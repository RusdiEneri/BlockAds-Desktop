# Changelog

All notable changes to this project will be documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
