#!/usr/bin/env bash
# Arch Linux Apple Silicon DFU Toolkit v2.0 (rios-dfu) — Launcher
set -euo pipefail

if [[ "$(id -u)" -eq 0 ]]; then
  echo "[BLOCKED] Refusing to launch GUI/toolkit as root (UID 0)." >&2
  echo "Run as your standard desktop user and use least-privilege udev rules for USB access." >&2
  exit 1
fi

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
export PYTHONPATH="$SCRIPT_DIR/src${PYTHONPATH:+:$PYTHONPATH}"

if [[ $# -eq 0 ]]; then
  exec python3 -m rios_dfu.cli gui
else
  exec python3 -m rios_dfu.cli "$@"
fi
