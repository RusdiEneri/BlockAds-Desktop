//! SQLite persistence. One connection guarded by a mutex: desktop DNS traffic
//! arrives from two threads at most, and the query log is written in batches by
//! the app layer, so a pool would only add lock contention.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::util::{canonical_domain, now_rfc3339};

static NEXT_RULE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

const DB_FILE: &str = "blockads.db";
const LOG_RETENTION: i64 = 50_000;
const LOG_PRUNE_SLACK: i64 = 1_000;

fn default_update_interval_hours() -> i64 {
    24
}

fn default_protection_mode() -> String {
    "proxy".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub upstream_doh_url: String,
    pub bootstrap_dns: String,
    pub cache_enabled: bool,
    pub cache_size: i64,
    pub auto_start: bool,
    pub system_dns_integrated: bool,
    #[serde(default = "default_update_interval_hours")]
    pub filter_update_interval_hours: i64,
    #[serde(default = "default_protection_mode")]
    pub protection_mode: String,
    #[serde(default)]
    pub firewall_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            upstream_doh_url: "https://dns.caliph.dev/dns-query".into(),
            bootstrap_dns: "1.1.1.1".into(),
            cache_enabled: true,
            cache_size: 4096,
            auto_start: false,
            system_dns_integrated: false,
            filter_update_interval_hours: 24,
            protection_mode: "proxy".into(),
            firewall_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRule {
    pub id: String,
    pub domain: String,
    pub action: String,
    pub enabled: bool,
    pub created_at: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub source_url: String,
    pub enabled: bool,
    pub format: String,
    pub etag: String,
    pub last_modified: String,
    pub last_attempt_at: String,
    pub last_success_at: String,
    pub last_status: String,
    pub last_error: String,
    pub content_checksum: String,
    pub rule_count: i64,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub starred: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionPatch<'a> {
    pub enabled: Option<bool>,
    pub starred: Option<bool>,
    pub status: Option<&'a str>,
    pub error: Option<&'a str>,
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
    pub checksum: Option<&'a str>,
    pub rule_count: Option<i64>,
    pub format: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBucket {
    pub bucket: String,
    pub total: i64,
    pub blocked: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: String,
    pub timestamp: String,
    pub domain: String,
    pub client_ip: String,
    #[serde(default)]
    pub app_name: String,
    #[serde(default)]
    pub app_path: String,
    pub query_type: String,
    pub status: String,
    pub upstream_latency_ms: i64,
    pub filter_rule: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct LogQuery<'a> {
    pub domain: &'a str,
    pub status: &'a str,
    pub query_type: &'a str,
    pub app_name: &'a str,
    pub hours: Option<i64>,
    pub limit: i64,
    pub offset: i64,
}

pub struct Store {
    conn: Connection,
    path: PathBuf,
    portable: bool,
}

impl Store {
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(data_dir)
            .map_err(|e| format!("Could not create {}: {e}", data_dir.display()))?;
        let path = data_dir.join(DB_FILE);
        let conn =
            Connection::open(&path).map_err(|e| format!("Could not open the database: {e}"))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))
            .map_err(|e| e.to_string())?;
        let store = Self {
            conn,
            path,
            portable: data_dir.starts_with(crate::platform::current_exe_dir()),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_portable(&self) -> bool {
        self.portable
    }

    fn migrate(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    name TEXT NOT NULL,
                    applied_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS app_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    upstream_doh_url TEXT NOT NULL,
                    bootstrap_dns TEXT NOT NULL,
                    cache_enabled INTEGER NOT NULL DEFAULT 1,
                    cache_size INTEGER NOT NULL DEFAULT 4096,
                    auto_start INTEGER NOT NULL DEFAULT 0,
                    system_dns_integrated INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS dns_rewrites (
                    id TEXT PRIMARY KEY,
                    domain TEXT NOT NULL,
                    record_type TEXT NOT NULL,
                    target TEXT NOT NULL,
                    ttl INTEGER NOT NULL DEFAULT 60,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    UNIQUE(domain, record_type)
                );
                CREATE TABLE IF NOT EXISTS custom_rules (
                    id TEXT PRIMARY KEY,
                    domain TEXT NOT NULL UNIQUE,
                    action TEXT NOT NULL,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL,
                    notes TEXT NOT NULL DEFAULT ''
                );
                CREATE TABLE IF NOT EXISTS filter_subscriptions (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    source_url TEXT NOT NULL UNIQUE,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    format TEXT NOT NULL DEFAULT 'hosts',
                    etag TEXT NOT NULL DEFAULT '',
                    last_modified TEXT NOT NULL DEFAULT '',
                    last_attempt_at TEXT NOT NULL DEFAULT '',
                    last_success_at TEXT NOT NULL DEFAULT '',
                    last_status TEXT NOT NULL DEFAULT 'pending',
                    last_error TEXT NOT NULL DEFAULT '',
                    content_checksum TEXT NOT NULL DEFAULT '',
                    rule_count INTEGER NOT NULL DEFAULT 0,
                    description TEXT NOT NULL DEFAULT '',
                    category TEXT NOT NULL DEFAULT '',
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS filter_snapshots (
                    subscription_id TEXT NOT NULL,
                    checksum TEXT NOT NULL,
                    content TEXT NOT NULL,
                    rule_count INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    PRIMARY KEY (subscription_id, checksum),
                    FOREIGN KEY (subscription_id) REFERENCES filter_subscriptions(id) ON DELETE CASCADE
                );
                CREATE TABLE IF NOT EXISTS query_events (
                    id TEXT PRIMARY KEY,
                    timestamp TEXT NOT NULL,
                    domain TEXT NOT NULL,
                    client_ip TEXT NOT NULL,
                    query_type TEXT NOT NULL,
                    status TEXT NOT NULL,
                    upstream_latency_ms INTEGER NOT NULL DEFAULT 0,
                    filter_rule TEXT NOT NULL DEFAULT '',
                    reason TEXT NOT NULL DEFAULT ''
                );
                CREATE INDEX IF NOT EXISTS idx_query_events_timestamp ON query_events(timestamp DESC);
                CREATE INDEX IF NOT EXISTS idx_query_events_status ON query_events(status);
                CREATE TABLE IF NOT EXISTS safesearch_policies (
                    provider_id TEXT PRIMARY KEY,
                    enabled INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );
                "#,
            )
            .map_err(|e| format!("Schema migration failed: {e}"))?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO schema_migrations (version, name, applied_at) VALUES (1, 'rust_initial_schema', ?1)",
                params![now_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        if !self.has_column("app_settings", "filter_update_interval_hours")? {
            self.conn
                .execute(
                    "ALTER TABLE app_settings ADD COLUMN filter_update_interval_hours INTEGER NOT NULL DEFAULT 24",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        if !self.has_column("filter_subscriptions", "starred")? {
            self.conn
                .execute(
                    "ALTER TABLE filter_subscriptions ADD COLUMN starred INTEGER NOT NULL DEFAULT 0",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        self.conn
            .execute(
                "INSERT OR IGNORE INTO schema_migrations (version, name, applied_at) VALUES (2, 'scheduler_and_stars', ?1)",
                params![now_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        if !self.has_column("app_settings", "protection_mode")? {
            self.conn
                .execute(
                    "ALTER TABLE app_settings ADD COLUMN protection_mode TEXT NOT NULL DEFAULT 'proxy'",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        if !self.has_column("app_settings", "firewall_enabled")? {
            self.conn
                .execute(
                    "ALTER TABLE app_settings ADD COLUMN firewall_enabled INTEGER NOT NULL DEFAULT 0",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        if !self.has_column("query_events", "app_name")? {
            self.conn
                .execute(
                    "ALTER TABLE query_events ADD COLUMN app_name TEXT NOT NULL DEFAULT ''",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        if !self.has_column("query_events", "app_path")? {
            self.conn
                .execute(
                    "ALTER TABLE query_events ADD COLUMN app_path TEXT NOT NULL DEFAULT ''",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        self.conn
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS firewall_rules (
                    id TEXT PRIMARY KEY,
                    app_name TEXT NOT NULL,
                    app_path TEXT NOT NULL UNIQUE,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    notes TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL
                );
                "#,
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO schema_migrations (version, name, applied_at) VALUES (3, 'wintun_wfp_per_app', ?1)",
                params![now_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn has_column(&self, table: &str, column: &str) -> Result<bool, String> {
        let mut stmt = self
            .conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| e.to_string())?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| e.to_string())?;
        for name in names {
            if name.map_err(|e| e.to_string())? == column {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn settings(&self) -> Result<Settings, String> {
        let found = self
            .conn
            .query_row(
                "SELECT upstream_doh_url, bootstrap_dns, cache_enabled, cache_size, auto_start, system_dns_integrated, filter_update_interval_hours, protection_mode, firewall_enabled FROM app_settings WHERE id = 1",
                [],
                |row| {
                    Ok(Settings {
                        upstream_doh_url: row.get(0)?,
                        bootstrap_dns: row.get(1)?,
                        cache_enabled: row.get(2)?,
                        cache_size: row.get(3)?,
                        auto_start: row.get(4)?,
                        system_dns_integrated: row.get(5)?,
                        filter_update_interval_hours: row.get(6)?,
                        protection_mode: row.get(7)?,
                        firewall_enabled: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(found.unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO app_settings (id, upstream_doh_url, bootstrap_dns, cache_enabled, cache_size, auto_start, system_dns_integrated, filter_update_interval_hours, protection_mode, firewall_enabled, updated_at)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    upstream_doh_url = excluded.upstream_doh_url,
                    bootstrap_dns = excluded.bootstrap_dns,
                    cache_enabled = excluded.cache_enabled,
                    cache_size = excluded.cache_size,
                    auto_start = excluded.auto_start,
                    system_dns_integrated = excluded.system_dns_integrated,
                    filter_update_interval_hours = excluded.filter_update_interval_hours,
                    protection_mode = excluded.protection_mode,
                    firewall_enabled = excluded.firewall_enabled,
                    updated_at = excluded.updated_at",
                params![
                    settings.upstream_doh_url,
                    settings.bootstrap_dns,
                    settings.cache_enabled as i64,
                    settings.cache_size,
                    settings.auto_start as i64,
                    settings.system_dns_integrated as i64,
                    settings.filter_update_interval_hours,
                    settings.protection_mode,
                    settings.firewall_enabled as i64,
                    now_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rules(&self) -> Result<Vec<CustomRule>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, domain, action, enabled, created_at, notes FROM custom_rules ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(CustomRule {
                    id: row.get(0)?,
                    domain: row.get(1)?,
                    action: row.get(2)?,
                    enabled: row.get(3)?,
                    created_at: row.get(4)?,
                    notes: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn insert_rule(
        &self,
        domain: &str,
        action: &str,
        notes: &str,
    ) -> Result<CustomRule, String> {
        let domain = crate::util::validate_domain(domain)?;
        let action = normalize_action(action)?;
        if self
            .conn
            .query_row(
                "SELECT 1 FROM custom_rules WHERE domain = ?1",
                params![domain],
                |_| Ok(()),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err(format!("A rule for {domain} already exists."));
        }
        let seq = NEXT_RULE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let rule = CustomRule {
            id: format!("rule-{}-{seq}", crate::util::unix_now_millis()),
            domain,
            action,
            enabled: true,
            created_at: now_rfc3339(),
            notes: notes.trim().to_string(),
        };
        self.conn
            .execute(
                "INSERT INTO custom_rules (id, domain, action, enabled, created_at, notes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![rule.id, rule.domain, rule.action, rule.enabled as i64, rule.created_at, rule.notes],
            )
            .map_err(|e| e.to_string())?;
        Ok(rule)
    }

    pub fn upsert_rule(
        &self,
        domain: &str,
        action: &str,
        notes: &str,
    ) -> Result<(CustomRule, bool), String> {
        let domain = crate::util::validate_domain(domain)?;
        let action = normalize_action(action)?;
        let existing = self
            .conn
            .query_row(
                "SELECT id, created_at FROM custom_rules WHERE domain = ?1",
                params![domain],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((id, created_at)) = existing {
            let trimmed_notes = notes.trim().to_string();
            self.conn
                .execute(
                    "UPDATE custom_rules SET action = ?2, notes = ?3, enabled = 1 WHERE id = ?1",
                    params![id, action, trimmed_notes],
                )
                .map_err(|e| e.to_string())?;
            return Ok((
                CustomRule {
                    id,
                    domain,
                    action,
                    enabled: true,
                    created_at,
                    notes: trimmed_notes,
                },
                true,
            ));
        }
        let seq = NEXT_RULE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let rule = CustomRule {
            id: format!("rule-{}-{seq}", crate::util::unix_now_millis()),
            domain,
            action,
            enabled: true,
            created_at: now_rfc3339(),
            notes: notes.trim().to_string(),
        };
        self.conn
            .execute(
                "INSERT INTO custom_rules (id, domain, action, enabled, created_at, notes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![rule.id, rule.domain, rule.action, rule.enabled as i64, rule.created_at, rule.notes],
            )
            .map_err(|e| e.to_string())?;
        Ok((rule, false))
    }

    pub fn update_rule(
        &self,
        id: &str,
        action: &str,
        notes: &str,
        enabled: bool,
    ) -> Result<(), String> {
        let action = normalize_action(action)?;
        let changed = self
            .conn
            .execute(
                "UPDATE custom_rules SET action = ?2, notes = ?3, enabled = ?4 WHERE id = ?1",
                params![id, action, notes.trim(), enabled as i64],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Rule not found.".into());
        }
        Ok(())
    }

    pub fn set_rule_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        let changed = self
            .conn
            .execute(
                "UPDATE custom_rules SET enabled = ?2 WHERE id = ?1",
                params![id, enabled as i64],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Rule not found.".into());
        }
        Ok(())
    }

    pub fn delete_rule(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM custom_rules WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rewrites(&self) -> Result<Vec<crate::dns::rewrite::Rule>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT domain, record_type, target, ttl, enabled FROM dns_rewrites ORDER BY domain ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(crate::dns::rewrite::Rule {
                    domain: row.get(0)?,
                    record_type: row.get(1)?,
                    target: row.get(2)?,
                    ttl: row.get(3)?,
                    enabled: row.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn save_rewrite(&self, rule: &crate::dns::rewrite::Rule) -> Result<(), String> {
        rule.validate()?;
        let domain = crate::util::canonical_domain(&rule.domain);
        let id = format!("{domain}:{}", rule.record_type.to_ascii_uppercase());
        let now = now_rfc3339();
        self.conn
            .execute(
                "INSERT INTO dns_rewrites (id, domain, record_type, target, ttl, enabled, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT(domain, record_type) DO UPDATE SET
                    target = excluded.target,
                    ttl = excluded.ttl,
                    enabled = excluded.enabled,
                    updated_at = excluded.updated_at",
                params![
                    id,
                    domain,
                    rule.record_type.to_ascii_uppercase(),
                    rule.target.trim(),
                    rule.ttl,
                    rule.enabled as i64,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_rewrite(&self, domain: &str, record_type: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM dns_rewrites WHERE domain = ?1 AND record_type = ?2",
                params![
                    crate::util::canonical_domain(domain),
                    record_type.to_ascii_uppercase()
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn subscriptions(&self) -> Result<Vec<Subscription>, String> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, source_url, enabled, format, etag, last_modified, last_attempt_at, last_success_at, last_status, last_error, content_checksum, rule_count, description, category, starred FROM filter_subscriptions ORDER BY starred DESC, name ASC",
        ).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Subscription {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    source_url: row.get(2)?,
                    enabled: row.get(3)?,
                    format: row.get(4)?,
                    etag: row.get(5)?,
                    last_modified: row.get(6)?,
                    last_attempt_at: row.get(7)?,
                    last_success_at: row.get(8)?,
                    last_status: row.get(9)?,
                    last_error: row.get(10)?,
                    content_checksum: row.get(11)?,
                    rule_count: row.get(12)?,
                    description: row.get(13)?,
                    category: row.get(14)?,
                    starred: row.get(15)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn find_subscription_by_url(&self, url: &str) -> Result<Option<Subscription>, String> {
        let normalized = url.trim().to_ascii_lowercase();
        Ok(self
            .subscriptions()?
            .into_iter()
            .find(|s| s.source_url.to_ascii_lowercase() == normalized))
    }

    pub fn insert_subscription(&self, sub: &Subscription) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO filter_subscriptions (id, name, source_url, enabled, format, etag, last_modified, last_attempt_at, last_success_at, last_status, last_error, content_checksum, rule_count, description, category, starred, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    sub.id, sub.name, sub.source_url, sub.enabled as i64, sub.format,
                    sub.etag, sub.last_modified, sub.last_attempt_at, sub.last_success_at,
                    sub.last_status, sub.last_error, sub.content_checksum, sub.rule_count,
                    sub.description, sub.category, sub.starred as i64, now_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_subscription_state(
        &self,
        id: &str,
        patch: SubscriptionPatch,
    ) -> Result<(), String> {
        if let Some(enabled) = patch.enabled {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, enabled as i64, now_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(starred) = patch.starred {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET starred = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, starred as i64, now_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(status) = patch.status {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET last_status = ?2, last_attempt_at = ?3, updated_at = ?3 WHERE id = ?1",
                    params![id, status, now_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
            if status == "ok" {
                self.conn
                    .execute(
                        "UPDATE filter_subscriptions SET last_success_at = ?2 WHERE id = ?1",
                        params![id, now_rfc3339()],
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        if let Some(error) = patch.error {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET last_error = ?2 WHERE id = ?1",
                    params![id, error],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(etag) = patch.etag {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET etag = ?2 WHERE id = ?1",
                    params![id, etag],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(last_modified) = patch.last_modified {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET last_modified = ?2 WHERE id = ?1",
                    params![id, last_modified],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(checksum) = patch.checksum {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET content_checksum = ?2 WHERE id = ?1",
                    params![id, checksum],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(rule_count) = patch.rule_count {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET rule_count = ?2 WHERE id = ?1",
                    params![id, rule_count],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(format) = patch.format {
            self.conn
                .execute(
                    "UPDATE filter_subscriptions SET format = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, format, now_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn update_subscription_meta(&self, sub: &Subscription) -> Result<(), String> {
        let changed = self
            .conn
            .execute(
                "UPDATE filter_subscriptions
                 SET name = ?2, source_url = ?3, format = ?4, category = ?5, description = ?6, updated_at = ?7
                 WHERE id = ?1",
                params![
                    sub.id,
                    sub.name,
                    sub.source_url,
                    sub.format,
                    sub.category,
                    sub.description,
                    now_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Filter list not found.".into());
        }
        Ok(())
    }

    pub fn delete_subscription(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM filter_subscriptions WHERE id = ?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_snapshot(
        &self,
        subscription_id: &str,
        checksum: &str,
        content: &str,
        rule_count: i64,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO filter_snapshots (subscription_id, checksum, content, rule_count, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![subscription_id, checksum, content, rule_count, now_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        // Remove superseded snapshots so repeated refreshes do not bloat SQLite.
        self.conn
            .execute(
                "DELETE FROM filter_snapshots WHERE subscription_id = ?1 AND checksum != ?2",
                params![subscription_id, checksum],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn snapshot(&self, subscription_id: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT content FROM filter_snapshots WHERE subscription_id = ?1 ORDER BY created_at DESC LIMIT 1",
                params![subscription_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn insert_log_entries(&mut self, entries: &[LogEntry]) -> Result<(), String> {
        if entries.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT OR IGNORE INTO query_events (id, timestamp, domain, client_ip, app_name, app_path, query_type, status, upstream_latency_ms, filter_rule, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                )
                .map_err(|e| e.to_string())?;
            for entry in entries {
                stmt.execute(params![
                    entry.id,
                    entry.timestamp,
                    entry.domain,
                    entry.client_ip,
                    entry.app_name,
                    entry.app_path,
                    entry.query_type,
                    entry.status,
                    entry.upstream_latency_ms,
                    entry.filter_rule,
                    entry.reason
                ])
                .map_err(|e| e.to_string())?;
            }
        }
        let row_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM query_events", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if row_count > LOG_RETENTION + LOG_PRUNE_SLACK {
            tx.execute(
                "DELETE FROM query_events WHERE id NOT IN (SELECT id FROM query_events ORDER BY timestamp DESC LIMIT ?1)",
                params![LOG_RETENTION],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn query_log(&self, filter: &LogQuery<'_>) -> Result<(Vec<LogEntry>, i64), String> {
        let like = format!("%{}%", filter.domain.trim().to_ascii_lowercase());
        let status = if filter.status.trim().is_empty() {
            "ALL".to_string()
        } else {
            filter.status.trim().to_ascii_uppercase()
        };
        let qtype = if filter.query_type.trim().is_empty() {
            "ALL".to_string()
        } else {
            filter.query_type.trim().to_ascii_uppercase()
        };
        let app = if filter.app_name.trim().is_empty() {
            "ALL".to_string()
        } else {
            filter.app_name.trim().to_ascii_lowercase()
        };
        let since = filter
            .hours
            .filter(|h| *h > 0)
            .map(|h| {
                let ts = time::OffsetDateTime::now_utc() - time::Duration::hours(h.clamp(1, 720));
                ts.format(&time::format_description::well_known::Rfc3339)
                    .unwrap_or_default()
            })
            .unwrap_or_default();

        let where_clause = "WHERE (?1 = '%%' OR domain LIKE ?1) AND (?2 = 'ALL' OR status = ?2) AND (?3 = 'ALL' OR query_type = ?3) AND (?4 = '' OR timestamp >= ?4) AND (?5 = 'all' OR LOWER(app_name) = ?5)";
        let app_param = app.to_ascii_lowercase();
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM query_events {where_clause}"),
                params![like, status, qtype, since, app_param],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;

        let sql = format!(
            "SELECT id, timestamp, domain, client_ip, app_name, app_path, query_type, status, upstream_latency_ms, filter_rule, reason FROM query_events {where_clause} ORDER BY timestamp DESC LIMIT ?6 OFFSET ?7"
        );
        let mut stmt = self.conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(
                params![
                    like,
                    status,
                    qtype,
                    since,
                    app_param,
                    filter.limit,
                    filter.offset
                ],
                |row| {
                    Ok(LogEntry {
                        id: row.get(0)?,
                        timestamp: row.get(1)?,
                        domain: row.get(2)?,
                        client_ip: row.get(3)?,
                        app_name: row.get(4)?,
                        app_path: row.get(5)?,
                        query_type: row.get(6)?,
                        status: row.get(7)?,
                        upstream_latency_ms: row.get(8)?,
                        filter_rule: row.get(9)?,
                        reason: row.get(10)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        let entries = rows
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok((entries, total))
    }

    pub fn distinct_logged_apps(&self) -> Result<Vec<(String, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT app_name, app_path FROM query_events WHERE app_name != '' ORDER BY LOWER(app_name) ASC LIMIT 200")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn firewall_rules(&self) -> Result<Vec<crate::firewall::FirewallRule>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, app_name, app_path, enabled, notes, created_at FROM firewall_rules ORDER BY LOWER(app_name) ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(crate::firewall::FirewallRule {
                    id: row.get(0)?,
                    app_name: row.get(1)?,
                    app_path: row.get(2)?,
                    enabled: row.get(3)?,
                    notes: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn insert_firewall_rule(
        &self,
        app_path: &str,
        notes: &str,
    ) -> Result<crate::firewall::FirewallRule, String> {
        let (app_name, clean_path) = crate::firewall::validate_app_path(app_path)?;
        let existing = self
            .conn
            .query_row(
                "SELECT id FROM firewall_rules WHERE LOWER(app_path) = LOWER(?1)",
                params![clean_path],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if existing.is_some() {
            return Err(format!("A firewall rule for {app_name} already exists."));
        }
        let seq = NEXT_RULE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let rule = crate::firewall::FirewallRule {
            id: format!("fw-{}-{seq}", crate::util::unix_now_millis()),
            app_name,
            app_path: clean_path,
            enabled: true,
            notes: notes.trim().to_string(),
            created_at: now_rfc3339(),
        };
        self.conn
            .execute(
                "INSERT INTO firewall_rules (id, app_name, app_path, enabled, notes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![rule.id, rule.app_name, rule.app_path, rule.enabled as i64, rule.notes, rule.created_at],
            )
            .map_err(|e| e.to_string())?;
        Ok(rule)
    }

    pub fn set_firewall_rule_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        let changed = self
            .conn
            .execute(
                "UPDATE firewall_rules SET enabled = ?2 WHERE id = ?1",
                params![id, enabled as i64],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Firewall rule not found.".into());
        }
        Ok(())
    }

    pub fn delete_firewall_rule(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM firewall_rules WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_query_log(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM query_events", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Hourly buckets for <= 168h, daily buckets for up to 720h (30 days).
    pub fn history(&self, hours: i64) -> Result<Vec<HistoryBucket>, String> {
        let hours = hours.clamp(1, 720);
        let daily = hours > 168;
        let sql = if daily {
            "SELECT strftime('%Y-%m-%d', timestamp) AS bucket,
                    COUNT(*) AS total,
                    SUM(CASE WHEN status = 'BLOCKED' THEN 1 ELSE 0 END) AS blocked
             FROM query_events
             WHERE timestamp >= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)
             GROUP BY bucket"
        } else {
            "SELECT strftime('%Y-%m-%dT%H:00:00', timestamp) AS bucket,
                    COUNT(*) AS total,
                    SUM(CASE WHEN status = 'BLOCKED' THEN 1 ELSE 0 END) AS blocked
             FROM query_events
             WHERE timestamp >= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?1)
             GROUP BY bucket"
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![format!("-{hours} hours")], |row| {
                Ok(HistoryBucket {
                    bucket: row.get(0)?,
                    total: row.get(1)?,
                    blocked: row.get::<_, Option<i64>>(2)?.unwrap_or(0),
                })
            })
            .map_err(|e| e.to_string())?;
        let mut found: std::collections::HashMap<String, (i64, i64)> =
            std::collections::HashMap::new();
        for row in rows {
            let entry = row.map_err(|e| e.to_string())?;
            found.insert(entry.bucket, (entry.total, entry.blocked));
        }

        let now = time::OffsetDateTime::now_utc();
        if daily {
            let days = (hours + 23) / 24;
            let mut out = Vec::with_capacity(days as usize);
            for offset in (0..days).rev() {
                let at = now - time::Duration::days(offset);
                let bucket = format!("{:04}-{:02}-{:02}", at.year(), at.month() as u8, at.day());
                let (total, blocked) = found.get(&bucket).copied().unwrap_or((0, 0));
                out.push(HistoryBucket {
                    bucket,
                    total,
                    blocked,
                });
            }
            return Ok(out);
        }

        let mut out = Vec::with_capacity(hours as usize);
        for offset in (0..hours).rev() {
            let at = now - time::Duration::hours(offset);
            let bucket = format!(
                "{:04}-{:02}-{:02}T{:02}:00:00",
                at.year(),
                at.month() as u8,
                at.day(),
                at.hour()
            );
            let (total, blocked) = found.get(&bucket).copied().unwrap_or((0, 0));
            out.push(HistoryBucket {
                bucket,
                total,
                blocked,
            });
        }
        Ok(out)
    }

    pub fn safe_search_enabled(&self) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT provider_id FROM safesearch_policies WHERE enabled = 1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    pub fn set_safe_search(&self, provider_id: &str, enabled: bool) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO safesearch_policies (provider_id, enabled, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(provider_id) DO UPDATE SET enabled = excluded.enabled, updated_at = excluded.updated_at",
                params![provider_id, enabled as i64, now_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn normalize_action(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "BLOCK" => Ok("BLOCK".into()),
        "ALLOW" => Ok("ALLOW".into()),
        other => Err(format!(
            "Unknown rule action {other:?}. Use BLOCK or ALLOW."
        )),
    }
}

/// Compose the active rule set: custom rules override subscribed lists, so the
/// index is built custom-first and inserts are idempotent per (domain, action).
pub fn collect_rules(
    rules: &[CustomRule],
    subscriptions: &[Subscription],
    store: &Store,
) -> Vec<(String, crate::filter::Action, String)> {
    use crate::filter::Action;
    let mut out: Vec<(String, Action, String)> = Vec::new();
    for rule in rules.iter().filter(|r| r.enabled) {
        let action = if rule.action.eq_ignore_ascii_case("ALLOW") {
            Action::Allow
        } else {
            Action::Block
        };
        out.push((canonical_domain(&rule.domain), action, "custom".to_string()));
    }
    for sub in subscriptions.iter().filter(|s| s.enabled) {
        let Ok(Some(content)) = store.snapshot(&sub.id) else {
            continue;
        };
        let parsed = crate::filter::parse_filter_list(
            std::io::Cursor::new(content),
            crate::filter::Format::parse(&sub.format),
        );
        for rule in parsed.rules {
            out.push((rule.domain, rule.action, sub.name.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_rule_uniqueness() {
        let dir =
            std::env::temp_dir().join(format!("blockads-store-{}", crate::util::unix_now_millis()));
        let store = Store::open(&dir).unwrap();
        let mut settings = store.settings().unwrap();
        assert_eq!(
            settings.upstream_doh_url,
            Settings::default().upstream_doh_url
        );
        settings.cache_size = 2048;
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().cache_size, 2048);

        store
            .insert_rule("ads.example.com", "block", "test")
            .unwrap();
        assert!(store
            .insert_rule("ads.example.com", "block", "dup")
            .is_err());
        let (updated, existed) = store
            .upsert_rule("ads.example.com", "allow", "override")
            .unwrap();
        assert!(existed);
        assert_eq!(updated.action, "ALLOW");
        assert!(updated.enabled);
        assert_eq!(store.rules().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_snapshot_prunes_superseded_content() {
        let dir =
            std::env::temp_dir().join(format!("blockads-snap-{}", crate::util::unix_now_millis()));
        let store = Store::open(&dir).unwrap();
        let sub = Subscription {
            id: "sub-1".into(),
            name: "Test".into(),
            source_url: "https://example.com/list.txt".into(),
            enabled: true,
            format: "hosts".into(),
            etag: String::new(),
            last_modified: String::new(),
            last_attempt_at: String::new(),
            last_success_at: String::new(),
            last_status: "ok".into(),
            last_error: String::new(),
            content_checksum: "sum1".into(),
            rule_count: 1,
            description: String::new(),
            category: "General".into(),
            starred: false,
        };
        store.insert_subscription(&sub).unwrap();
        store
            .save_snapshot("sub-1", "sum1", "0.0.0.0 a.example\n", 1)
            .unwrap();
        store
            .save_snapshot("sub-1", "sum2", "0.0.0.0 b.example\n", 1)
            .unwrap();
        let count: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM filter_snapshots WHERE subscription_id = 'sub-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            store.snapshot("sub-1").unwrap().as_deref(),
            Some("0.0.0.0 b.example\n")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_aggregates_recent_utc_entries() {
        let dir =
            std::env::temp_dir().join(format!("blockads-hist-{}", crate::util::unix_now_millis()));
        let mut store = Store::open(&dir).unwrap();
        let now = now_rfc3339();
        store
            .insert_log_entries(&[
                LogEntry {
                    id: "1".into(),
                    timestamp: now.clone(),
                    domain: "a.example".into(),
                    client_ip: "127.0.0.1".into(),
                    app_name: "brave.exe".into(),
                    app_path: "C:\\brave.exe".into(),
                    query_type: "A".into(),
                    status: "BLOCKED".into(),
                    upstream_latency_ms: 0,
                    filter_rule: "a.example".into(),
                    reason: "blocked".into(),
                },
                LogEntry {
                    id: "2".into(),
                    timestamp: now,
                    domain: "b.example".into(),
                    client_ip: "127.0.0.1".into(),
                    app_name: String::new(),
                    app_path: String::new(),
                    query_type: "A".into(),
                    status: "ALLOWED".into(),
                    upstream_latency_ms: 12,
                    filter_rule: String::new(),
                    reason: "allowed".into(),
                },
            ])
            .unwrap();
        let buckets = store.history(24).unwrap();
        assert_eq!(buckets.len(), 24);
        assert_eq!(buckets.iter().map(|b| b.total).sum::<i64>(), 2);
        assert_eq!(buckets.iter().map(|b| b.blocked).sum::<i64>(), 1);

        let daily = store.history(720).unwrap();
        assert_eq!(daily.len(), 30);
        assert_eq!(daily.iter().map(|b| b.total).sum::<i64>(), 2);

        let (filtered, total) = store
            .query_log(&LogQuery {
                domain: "a.ex",
                status: "BLOCKED",
                query_type: "A",
                app_name: "brave.exe",
                hours: Some(24),
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(total, 1);
        assert_eq!(filtered[0].domain, "a.example");
        assert_eq!(store.distinct_logged_apps().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
