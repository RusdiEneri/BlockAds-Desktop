# BlockAds Desktop

BlockAds Desktop is an open-source Windows DNS filtering application built with a **Rust** backend (`src-tauri`), **Tauri v2**, and a **React + TypeScript + Tailwind CSS** desktop interface.

Inspired by [blockads-android](https://github.com/pass-with-high-score/blockads-android) and AdGuard Home, BlockAds Desktop filters ad, tracker, and malware domains through a local DNS proxy with encrypted DNS-over-HTTPS (DoH) upstream resolution, without kernel drivers or HTTPS root certificates.

## Architecture and Stack

- **Desktop runtime**: Tauri v2 (Rust + Microsoft Edge WebView2) with system tray integration.
- **DNS core**: Pure Rust wire-format handler (`src-tauri/src/dns/`), compact reversed-label trie with interned sources (`src-tauri/src/filter.rs`), loopback UDP/TCP listener with inline fast-path and bounded upstream worker pool.
- **Encrypted upstream**: RFC 8484 DoH via `reqwest` + `rustls` (native system root CAs, HTTP/2), bootstrap lookup scoped to the DoH endpoint hostname, zero plaintext fallback for user queries.
- **Persistence**: Bundled SQLite via `rusqlite` in WAL mode (`blockads.db`), batched asynchronous query log writer, single active snapshot per subscription.
- **Frontend**: React 19, TypeScript, Vite, Tailwind CSS with Material 3 dark tokens mirrored from `blockads-android` (documented in [`DESIGN.md`](./DESIGN.md)).
- **Target OS**: Windows 10 / Windows 11 (64-bit x64).

## Implemented Features

- **Curated filter catalog and manual HTTPS subscriptions**: AdAway, StevenBlack Unified, OISD Basic, URLhaus, Dan Pollock, and Peter Lowe, plus manual HTTPS URL preview (`! Title:`, `! Description:`, `! Homepage:`).
- **Hardened filter downloader**: HTTPS-only enforcement, embedded credential rejection, manual redirect validation (max 5 hops, blocks HTTPS-to-HTTP downgrades), SSRF protection rejecting private/loopback/link-local/CGNAT/metadata IPs (pinned to resolved IP), 25 MB response limit, HTML error-page rejection, and SHA-256 snapshot tracking with HTTP `ETag` / `Last-Modified` conditional updates.
- **Local DNS proxy and O(1) cache**: Loopback listener on `127.0.0.1:53` (and `[::1]:53` when IPv6 loopback is available), falling back to an ephemeral port if port 53 is occupied. Bounded intrusive doubly-linked-list LRU cache partitioning by `(name, qtype, qclass, DO, CD)`, zero-TTL compliance, RFC 2308 negative caching, EDNS ECS/Cookie bypass, RFC 9520 failure damping, and a single-probe half-open circuit breaker.
- **Rewrites and SafeSearch**: Exact/wildcard `A`, `AAAA`, and chained `CNAME` rewrites with loop detection (8-hop cap) and NODATA synthesis. SafeSearch policies for Google, Bing, DuckDuckGo, and YouTube (Yandex is marked unsupported because it requires dedicated resolvers). Explicit user rewrites take precedence over SafeSearch policies.
- **Windows integration**: Portable mode (`portable.marker` or sibling `data/` directory with write probe) and installed mode (`%LOCALAPPDATA%\BlockAds Desktop`), per-user `HKCU` startup toggle, administrator-checked system DNS switching with static DNS backup and rollback on partial failure, and tray actions (Open, Pause protection, Quit and restore DNS).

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
