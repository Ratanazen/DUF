# Test Report — Apple Silicon DFU Studio (Arch Linux x86_64)

- **Host OS**: Arch Linux `x86_64`, Kernel `7.2.15-arch1-1`
- **Toolchain**: `rustc 1.99.1`, `cargo 1.99.1`, `gtk4 4.24.2`, `libadwaita-1 1.10.0`
- **Date**: 2026-11-28

## Verification Matrix

| Check | Status | Actual Result |
|---|---|---|
| `./scripts/check-deps.sh` | **PASS** | All 8 binaries and 7 `pkg-config` libraries detected |
| `cargo fmt --check` | **PASS** | 0 formatting diffs |
| `cargo check` | **PASS** | Clean compilation |
| `cargo clippy --all-targets --all-features -- -D warnings` | **PASS** | 0 warnings, 0 errors |
| `cargo test` | **PASS** | **18/18 integration tests passed** (`diagnostic_tests`: 5, `ipsw_api_tests`: 6, `usb_parser_tests`: 3, `validation_tests`: 4) |
| `./scripts/build.sh` (`cargo build --release`) | **PASS** | `target/release/mac-dfu-toolkit` (`7.4 MiB`) |
| `./scripts/package-linux.sh` | **PASS** | `dist/apple-silicon-dfu-studio-1.0.0-linux-x86_64.tar.gz` (`SHA-256: df5917bd15b7a1a1921a61efd451e90b6e37c95bea98c8a9635a7de332f199ab`) |
| GUI Launch Smoke Test (`timeout 2 ./target/release/mac-dfu-toolkit`) | **PASS** | Exited cleanly with code `0`, zero fatal GTK/Libadwaita errors |
| Live Physical Mac mini M1 (`Macmini9,1`) DFU Hardware Test | **BLOCKED** | No physical Mac mini M1 connected via USB during test execution |
| `git status` / `git branch` | **BLOCKED** | Workspace is not initialized as a Git repository |
