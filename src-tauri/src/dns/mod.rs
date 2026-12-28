//! The local resolver: turns one datagram into an answer while recording the
//! verdict for telemetry, the live feed and the query log.

pub mod cache;
pub mod proto;
pub mod rewrite;
pub mod server;

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::RwLock;

use crate::filter::{Action, Matcher};
use crate::upstream::DoHResolver;

use self::cache::UpstreamFailure;
use self::proto::{qtype, rcode};
use self::rewrite::Rewriter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Blocked,
    Allowed,
    Failed,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Blocked => "BLOCKED",
            Decision::Allowed => "ALLOWED",
            Decision::Failed => "FAILED",
        }
    }
}

/// One resolved (or refused) query. This struct is what the UI renders.
#[derive(Debug, Clone)]
pub struct QueryEvent {
    pub id: u64,
    pub timestamp: String,
    pub domain: String,
    pub client_ip: String,
    pub query_type: String,
    pub decision: Decision,
    pub latency_ms: u32,
    pub filter_rule: String,
    pub reason: String,
    pub protocol: &'static str,
    pub rcode: u8,
}

/// Rolling engine counters. Every number here is measured, never synthesised.
#[derive(Debug, Default)]
pub struct EngineCounters {
    pub total: AtomicU64,
    pub allowed: AtomicU64,
    pub blocked: AtomicU64,
    pub failed: AtomicU64,
    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
}

impl EngineCounters {
    pub fn record(&self, decision: Decision, cache_hit: bool) {
        self.total.fetch_add(1, Ordering::Relaxed);
        match decision {
            Decision::Blocked => self.blocked.fetch_add(1, Ordering::Relaxed),
            Decision::Allowed => self.allowed.fetch_add(1, Ordering::Relaxed),
            Decision::Failed => self.failed.fetch_add(1, Ordering::Relaxed),
        };
        if cache_hit {
            self.cache_hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.cache_misses.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub type Observer = Arc<dyn Fn(QueryEvent) + Send + Sync>;

pub struct Resolver {
    matcher: RwLock<Arc<Matcher>>,
    rewriter: RwLock<Arc<Rewriter>>,
    upstream: RwLock<Option<Arc<DoHResolver>>>,
    cache: cache::DnsCache,
    failure: cache::FailureCache,
    breaker: Breaker,
    filtering_enabled: AtomicBool,
    sinkhole_ttl: u32,
    counters: Arc<EngineCounters>,
    observer: RwLock<Option<Observer>>,
}

impl Resolver {
    pub fn new(cache_capacity: usize) -> Self {
        Self {
            matcher: RwLock::new(Matcher::from_rules(std::iter::empty())),
            rewriter: RwLock::new(Arc::new(Rewriter::default())),
            upstream: RwLock::new(None),
            cache: cache::DnsCache::new(cache_capacity),
            failure: cache::FailureCache::new(),
            breaker: Breaker::new(),
            filtering_enabled: AtomicBool::new(true),
            sinkhole_ttl: 60,
            counters: Arc::new(EngineCounters::default()),
            observer: RwLock::new(None),
        }
    }

    pub fn counters(&self) -> Arc<EngineCounters> {
        Arc::clone(&self.counters)
    }

    pub fn set_observer(&self, observer: Observer) {
        *self.observer.write() = Some(observer);
    }

    pub fn set_matcher(&self, matcher: Arc<Matcher>) {
        *self.matcher.write() = matcher;
    }

    pub fn matcher(&self) -> Arc<Matcher> {
        Arc::clone(&self.matcher.read())
    }

    pub fn set_rewriter(&self, rewriter: Arc<Rewriter>) {
        *self.rewriter.write() = rewriter;
    }

    pub fn rewriter(&self) -> Arc<Rewriter> {
        Arc::clone(&self.rewriter.read())
    }

    pub fn set_upstream(&self, upstream: Option<Arc<DoHResolver>>) {
        *self.upstream.write() = upstream;
    }

    pub fn has_upstream(&self) -> bool {
        self.upstream.read().is_some()
    }

    /// Last measured DoH round trip. `None` until the first successful query.
    pub fn upstream_latency_ms(&self) -> Option<u32> {
        self.upstream
            .read()
            .as_ref()
            .map(|resolver| resolver.latency_ms())
            .filter(|value| *value > 0)
    }

    pub fn set_filtering_enabled(&self, enabled: bool) {
        self.filtering_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn filtering_enabled(&self) -> bool {
        self.filtering_enabled.load(Ordering::Relaxed)
    }

    pub fn flush(&self) {
        self.cache.flush();
        self.failure.flush();
        self.breaker.reset();
    }

    pub fn cache_stats(&self) -> cache::CacheStats {
        self.cache.stats()
    }

    pub fn breaker_open(&self) -> bool {
        !self.breaker.allow()
    }

    fn publish(&self, event: QueryEvent) {
        self.counters
            .record(event.decision, event.reason.starts_with("cache hit"));
        if let Some(observer) = self.observer.read().as_ref() {
            observer(event);
        }
    }

    /// Synchronous entry point used by the UDP/TCP listener and by the
    /// dashboard's manual probe. Blocking is fine: each socket has its own
    /// worker.
    pub fn handle(&self, raw: &[u8], client_ip: &str, protocol: &'static str) -> Vec<u8> {
        let Some(request) = proto::parse_request(raw) else {
            return Vec::new();
        };
        let now_ms = crate::util::unix_now_millis();
        let domain = crate::util::canonical_domain(&request.question.name);
        let query_type = qtype::name(request.question.qtype);
        let base =
            |decision: Decision, latency_ms: u32, rule: String, reason: String, rcode: u8| {
                QueryEvent {
                    id: now_ms,
                    timestamp: crate::util::now_rfc3339(),
                    domain: domain.clone(),
                    client_ip: client_ip.to_string(),
                    query_type: query_type.clone(),
                    decision,
                    latency_ms,
                    filter_rule: rule,
                    reason,
                    protocol,
                    rcode,
                }
            };

        if let Err(rcode) = proto::request_supported(&request) {
            let reply = proto::error_reply(&request, rcode);
            self.publish(base(
                Decision::Failed,
                0,
                String::new(),
                "malformed request rejected".into(),
                rcode,
            ));
            return reply;
        }

        // 1. Local rewrites win over everything, including blocklists.
        if let Some(reply) = self.rewriter.read().rewrite(&request) {
            self.publish(base(
                Decision::Allowed,
                0,
                String::new(),
                "matched local DNS rewrite".into(),
                rcode::NOERROR,
            ));
            return reply;
        }

        // 2. Blocklist verdict.
        let verdict = if self.filtering_enabled() {
            self.matcher.read().match_domain(&domain)
        } else {
            Default::default()
        };
        if verdict.is_block() {
            let reply = proto::sinkhole_reply(&request, self.sinkhole_ttl);
            self.publish(base(
                Decision::Blocked,
                0,
                verdict.matched_domain.clone(),
                if verdict.source.is_empty() {
                    "matched block rule".into()
                } else {
                    format!("matched block rule from {}", verdict.source)
                },
                rcode::NOERROR,
            ));
            return reply;
        }
        let allow_rule = if verdict.action == Some(Action::Allow) {
            verdict.matched_domain.clone()
        } else {
            String::new()
        };

        // 3. Cache.
        if let Some(mut cached) = self.cache.get(&request) {
            proto::set_id(&mut cached, request.header.id);
            proto::apply_question_case(&mut cached, &request);
            let reason = if allow_rule.is_empty() {
                "cache hit".to_string()
            } else {
                format!("cache hit (allow rule {allow_rule})")
            };
            self.publish(base(
                Decision::Allowed,
                0,
                allow_rule,
                reason,
                rcode::NOERROR,
            ));
            return cached;
        }

        // 4. Recent failure cache (RFC 9520 style damping).
        if self.failure.get(&request).is_some() {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(base(
                Decision::Failed,
                0,
                allow_rule,
                "cached upstream failure".into(),
                rcode::SERVFAIL,
            ));
            return reply;
        }

        // 5. Upstream. No plaintext fallback: if DoH is unusable, SERVFAIL.
        let Some(upstream) = self.upstream.read().clone() else {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(base(
                Decision::Failed,
                0,
                allow_rule,
                "no upstream resolver configured".into(),
                rcode::SERVFAIL,
            ));
            return reply;
        };

        if !self.breaker.allow() {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(base(
                Decision::Failed,
                0,
                allow_rule,
                "upstream circuit breaker open".into(),
                rcode::SERVFAIL,
            ));
            return reply;
        }

        let started = std::time::Instant::now();
        match upstream.resolve(raw) {
            Ok((mut reply, rcode)) => {
                self.breaker.record_success();
                let latency = started.elapsed().as_millis() as u32;
                proto::set_id(&mut reply, request.header.id);
                if rcode == rcode::NOERROR {
                    self.cache.put(&request, &reply);
                } else if rcode == rcode::NXDOMAIN {
                    self.failure.set(&request, UpstreamFailure::Negative);
                    self.cache.put(&request, &reply);
                } else if rcode == rcode::SERVFAIL {
                    self.failure.set(&request, UpstreamFailure::ServFail);
                }
                let decision = if rcode == rcode::SERVFAIL {
                    Decision::Failed
                } else {
                    Decision::Allowed
                };
                let reason = if allow_rule.is_empty() {
                    format!("resolved upstream in {latency} ms")
                } else {
                    format!("allow rule {allow_rule}, resolved upstream in {latency} ms")
                };
                self.publish(base(decision, latency, allow_rule, reason, rcode));
                reply
            }
            Err(err) => {
                self.breaker.record_failure();
                self.failure.set(&request, UpstreamFailure::Transport);
                let reply = proto::error_reply(&request, rcode::SERVFAIL);
                self.publish(base(
                    Decision::Failed,
                    started.elapsed().as_millis() as u32,
                    allow_rule,
                    format!("upstream failure: {err}"),
                    rcode::SERVFAIL,
                ));
                reply
            }
        }
    }

    /// Answer a probe without touching the network, used by the dashboard's
    /// "test a domain" control so the operator can see the verdict text.
    pub fn explain(&self, domain: &str) -> String {
        let verdict = self.matcher.read().match_domain(domain);
        match verdict.action {
            Some(Action::Block) => format!(
                "BLOCK via {} rule {}",
                verdict.source, verdict.matched_domain
            ),
            Some(Action::Allow) => format!(
                "ALLOW via {} rule {}",
                verdict.source, verdict.matched_domain
            ),
            None => "PASS, no rule matched".to_string(),
        }
    }
}

/// Three-state breaker: closed, open with a deadline, half-open after it.
pub struct Breaker {
    failures: AtomicU64,
    open_until_ms: AtomicU64,
    backoff_ms: AtomicU64,
}

impl Breaker {
    fn new() -> Self {
        Self {
            failures: AtomicU64::new(0),
            open_until_ms: AtomicU64::new(0),
            backoff_ms: AtomicU64::new(1_000),
        }
    }

    pub fn allow(&self) -> bool {
        let until = self.open_until_ms.load(Ordering::Relaxed);
        crate::util::unix_now_millis() >= until
    }

    pub fn record_success(&self) {
        self.failures.store(0, Ordering::Relaxed);
        self.open_until_ms.store(0, Ordering::Relaxed);
        self.backoff_ms.store(1_000, Ordering::Relaxed);
    }

    pub fn record_failure(&self) {
        let failures = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
        if failures < 3 {
            return;
        }
        let backoff = (self.backoff_ms.load(Ordering::Relaxed) * 2).min(300_000);
        self.backoff_ms.store(backoff, Ordering::Relaxed);
        let until = crate::util::unix_now_millis() + backoff;
        self.open_until_ms.store(until, Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.record_success();
        self.failures.store(0, Ordering::Relaxed);
    }
}

/// `0.0.0.0` and `::` helpers so the rewriter does not re-parse literals.
pub fn zero_v4() -> [u8; 4] {
    Ipv4Addr::UNSPECIFIED.octets()
}

pub fn zero_v6() -> [u8; 16] {
    Ipv6Addr::UNSPECIFIED.octets()
}
