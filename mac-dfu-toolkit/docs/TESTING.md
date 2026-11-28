# Testing Guide — Mac DFU Toolkit

Run all quality gates without requiring a physical Mac:

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
```

Test suites in `tests/`:
- `ipsw_api_tests.rs`: Valid JSON, malformed JSON, missing fields, empty firmware list, Apple CDN check, mock HTTP 503 error, mock 1s network timeout.
- `validation_tests.rs`: Disk space check, file size validation, SHA-256 match/mismatch, missing `BuildManifest.plist`, unapproved download blocking, and cancellation.
- `diagnostic_tests.rs`: Arch Linux detection, `df` parsing, config save/load/validation, report export, and secret redaction.
- `usb_parser_tests.rs`: `lsusb` parsing, candidate DFU (`05ac:1227` / `05ac:1281`) detection, sysfs fallback, and missing binary handling.
