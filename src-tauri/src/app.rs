//! Application state and the Tauri command surface.
//!
//! One `AppState` owns the engine handles; every command returns plain serde
//! data so the React layer stays a thin view.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::catalog::{self, CatalogItem, Preview, SafeSearchProvider};
use crate::dns::rewrite::{Rewriter, Rule};
use crate::dns::server::Listener;
use crate::dns::{QueryEvent, Resolver};
use crate::filter::{Action, Format, Matcher};
use crate::firewall::{FirewallRule, FirewallStatus, WfpController};
use crate::platform::{self, StartupStatus};
use crate::storage::{self, CustomRule, LogEntry, LogQuery, Settings, Store, Subscription};
use crate::upstream::{self, DoHResolver, FetchOutcome};
use crate::util;
use crate::wintun_vpn::{self, WintunStatus, WintunTunnel};

static NEXT_SUB_SEQ: AtomicU64 = AtomicU64::new(1);

struct CachedSubRules {
    checksum: String,
    rules: Vec<(String, Action)>,
}

struct CachedPreview {
    normalized_url: String,
    body: String,
    etag: String,
    last_modified: String,
    stored_at: Instant,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterUpdateInput {
    pub id: String,
    pub name: String,
    pub source_url: String,
    pub format: String,
    pub category: String,
    pub description: String,
}

pub struct AppState {
    core: RwLock<Core>,
    engine: Arc<Resolver>,
    db: Arc<Mutex<Store>>,
    feed: Arc<Mutex<VecDeque<LiveEvent>>>,
    log_queue: Arc<Mutex<Vec<LogEntry>>>,
    sub_cache: Mutex<HashMap<String, CachedSubRules>>,
    preview_cache: Mutex<Option<CachedPreview>>,
    armed: AtomicBool,
    last_error: RwLock<Option<String>>,
    started_at: Instant,
    listener: Mutex<Option<Listener>>,
    listener_v6: Mutex<Option<Listener>>,
    wintun: Mutex<Option<WintunTunnel>>,
    wfp: WfpController,
    loop_running: Arc<AtomicBool>,
    next_update_at: Arc<Mutex<Option<i64>>>,
    peak_qps: AtomicU64,
    qps_snapshot: Mutex<(u64, f64)>,
}

struct Core {
    settings: Settings,
    custom_rules: Vec<CustomRule>,
    subscriptions: Vec<Subscription>,
    rewrites: Vec<Rule>,
    safe_search: Vec<String>,
    firewall_rules: Vec<FirewallRule>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEvent {
    pub id: u64,
    pub time: String,
    pub domain: String,
    pub query_type: String,
    pub status: &'static str,
    pub latency_ms: u32,
    pub rule: String,
    pub client_ip: String,
    pub app_name: String,
    pub app_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectionStatus {
    pub running: bool,
    pub armed: bool,
    pub system_dns: bool,
    pub mode: String,
    pub state: String,
    pub listen_addr: String,
    pub upstream_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryLogRequest {
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub status: String,
    pub query_type: Option<String>,
    pub app_name: Option<String>,
    pub hours: Option<i64>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_limit() -> i64 {
    200
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub engine: String,
    pub platform: String,
    pub data_dir: String,
    pub portable: bool,
    pub elevated: bool,
    pub milestone: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryStats {
    pub queries_per_sec: f64,
    pub peak_queries_per_sec: u64,
    pub cache_hit_rate: f64,
    pub cached_entries: usize,
    pub cache_capacity: usize,
    pub total_answers: i64,
    pub total_blocked: i64,
    pub blocked_percent: f64,
    pub upstream_latency_ms: u32,
    pub memory_mb: f64,
    pub uptime_seconds: i64,
    pub breaker_open: bool,
    pub engine_version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterList {
    pub id: String,
    pub name: String,
    pub source_url: String,
    pub enabled: bool,
    pub format: String,
    pub rule_count: i64,
    pub last_updated: String,
    pub last_attempt_at: String,
    pub last_success_at: String,
    pub last_status: String,
    pub last_error: String,
    pub description: String,
    pub category: String,
    pub starred: bool,
}

impl From<&Subscription> for FilterList {
    fn from(sub: &Subscription) -> Self {
        Self {
            id: sub.id.clone(),
            name: sub.name.clone(),
            source_url: sub.source_url.clone(),
            enabled: sub.enabled,
            format: sub.format.clone(),
            rule_count: sub.rule_count,
            last_updated: if sub.last_success_at.is_empty() {
                sub.last_attempt_at.clone()
            } else {
                sub.last_success_at.clone()
            },
            last_attempt_at: sub.last_attempt_at.clone(),
            last_success_at: sub.last_success_at.clone(),
            last_status: sub.last_status.clone(),
            last_error: sub.last_error.clone(),
            description: sub.description.clone(),
            category: sub.category.clone(),
            starred: sub.starred,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerStatus {
    pub interval_hours: i64,
    pub next_update_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupSubscription {
    name: String,
    source_url: String,
    enabled: bool,
    format: String,
    description: String,
    category: String,
    #[serde(default)]
    starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupPayload {
    version: u32,
    exported_at: String,
    settings: Settings,
    custom_rules: Vec<CustomRule>,
    rewrites: Vec<Rule>,
    safe_search: Vec<String>,
    subscriptions: Vec<BackupSubscription>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub source_url: String,
    pub format: String,
    pub homepage: String,
    pub maintainer: String,
    pub license: String,
    pub is_subscribed: bool,
    pub subscribed_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticCheck {
    pub name: String,
    pub category: String,
    pub status: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeSearchRow {
    pub id: String,
    pub name: String,
    pub domains: Vec<String>,
    pub target: String,
    pub doc_url: String,
    pub enabled: bool,
    pub status: String,
    pub warning: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub subscription_id: String,
    pub status: String,
    pub rule_count: i64,
    pub message: String,
}

impl AppState {
    fn bootstrap(app: &AppHandle) -> Result<Self, String> {
        let data_dir = platform::data_dir();
        let store = Store::open(&data_dir)?;
        let mut settings = store.settings()?;
        // Reconcile stale system_dns_integrated if Windows adapters no longer point to loopback or TUN DNS.
        if settings.system_dns_integrated {
            let still_routed = platform::adapter_dns_servers()
                .map(|adapters| {
                    !adapters.is_empty()
                        && adapters.iter().all(|(_, servers)| {
                            !servers.is_empty()
                                && servers
                                    .iter()
                                    .all(|s| s == "127.0.0.1" || s == wintun_vpn::TUN_DNS_IP)
                        })
                })
                .unwrap_or(false);
            if !still_routed {
                settings.system_dns_integrated = false;
                let _ = store.save_settings(&settings);
            }
        }
        let engine = Arc::new(Resolver::new(settings.cache_size.max(64) as usize));
        engine.set_cache_enabled(settings.cache_enabled);

        let initial_interval = settings.filter_update_interval_hours;
        let initial_fw_enabled = settings.firewall_enabled;
        let initial_fw_rules = store.firewall_rules()?;
        let initial_next = if initial_interval > 0 {
            Some(util::unix_now() + initial_interval * 3600)
        } else {
            None
        };
        let state = Self {
            core: RwLock::new(Core {
                settings,
                custom_rules: store.rules()?,
                subscriptions: store.subscriptions()?,
                rewrites: store.rewrites()?,
                safe_search: store.safe_search_enabled()?,
                firewall_rules: initial_fw_rules.clone(),
            }),
            engine: Arc::clone(&engine),
            db: Arc::new(Mutex::new(store)),
            feed: Arc::new(Mutex::new(VecDeque::with_capacity(200))),
            log_queue: Arc::new(Mutex::new(Vec::new())),
            sub_cache: Mutex::new(HashMap::new()),
            preview_cache: Mutex::new(None),
            armed: AtomicBool::new(false),
            last_error: RwLock::new(None),
            started_at: Instant::now(),
            listener: Mutex::new(None),
            listener_v6: Mutex::new(None),
            wintun: Mutex::new(None),
            wfp: WfpController::new(),
            loop_running: Arc::new(AtomicBool::new(true)),
            next_update_at: Arc::new(Mutex::new(initial_next)),
            peak_qps: AtomicU64::new(0),
            qps_snapshot: Mutex::new((0, 0.0)),
        };

        state.install_observer(app);
        state.rebuild_index()?;
        state.rebuild_rewrites();
        state.rebuild_upstream()?;
        if initial_fw_enabled {
            let _ = state.wfp.sync(true, &initial_fw_rules);
        }
        state.start_writer(app);
        Ok(state)
    }

    fn install_observer(&self, app: &AppHandle) {
        let handle = app.clone();
        let feed = Arc::clone(&self.feed);
        let queue = Arc::clone(&self.log_queue);
        self.engine.set_observer(Arc::new(move |event: QueryEvent| {
            let live = LiveEvent {
                id: event.id,
                time: util::clock_hms(util::unix_now()),
                domain: event.domain.clone(),
                query_type: event.query_type.clone(),
                status: event.decision.as_str(),
                latency_ms: event.latency_ms,
                rule: if event.filter_rule.is_empty() {
                    "-".to_string()
                } else {
                    event.filter_rule.clone()
                },
                client_ip: event.client_ip.clone(),
                app_name: event.app_name.clone(),
                app_path: event.app_path.clone(),
            };
            {
                let mut feed = feed.lock();
                feed.push_front(live.clone());
                if feed.len() > 200 {
                    feed.pop_back();
                }
            }
            {
                let mut queue = queue.lock();
                if queue.len() < 4_096 {
                    queue.push(LogEntry {
                        id: format!("{}-{}", util::unix_now_millis(), event.id),
                        timestamp: event.timestamp.clone(),
                        domain: event.domain.clone(),
                        client_ip: event.client_ip.clone(),
                        app_name: event.app_name.clone(),
                        app_path: event.app_path.clone(),
                        query_type: event.query_type.clone(),
                        status: event.decision.as_str().to_string(),
                        upstream_latency_ms: event.latency_ms as i64,
                        filter_rule: event.filter_rule.clone(),
                        reason: event.reason.clone(),
                    });
                }
            }
            let _ = handle.emit("query:event", &live);
        }));
    }

    /// Persist the live feed into SQLite in batches so the DNS path never
    /// waits on disk.
    fn start_writer(&self, app: &AppHandle) {
        let queue = Arc::clone(&self.log_queue);
        let db = Arc::clone(&self.db);
        let running = Arc::clone(&self.loop_running);
        let handle = app.clone();
        std::thread::spawn(move || {
            while running.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(750));
                let batch: Vec<LogEntry> = {
                    let mut queue = queue.lock();
                    if queue.is_empty() {
                        continue;
                    }
                    std::mem::take(&mut *queue)
                };
                let outcome = db.lock().insert_log_entries(&batch);
                if let Err(err) = outcome {
                    let _ = handle.emit("log:write-error", err);
                }
            }
        });
    }

    fn flush_logs(&self) {
        let batch: Vec<LogEntry> = {
            let mut queue = self.log_queue.lock();
            if queue.is_empty() {
                return;
            }
            std::mem::take(&mut *queue)
        };
        let _ = self.db.lock().insert_log_entries(&batch);
    }

    fn rebuild_index(&self) -> Result<(), String> {
        let (custom_rules, subscriptions) = {
            let core = self.core.read();
            (core.custom_rules.clone(), core.subscriptions.clone())
        };
        let mut cache = self.sub_cache.lock();
        let active_ids: std::collections::HashSet<&str> = subscriptions
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.as_str())
            .collect();
        cache.retain(|id, _| active_ids.contains(id.as_str()));

        for sub in subscriptions.iter().filter(|s| s.enabled) {
            let needs_parse = cache
                .get(&sub.id)
                .map(|c| c.checksum != sub.content_checksum || sub.content_checksum.is_empty())
                .unwrap_or(true);
            if needs_parse {
                let snapshot = self.db.lock().snapshot(&sub.id).ok().flatten();
                let Some(content) = snapshot else {
                    continue;
                };
                let mut parsed = crate::filter::parse_filter_list(
                    std::io::Cursor::new(&content),
                    Format::parse(&sub.format),
                );
                if parsed.rules.is_empty() && !sub.format.eq_ignore_ascii_case("auto") {
                    parsed = crate::filter::parse_filter_list(
                        std::io::Cursor::new(&content),
                        Format::Auto,
                    );
                }
                let rules = parsed
                    .rules
                    .into_iter()
                    .map(|r| (r.domain, r.action))
                    .collect();
                cache.insert(
                    sub.id.clone(),
                    CachedSubRules {
                        checksum: sub.content_checksum.clone(),
                        rules,
                    },
                );
            }
        }

        // Borrow domain/source slices straight from custom_rules and sub_cache to avoid
        // cloning hundreds of thousands of Strings on every rule toggle.
        let custom_canonical: Vec<(String, Action)> = custom_rules
            .iter()
            .filter(|r| r.enabled)
            .map(|rule| {
                let action = if rule.action.eq_ignore_ascii_case("ALLOW") {
                    Action::Allow
                } else {
                    Action::Block
                };
                (util::canonical_domain(&rule.domain), action)
            })
            .collect();

        let mut refs: Vec<(&str, Action, &str)> = Vec::new();
        for (domain, action) in &custom_canonical {
            refs.push((domain.as_str(), *action, "custom"));
        }
        for sub in subscriptions.iter().filter(|s| s.enabled) {
            if let Some(cached) = cache.get(&sub.id) {
                refs.reserve(cached.rules.len());
                let source = sub.name.as_str();
                for (domain, action) in &cached.rules {
                    refs.push((domain.as_str(), *action, source));
                }
            }
        }
        let matcher = Matcher::from_rules(refs);
        drop(cache);
        self.engine.set_matcher(matcher);
        Ok(())
    }

    fn rebuild_rewrites(&self) {
        let core = self.core.read();
        // SafeSearch goes in first so explicit user rewrites always take precedence.
        let mut rules = catalog::providers_to_rules(&core.safe_search);
        rules.extend(core.rewrites.clone());
        self.engine.set_rewriter(Arc::new(Rewriter::build(&rules)));
    }

    fn rebuild_upstream(&self) -> Result<(), String> {
        let settings = self.core.read().settings.clone();
        match DoHResolver::new(
            &settings.upstream_doh_url,
            &settings.bootstrap_dns,
            Duration::from_secs(5),
        ) {
            Ok(resolver) => {
                self.engine.set_upstream(Some(resolver));
                *self.last_error.write() = None;
                Ok(())
            }
            Err(err) => {
                self.engine.set_upstream(None);
                *self.last_error.write() = Some(err.clone());
                Err(err)
            }
        }
    }

    fn protection_status(&self) -> ProtectionStatus {
        let core = self.core.read();
        let mode = core.settings.protection_mode.clone();
        let tun_active = self.wintun.lock().is_some();
        let listener = self.listener.lock();
        let running = listener.is_some() || tun_active;
        let listen_addr = if tun_active {
            format!(
                "{} -> {}:53 (TUN)",
                wintun_vpn::TUN_CLIENT_IP,
                wintun_vpn::TUN_DNS_IP
            )
        } else {
            listener
                .as_ref()
                .map(|l| format!("127.0.0.1:{}", l.port()))
                .unwrap_or_else(|| "-".to_string())
        };
        drop(listener);
        let armed = self.armed.load(Ordering::Relaxed);
        let system_dns = armed && (tun_active || core.settings.system_dns_integrated);
        let message = if !running {
            "The DNS listener is not running. Restart the app to rebind it.".to_string()
        } else if !armed {
            if mode == "wintun" {
                "Local VPN (Wintun) mode is selected. Enable protection to start the virtual TUN adapter.".to_string()
            } else {
                "The engine listens on loopback only. Windows traffic still uses its current DNS servers.".to_string()
            }
        } else if tun_active {
            "Local VPN (BlockAds VPN TUN) is active. All adapter DNS queries pass through Wintun."
                .to_string()
        } else if system_dns {
            "System DNS is routed through BlockAds loopback proxy. Filtering covers every application.".to_string()
        } else {
            "Filtering is active on the loopback listener. Enable system wide DNS to cover all applications.".to_string()
        };
        ProtectionStatus {
            running,
            armed,
            system_dns,
            mode,
            state: if !running {
                "STOPPED"
            } else if armed {
                "RUN"
            } else {
                "STANDBY"
            }
            .to_string(),
            listen_addr,
            upstream_url: core.settings.upstream_doh_url.clone(),
            message,
        }
    }

    fn stop_wintun(&self) {
        self.wintun.lock().take();
    }

    fn persist_settings(&self, settings: &Settings) -> Result<(), String> {
        self.db.lock().save_settings(settings)
    }

    fn ensure_listener(&self) -> Result<(), String> {
        let mut slot = self.listener.lock();
        if slot.is_some() {
            return Ok(());
        }
        // 53 is the only port Windows will accept for adapter DNS, so try it
        // first. Falling back to an ephemeral port keeps the engine usable for
        // loopback testing, but system wide coverage then reports honestly that
        // it is unavailable.
        let attempt = Listener::bind(Arc::clone(&self.engine), false, 53)
            .or_else(|_| Listener::bind(Arc::clone(&self.engine), false, 0));
        match attempt {
            Ok(listener) => {
                let port = listener.port();
                let mut v6_slot = self.listener_v6.lock();
                if v6_slot.is_none() {
                    if let Ok(v6) = Listener::bind(Arc::clone(&self.engine), true, port) {
                        *v6_slot = Some(v6);
                    }
                }
                *slot = Some(listener);
                Ok(())
            }
            Err(err) => Err(format!("Could not start the DNS listener: {err}")),
        }
    }

    fn ipv6_bound(&self) -> bool {
        self.listener_v6.lock().is_some()
    }

    fn listener_is_standard(&self) -> bool {
        self.listener
            .lock()
            .as_ref()
            .map(|l| l.port() == 53)
            .unwrap_or(false)
    }
}

fn catalog_rows(state: &AppState) -> Vec<CatalogRow> {
    let subs = state.core.read().subscriptions.clone();
    catalog::CATALOG
        .iter()
        .map(|item: &CatalogItem| {
            let existing = subs.iter().find(|s| {
                catalog::normalize_url(&s.source_url) == catalog::normalize_url(item.source_url)
            });
            CatalogRow {
                id: item.id.to_string(),
                name: item.name.to_string(),
                description: item.description.to_string(),
                category: item.category.to_string(),
                source_url: item.source_url.to_string(),
                format: item.format.to_string(),
                homepage: item.homepage.to_string(),
                maintainer: item.maintainer.to_string(),
                license: item.license.to_string(),
                is_subscribed: existing.is_some(),
                subscribed_id: existing.map(|s| s.id.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

fn safe_search_rows(state: &AppState) -> Vec<SafeSearchRow> {
    let enabled = state.core.read().safe_search.clone();
    catalog::SAFESEARCH_PROVIDERS
        .iter()
        .map(|p: &SafeSearchProvider| {
            let on = enabled.iter().any(|id| id == p.id);
            SafeSearchRow {
                id: p.id.to_string(),
                name: p.name.to_string(),
                domains: p.domains.iter().map(|d| d.to_string()).collect(),
                target: p.target.to_string(),
                doc_url: p.doc_url.to_string(),
                enabled: on,
                status: if !p.supported {
                    "UNSUPPORTED"
                } else if on {
                    "ACTIVE"
                } else {
                    "DISABLED"
                }
                .to_string(),
                warning: p.warning.to_string(),
            }
        })
        .collect()
}

fn sort_subscriptions(subs: &mut [Subscription]) {
    subs.sort_by(|a, b| b.starred.cmp(&a.starred).then_with(|| a.name.cmp(&b.name)));
}

fn sync_sub_error(state: &AppState, id: &str, message: &str) {
    let _ = state.db.lock().update_subscription_state(
        id,
        storage::SubscriptionPatch {
            status: Some("error"),
            error: Some(message),
            ..Default::default()
        },
    );
    let now = util::now_rfc3339();
    let mut core = state.core.write();
    for sub in core.subscriptions.iter_mut() {
        if sub.id == id {
            sub.last_status = "error".into();
            sub.last_error = message.to_string();
            sub.last_attempt_at = now.clone();
        }
    }
}

fn take_cached_preview(state: &AppState, normalized_url: &str) -> Option<(String, String, String)> {
    let mut slot = state.preview_cache.lock();
    let matches = slot
        .as_ref()
        .map(|p| {
            p.normalized_url == normalized_url && p.stored_at.elapsed() < Duration::from_secs(300)
        })
        .unwrap_or(false);
    if matches {
        slot.take().map(|p| (p.body, p.etag, p.last_modified))
    } else {
        None
    }
}

fn download_subscription(state: &AppState, id: &str) -> Result<UpdateResult, String> {
    let subscription = state
        .core
        .read()
        .subscriptions
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| "Filter list not found.".to_string())?;

    let normalized = catalog::normalize_url(&subscription.source_url);
    let (body, etag, last_modified) = if let Some(cached) = take_cached_preview(state, &normalized)
    {
        cached
    } else {
        let outcome = upstream::fetch_https_limited(
            &subscription.source_url,
            Some(&subscription.etag),
            Some(&subscription.last_modified),
            Duration::from_secs(30),
        );
        match outcome {
            Ok(FetchOutcome::NotModified) => {
                state.db.lock().update_subscription_state(
                    id,
                    storage::SubscriptionPatch {
                        status: Some("ok"),
                        error: Some(""),
                        ..Default::default()
                    },
                )?;
                let now = util::now_rfc3339();
                let mut core = state.core.write();
                for sub in core.subscriptions.iter_mut() {
                    if sub.id == id {
                        sub.last_status = "ok".into();
                        sub.last_error.clear();
                        sub.last_attempt_at = now.clone();
                        sub.last_success_at = now.clone();
                    }
                }
                return Ok(UpdateResult {
                    subscription_id: id.to_string(),
                    status: "unchanged".into(),
                    rule_count: subscription.rule_count,
                    message: "The server reported no changes.".into(),
                });
            }
            Ok(FetchOutcome::Body {
                body,
                etag,
                last_modified,
            }) => (body, etag, last_modified),
            Err(message) => {
                sync_sub_error(state, id, &message);
                return Err(message);
            }
        }
    };

    let configured_format = Format::parse(&subscription.format);
    let mut parsed =
        crate::filter::parse_filter_list(std::io::Cursor::new(&body), configured_format);
    let mut effective_format = subscription.format.clone();
    // Self-heal subscriptions stored with an incorrect format (e.g. adblock marked as domains).
    if parsed.rules.is_empty() && configured_format != Format::Auto {
        let retry = crate::filter::parse_filter_list(std::io::Cursor::new(&body), Format::Auto);
        if !retry.rules.is_empty() {
            effective_format = catalog::detect_format_from_rules(&retry.rules, &body).to_string();
            parsed = retry;
        }
    } else if configured_format == Format::Auto && !parsed.rules.is_empty() {
        effective_format = catalog::detect_format_from_rules(&parsed.rules, &body).to_string();
    }
    if parsed.rules.is_empty() {
        let message = "The downloaded list contained no usable domains.".to_string();
        sync_sub_error(state, id, &message);
        return Err(message);
    }
    let checksum = upstream::sha256_hex(body.as_bytes());
    let rule_count = parsed.rules.len() as i64;
    let cached_rules: Vec<(String, Action)> = parsed
        .rules
        .into_iter()
        .map(|r| (r.domain, r.action))
        .collect();
    {
        let db = state.db.lock();
        db.save_snapshot(id, &checksum, &body, rule_count)?;
        db.update_subscription_state(
            id,
            storage::SubscriptionPatch {
                status: Some("ok"),
                error: Some(""),
                etag: Some(&etag),
                last_modified: Some(&last_modified),
                checksum: Some(&checksum),
                rule_count: Some(rule_count),
                format: Some(&effective_format),
                ..Default::default()
            },
        )?;
    }
    state.sub_cache.lock().insert(
        id.to_string(),
        CachedSubRules {
            checksum: checksum.clone(),
            rules: cached_rules,
        },
    );
    {
        let mut core = state.core.write();
        let now = util::now_rfc3339();
        for sub in core.subscriptions.iter_mut() {
            if sub.id == id {
                sub.last_status = "ok".into();
                sub.last_error.clear();
                sub.etag = etag.clone();
                sub.last_modified = last_modified.clone();
                sub.content_checksum = checksum.clone();
                sub.rule_count = rule_count;
                sub.format = effective_format.clone();
                sub.last_success_at = now.clone();
                sub.last_attempt_at = now.clone();
            }
        }
    }
    state.rebuild_index()?;
    Ok(UpdateResult {
        subscription_id: id.to_string(),
        status: "updated".into(),
        rule_count,
        message: format!("{rule_count} domains indexed ({effective_format})."),
    })
}

#[tauri::command]
pub fn get_app_info(state: State<'_, Arc<AppState>>) -> AppInfo {
    let db = state.db.lock();
    AppInfo {
        name: "BlockAds Desktop".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        engine: "Rust DNS core".into(),
        platform: format!("windows/{}", std::env::consts::ARCH),
        data_dir: db.path().display().to_string(),
        portable: db.is_portable(),
        elevated: platform::is_elevated(),
        milestone: "Rust rewrite: local engine, system DNS and tray".into(),
    }
}

#[tauri::command]
pub fn get_protection_status(state: State<'_, Arc<AppState>>) -> ProtectionStatus {
    state.protection_status()
}

#[tauri::command]
pub async fn set_protection(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<ProtectionStatus, String> {
    let state = Arc::clone(state.inner());
    let status = tauri::async_runtime::spawn_blocking(move || -> Result<ProtectionStatus, String> {
        let mode = state.core.read().settings.protection_mode.clone();
        if !enabled {
            state.armed.store(false, Ordering::Relaxed);
            state.engine.set_filtering_enabled(false);
            let was_integrated = state.core.read().settings.system_dns_integrated;
            let was_tun = state.wintun.lock().is_some();
            if was_integrated || was_tun {
                let _ = platform::restore_system_dns();
            }
            state.stop_wintun();
            let mut settings = state.core.read().settings.clone();
            settings.system_dns_integrated = false;
            state.persist_settings(&settings)?;
            state.core.write().settings = settings;
            return Ok(state.protection_status());
        }

        if mode == "wintun" {
            let tunnel = WintunTunnel::start(Arc::clone(&state.engine))?;
            *state.wintun.lock() = Some(tunnel);
            state.armed.store(true, Ordering::Relaxed);
            state.engine.set_filtering_enabled(true);
            let outcome = platform::apply_system_dns_target(wintun_vpn::TUN_DNS_IP, None);
            let mut settings = state.core.read().settings.clone();
            settings.system_dns_integrated = outcome.is_ok();
            state.persist_settings(&settings)?;
            state.core.write().settings = settings;
            if let Err(message) = outcome {
                state.stop_wintun();
                state.armed.store(false, Ordering::Relaxed);
                *state.last_error.write() = Some(message.clone());
                return Err(message);
            }
            return Ok(state.protection_status());
        }

        state.stop_wintun();
        state.ensure_listener()?;

        if !state.listener_is_standard() {
            state.armed.store(true, Ordering::Relaxed);
            state.engine.set_filtering_enabled(true);
            let mut status = state.protection_status();
            status.message = "Port 53 is busy, so the engine is filtering on a loopback port only. Free port 53 (another DNS service is running) and reconnect to cover Windows traffic.".to_string();
            return Ok(status);
        }

        state.armed.store(true, Ordering::Relaxed);
        state.engine.set_filtering_enabled(true);

        let outcome = platform::apply_system_dns(state.ipv6_bound());
        let mut settings = state.core.read().settings.clone();
        settings.system_dns_integrated = outcome.is_ok();
        state.persist_settings(&settings)?;
        state.core.write().settings = settings;

        if let Err(message) = outcome {
            *state.last_error.write() = Some(message.clone());
            let mut status = state.protection_status();
            status.message = format!("{} {}", status.message, message);
            return Ok(status);
        }
        Ok(state.protection_status())
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("protection:changed", &status);
    Ok(status)
}

#[tauri::command]
pub async fn set_protection_mode(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
) -> Result<ProtectionStatus, String> {
    let normalized = match mode.trim().to_ascii_lowercase().as_str() {
        "proxy" => "proxy",
        "wintun" => "wintun",
        _ => return Err("Protection mode must be 'proxy' or 'wintun'.".into()),
    };
    let state = Arc::clone(state.inner());
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<ProtectionStatus, String> {
            let was_armed = state.armed.load(Ordering::Relaxed);
            if was_armed {
                let _ = platform::restore_system_dns();
                state.stop_wintun();
                state.armed.store(false, Ordering::Relaxed);
            }
            let mut settings = state.core.read().settings.clone();
            settings.protection_mode = normalized.to_string();
            settings.system_dns_integrated = false;
            state.persist_settings(&settings)?;
            state.core.write().settings = settings;
            Ok(state.protection_status())
        })
        .await
        .map_err(|e| e.to_string())??;
    let _ = app.emit("protection:changed", &status);
    Ok(status)
}

#[tauri::command]
pub fn get_wintun_status(state: State<'_, Arc<AppState>>) -> WintunStatus {
    let running = state.wintun.lock().is_some();
    wintun_vpn::wintun_status(running)
}

#[tauri::command]
pub async fn install_wintun(state: State<'_, Arc<AppState>>) -> Result<WintunStatus, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        wintun_vpn::install_wintun_dll()?;
        Ok(wintun_vpn::wintun_status(state.wintun.lock().is_some()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_telemetry(state: State<'_, Arc<AppState>>) -> TelemetryStats {
    let counters = state.engine.counters();
    let total = counters.total.load(Ordering::Relaxed) as i64;
    let blocked = counters.blocked.load(Ordering::Relaxed) as i64;
    let hits = counters.cache_hits.load(Ordering::Relaxed);
    let misses = counters.cache_misses.load(Ordering::Relaxed);
    let stats = state.engine.cache_stats();
    let uptime = state.started_at.elapsed().as_secs().max(1) as i64;

    // Rate over the window since the previous sample, floored at 0.4s so a
    // double click does not produce a spike.
    let qps = {
        let elapsed = state.started_at.elapsed().as_secs_f64();
        let mut snapshot = state.qps_snapshot.lock();
        let (previous_total, previous_at) = *snapshot;
        let window = (elapsed - previous_at).max(0.4);
        let rate = ((total as f64 - previous_total as f64) / window).max(0.0);
        *snapshot = (total as u64, elapsed);
        rate
    };
    let peak = state.peak_qps.load(Ordering::Relaxed);
    if qps as u64 > peak {
        state.peak_qps.store(qps as u64, Ordering::Relaxed);
    }
    let upstream_latency = state.engine.upstream_latency_ms().unwrap_or(0);

    TelemetryStats {
        queries_per_sec: (qps * 10.0).round() / 10.0,
        peak_queries_per_sec: peak.max(qps as u64),
        cache_hit_rate: if hits + misses > 0 {
            (hits as f64 * 100.0 / (hits + misses) as f64 * 10.0).round() / 10.0
        } else {
            0.0
        },
        cached_entries: stats.size,
        cache_capacity: stats.capacity,
        total_answers: total,
        total_blocked: blocked,
        blocked_percent: if total > 0 {
            (blocked as f64 * 100.0 / total as f64 * 100.0).round() / 100.0
        } else {
            0.0
        },
        upstream_latency_ms: upstream_latency,
        memory_mb: (platform::resident_memory_mb() * 10.0).round() / 10.0,
        uptime_seconds: uptime,
        breaker_open: state.engine.breaker_open(),
        engine_version: format!("rust-core {}", env!("CARGO_PKG_VERSION")),
    }
}

#[tauri::command]
pub fn get_live_feed(state: State<'_, Arc<AppState>>) -> Vec<LiveEvent> {
    state.feed.lock().iter().cloned().collect()
}

#[tauri::command]
pub fn get_query_log(
    state: State<'_, Arc<AppState>>,
    request: QueryLogRequest,
) -> Result<serde_json::Value, String> {
    let db = state.db.lock();
    let (entries, total) = db.query_log(&LogQuery {
        domain: &request.domain,
        status: &request.status,
        query_type: request.query_type.as_deref().unwrap_or("ALL"),
        app_name: request.app_name.as_deref().unwrap_or("ALL"),
        hours: request.hours,
        limit: request.limit.clamp(1, 500),
        offset: request.offset.max(0),
    })?;
    Ok(serde_json::json!({ "entries": entries, "total": total }))
}

fn csv_cell(raw: &str) -> String {
    let trimmed = raw.trim_start();
    let neutralized = if trimmed.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{raw}")
    } else {
        raw.to_string()
    };
    let escaped = neutralized.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

#[tauri::command]
pub fn export_query_log(
    state: State<'_, Arc<AppState>>,
    request: QueryLogRequest,
    format: String,
) -> Result<String, String> {
    let (entries, _) = state.db.lock().query_log(&LogQuery {
        domain: &request.domain,
        status: &request.status,
        query_type: request.query_type.as_deref().unwrap_or("ALL"),
        app_name: request.app_name.as_deref().unwrap_or("ALL"),
        hours: request.hours,
        limit: 5_000,
        offset: 0,
    })?;
    if format.eq_ignore_ascii_case("json") {
        return serde_json::to_string_pretty(&entries).map_err(|e| e.to_string());
    }
    let mut out = String::from(
        "timestamp,domain,app_name,query_type,status,latency_ms,client_ip,rule,reason\n",
    );
    for entry in entries {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            csv_cell(&entry.timestamp),
            csv_cell(&entry.domain),
            csv_cell(&entry.app_name),
            csv_cell(&entry.query_type),
            csv_cell(&entry.status),
            entry.upstream_latency_ms,
            csv_cell(&entry.client_ip),
            csv_cell(&entry.filter_rule),
            csv_cell(&entry.reason),
        ));
    }
    Ok(out)
}

#[tauri::command]
pub fn get_logged_apps(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<crate::app_lookup::AppCandidate>, String> {
    let rows = state.db.lock().distinct_logged_apps()?;
    Ok(rows
        .into_iter()
        .map(|(app_name, app_path)| crate::app_lookup::AppCandidate { app_name, app_path })
        .collect())
}

#[tauri::command]
pub fn get_app_candidates(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<crate::app_lookup::AppCandidate>, String> {
    let mut map: HashMap<String, crate::app_lookup::AppCandidate> = HashMap::new();
    for app in crate::app_lookup::list_running_apps() {
        map.insert(app.app_path.to_ascii_lowercase(), app);
    }
    for (app_name, app_path) in state.db.lock().distinct_logged_apps()? {
        if !app_path.is_empty() {
            map.entry(app_path.to_ascii_lowercase())
                .or_insert(crate::app_lookup::AppCandidate { app_name, app_path });
        }
    }
    let mut out: Vec<_> = map.into_values().collect();
    out.sort_by(|a, b| {
        a.app_name
            .to_ascii_lowercase()
            .cmp(&b.app_name.to_ascii_lowercase())
    });
    Ok(out)
}

#[tauri::command]
pub fn get_firewall_status(state: State<'_, Arc<AppState>>) -> FirewallStatus {
    let enabled = state.core.read().settings.firewall_enabled;
    let elevated = platform::is_elevated();
    let active_filters = state.wfp.active_filter_count();
    let enforced = enabled && elevated && active_filters > 0;
    let message = if !enabled {
        "Per-app firewall is paused. Saved rules remain in SQLite.".into()
    } else if !elevated {
        "Rules are saved, but WFP enforcement requires running BlockAds Desktop as administrator."
            .into()
    } else {
        format!("WFP dynamic session active with {active_filters} block filter(s) across IPv4 and IPv6.")
    };
    FirewallStatus {
        enabled,
        enforced,
        elevated,
        active_filters,
        message,
    }
}

#[tauri::command]
pub fn get_firewall_rules(state: State<'_, Arc<AppState>>) -> Vec<FirewallRule> {
    state.core.read().firewall_rules.clone()
}

#[tauri::command]
pub async fn set_firewall_enabled(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<FirewallStatus, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let mut settings = state.core.read().settings.clone();
        settings.firewall_enabled = enabled;
        state.persist_settings(&settings)?;
        let rules = {
            let mut core = state.core.write();
            core.settings = settings;
            core.firewall_rules.clone()
        };
        Ok(state.wfp.sync(enabled, &rules))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn add_firewall_rule(
    state: State<'_, Arc<AppState>>,
    app_path: String,
    notes: String,
) -> Result<FirewallRule, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let rule = state.db.lock().insert_firewall_rule(&app_path, &notes)?;
        let (fw_enabled, rules) = {
            let mut core = state.core.write();
            core.firewall_rules.push(rule.clone());
            core.firewall_rules.sort_by(|a, b| {
                a.app_name
                    .to_ascii_lowercase()
                    .cmp(&b.app_name.to_ascii_lowercase())
            });
            (core.settings.firewall_enabled, core.firewall_rules.clone())
        };
        if fw_enabled {
            let _ = state.wfp.sync(true, &rules);
        }
        Ok(rule)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn toggle_firewall_rule(
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        state.db.lock().set_firewall_rule_enabled(&id, enabled)?;
        let (fw_enabled, rules) = {
            let mut core = state.core.write();
            for rule in core.firewall_rules.iter_mut() {
                if rule.id == id {
                    rule.enabled = enabled;
                }
            }
            (core.settings.firewall_enabled, core.firewall_rules.clone())
        };
        if fw_enabled {
            let _ = state.wfp.sync(true, &rules);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_firewall_rule(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        state.db.lock().delete_firewall_rule(&id)?;
        let (fw_enabled, rules) = {
            let mut core = state.core.write();
            core.firewall_rules.retain(|r| r.id != id);
            (core.settings.firewall_enabled, core.firewall_rules.clone())
        };
        if fw_enabled {
            let _ = state.wfp.sync(true, &rules);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn clear_query_log(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.db.lock().clear_query_log()
}

#[tauri::command]
pub fn get_history(
    state: State<'_, Arc<AppState>>,
    hours: i64,
) -> Result<Vec<storage::HistoryBucket>, String> {
    state.db.lock().history(hours)
}

#[tauri::command]
pub async fn simulate_query(
    state: State<'_, Arc<AppState>>,
    domain: String,
    query_type: String,
) -> Result<serde_json::Value, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let domain = util::validate_domain(&domain)?;
        let qtype = match query_type.to_ascii_uppercase().as_str() {
            "AAAA" => crate::dns::proto::qtype::AAAA,
            "HTTPS" => crate::dns::proto::qtype::HTTPS,
            "CNAME" => crate::dns::proto::qtype::CNAME,
            _ => crate::dns::proto::qtype::A,
        };
        let mut query = Vec::new();
        let id = (util::unix_now_millis() & 0xFFFF) as u16;
        query.extend_from_slice(&id.to_be_bytes());
        query.extend_from_slice(&0x0100u16.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        query.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
        query.extend_from_slice(&crate::dns::proto::encode_name(&domain));
        query.extend_from_slice(&qtype.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        let reply = state.engine.handle(&query, "127.0.0.1 (probe)", "UDP");
        let rcode = reply.get(3).map(|b| b & 0x0F).unwrap_or(3);
        Ok(serde_json::json!({
            "domain": domain,
            "verdict": state.engine.explain(&domain),
            "rcode": rcode,
            "answerBytes": reply.len(),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_filter_lists(state: State<'_, Arc<AppState>>) -> Vec<FilterList> {
    state
        .core
        .read()
        .subscriptions
        .iter()
        .map(FilterList::from)
        .collect()
}

#[tauri::command]
pub fn get_catalog(state: State<'_, Arc<AppState>>) -> Vec<CatalogRow> {
    catalog_rows(&state)
}

#[tauri::command]
pub fn toggle_filter_list(
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> Result<Vec<FilterList>, String> {
    state.db.lock().update_subscription_state(
        &id,
        storage::SubscriptionPatch {
            enabled: Some(enabled),
            ..Default::default()
        },
    )?;
    {
        let mut core = state.core.write();
        for sub in core.subscriptions.iter_mut() {
            if sub.id == id {
                sub.enabled = enabled;
            }
        }
    }
    state.rebuild_index()?;
    Ok(get_filter_lists(state))
}

#[tauri::command]
pub fn delete_filter_list(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<FilterList>, String> {
    state.db.lock().delete_subscription(&id)?;
    state.sub_cache.lock().remove(&id);
    state.core.write().subscriptions.retain(|s| s.id != id);
    state.rebuild_index()?;
    Ok(get_filter_lists(state))
}

#[tauri::command]
pub async fn refresh_filter(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<UpdateResult, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || download_subscription(&state, &id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn refresh_all_filters(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<UpdateResult>, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<String> = state
            .core
            .read()
            .subscriptions
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.clone())
            .collect();
        let mut results = Vec::new();
        for id in ids {
            match download_subscription(&state, &id) {
                Ok(result) => results.push(result),
                Err(err) => results.push(UpdateResult {
                    subscription_id: id,
                    status: "error".into(),
                    rule_count: 0,
                    message: err,
                }),
            }
        }
        Ok(results)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn add_filter_subscription(
    state: State<'_, Arc<AppState>>,
    name: String,
    source_url: String,
    format: String,
    category: String,
    description: String,
) -> Result<FilterList, String> {
    let normalized = catalog::normalize_url(&source_url);
    let parsed = url::Url::parse(&normalized).map_err(|e| format!("Invalid URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Filter lists must be fetched over https.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Filter URLs must not contain embedded credentials.".into());
    }
    if state
        .core
        .read()
        .subscriptions
        .iter()
        .any(|s| catalog::normalize_url(&s.source_url) == normalized)
    {
        return Err("That list is already subscribed.".into());
    }
    let clean_name = if name.trim().is_empty() {
        parsed.host_str().unwrap_or("Custom filter").to_string()
    } else {
        catalog::sanitize(&name, 80)
    };
    let seq = NEXT_SUB_SEQ.fetch_add(1, Ordering::Relaxed);
    let subscription = Subscription {
        id: format!("sub-{}-{seq}", util::unix_now_millis()),
        name: clean_name,
        source_url: normalized,
        enabled: true,
        format: if format.trim().is_empty() {
            "auto".into()
        } else {
            format.trim().to_ascii_lowercase()
        },
        etag: String::new(),
        last_modified: String::new(),
        last_attempt_at: util::now_rfc3339(),
        last_success_at: String::new(),
        last_status: "pending".into(),
        last_error: String::new(),
        content_checksum: String::new(),
        rule_count: 0,
        description: catalog::sanitize(&description, 220),
        category: if category.trim().is_empty() {
            "Custom".into()
        } else {
            catalog::sanitize(&category, 40)
        },
        starred: false,
    };
    state.db.lock().insert_subscription(&subscription)?;
    {
        let mut core = state.core.write();
        core.subscriptions.push(subscription.clone());
        sort_subscriptions(&mut core.subscriptions);
    }
    Ok(FilterList::from(&subscription))
}

#[tauri::command]
pub fn update_filter_subscription(
    state: State<'_, Arc<AppState>>,
    input: FilterUpdateInput,
) -> Result<Vec<FilterList>, String> {
    let normalized = catalog::normalize_url(&input.source_url);
    let parsed = url::Url::parse(&normalized).map_err(|e| format!("Invalid URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Filter lists must be fetched over https.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Filter URLs must not contain embedded credentials.".into());
    }
    let allowed_format = match input.format.trim().to_ascii_lowercase().as_str() {
        "auto" | "hosts" | "domains" | "plain" | "adblock" => {
            let f = input.format.trim().to_ascii_lowercase();
            if f == "plain" {
                "domains".to_string()
            } else {
                f
            }
        }
        _ => "auto".to_string(),
    };
    let clean_name = if input.name.trim().is_empty() {
        parsed.host_str().unwrap_or("Custom filter").to_string()
    } else {
        catalog::sanitize(&input.name, 80)
    };
    let clean_category = if input.category.trim().is_empty() {
        "Custom".to_string()
    } else {
        catalog::sanitize(&input.category, 40)
    };
    let clean_description = catalog::sanitize(&input.description, 220);

    let (updated, url_or_fmt_changed) = {
        let mut core = state.core.write();
        if core
            .subscriptions
            .iter()
            .any(|s| s.id != input.id && catalog::normalize_url(&s.source_url) == normalized)
        {
            return Err("Another subscription already uses that URL.".into());
        }
        let Some(sub) = core.subscriptions.iter_mut().find(|s| s.id == input.id) else {
            return Err("Filter list not found.".into());
        };
        let changed = catalog::normalize_url(&sub.source_url) != normalized
            || !sub.format.eq_ignore_ascii_case(&allowed_format);
        sub.name = clean_name;
        sub.source_url = normalized;
        sub.format = allowed_format;
        sub.category = clean_category;
        sub.description = clean_description;
        let cloned = sub.clone();
        sort_subscriptions(&mut core.subscriptions);
        (cloned, changed)
    };
    state.db.lock().update_subscription_meta(&updated)?;
    if url_or_fmt_changed {
        state.sub_cache.lock().remove(&updated.id);
        state.rebuild_index()?;
    }
    Ok(get_filter_lists(state))
}

#[tauri::command]
pub async fn preview_filter_url(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<Preview, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let normalized = catalog::normalize_url(&url);
        let outcome =
            upstream::fetch_https_limited(&normalized, None, None, Duration::from_secs(20))?;
        let FetchOutcome::Body {
            body,
            etag,
            last_modified,
        } = outcome
        else {
            return Err("The server returned no content.".into());
        };
        let mut preview = catalog::extract_preview(&normalized, &body);
        *state.preview_cache.lock() = Some(CachedPreview {
            normalized_url: normalized.clone(),
            body,
            etag,
            last_modified,
            stored_at: Instant::now(),
        });
        if let Some(existing) = state
            .core
            .read()
            .subscriptions
            .iter()
            .find(|s| catalog::normalize_url(&s.source_url) == normalized)
        {
            preview.is_already_subscribed = true;
            preview.existing_subscription = existing.name.clone();
        }
        Ok(preview)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_custom_rules(state: State<'_, Arc<AppState>>) -> Vec<CustomRule> {
    state.core.read().custom_rules.clone()
}

#[tauri::command]
pub fn add_custom_rule(
    state: State<'_, Arc<AppState>>,
    domain: String,
    action: String,
    notes: String,
) -> Result<CustomRule, String> {
    let rule = state.db.lock().insert_rule(&domain, &action, &notes)?;
    state.core.write().custom_rules.insert(0, rule.clone());
    state.rebuild_index()?;
    Ok(rule)
}

#[tauri::command]
pub fn upsert_custom_rule(
    state: State<'_, Arc<AppState>>,
    domain: String,
    action: String,
    notes: String,
) -> Result<CustomRule, String> {
    let (rule, existed) = state.db.lock().upsert_rule(&domain, &action, &notes)?;
    {
        let mut core = state.core.write();
        if existed {
            if let Some(slot) = core.custom_rules.iter_mut().find(|r| r.id == rule.id) {
                *slot = rule.clone();
            } else {
                core.custom_rules.insert(0, rule.clone());
            }
        } else {
            core.custom_rules.insert(0, rule.clone());
        }
    }
    state.rebuild_index()?;
    Ok(rule)
}

#[tauri::command]
pub fn update_custom_rule(
    state: State<'_, Arc<AppState>>,
    id: String,
    action: String,
    notes: String,
    enabled: bool,
) -> Result<(), String> {
    state.db.lock().update_rule(&id, &action, &notes, enabled)?;
    {
        let mut core = state.core.write();
        if let Some(rule) = core.custom_rules.iter_mut().find(|r| r.id == id) {
            rule.action = action.to_ascii_uppercase();
            rule.notes = notes;
            rule.enabled = enabled;
        }
    }
    state.rebuild_index()
}

#[tauri::command]
pub fn toggle_custom_rule(
    state: State<'_, Arc<AppState>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    state.db.lock().set_rule_enabled(&id, enabled)?;
    {
        let mut core = state.core.write();
        if let Some(rule) = core.custom_rules.iter_mut().find(|r| r.id == id) {
            rule.enabled = enabled;
        }
    }
    state.rebuild_index()
}

#[tauri::command]
pub fn delete_custom_rule(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.db.lock().delete_rule(&id)?;
    state.core.write().custom_rules.retain(|r| r.id != id);
    state.rebuild_index()
}

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Settings {
    state.core.read().settings.clone()
}

#[tauri::command]
pub fn toggle_filter_star(
    state: State<'_, Arc<AppState>>,
    id: String,
    starred: bool,
) -> Result<Vec<FilterList>, String> {
    state.db.lock().update_subscription_state(
        &id,
        storage::SubscriptionPatch {
            starred: Some(starred),
            ..Default::default()
        },
    )?;
    {
        let mut core = state.core.write();
        for sub in core.subscriptions.iter_mut() {
            if sub.id == id {
                sub.starred = starred;
            }
        }
        core.subscriptions
            .sort_by(|a, b| b.starred.cmp(&a.starred).then_with(|| a.name.cmp(&b.name)));
    }
    Ok(get_filter_lists(state))
}

#[tauri::command]
pub fn get_scheduler_status(state: State<'_, Arc<AppState>>) -> SchedulerStatus {
    SchedulerStatus {
        interval_hours: state.core.read().settings.filter_update_interval_hours,
        next_update_at: *state.next_update_at.lock(),
    }
}

#[tauri::command]
pub fn set_filter_update_interval(
    state: State<'_, Arc<AppState>>,
    hours: i64,
) -> Result<SchedulerStatus, String> {
    if !matches!(hours, 0 | 6 | 12 | 24 | 48) {
        return Err("Update interval must be 0, 6, 12, 24, or 48 hours.".into());
    }
    let mut settings = state.core.read().settings.clone();
    settings.filter_update_interval_hours = hours;
    state.persist_settings(&settings)?;
    state.core.write().settings = settings;
    let next = if hours > 0 {
        Some(util::unix_now() + hours * 3600)
    } else {
        None
    };
    *state.next_update_at.lock() = next;
    Ok(SchedulerStatus {
        interval_hours: hours,
        next_update_at: next,
    })
}

#[tauri::command]
pub async fn update_upstream(
    state: State<'_, Arc<AppState>>,
    url: String,
    bootstrap: String,
) -> Result<Settings, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let (validated, stamp_bootstrap) = util::resolve_doh_input(&url)?;
        let mut settings = state.core.read().settings.clone();
        settings.upstream_doh_url = validated;
        if let Some(ip) = stamp_bootstrap {
            settings.bootstrap_dns = ip;
        } else if !bootstrap.trim().is_empty() {
            settings.bootstrap_dns = bootstrap.trim().to_string();
        }
        state.persist_settings(&settings)?;
        state.core.write().settings = settings.clone();
        state.rebuild_upstream()?;
        state.engine.flush();
        Ok(settings)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn export_backup(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let core = state.core.read();
    let payload = BackupPayload {
        version: 1,
        exported_at: util::now_rfc3339(),
        settings: core.settings.clone(),
        custom_rules: core.custom_rules.clone(),
        rewrites: core.rewrites.clone(),
        safe_search: core.safe_search.clone(),
        subscriptions: core
            .subscriptions
            .iter()
            .map(|s| BackupSubscription {
                name: s.name.clone(),
                source_url: s.source_url.clone(),
                enabled: s.enabled,
                format: s.format.clone(),
                description: s.description.clone(),
                category: s.category.clone(),
                starred: s.starred,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_backup(
    state: State<'_, Arc<AppState>>,
    raw_json: String,
) -> Result<serde_json::Value, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        if raw_json.len() > 2 * 1024 * 1024 {
            return Err("Backup file exceeds the 2 MB limit.".into());
        }
        let payload: BackupPayload =
            serde_json::from_str(&raw_json).map_err(|e| format!("Invalid backup JSON: {e}"))?;
        let (doh_url, _) = util::resolve_doh_input(&payload.settings.upstream_doh_url)?;
        if !matches!(
            payload.settings.filter_update_interval_hours,
            0 | 6 | 12 | 24 | 48
        ) {
            return Err("Backup contains an unsupported filter update interval.".into());
        }

        let mut next_settings = payload.settings;
        next_settings.upstream_doh_url = doh_url;
        next_settings.system_dns_integrated = state.core.read().settings.system_dns_integrated;
        state.persist_settings(&next_settings)?;
        state.core.write().settings = next_settings.clone();
        state.engine.set_cache_enabled(next_settings.cache_enabled);
        *state.next_update_at.lock() = if next_settings.filter_update_interval_hours > 0 {
            Some(util::unix_now() + next_settings.filter_update_interval_hours * 3600)
        } else {
            None
        };

        let mut rules_added = 0usize;
        let mut rewrites_added = 0usize;
        let mut subs_added = 0usize;

        for rule in payload.custom_rules {
            if let Ok((saved, _)) =
                state
                    .db
                    .lock()
                    .upsert_rule(&rule.domain, &rule.action, &rule.notes)
            {
                if !rule.enabled {
                    let _ = state.db.lock().set_rule_enabled(&saved.id, false);
                }
                rules_added += 1;
            }
        }
        for rw in payload.rewrites {
            if rw.validate().is_ok() && state.db.lock().save_rewrite(&rw).is_ok() {
                rewrites_added += 1;
            }
        }
        for provider_id in payload.safe_search {
            let valid = catalog::SAFESEARCH_PROVIDERS
                .iter()
                .any(|p| p.id == provider_id && p.supported);
            if valid {
                let _ = state.db.lock().set_safe_search(&provider_id, true);
            }
        }
        for sub in payload.subscriptions {
            let normalized = catalog::normalize_url(&sub.source_url);
            let Ok(parsed) = url::Url::parse(&normalized) else {
                continue;
            };
            if parsed.scheme() != "https"
                || !parsed.username().is_empty()
                || parsed.password().is_some()
            {
                continue;
            }
            let already = state
                .core
                .read()
                .subscriptions
                .iter()
                .any(|s| catalog::normalize_url(&s.source_url) == normalized);
            if already {
                continue;
            }
            let seq = NEXT_SUB_SEQ.fetch_add(1, Ordering::Relaxed);
            let created = Subscription {
                id: format!("sub-{}-{seq}", util::unix_now_millis()),
                name: catalog::sanitize(&sub.name, 80),
                source_url: normalized,
                enabled: sub.enabled,
                format: if sub.format.trim().is_empty() {
                    "hosts".into()
                } else {
                    sub.format
                },
                etag: String::new(),
                last_modified: String::new(),
                last_attempt_at: util::now_rfc3339(),
                last_success_at: String::new(),
                last_status: "pending".into(),
                last_error: String::new(),
                content_checksum: String::new(),
                rule_count: 0,
                description: catalog::sanitize(&sub.description, 220),
                category: if sub.category.trim().is_empty() {
                    "Custom".into()
                } else {
                    catalog::sanitize(&sub.category, 40)
                },
                starred: sub.starred,
            };
            if state.db.lock().insert_subscription(&created).is_ok() {
                state.core.write().subscriptions.push(created);
                subs_added += 1;
            }
        }

        {
            let db = state.db.lock();
            let mut core = state.core.write();
            core.custom_rules = db.rules()?;
            core.rewrites = db.rewrites()?;
            core.safe_search = db.safe_search_enabled()?;
            core.subscriptions = db.subscriptions()?;
        }
        state.rebuild_index()?;
        state.rebuild_rewrites();
        state.rebuild_upstream()?;
        state.engine.flush();

        Ok(serde_json::json!({
            "rulesAdded": rules_added,
            "rewritesAdded": rewrites_added,
            "subscriptionsAdded": subs_added,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn check_dns_leak(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<DiagnosticCheck>, String> {
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let mut checks = Vec::new();
        let settings = state.core.read().settings.clone();

        match DoHResolver::new(&settings.upstream_doh_url, &settings.bootstrap_dns, Duration::from_secs(6)) {
            Ok(resolver) => match resolver.probe() {
                Ok(ms) => checks.push(DiagnosticCheck {
                    name: "Encrypted DoH upstream".into(),
                    category: "Leak check".into(),
                    status: "PASS".into(),
                    details: format!("Resolved example.com over HTTPS via {} in {ms} ms.", settings.upstream_doh_url),
                }),
                Err(err) => checks.push(DiagnosticCheck {
                    name: "Encrypted DoH upstream".into(),
                    category: "Leak check".into(),
                    status: "FAIL".into(),
                    details: format!("DoH probe failed: {err}. User queries return SERVFAIL instead of falling back to plaintext."),
                }),
            },
            Err(err) => checks.push(DiagnosticCheck {
                name: "Encrypted DoH upstream".into(),
                category: "Leak check".into(),
                status: "FAIL".into(),
                details: err,
            }),
        }

        match platform::adapter_dns_servers() {
            Ok(adapters) if adapters.is_empty() => checks.push(DiagnosticCheck {
                name: "Adapter DNS servers".into(),
                category: "Leak check".into(),
                status: "WARN".into(),
                details: "No connected IPv4 adapters reported by Windows.".into(),
            }),
            Ok(adapters) => {
                let mut external = Vec::new();
                let mut loopback = Vec::new();
                for (alias, servers) in adapters {
                    if servers.iter().any(|s| s == "127.0.0.1") && servers.iter().all(|s| s == "127.0.0.1") {
                        loopback.push(alias);
                    } else {
                        external.push(format!("{alias} ({})", if servers.is_empty() { "none".into() } else { servers.join(", ") }));
                    }
                }
                let status = if !external.is_empty() { "WARN" } else { "PASS" };
                let details = if !external.is_empty() {
                    format!("Traffic on these adapters bypasses BlockAds: {}.", external.join("; "))
                } else {
                    format!("All connected adapters point exclusively to 127.0.0.1: {}.", loopback.join(", "))
                };
                checks.push(DiagnosticCheck {
                    name: "Adapter DNS servers".into(),
                    category: "Leak check".into(),
                    status: status.into(),
                    details,
                });
            }
            Err(err) => checks.push(DiagnosticCheck {
                name: "Adapter DNS servers".into(),
                category: "Leak check".into(),
                status: "WARN".into(),
                details: err,
            }),
        }

        checks.push(DiagnosticCheck {
            name: "Plaintext fallback policy".into(),
            category: "Leak check".into(),
            status: "PASS".into(),
            details: "Zero silent fallback: upstream errors return SERVFAIL rather than sending user queries over UDP port 53.".into(),
        });

        Ok(checks)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_rewrites(state: State<'_, Arc<AppState>>) -> Vec<Rule> {
    state.core.read().rewrites.clone()
}

#[tauri::command]
pub fn save_rewrite(state: State<'_, Arc<AppState>>, rule: Rule) -> Result<Vec<Rule>, String> {
    state.db.lock().save_rewrite(&rule)?;
    {
        let mut core = state.core.write();
        let canonical = util::canonical_domain(&rule.domain);
        core.rewrites.retain(|r| {
            !(util::canonical_domain(&r.domain) == canonical
                && r.record_type.eq_ignore_ascii_case(&rule.record_type))
        });
        core.rewrites.push(Rule {
            domain: canonical,
            ..rule
        });
        core.rewrites.sort_by(|a, b| a.domain.cmp(&b.domain));
    }
    state.rebuild_rewrites();
    state.engine.flush();
    Ok(state.core.read().rewrites.clone())
}

#[tauri::command]
pub fn delete_rewrite(
    state: State<'_, Arc<AppState>>,
    domain: String,
    record_type: String,
) -> Result<Vec<Rule>, String> {
    state.db.lock().delete_rewrite(&domain, &record_type)?;
    let canonical = util::canonical_domain(&domain);
    state.core.write().rewrites.retain(|r| {
        !(util::canonical_domain(&r.domain) == canonical
            && r.record_type.eq_ignore_ascii_case(&record_type))
    });
    state.rebuild_rewrites();
    state.engine.flush();
    Ok(state.core.read().rewrites.clone())
}

#[tauri::command]
pub fn get_safe_search(state: State<'_, Arc<AppState>>) -> Vec<SafeSearchRow> {
    safe_search_rows(&state)
}

#[tauri::command]
pub fn toggle_safe_search(
    state: State<'_, Arc<AppState>>,
    provider_id: String,
    enabled: bool,
) -> Result<Vec<SafeSearchRow>, String> {
    let provider = catalog::SAFESEARCH_PROVIDERS
        .iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| "Unknown SafeSearch provider.".to_string())?;
    if enabled && !provider.supported {
        return Err(provider.warning.to_string());
    }
    state.db.lock().set_safe_search(&provider_id, enabled)?;
    {
        let mut core = state.core.write();
        if enabled {
            if !core.safe_search.iter().any(|id| id == &provider_id) {
                core.safe_search.push(provider_id);
            }
        } else {
            core.safe_search.retain(|id| id != &provider_id);
        }
    }
    state.rebuild_rewrites();
    state.engine.flush();
    Ok(safe_search_rows(&state))
}

#[tauri::command]
pub fn get_startup_status() -> StartupStatus {
    platform::startup_status()
}

#[tauri::command]
pub fn set_start_with_windows(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<StartupStatus, String> {
    let status = platform::set_startup(enabled)?;
    let mut settings = state.core.read().settings.clone();
    settings.auto_start = enabled;
    state.persist_settings(&settings)?;
    state.core.write().settings = settings;
    Ok(status)
}

#[tauri::command]
pub fn run_diagnostics(state: State<'_, Arc<AppState>>) -> Vec<DiagnosticCheck> {
    let mut checks = Vec::new();
    let port = state.listener.lock().as_ref().map(|l| l.port());
    let has_v6 = state.ipv6_bound();
    checks.push(DiagnosticCheck {
        name: "Loopback listener".into(),
        category: "Engine".into(),
        status: if port.is_some() { "PASS" } else { "FAIL" }.into(),
        details: match port {
            Some(port) if has_v6 => {
                format!("UDP and TCP are serving on 127.0.0.1:{port} and [::1]:{port}.")
            }
            Some(port) => {
                format!("UDP and TCP are serving on 127.0.0.1:{port} (IPv6 loopback unavailable).")
            }
            None => "No listener is bound. Restart the app to rebind it.".into(),
        },
    });

    let matcher = state.engine.matcher();
    checks.push(DiagnosticCheck {
        name: "Filter index".into(),
        category: "Engine".into(),
        status: if matcher.rule_count() > 0 {
            "PASS"
        } else {
            "WARN"
        }
        .into(),
        details: format!(
            "{} rules loaded from custom rules and enabled subscriptions.",
            matcher.rule_count()
        ),
    });

    checks.push(DiagnosticCheck {
        name: "Upstream DoH".into(),
        category: "Encrypted DNS".into(),
        status: if state.engine.has_upstream() {
            "PASS"
        } else {
            "FAIL"
        }
        .into(),
        details: match state.last_error.read().clone() {
            Some(err) => err,
            None => format!(
                "Client ready for {} (latency measured per query).",
                state.core.read().settings.upstream_doh_url
            ),
        },
    });

    let system_dns = state.protection_status().system_dns;
    checks.push(DiagnosticCheck {
        name: "System wide DNS".into(),
        category: "Windows".into(),
        status: if system_dns { "PASS" } else { "INFO" }.into(),
        details: if system_dns {
            "Windows adapters are routed through BlockAds.".into()
        } else if platform::is_elevated() {
            "Running elevated: adapter DNS changes are permitted when protection is enabled.".into()
        } else {
            "Not elevated: Windows will refuse adapter DNS changes until the app runs as administrator."
                .to_string()
        },
    });

    let stats = state.engine.cache_stats();
    checks.push(DiagnosticCheck {
        name: "Query cache".into(),
        category: "Engine".into(),
        status: "INFO".into(),
        details: format!(
            "{} of {} slots in use, {} hits and {} misses since start.",
            stats.size, stats.capacity, stats.hits, stats.misses
        ),
    });
    checks
}

fn start_scheduler(state: Arc<AppState>, app: AppHandle) {
    let running = Arc::clone(&state.loop_running);
    let next_slot = Arc::clone(&state.next_update_at);
    std::thread::spawn(move || {
        while running.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_secs(1));
            let interval = state.core.read().settings.filter_update_interval_hours;
            if interval <= 0 {
                continue;
            }
            let due = {
                let slot = next_slot.lock();
                matches!(*slot, Some(ts) if util::unix_now() >= ts)
            };
            if !due {
                continue;
            }
            let ids: Vec<String> = state
                .core
                .read()
                .subscriptions
                .iter()
                .filter(|s| s.enabled)
                .map(|s| s.id.clone())
                .collect();
            for id in ids {
                if !running.load(Ordering::Relaxed) {
                    return;
                }
                let _ = download_subscription(&state, &id);
            }
            // Add modest deterministic spread based on clock millis to avoid hammering hosts.
            let base = interval * 3600;
            let jitter = ((util::unix_now_millis() % 120) as i64) - 60;
            *next_slot.lock() = Some(util::unix_now() + base + jitter);
            let _ = app.emit("filters:updated", ());
        }
    });
}

/// Tray, windows and state wiring.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let state = Arc::new(AppState::bootstrap(&handle)?);
            state.ensure_listener()?;
            start_scheduler(Arc::clone(&state), handle.clone());
            app.manage(state);
            build_tray(&handle)?;
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Closing the window keeps the engine alive in the tray.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_protection_status,
            set_protection,
            set_protection_mode,
            get_wintun_status,
            install_wintun,
            get_telemetry,
            get_live_feed,
            get_query_log,
            export_query_log,
            get_logged_apps,
            get_app_candidates,
            get_firewall_status,
            get_firewall_rules,
            set_firewall_enabled,
            add_firewall_rule,
            toggle_firewall_rule,
            delete_firewall_rule,
            clear_query_log,
            get_history,
            simulate_query,
            get_filter_lists,
            get_catalog,
            toggle_filter_list,
            toggle_filter_star,
            delete_filter_list,
            refresh_filter,
            refresh_all_filters,
            add_filter_subscription,
            update_filter_subscription,
            preview_filter_url,
            get_scheduler_status,
            set_filter_update_interval,
            get_custom_rules,
            add_custom_rule,
            upsert_custom_rule,
            update_custom_rule,
            toggle_custom_rule,
            delete_custom_rule,
            get_settings,
            update_upstream,
            export_backup,
            import_backup,
            check_dns_leak,
            get_rewrites,
            save_rewrite,
            delete_rewrite,
            get_safe_search,
            toggle_safe_search,
            get_startup_status,
            set_start_with_windows,
            run_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("BlockAds Desktop failed to start");
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let open = MenuItem::with_id(app, "open", "Open BlockAds Desktop", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause protection", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit and restore DNS", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("BlockAds Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "pause" => {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    state.engine.set_filtering_enabled(false);
                    state.armed.store(false, Ordering::Relaxed);
                    let was_tun = state.wintun.lock().is_some();
                    if state.core.read().settings.system_dns_integrated || was_tun {
                        let _ = platform::restore_system_dns();
                        let mut settings = state.core.read().settings.clone();
                        settings.system_dns_integrated = false;
                        let _ = state.persist_settings(&settings);
                        state.core.write().settings = settings;
                    }
                    state.stop_wintun();
                    let _ = app.emit("protection:changed", state.protection_status());
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    let was_tun = state.wintun.lock().is_some();
                    if state.core.read().settings.system_dns_integrated || was_tun {
                        let _ = platform::restore_system_dns();
                        let mut settings = state.core.read().settings.clone();
                        settings.system_dns_integrated = false;
                        let _ = state.persist_settings(&settings);
                        state.core.write().settings = settings;
                    }
                    state.stop_wintun();
                    state.wfp.clear();
                    state.loop_running.store(false, Ordering::Relaxed);
                    state.flush_logs();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
