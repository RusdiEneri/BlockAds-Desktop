# Contributing to BlockAds Desktop

Thank you for your interest in contributing to BlockAds Desktop.

## Prerequisites

- **Rust**: stable toolchain with `rustfmt` and `clippy`, plus Visual Studio C++ Build Tools (MSVC) on Windows.
- **Node.js and npm**: Node.js 22+ and npm.
- **WebView2 Runtime**: Included by default in Windows 11 and current Windows 10 releases.
- **Git**: Installed and configured.

## Getting Started

1. Clone the repository:
   ```bash
   git clone https://github.com/RusdiEneri/BlockAds-Desktop.git
   cd BlockAds-Desktop
   ```

2. Install frontend dependencies:
   ```powershell
   npm --prefix frontend ci
   ```

3. Run in development mode:
   ```powershell
   npx --prefix frontend tauri dev
   ```

## Principles

- **Core separation**: Keep DNS wire handling, caching, filtering, upstream DoH, and storage testable in `src-tauri/src/` without a GUI window.
- **Truth in reporting**: Never display "Protected" unless Windows system DNS is actually routed through the local port 53 listener.
- **Quality**: Follow existing style, avoid placeholder controls, and keep changes minimal and well tested.

## Verification

Run these checks before opening a Pull Request:

```powershell
# Frontend typecheck and production build
npx --prefix frontend tsc --noEmit
npm --prefix frontend run build

# Rust formatting, clippy, tests, and release build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --all-targets
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
```

## Submitting Changes

1. Create a feature branch from `master` (`git checkout -b feat/my-feature`).
2. Add unit or integration tests covering your change.
3. Commit with a clear conventional message (`feat: ...`, `fix: ...`, `docs: ...`).
4. Push to your fork and open a Pull Request with your verification results.
