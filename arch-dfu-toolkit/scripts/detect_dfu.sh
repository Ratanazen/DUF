#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - DFU Device Detection (Read-Only)
# ==============================================================================
# Detects Apple DFU devices via USB and queries exact hardware identity via
# irecovery -q. Never assumes an Apple DFU USB ID belongs to Macmini9,1.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs
configure_build_env

LSUSB_FIXTURE="${TOOLKIT_LSUSB_FIXTURE:-}"
IRECOVERY_FIXTURE="${TOOLKIT_IRECOVERY_FIXTURE:-}"

get_lsusb_output() {
  if [[ -n "${LSUSB_FIXTURE}" && -r "${LSUSB_FIXTURE}" ]]; then
    cat "${LSUSB_FIXTURE}"
  else
    lsusb 2>/dev/null || true
  fi
}

get_irecovery_query() {
  if [[ -n "${IRECOVERY_FIXTURE}" && -r "${IRECOVERY_FIXTURE}" ]]; then
    cat "${IRECOVERY_FIXTURE}"
    return 0
  fi

  local irec_bin
  irec_bin="$(find_stack_binary irecovery)"
  if [[ -z "${irec_bin}" ]]; then
    return 127
  fi

  # Read-only query (-q)
  timeout 10 "${irec_bin}" -q 2>&1
}

extract_field() {
  local data="$1"
  local key="$2"
  printf '%s\n' "${data}" | awk -F': ' -v k="${key}" '$1 == k {print $2; exit}' | tr -d '\r'
}

main() {
  log_section "DFU DEVICE DETECTION & MODEL VERIFICATION (READ-ONLY)"

  local usb_out
  usb_out="$(get_lsusb_output)"

  if ! printf '%s\n' "${usb_out}" | grep -qi "ID ${APPLE_DFU_USB_ID}"; then
    if printf '%s\n' "${usb_out}" | grep -qi "ID ${APPLE_RECOVERY_USB_ID}"; then
      report_error \
        "ERR_DFU_002" \
        "Apple device detected in Recovery Mode (${APPLE_RECOVERY_USB_ID}), not DFU Mode (${APPLE_DFU_USB_ID})." \
        "lsusb | grep -i ${APPLE_VENDOR_ID}" \
        "Place the Mac mini M1 into DFU mode: unplug power 10s, hold power while reconnecting power, hold ~3s until amber light."
      exit 2
    fi

    report_error \
      "ERR_DFU_001" \
      "No Apple DFU Mode device (${APPLE_DFU_USB_ID}) detected on USB." \
      "lsusb | grep -i ${APPLE_DFU_USB_ID}" \
      "Verify data-capable USB-C cable is plugged into the Mac mini M1 leftmost USB-C port (nearest Ethernet) and enter DFU mode."
    exit 2
  fi

  log_ok "USB DFU presence detected (${APPLE_DFU_USB_ID}). Querying exact hardware identity..."

  local q_out=""
  local q_rc=0
  q_out="$(get_irecovery_query)" || q_rc=$?

  if (( q_rc == 127 )); then
    report_error \
      "ERR_DEP_003" \
      "irecovery binary is not installed; cannot query DFU hardware identifiers." \
      "command -v irecovery" \
      "Run scripts/build_stack.sh to build libirecovery/irecovery."
    exit 1
  fi

  if (( q_rc != 0 )) || [[ -z "${q_out}" ]]; then
    if printf '%s\n' "${q_out}" | grep -qiE "permission|access denied|unable to open"; then
      report_error \
        "ERR_PERM_002" \
        "Permission denied opening Apple DFU USB interface." \
        "ls -l /dev/bus/usb/*/*" \
        "Configure a udev rule for vendor 05ac product 1227 (MODE=0660, GROUP=plugdev/wheel) or run read-only 'sudo irecovery -q'."
      exit 3
    fi

    report_error \
      "ERR_DFU_003" \
      "irecovery failed to query the connected DFU device." \
      "irecovery -q" \
      "Reconnect the USB-C cable (use a direct USB-C port, avoid unpowered hubs) and retry."
    exit 3
  fi

  local cpid bdid product mode ecid name
  cpid="$(extract_field "${q_out}" "CPID")"
  bdid="$(extract_field "${q_out}" "BDID")"
  product="$(extract_field "${q_out}" "PRODUCT")"
  mode="$(extract_field "${q_out}" "MODE")"
  ecid="$(extract_field "${q_out}" "ECID")"
  name="$(extract_field "${q_out}" "NAME")"

  log_info "Detected DFU Hardware Identity:"
  printf '  PRODUCT : %s\n' "${product:-UNKNOWN}"
  printf '  NAME    : %s\n' "${name:-UNKNOWN}"
  printf '  CPID    : %s\n' "${cpid:-UNKNOWN}"
  printf '  BDID    : %s\n' "${bdid:-UNKNOWN}"
  printf '  MODE    : %s\n' "${mode:-UNKNOWN}"
  printf '  ECID    : %s\n' "${ecid:-UNKNOWN}"

  # Strict target verification (never treat iPhone/iPad or other Mac as Macmini9,1)
  if [[ "${product}" != "${TARGET_PRODUCT_TYPE}" ]]; then
    report_error \
      "ERR_TARGET_001" \
      "Connected DFU device '${product:-UNKNOWN}' (${name:-Unknown}) does NOT match expected target '${TARGET_PRODUCT_TYPE}' (${TARGET_MODEL_NAME})." \
      "irecovery -q" \
      "Disconnect non-target Apple devices (e.g. iPhone/iPad/other Mac) or update config/settings.conf only if targeting verified hardware."
    exit 4
  fi

  if [[ "${cpid}" != "${TARGET_CPID}" ]]; then
    log_warn "CPID mismatch: detected '${cpid}', expected '${TARGET_CPID}' for Apple M1 (t8103)."
  fi

  if [[ "${mode}" != "DFU" ]]; then
    log_warn "Device mode is '${mode:-UNKNOWN}' rather than 'DFU'."
  fi

  log_ok "Exact target verified: ${TARGET_MODEL_NAME} (${product}, CPID=${cpid}, MODE=${mode})."
  printf 'DETECTED_PRODUCT=%s\n' "${product}"
}

main "$@"
