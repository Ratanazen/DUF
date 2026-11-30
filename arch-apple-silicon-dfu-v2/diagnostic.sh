#!/usr/bin/env bash
# Arch Linux Apple Silicon DFU Toolkit v2.0 (rios-dfu) — Read-Only Host Diagnostic Report
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
export PYTHONPATH="$SCRIPT_DIR/src${PYTHONPATH:+:$PYTHONPATH}"

echo "========================================================================"
echo "  Arch Linux Apple Silicon DFU Toolkit v3.0 — Read-Only Diagnostic Run"
echo "========================================================================"
echo "Timestamp : $(date -Iseconds)"
echo "User      : $(id -un) (UID $(id -u))"
echo "Kernel    : $(uname -srmo)"
echo ""

echo "--- 1. Filesystem Storage (/home) ---"
df -h /home || true
echo ""

echo "--- 2. rios-dfu status ---"
python3 -m rios_dfu.cli status
echo ""

echo "--- 3. rios-dfu detect --all ---"
python3 -m rios_dfu.cli detect --all
echo ""

echo "--- 4. rios-dfu inspect ---"
python3 -m rios_dfu.cli inspect
echo ""

echo "--- 5. DFU Revive, Restore Preflight & 10-Point Diagnostics (Read-Only) ---"
python3 -m rios_dfu.cli revive --check
echo ""
python3 -m rios_dfu.cli restore --check
echo ""
python3 -m rios_dfu.cli diagnose
echo ""

echo "--- 6. usbmuxd & Apple udev Rules ---"
if command -v systemctl >/dev/null 2>&1; then
  echo "usbmuxd.service : $(systemctl is-active usbmuxd 2>/dev/null || true)"
fi
find /etc/udev/rules.d -maxdepth 1 -type f \( -iname '*apple*' -o -iname '*dfu*' \) -exec ls -la {} + 2>/dev/null | sort || echo "No custom Apple/DFU udev rules in /etc/udev/rules.d/"
echo ""

echo "--- 7. Recent Kernel USB Events (last 20 matching lines) ---"
if command -v journalctl >/dev/null 2>&1; then
  journalctl -k -n 200 --no-pager 2>/dev/null | grep -iE 'usb|05ac|apple|xhci' | tail -n 20 || echo "No recent matching kernel USB messages."
else
  echo "journalctl unavailable."
fi
echo ""
echo "Diagnostic complete (100% read-only; no devices modified)."
