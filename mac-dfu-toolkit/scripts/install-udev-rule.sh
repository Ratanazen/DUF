#!/usr/bin/env bash
# ==============================================================================
# DFU Studio — Install Least-Privilege Apple USB udev Rule (70-*)
# ==============================================================================
# Installs packaging/udev/70-dfu-studio-apple-usb.rules to /etc/udev/rules.d/
# Uses systemd TAG+="uaccess" (active desktop seat user ACL only — NO MODE="0666"
# and NO stopping/killing of usbmuxd.service).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC_RULE="${ROOT}/packaging/udev/70-dfu-studio-apple-usb.rules"
DST_RULE="/etc/udev/rules.d/70-dfu-studio-apple-usb.rules"

DRY_RUN="false"
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN="true"
fi

if [[ ! -f "${SRC_RULE}" ]]; then
  echo "[FAIL] Source udev rule missing: ${SRC_RULE}" >&2
  exit 1
fi

# Safety sanity check: refuse broad world-writable permissions in active rule lines
if grep -vE '^[[:space:]]*#' "${SRC_RULE}" | grep -Eq '0666|0777|MODE='; then
  echo "[FAIL] Safety policy violation: broad world-writable mode found in ${SRC_RULE}" >&2
  exit 1
fi

if [[ "${DRY_RUN}" == "true" ]]; then
  echo "[DRY-RUN] Would install ${SRC_RULE} -> ${DST_RULE} (mode 0644, root:root)"
  echo "[DRY-RUN] Would run: udevadm control --reload-rules"
  echo "[DRY-RUN] Would run: udevadm trigger --subsystem-match=usb --attr-match=idVendor=05ac"
  echo "[DRY-RUN] Would preserve usbmuxd.service untouched."
  exit 0
fi

if [[ "${EUID}" -ne 0 ]]; then
  echo "[BLOCKED] Installing ${DST_RULE} requires root privileges." >&2
  echo "Run: sudo \"${BASH_SOURCE[0]}\"" >&2
  exit 1
fi

install -Dm644 "${SRC_RULE}" "${DST_RULE}"
udevadm control --reload-rules
udevadm trigger --subsystem-match=usb --attr-match=idVendor=05ac
udevadm settle --timeout=5 || true

echo "[PASS] Installed least-privilege udev rule: ${DST_RULE}"
echo "Next steps:"
echo "  1. Reconnect your Apple USB cable if the existing node ACL did not update immediately."
echo "  2. Verify ACLs: getfacl /dev/bus/usb/001/* (look for user:<your-user>:rw-)"
echo "  3. Click 'Refresh' in DFU Studio or run: mac-dfu-toolkit --probe-usb"
