#!/usr/bin/env bash
# ==============================================================================
# Optional Web UI Launcher (Bridges to v1.0 Localhost Read-Only UI)
# ==============================================================================
set -euo pipefail

UI_SERVER="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/arch-dfu-toolkit/ui/server.py"
if [[ ! -f "${UI_SERVER}" ]]; then
  echo "[BLOCKED] Optional UI server not found at: ${UI_SERVER}" >&2
  exit 1
fi

exec python3 "${UI_SERVER}" --host 127.0.0.1 --port 8765 "$@"
