#!/usr/bin/env bash
# Arch Linux Apple Silicon DFU Toolkit v2.0 (rios-dfu) — Safe Non-Root Uninstaller
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
LOCAL_BIN="${HOME}/.local/bin"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/rios-dfu"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/rios-dfu"

if [[ "$(id -u)" -eq 0 ]]; then
  echo "[BLOCKED] Run uninstall.sh as your regular user, not root." >&2
  exit 1
fi

echo "=== Uninstalling Arch Linux Apple Silicon DFU Toolkit v2.0 (rios-dfu) ==="

for target in \
  "$LOCAL_BIN/rios-dfu" \
  "$LOCAL_BIN/rios-usb-probe" \
  "$SCRIPT_DIR/bin/rios-usb-probe"; do
  if [[ -L "$target" || -f "$target" ]]; then
    rm -f "$target"
    echo "[REMOVED] $target"
  fi
done

if [[ -d "$SCRIPT_DIR/bin" ]]; then
  rmdir "$SCRIPT_DIR/bin" 2>/dev/null || true
fi

echo ""
echo "[PRESERVED] User configuration : $CONFIG_DIR"
echo "[PRESERVED] Logs & history     : $STATE_DIR"
echo "To remove saved settings/logs manually, run:"
echo "  rm -rf \"$CONFIG_DIR\" \"$STATE_DIR\""

if [[ -f /etc/udev/rules.d/70-rios-dfu-apple-usb.rules ]]; then
  echo ""
  echo "[INFO] System udev rule left untouched: /etc/udev/rules.d/70-rios-dfu-apple-usb.rules"
  echo "       To remove it manually:"
  echo "         sudo rm -f /etc/udev/rules.d/70-rios-dfu-apple-usb.rules && sudo udevadm control --reload-rules"
fi
