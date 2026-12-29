# Changelog

All notable changes to this project will be documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.7.0] - 2026-12-29

### Added
- Local DNS VPN mode (`src-tauri/src/wintun_vpn.rs`) powered by WireGuard's signed `wintun.dll` loaded dynamically with explicit Authenticode verification (`WireGuard LLC`), creating a `BlockAds VPN` TUN adapter (`10.177.0.2/30` -> `10.177.0.1:53`) with pure-Rust IPv4/UDP DNS parsing, checksum recomputation, and an 8-worker packet pool.
- Per-app DNS query attribution (`src-tauri/src/app_lookup.rs`) using Windows IpHelper (`GetExtendedUdpTable`, `GetExtendedTcpTable`, `QueryFullProcessImageNameW`) with a 15-second PID cache, wired into UDP, TCP, and TUN handlers.
- Per-app outbound firewall (`src-tauri/src/firewall.rs`) backed by a Windows Filtering Platform (WFP) dynamic session (`FWPM_SESSION_FLAG_DYNAMIC`) blocking IPv4 and IPv6 `ALE_AUTH_CONNECT` traffic by `ALE_APP_ID` with auto-cleanup on exit and self-block protection.
- SQLite migration v3 (`wintun_wfp_per_app`) adding `protection_mode`, `firewall_enabled`, `query_events.app_name`/`app_path`, and the `firewall_rules` table.
- New `Firewall` view (`frontend/src/features/firewall/FirewallView.tsx`), Query Log app filter dropdown, `App` column, quick `Block app` action, and Settings controls for `Interception mode` and `Install signed Wintun`.
- Elevated Windows integration test (`src-tauri/tests/live_windows_features.rs`) covering real IpHelper attribution, WFP dynamic sessions, and live Wintun DNS round-trips.

### Fixed
- Disabled IPv4 Duplicate Address Detection (`DadTransmits 0`) and Router Discovery before assigning the Wintun TUN address so `10.177.0.2` transitions immediately to `Preferred` instead of triggering `WSAEHOSTUNREACH` (`10065`).

### Performance
- Boxed `UpstreamTask` inside `FastPath` to shrink fast-path stack frames by 224 bytes.
- Verified live Windows release build at `30.1 MB` working set (`9.8 MB` private), `0.37 ms` avg cached burst lookup, `19.2 ms` reused-H2 DoH lookup, and 73/73 post-upgrade queries attributed.

## [0.6.1] - 2026-12-29

### Fixed
- Fixed Adblock (`||domain^`) and `127.0.0.1` hosts format auto-detection in `catalog::extract_preview()` (resolved HaGeZi `ultimate.txt` failing with 0 usable domains).
- Added self-healing `Format::Auto` fallback and in-memory status syncing in `download_subscription()` so failed or stale format states recover automatically.
- Replaced dead catalog URLs (`oisd-basic` 404 -> `oisd-small` `https://small.oisd.nl/`, `urlhaus` 410 -> `https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-hosts.txt`), corrected `abpvn` format from `adblock` to `hosts`, and added `HaGeZi Multi Normal`.
- Reconciled stale `system_dns_integrated` on startup against live Windows adapter DNS settings.
- Preserved `enabled` state when importing custom rules from JSON backups.

### Changed
- Added 5-minute preview caching so `Inspect` followed by `Add & fetch` indexes immediately without downloading large lists twice.
- Added full Filter List CRUD (`update_filter_subscription`, inline Edit, search box, Retry failed) and Custom Rule/Rewrite inline Edit plus `upsert_custom_rule` for quick Block/Allow overrides.
- Borrowed domain/source slices straight from `sub_cache` in `rebuild_index()` to eliminate cloning hundreds of thousands of strings on rule toggles.
- Added `src-tauri/tests/live_catalog.rs` verifying all 10 curated lists plus HaGeZi `ultimate.txt` end-to-end.

## [0.6.0] - 2026-12-29

### Added
- Redesigned BlockAds Desktop app icon (`src-tauri/icons/*`) and inline SVG `BrandLogo` mark using a minimalist laptop-with-blocked-ad X badge motif derived from the desktop brand reference.
- Mineral-slate desktop redesign (`ENERGY 2 / RHYTHM 3 / MOTION 1`) eliminating nested bordered cards: 36-tick radial protection dial, DNS pipeline strip, collapsible sidebar with mobile bottom navigation, desktop query-log table, arc effectiveness gauge, interactive crosshair time-series chart, Dark/Light/System modes, and 5 WCAG AA accent presets (`green`, `blue`, `teal`, `amber`, `rose`).
- English and Bahasa Indonesia localization dictionaries (`frontend/src/lib/i18n.ts`).
- Expanded curated filter catalog to 9 HTTPS lists (adding AdGuard DNS, EasyPrivacy, and ABPVN Regional), starred subscriptions, and a background auto-update scheduler (`Off`, `6h`, `12h`, `24h`, `48h`) emitting `filters:updated`.
- Pure-Rust DoH `sdns://` DNS stamp parser (protocol `0x02`) and embedded-credential rejection for upstream URLs.
- Query log retention raised to 50,000 rows, record-type and time-range filters, CSV (formula-injection neutralized) and JSON export (max 5,000 rows), and quick per-row Block/Allow rule actions.
- 30-day activity history window (`720` hours, aggregated into daily buckets above 7 days).
- JSON backup and restore (2 MB limit, HTTPS-only validation, preserves Windows system DNS flag) and read-only DNS leak check probing the active DoH resolver and Windows adapter DNS servers.

## [0.5.1] - 2026-12-28

### Changed
- Rewrote the DNS engine and desktop shell from Go/Wails v2 to Rust/Tauri v2 (`src-tauri/`).
- Replaced single-threaded UDP dispatch with an inline fast-path plus bounded 16-worker upstream pool and blocking TCP accept with zero-poll wake-on-shutdown.
- Replaced two-lock O(N) LRU cache with a single-lock O(1) intrusive doubly-linked-list LRU cache that parses EDNS DO and ECS/Cookie options in one pass and respects `cache_enabled`.
- Compacted the reversed-label filter trie by interning source strings, removing per-node domain copies, preserving custom-rule precedence over subscription rules, and caching parsed subscription rules by checksum.
- Restored SSRF protection, HTTPS-to-HTTP redirect downgrade blocking, embedded credential rejection, and a 25 MB response limit in the Rust filter downloader (`src-tauri/src/upstream.rs`).
- Fixed rewrite precedence so explicit user rewrites override SafeSearch CNAME rules.
- Added best-effort IPv6 loopback (`::1`) listener binding and static DNS backup/rollback in Windows adapter configuration.
- Moved blocking Tauri commands off the main UI thread via `tauri::async_runtime::spawn_blocking`.
- Synced header/sidebar protection badges with actual `systemDns` state, subscribed to `protection:changed` tray events, fixed `QueryLogView` refresh past 200 entries, fixed `#6e7681` WCAG contrast failures, and removed unused Wails assets and Rust dependencies.

## [0.5.0] - 2026-12-28

### Changed
- Migrated backend and desktop shell from Wails/Go to Tauri v2/Rust (`2b67ce2`).
- Updated CI, CodeQL, Windows release workflow, and PR triage automation for Cargo/Tauri.

## [0.4.0] - 2026-10-22

### Added
- Provider-specific SafeSearch policies, filter manager and scheduler, SQLite persistence, DNS rewrites, LRU cache with RFC 2308 negative caching and circuit breaker, DoH resolver, and initial Wails v2 desktop UI.
