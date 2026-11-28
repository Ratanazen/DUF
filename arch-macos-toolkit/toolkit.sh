#!/usr/bin/env bash
# ==============================================================================
# Arch macOS Upgrade & Recovery Toolkit v2.0 - Launcher
# ==============================================================================
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v python3 >/dev/null 2>&1; then
  echo "[BLOCKED] python3 is required to run Arch macOS Upgrade & Recovery Toolkit v2.0." >&2
  exit 1
fi

export PYTHONPATH="${TOOLKIT_ROOT}/src${PYTHONPATH:+:${PYTHONPATH}}"
exec python3 -m toolkit.cli "$@"
