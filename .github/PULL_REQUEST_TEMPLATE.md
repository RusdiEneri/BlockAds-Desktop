## Summary
<!-- Provide a concise summary of the purpose and changes introduced in this PR -->

## Type of Change
- [ ] Bug fix (non-breaking change fixing an issue)
- [ ] New feature (non-breaking change adding functionality)
- [ ] Breaking change (fix or feature that causes existing functionality to change)
- [ ] Documentation update
- [ ] Performance / Refactoring

## Verification & Testing
<!-- Please describe the tests and verification steps performed -->
- [ ] `cargo fmt --all -- --check` passes (in `src-tauri/`)
- [ ] `cargo clippy --all-targets -- -D warnings` passes (in `src-tauri/`)
- [ ] `cargo test --all-targets` passes (in `src-tauri/`)
- [ ] `npm --prefix frontend run build` passes cleanly
- [ ] `cargo build --release --locked` compiles without errors (in `src-tauri/`)

## Checklist
- [ ] My code adheres to the project's coding and anti-slop guidelines.
- [ ] No secrets, credentials, or sensitive machine paths are included.
- [ ] Tests covering new logic or bug fixes have been added.
- [ ] Documentation has been updated accordingly.
