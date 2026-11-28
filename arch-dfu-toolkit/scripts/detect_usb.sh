#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - USB Device Detection (Read-Only)
# ==============================================================================
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs

LSUSB_FIXTURE="${TOOLKIT_LSUSB_FIXTURE:-}"

run_lsusb() {
  if [[ -n "${LSUSB_FIXTURE}" && -r "${LSUSB_FIXTURE}" ]]; then
    cat "${LSUSB_FIXTURE}"
  else
    lsusb
  fi
}

main() {
  log_section "USB CONTROLLER & DEVICE DETECTION (READ-ONLY)"

  if [[ -z "${LSUSB_FIXTURE}" ]] && ! has_cmd lsusb; then
    report_error \
      "ERR_USB_000" \
      "lsusb command not found (usbutils package missing)." \
      "command -v lsusb" \
      "Install usbutils via scripts/install_dependencies.sh."
    exit 1
  fi

  local usb_out
  usb_out="$(run_lsusb)"

  log_info "Connected USB devices:"
  printf '%s\n' "${usb_out}"

  if [[ -z "${LSUSB_FIXTURE}" ]] && has_cmd lsusb; then
    log_section "USB TOPOLOGY (lsusb -t)"
    lsusb -t || true
  fi

  log_section "APPLE USB DEVICE FILTER (Vendor ID ${APPLE_VENDOR_ID})"
  local apple_lines
  apple_lines="$(printf '%s\n' "${usb_out}" | grep -i "ID ${APPLE_VENDOR_ID}:" || true)"

  if [[ -z "${apple_lines}" ]]; then
    report_error \
      "ERR_USB_001" \
      "No Apple USB devices (Vendor ID ${APPLE_VENDOR_ID}) detected." \
      "lsusb | grep -i ${APPLE_VENDOR_ID}" \
      "Connect the Mac mini M1 using a verified data-capable USB-C cable into the leftmost Thunderbolt/USB-C port (nearest Ethernet)."
    exit 2
  fi

  printf '%s\n' "${apple_lines}"

  if printf '%s\n' "${apple_lines}" | grep -qi "ID ${APPLE_DFU_USB_ID}"; then
    log_ok "Apple DFU Mode USB device detected (${APPLE_DFU_USB_ID})."
    log_warn "NOTE: USB ID ${APPLE_DFU_USB_ID} is shared by iPhones, iPads, and Apple Silicon Macs."
    log_warn "Do NOT assume this is a supported ${TARGET_PRODUCT_TYPE} until verified via scripts/detect_dfu.sh."
  elif printf '%s\n' "${apple_lines}" | grep -qi "ID ${APPLE_RECOVERY_USB_ID}"; then
    log_warn "Apple Recovery Mode USB device detected (${APPLE_RECOVERY_USB_ID}), NOT DFU Mode."
    log_info "For DFU restore/revive, place the Mac mini M1 into DFU mode (ID ${APPLE_DFU_USB_ID})."
  else
    log_info "Apple USB device(s) found, but none are currently in DFU (${APPLE_DFU_USB_ID}) or Recovery (${APPLE_RECOVERY_USB_ID}) mode."
  fi

  if [[ -z "${LSUSB_FIXTURE}" ]] && has_cmd lsblk; then
    log_section "BLOCK DEVICES (READ-ONLY REFERENCE — NEVER FORMAT AUTOMATICALLY)"
    lsblk -o NAME,SIZE,TRAN,RM,MODEL,FSTYPE,LABEL,MOUNTPOINTS
  fi
}

main "$@"
