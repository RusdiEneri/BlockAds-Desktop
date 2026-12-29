//! The local resolver: turns one datagram into an answer while recording the
//! verdict for telemetry, the live feed and the query log.

pub mod cache;
pub mod proto;
pub mod rewrite;
pub mod server;

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};

use crate::filter::{Action, Matcher};
use crate::upstream::DoHResolver;

use self::cache::UpstreamFailure;
use self::proto::{qtype, rcode, Request};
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
    pub app_name: String,
    pub app_path: String,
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
    pub fn record(&self, decision: Decision, cache_outcome: Option<bool>) {
        self.total.fetch_add(1, Ordering::Relaxed);
        match decision {
            Decision::Blocked => self.blocked.fetch_add(1, Ordering::Relaxed),
            Decision::Allowed => self.allowed.fetch_add(1, Ordering::Relaxed),
            Decision::Failed => self.failed.fetch_add(1, Ordering::Relaxed),
        };
        if let Some(hit) = cache_outcome {
            if hit {
                self.cache_hits.fetch_add(1, Ordering::Relaxed);
            } else {
                self.cache_misses.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

pub type Observer = Arc<dyn Fn(QueryEvent) + Send + Sync>;

/// Metadata needed to complete an upstream lookup on a worker thread.
pub struct UpstreamTask {
    pub request: Request,
    pub domain: String,
    pub query_type: String,
    pub allow_rule: String,
    pub app_name: String,
    pub app_path: String,
    pub upstream: Arc<DoHResolver>,
}

/// Outcome of the non-blocking local resolution stage.
pub enum FastPath {
    Reply(Vec<u8>),
    Upstream(Box<UpstreamTask>),
}

struct EventDetails {
    decision: Decision,
    latency_ms: u32,
    filter_rule: String,
    reason: String,
    rcode: u8,
}

#[derive(Clone, Copy)]
struct QuerySource<'a> {
    client_ip: &'a str,
    app_name: &'a str,
    app_path: &'a str,
    protocol: &'static str,
}

pub struct Resolver {
    matcher: RwLock<Arc<Matcher>>,
    rewriter: RwLock<Arc<Rewriter>>,
    upstream: RwLock<Option<Arc<DoHResolver>>>,
    cache: cache::DnsCache,
    failure: cache::FailureCache,
    breaker: Breaker,
    filtering_enabled: AtomicBool,
    sinkhole_ttl: u32,
    next_event_id: AtomicU64,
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
            next_event_id: AtomicU64::new(1),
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

    pub fn set_cache_enabled(&self, enabled: bool) {
        self.cache.set_enabled(enabled);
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
        self.breaker.is_open()
    }

    fn next_id(&self) -> u64 {
        self.next_event_id.fetch_add(1, Ordering::Relaxed)
    }

    fn publish(&self, event: QueryEvent, cache_outcome: Option<bool>) {
        self.counters.record(event.decision, cache_outcome);
        if let Some(observer) = self.observer.read().as_ref() {
            observer(event);
        }
    }

    fn make_event(
        &self,
        domain: String,
        query_type: String,
        source: QuerySource<'_>,
        details: EventDetails,
    ) -> QueryEvent {
        QueryEvent {
            id: self.next_id(),
            timestamp: crate::util::now_rfc3339(),
            domain,
            client_ip: source.client_ip.to_string(),
            app_name: source.app_name.to_string(),
            app_path: source.app_path.to_string(),
            query_type,
            decision: details.decision,
            latency_ms: details.latency_ms,
            filter_rule: details.filter_rule,
            reason: details.reason,
            protocol: source.protocol,
            rcode: details.rcode,
        }
    }

    /// Run rewrites, blocklists, cache lookup, failure damping, and breaker
    /// checks without touching the network.
    pub fn handle_fast(&self, raw: &[u8], client_ip: &str, protocol: &'static str) -> FastPath {
        self.handle_fast_with_app(raw, client_ip, "", "", protocol)
    }

    pub fn handle_fast_with_app(
        &self,
        raw: &[u8],
        client_ip: &str,
        app_name: &str,
        app_path: &str,
        protocol: &'static str,
    ) -> FastPath {
        let Some(request) = proto::parse_request(raw) else {
            return FastPath::Reply(Vec::new());
        };
        let domain = crate::util::canonical_domain(&request.question.name);
        let query_type = qtype::name(request.question.qtype);
        let source = QuerySource {
            client_ip,
            app_name,
            app_path,
            protocol,
        };

        if let Err(rcode) = proto::request_supported(&request) {
            let reply = proto::error_reply(&request, rcode);
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Failed,
                        latency_ms: 0,
                        filter_rule: String::new(),
                        reason: "malformed request rejected".into(),
                        rcode,
                    },
                ),
                None,
            );
            return FastPath::Reply(reply);
        }

        // Local rewrites win over blocklists and cache.
        if let Some(reply) = self.rewriter.read().rewrite(&request) {
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Allowed,
                        latency_ms: 0,
                        filter_rule: String::new(),
                        reason: "matched local DNS rewrite".into(),
                        rcode: rcode::NOERROR,
                    },
                ),
                None,
            );
            return FastPath::Reply(reply);
        }

        let verdict = if self.filtering_enabled() {
            self.matcher.read().match_domain(&domain)
        } else {
            Default::default()
        };
        if verdict.is_block() {
            let reply = proto::sinkhole_reply(&request, self.sinkhole_ttl);
            let reason = if verdict.source.is_empty() {
                "matched block rule".into()
            } else {
                format!("matched block rule from {}", verdict.source)
            };
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Blocked,
                        latency_ms: 0,
                        filter_rule: verdict.matched_domain,
                        reason,
                        rcode: rcode::NOERROR,
                    },
                ),
                None,
            );
            return FastPath::Reply(reply);
        }
        let allow_rule = if verdict.action == Some(Action::Allow) {
            verdict.matched_domain
        } else {
            String::new()
        };

        if let Some(mut cached) = self.cache.get(&request) {
            proto::set_id(&mut cached, request.header.id);
            proto::apply_question_case(&mut cached, &request);
            let cached_rcode = cached.get(3).map(|b| b & 0x0F).unwrap_or(rcode::NOERROR);
            let reason = if allow_rule.is_empty() {
                "cache hit".to_string()
            } else {
                format!("cache hit (allow rule {allow_rule})")
            };
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Allowed,
                        latency_ms: 0,
                        filter_rule: allow_rule,
                        reason,
                        rcode: cached_rcode,
                    },
                ),
                Some(true),
            );
            return FastPath::Reply(cached);
        }

        if self.failure.get(&request).is_some() {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Failed,
                        latency_ms: 0,
                        filter_rule: allow_rule,
                        reason: "cached upstream failure".into(),
                        rcode: rcode::SERVFAIL,
                    },
                ),
                Some(false),
            );
            return FastPath::Reply(reply);
        }

        // No plaintext fallback: SERVFAIL when DoH is unconfigured or open.
        let Some(upstream) = self.upstream.read().clone() else {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Failed,
                        latency_ms: 0,
                        filter_rule: allow_rule,
                        reason: "no upstream resolver configured".into(),
                        rcode: rcode::SERVFAIL,
                    },
                ),
                Some(false),
            );
            return FastPath::Reply(reply);
        };

        if !self.breaker.allow() {
            let reply = proto::error_reply(&request, rcode::SERVFAIL);
            self.publish(
                self.make_event(
                    domain,
                    query_type,
                    source,
                    EventDetails {
                        decision: Decision::Failed,
                        latency_ms: 0,
                        filter_rule: allow_rule,
                        reason: "upstream circuit breaker open".into(),
                        rcode: rcode::SERVFAIL,
                    },
                ),
                Some(false),
            );
            return FastPath::Reply(reply);
        }

        FastPath::Upstream(Box::new(UpstreamTask {
            request,
            domain,
            query_type,
            allow_rule,
            app_name: app_name.to_string(),
            app_path: app_path.to_string(),
            upstream,
        }))
    }

    /// Execute the blocking DoH lookup returned by `handle_fast`.
    pub fn finish_upstream(
        &self,
        task: UpstreamTask,
        client_ip: &str,
        protocol: &'static str,
    ) -> Vec<u8> {
        let source = QuerySource {
            client_ip,
            app_name: &task.app_name,
            app_path: &task.app_path,
            protocol,
        };
        let started = std::time::Instant::now();
        match task.upstream.resolve(&task.request.raw) {
            Ok((mut reply, rcode)) => {
                self.breaker.record_success();
                let latency = started.elapsed().as_millis() as u32;
                proto::set_id(&mut reply, task.request.header.id);
                if rcode == rcode::NOERROR || rcode == rcode::NXDOMAIN {
                    self.cache.put(&task.request, &reply);
                } else if rcode == rcode::SERVFAIL {
                    self.failure.set(&task.request, UpstreamFailure::ServFail);
                }
                let decision = if rcode == rcode::SERVFAIL {
                    Decision::Failed
                } else {
                    Decision::Allowed
                };
                let reason = if task.allow_rule.is_empty() {
                    format!("resolved upstream in {latency} ms")
                } else {
                    format!(
                        "allow rule {}, resolved upstream in {latency} ms",
                        task.allow_rule
                    )
                };
                self.publish(
                    self.make_event(
                        task.domain,
                        task.query_type,
                        source,
                        EventDetails {
                            decision,
                            latency_ms: latency,
                            filter_rule: task.allow_rule,
                            reason,
                            rcode,
                        },
                    ),
                    Some(false),
                );
                reply
            }
            Err(err) => {
                self.breaker.record_failure();
                self.failure.set(&task.request, UpstreamFailure::Transport);
                let reply = proto::error_reply(&task.request, rcode::SERVFAIL);
                self.publish(
                    self.make_event(
                        task.domain,
                        task.query_type,
                        source,
                        EventDetails {
                            decision: Decision::Failed,
                            latency_ms: started.elapsed().as_millis() as u32,
                            filter_rule: task.allow_rule,
                            reason: format!("upstream failure: {err}"),
                            rcode: rcode::SERVFAIL,
                        },
                    ),
                    Some(false),
                );
                reply
            }
        }
    }

    /// Synchronous entry point used by TCP workers, TUN pump, and probes.
    pub fn handle(&self, raw: &[u8], client_ip: &str, protocol: &'static str) -> Vec<u8> {
        match self.handle_fast(raw, client_ip, protocol) {
            FastPath::Reply(reply) => reply,
            FastPath::Upstream(task) => self.finish_upstream(*task, client_ip, protocol),
        }
    }

    pub fn handle_with_port(
        &self,
        raw: &[u8],
        client_ip: &str,
        client_port: u16,
        protocol: &'static str,
    ) -> Vec<u8> {
        let (app_name, app_path) = crate::app_lookup::resolve_owner(client_ip, client_port, "UDP");
        match self.handle_fast_with_app(raw, client_ip, &app_name, &app_path, protocol) {
            FastPath::Reply(reply) => reply,
            FastPath::Upstream(task) => self.finish_upstream(*task, client_ip, protocol),
        }
    }

    /// Answer a probe without touching the network.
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

struct BreakerState {
    failures: u32,
    open_until_ms: u64,
    backoff_ms: u64,
    probe_in_flight: bool,
}

/// Three-state circuit breaker: closed, open with exponential backoff, and
/// single-probe half-open once the deadline elapses.
pub struct Breaker {
    state: Mutex<BreakerState>,
}

impl Breaker {
    fn new() -> Self {
        Self {
            state: Mutex::new(BreakerState {
                failures: 0,
                open_until_ms: 0,
                backoff_ms: 1_000,
                probe_in_flight: false,
            }),
        }
    }

    pub fn is_open(&self) -> bool {
        let state = self.state.lock();
        crate::util::unix_now_millis() < state.open_until_ms
    }

    pub fn allow(&self) -> bool {
        let mut state = self.state.lock();
        if state.open_until_ms == 0 {
            return true;
        }
        let now = crate::util::unix_now_millis();
        if now < state.open_until_ms || state.probe_in_flight {
            return false;
        }
        // Admit one half-open probe instead of unleashing every queued query.
        state.probe_in_flight = true;
        true
    }

    pub fn record_success(&self) {
        let mut state = self.state.lock();
        state.failures = 0;
        state.open_until_ms = 0;
        state.backoff_ms = 1_000;
        state.probe_in_flight = false;
    }

    pub fn record_failure(&self) {
        let mut state = self.state.lock();
        if state.probe_in_flight {
            state.probe_in_flight = false;
            state.backoff_ms = (state.backoff_ms * 2).min(300_000);
            state.open_until_ms = crate::util::unix_now_millis() + state.backoff_ms;
            return;
        }
        state.failures = state.failures.saturating_add(1);
        if state.failures < 3 {
            return;
        }
        state.failures = 0;
        state.backoff_ms = (state.backoff_ms * 2).min(300_000);
        state.open_until_ms = crate::util::unix_now_millis() + state.backoff_ms;
    }

    pub fn reset(&self) {
        self.record_success();
    }
}

/// `0.0.0.0` and `::` helpers so the rewriter does not re-parse literals.
pub fn zero_v4() -> [u8; 4] {
    Ipv4Addr::UNSPECIFIED.octets()
}

pub fn zero_v6() -> [u8; 16] {
    Ipv6Addr::UNSPECIFIED.octets()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaker_admits_single_half_open_probe() {
        let breaker = Breaker::new();
        breaker.record_failure();
        breaker.record_failure();
        assert!(breaker.allow());
        breaker.record_failure();
        assert!(breaker.is_open());
        assert!(!breaker.allow());

        // Simulate deadline reached.
        breaker.state.lock().open_until_ms = 1;
        assert!(breaker.allow(), "first probe allowed");
        assert!(!breaker.allow(), "concurrent second probe rejected");
        breaker.record_success();
        assert!(breaker.allow());
        assert!(!breaker.is_open());
    }
}
