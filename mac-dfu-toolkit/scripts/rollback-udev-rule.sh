#!/usr/bin/env bash
# ==============================================================================
# DFU Studio — Rollback Least-Privilege Apple USB udev Rule
# ==============================================================================
# Cleanly removes /etc/udev/rules.d/70-dfu-studio-apple-usb.rules and reloads
# udev without touching unrelated rules or usbmuxd.service.
set -euo pipefail

DST_RULE="/etc/udev/rules.d/70-dfu-studio-apple-usb.rules"

DRY_RUN="false"
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN="true"
fi

if [[ "${DRY_RUN}" == "true" ]]; then
  echo "[DRY-RUN] Would remove ${DST_RULE} (if present)"
  echo "[DRY-RUN] Would run: udevadm control --reload-rules"
  echo "[DRY-RUN] Would run: udevadm trigger --subsystem-match=usb --attr-match=idVendor=05ac"
  exit 0
fi

if [[ "${EUID}" -ne 0 ]]; then
  echo "[BLOCKED] Removing ${DST_RULE} requires root privileges." >&2
  echo "Run: sudo \"${BASH_SOURCE[0]}\"" >&2
  exit 1
fi

if [[ -f "${DST_RULE}" ]]; then
  rm -f "${DST_RULE}"
  echo "[PASS] Removed ${DST_RULE}"
else
  echo "[INFO] ${DST_RULE} is not installed (nothing to remove)."
fi

udevadm control --reload-rules
udevadm trigger --subsystem-match=usb --attr-match=idVendor=05ac
udevadm settle --timeout=5 || true
echo "[PASS] Reloaded udev rules. Reconnect USB device to restore default node ACLs."
