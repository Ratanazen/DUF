#!/usr/bin/env bash
# ==============================================================================
# Apple Silicon DFU Studio - Full QA & Test Script
# ==============================================================================
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
