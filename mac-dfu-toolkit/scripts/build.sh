#!/usr/bin/env bash
# ==============================================================================
# Apple Silicon DFU Studio - Release Build Script
# ==============================================================================
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"
cargo build --release
ls -lh target/release/mac-dfu-toolkit
