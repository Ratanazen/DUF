#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Main Launcher & Terminal UI
# ==============================================================================
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=./lib/safety.sh
source "${TOOLKIT_ROOT}/lib/safety.sh"

ensure_toolkit_dirs
configure_build_env

MODE="${DEFAULT_MODE}"
NON_INTERACTIVE="false"
RUN_ACTION=""
IPSW_ARG=""

usage() {
  cat <<'EOF'
Arch Linux DFU Restore Toolkit v1.0

Usage: ./toolkit.sh [OPTIONS]

Options:
  --dry-run            Enable dry-run mode (no package installs, builds, or restores)
  --mode MODE          Set operating mode: diagnostic | preparation | restore
  --ipsw PATH          Specify IPSW file path for validation or readiness checks
  --non-interactive    Run without interactive prompts
  --action NUM         Execute a single menu action (1-9) and exit
  -v, --version        Print toolkit version and exit
  -h, --help           Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN="true"
      shift
      ;;
    --mode)
      MODE="${2:?Missing mode value}"
      shift 2
      ;;
    --ipsw)
      IPSW_ARG="${2:?Missing IPSW path}"
      shift 2
      ;;
    --non-interactive)
      NON_INTERACTIVE="true"
      shift
      ;;
    --action)
      RUN_ACTION="${2:?Missing action number}"
      shift 2
      ;;
    -v|--version)
      printf '%s v%s\n' "${TOOLKIT_NAME}" "${TOOLKIT_VERSION}"
      exit 0
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      report_error "ERR_ARG_000" "Unknown CLI option: $1" "./toolkit.sh --help" "Use valid CLI options."
      exit 1
      ;;
  esac
done

export DRY_RUN NON_INTERACTIVE

print_menu() {
  cat <<'EOF'

========================================
 ARCH LINUX DFU RESTORE TOOLKIT v1.0
========================================

[1] System Diagnostics
[2] Install Dependencies
[3] Build Source Stack
[4] Detect USB Devices
[5] Detect DFU Devices
[6] Validate IPSW
[7] Compatibility Report
[8] Generate Diagnostic Report
[9] Restore Readiness Check
[0] Exit

========================================
 Activation Lock Bypass: NOT SUPPORTED
========================================
EOF
  printf ' Mode: %s | Dry-Run: %s | Target: %s (%s)\n' \
    "${MODE}" "${DRY_RUN}" "${TARGET_MODEL_NAME}" "${TARGET_PRODUCT_TYPE}"
}

run_restore_readiness_check() {
  log_section "RESTORE READINESS CHECK (MODE C SAFETY GATE)"

  local detected_model="UNKNOWN"
  local dfu_out=""
  if dfu_out="$("${TOOLKIT_ROOT}/scripts/detect_dfu.sh" 2>&1)"; then
    detected_model="$(printf '%s\n' "${dfu_out}" | awk -F= '/^DETECTED_PRODUCT=/{print $2; exit}')"
    detected_model="${detected_model:-UNKNOWN}"
  fi

  local upstream_supported="false"
  if verify_libirecovery_target_support "${TARGET_PRODUCT_TYPE}" >/dev/null 2>&1; then
    upstream_supported="true"
  fi

  local deps_verified="false"
  if "${TOOLKIT_ROOT}/scripts/build_stack.sh" --check >/dev/null 2>&1; then
    deps_verified="true"
  fi

  local ipsw_path="${IPSW_ARG}"
  if [[ -z "${ipsw_path}" && "${NON_INTERACTIVE}" != "true" ]]; then
    read -r -p "Enter path to IPSW file (or leave blank to check readiness without IPSW): " ipsw_path
  fi

  local ipsw_verified="false"
  if [[ -n "${ipsw_path}" ]]; then
    if "${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" "${ipsw_path}"; then
      ipsw_verified="true"
    fi
  fi

  safe_restore_workflow \
    "${ipsw_path}" \
    "${detected_model}" \
    "${upstream_supported}" \
    "${ipsw_verified}" \
    "${deps_verified}" || true
}

dispatch_action() {
  local choice="$1"
  local dry_flag=()
  [[ "${DRY_RUN}" == "true" ]] && dry_flag=("--dry-run")

  case "${choice}" in
    1)
      "${TOOLKIT_ROOT}/scripts/detect_system.sh" || true
      ;;
    2)
      "${TOOLKIT_ROOT}/scripts/install_dependencies.sh" "${dry_flag[@]}" || true
      ;;
    3)
      "${TOOLKIT_ROOT}/scripts/build_stack.sh" "${dry_flag[@]}" || true
      ;;
    4)
      "${TOOLKIT_ROOT}/scripts/detect_usb.sh" || true
      ;;
    5)
      "${TOOLKIT_ROOT}/scripts/detect_dfu.sh" || true
      ;;
    6)
      local ipsw_path="${IPSW_ARG}"
      if [[ -z "${ipsw_path}" && "${NON_INTERACTIVE}" != "true" ]]; then
        read -r -p "Enter path to .ipsw file: " ipsw_path
      fi
      "${TOOLKIT_ROOT}/scripts/validate_ipsw.sh" "${ipsw_path}" || true
      ;;
    7)
      "${TOOLKIT_ROOT}/scripts/compatibility_check.sh" || true
      ;;
    8)
      "${TOOLKIT_ROOT}/scripts/generate_report.sh" || true
      ;;
    9)
      run_restore_readiness_check
      ;;
    0)
      log_info "Exiting ${TOOLKIT_NAME}. Log saved to ${TOOLKIT_LOG_FILE}"
      exit 0
      ;;
    *)
      log_warn "Invalid selection: '${choice}'. Choose 0-9."
      ;;
  esac
}

main() {
  if [[ -n "${RUN_ACTION}" ]]; then
    dispatch_action "${RUN_ACTION}"
    exit 0
  fi

  if [[ "${NON_INTERACTIVE}" == "true" ]]; then
    log_info "Non-interactive mode without --action; running compatibility check (read-only)."
    "${TOOLKIT_ROOT}/scripts/compatibility_check.sh"
    exit 0
  fi

  while true; do
    print_menu
    local choice=""
    read -r -p "Select an option [0-9]: " choice
    dispatch_action "${choice}"
  done
}

main
