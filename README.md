# BlockAds Desktop

BlockAds Desktop is an open-source Windows DNS filtering application built with a **Rust** backend (`src-tauri`), **Tauri v2**, and a **React + TypeScript + Tailwind CSS** desktop interface.

Inspired by [blockads-android](https://github.com/pass-with-high-score/blockads-android) and AdGuard Home, BlockAds Desktop filters ad, tracker, and malware domains through a local DNS proxy with encrypted DNS-over-HTTPS (DoH) upstream resolution, without kernel drivers or HTTPS root certificates.

## Architecture and Stack

- **Desktop runtime**: Tauri v2 (Rust + Microsoft Edge WebView2) with system tray integration.
- **DNS core**: Pure Rust wire-format handler (`src-tauri/src/dns/`), compact reversed-label trie with interned sources (`src-tauri/src/filter.rs`), loopback UDP/TCP listener with inline fast-path and bounded upstream worker pool.
- **Encrypted upstream**: RFC 8484 DoH via `reqwest` + `rustls` (native system root CAs, HTTP/2), bootstrap lookup scoped to the DoH endpoint hostname, `sdns://` DoH DNS stamp parsing (protocol `0x02`), and zero plaintext fallback for user queries.
- **Persistence**: Bundled SQLite via `rusqlite` in WAL mode (`blockads.db`), batched asynchronous query log writer (50,000-row retention), single active snapshot per subscription, and idempotent schema migrations.
- **Frontend**: React 19, TypeScript, Vite, Tailwind CSS with WCAG AA Dark/Light/System themes, 5 accent presets, and English/Indonesian localization (documented in [`DESIGN.md`](./DESIGN.md)).
- **Target OS**: Windows 10 / Windows 11 (64-bit x64).

## Implemented Features

- **Curated filter catalog, stars, and auto-update scheduler**: 10 curated HTTPS lists (including HaGeZi Multi Normal, AdGuard DNS, EasyPrivacy, ABPVN Regional, AdAway, StevenBlack Unified, OISD Small, URLhaus Malware Filter, Dan Pollock, and Peter Lowe), manual HTTPS URL preview with automatic format detection (`adblock` / `hosts` / `domains` / `auto`), inline subscription editing, starred favorites tab, and background refresh scheduler (`Off`, `6h`, `12h`, `24h`, `48h`).
- **Hardened filter downloader**: HTTPS-only enforcement, embedded credential rejection, manual redirect validation (max 5 hops, blocks HTTPS-to-HTTP downgrades), SSRF protection rejecting private/loopback/link-local/CGNAT/metadata IPs (pinned to resolved IP), 25 MB response limit, HTML error-page rejection, and SHA-256 snapshot tracking with HTTP `ETag` / `Last-Modified` conditional updates.
- **Local DNS proxy, optional Wintun local VPN (TUN), and O(1) cache**: Default loopback listener on `127.0.0.1:53` (and `[::1]:53` when IPv6 loopback is available), falling back to an ephemeral port if port 53 is occupied. Optional **Local VPN (Wintun)** mode loads WireGuard's signed `wintun.dll` (verified via Authenticode signature on user-triggered install), creates a virtual `BlockAds VPN` adapter (`10.177.0.2/30` -> `10.177.0.1:53`), and handles raw IPv4/UDP DNS packets directly through the Rust `Resolver` with recomputed IPv4/UDP checksums. Bounded intrusive doubly-linked-list LRU cache partitioning by `(name, qtype, qclass, DO, CD)`, zero-TTL compliance, RFC 2308 negative caching, EDNS ECS/Cookie bypass, RFC 9520 failure damping, and a single-probe half-open circuit breaker.
- **Per-app query attribution and WFP firewall**: Read-only Windows IpHelper socket lookup (`GetExtendedUdpTable`/`GetExtendedTcpTable` + `QueryFullProcessImageNameW`) attributes queries to owning `.exe` process names in the Live Feed and Query Log with per-app filtering. The **Firewall** view manages per-app outbound block rules persisted in SQLite and enforced on IPv4/IPv6 via a **Windows Filtering Platform dynamic session** (`FWPM_SESSION_FLAG_DYNAMIC`) so Windows automatically clears filters if the process exits unexpectedly (refuses to block BlockAds Desktop itself).
- **Query logs, history, and exports**: Verdict/domain/record-type/time-range filtering, 50,000-row retention, CSV (formula-injection safe) and JSON export (up to 5,000 rows), quick per-row Block/Allow rules, and SQLite activity history up to 30 days (daily buckets above 7 days).
- **Rewrites, SafeSearch, backup, and leak check**: Exact/wildcard `A`, `AAAA`, and chained `CNAME` rewrites with loop detection (8-hop cap) and NODATA synthesis. SafeSearch policies for Google, Bing, DuckDuckGo, and YouTube (Yandex is marked unsupported because it requires dedicated resolvers). Explicit user rewrites take precedence over SafeSearch policies. JSON backup/restore (2 MB max, HTTPS-only, preserves active Windows DNS flag) and read-only DNS leak check probing the active DoH resolver and Windows adapter DNS servers.
- **Windows integration**: Portable mode (`portable.marker` or sibling `data/` directory with write probe) and installed mode (`%LOCALAPPDATA%\BlockAds Desktop`), per-user `HKCU` startup toggle, administrator-checked system DNS switching with static DNS backup and rollback on partial failure, and tray actions (Open, Pause protection, Quit and restore DNS).

## Scope Boundaries (Android vs Desktop)

Features from `blockads-android` that remain intentionally excluded are multi-protocol Proxy/VPN clients (WireGuard, AmneziaWG, Trojan, VLESS, VMess, Shadowsocks, Hysteria2), system-wide HTTPS MITM cosmetic CSS/JS scriptlets (Root CA installation), ODoH/HTTP3, and GeoIP traffic destination maps.

## Prerequisites

- Windows 10 or Windows 11 (64-bit x64)
- Rust stable toolchain (`rustup`, `rustfmt`, `clippy`) and MSVC Build Tools
- Node.js 22+ and `npm`
- Microsoft Edge WebView2 (preinstalled on Windows 11 and current Windows 10)

## Development and Verification

```powershell
# Install frontend dependencies
cd frontend
npm ci
cd ..

# Typecheck and build frontend
npx --prefix frontend tsc --noEmit
npm --prefix frontend run build

# Format, lint, and test Rust core
cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets

# Optional live DoH check (requires network access)
cargo test --test live_upstream -- --ignored --nocapture

# Build release executable
cargo build --release --locked
cd ..

# Build Windows NSIS installer
npx --prefix frontend tauri build --bundles nsis
```

## Distribution Packages

Releases are automated by `.github/workflows/release-windows.yml` on `v*` tags:

1. Standalone executable: `BlockAds-Desktop-vX.Y.Z-windows-x64.exe`
2. Portable archive: `BlockAds-Desktop-vX.Y.Z-windows-x64-portable.zip` (includes `portable.marker` and `README-PORTABLE.txt`)
3. Windows NSIS installer: `BlockAds-Desktop-vX.Y.Z-windows-x64-setup.exe`
4. Checksums: `SHA256SUMS.txt`

## Documentation

- [`DESIGN.md`](./DESIGN.md): Visual tokens and component conventions matching the shipped UI.
- [`docs/architecture.md`](./docs/architecture.md): Architecture specification and DNS pipeline notes.
- [`docs/roadmap.md`](./docs/roadmap.md): Development milestone history and upcoming work.
- [`docs/threat-model.md`](./docs/threat-model.md): Threat model and SSRF/DoH/storage boundaries.
- [`CONTRIBUTING.md`](./CONTRIBUTING.md): Contributor setup and verification steps.
- [`SECURITY.md`](./SECURITY.md): Vulnerability reporting and security posture.
- [`CHANGELOG.md`](./CHANGELOG.md): Version history.

## License

MIT License. Copyright (c) 2026 Nuruddin Rusydi Ilham and BlockAds Desktop Contributors.
