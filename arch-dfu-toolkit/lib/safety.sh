#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Safety & Restore Confirmation Gates
# ==============================================================================
# Enforces:
#  - No destructive commands by default
#  - Explicit 6-gate verification before Mode C (Restore)
#  - Exact confirmation phrase: "ERASE AND RESTORE MAC"
#  - Activation Lock Policy compliance

if [[ -n "${_TOOLKIT_SAFETY_LOADED:-}" ]]; then
  return 0
fi
readonly _TOOLKIT_SAFETY_LOADED=1

TOOLKIT_ROOT="${TOOLKIT_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"

# shellcheck source=../config/settings.conf
source "${TOOLKIT_ROOT}/config/settings.conf"
# shellcheck source=./logger.sh
source "${TOOLKIT_ROOT}/lib/logger.sh"
# shellcheck source=./functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

readonly RESTORE_CONFIRMATION_PHRASE="ERASE AND RESTORE MAC"

# Prompt for yes/no confirmation (respects DRY_RUN and NON_INTERACTIVE)
confirm_action() {
  local prompt_msg="$1"
  if [[ "${DRY_RUN:-false}" == "true" ]]; then
    log_info "[DRY-RUN] Would prompt user: ${prompt_msg}"
    return 0
  fi
  if [[ "${NON_INTERACTIVE:-false}" == "true" ]]; then
    log_warn "Non-interactive mode enabled; declining interactive confirmation: ${prompt_msg}"
    return 1
  fi
  local reply=""
  read -r -p "${prompt_msg} [y/N]: " reply
  [[ "${reply}" == "y" || "${reply}" == "Y" || "${reply}" == "yes" || "${reply}" == "YES" ]]
}

# Validate exact destructive confirmation phrase (testable with stdin/arg)
verify_restore_confirmation_phrase() {
  local input_phrase="$1"
  if [[ "${input_phrase}" == "${RESTORE_CONFIRMATION_PHRASE}" ]]; then
    return 0
  fi
  return 1
}

# Evaluate all 6 mandatory Mode C Restore Readiness Gates (Section 8)
# Arguments:
#   $1 = detected_model (e.g., Macmini9,1 or UNKNOWN)
#   $2 = upstream_supported (true|false)
#   $3 = ipsw_verified (true|false)
#   $4 = deps_verified (true|false)
#   $5 = backup_confirmed (true|false)
#   $6 = erase_phrase (string, must equal "ERASE AND RESTORE MAC")
evaluate_restore_gates() {
  local detected_model="${1:-UNKNOWN}"
  local upstream_supported="${2:-false}"
  local ipsw_verified="${3:-false}"
  local deps_verified="${4:-false}"
  local backup_confirmed="${5:-false}"
  local erase_phrase="${6:-}"

  local failed=0

  if [[ "${detected_model}" != "${TARGET_PRODUCT_TYPE}" ]]; then
    report_error \
      "ERR_SAFE_001" \
      "Exact target Mac model not verified (detected='${detected_model}', expected='${TARGET_PRODUCT_TYPE}')." \
      "\"${TOOLKIT_ROOT}/scripts/detect_dfu.sh\"" \
      "Connect the Mac mini M1 in DFU mode via the leftmost USB-C port and re-run DFU detection."
    failed=1
  else
    log_ok "Gate 1/6 PASSED: Exact Mac model identified (${detected_model})."
  fi

  if [[ "${upstream_supported}" != "true" ]]; then
    report_error \
      "ERR_SAFE_002" \
      "Upstream Linux DFU restore support for ${TARGET_PRODUCT_TYPE} is not verified." \
      "\"${TOOLKIT_ROOT}/scripts/compatibility_check.sh\"" \
      "Build verified upstream libimobiledevice stack or use the official Apple Configurator / Finder workflow."
    failed=1
  else
    log_ok "Gate 2/6 PASSED: Upstream tooling explicitly includes ${TARGET_PRODUCT_TYPE} support."
  fi

  if [[ "${ipsw_verified}" != "true" ]]; then
    report_error \
      "ERR_SAFE_003" \
      "IPSW compatibility is not verified for ${TARGET_PRODUCT_TYPE}." \
      "\"${TOOLKIT_ROOT}/scripts/validate_ipsw.sh\" <path-to.ipsw>" \
      "Download an official macOS Universal IPSW matching ${TARGET_PRODUCT_TYPE} and validate it first."
    failed=1
  else
    log_ok "Gate 3/6 PASSED: IPSW integrity and target compatibility verified."
  fi

  if [[ "${deps_verified}" != "true" ]]; then
    report_error \
      "ERR_SAFE_004" \
      "Required host dependencies (idevicerestore, irecovery, libirecovery, libtatsu) are not verified." \
      "\"${TOOLKIT_ROOT}/scripts/build_stack.sh\" --check" \
      "Install required dependencies and build/verify the source stack."
    failed=1
  else
    log_ok "Gate 4/6 PASSED: Required host dependencies verified."
  fi

  if [[ "${backup_confirmed}" != "true" ]]; then
    report_error \
      "ERR_SAFE_005" \
      "User has not confirmed that important data is backed up." \
      "N/A (User verification required)" \
      "Back up all important data before attempting any restore operation, or try DFU Revive on a Mac host."
    failed=1
  else
    log_ok "Gate 5/6 PASSED: Data backup explicitly confirmed by user."
  fi

  if ! verify_restore_confirmation_phrase "${erase_phrase}"; then
    report_error \
      "ERR_SAFE_006" \
      "Destructive erase confirmation phrase did not match required text." \
      "Required exact phrase: ${RESTORE_CONFIRMATION_PHRASE}" \
      "Restore aborted safely. No changes were made to any connected device."
    failed=1
  else
    log_ok "Gate 6/6 PASSED: Explicit data erasure confirmation phrase verified."
  fi

  if (( failed != 0 )); then
    print_activation_lock_notice
    print_official_apple_workflow
    return 1
  fi

  return 0
}

# Execute Mode C (Restore) ONLY when explicitly enabled and all 6 gates pass
safe_restore_workflow() {
  local ipsw_path="${1:-}"
  local detected_model="${2:-UNKNOWN}"
  local upstream_supported="${3:-false}"
  local ipsw_verified="${4:-false}"
  local deps_verified="${5:-false}"

  log_section "SAFE RESTORE MODE (MODE C) - READINESS & SAFETY GATE"
  print_activation_lock_notice

  if [[ "${ENABLE_RESTORE_MODE:-false}" != "true" ]]; then
    report_error \
      "ERR_MODE_001" \
      "Mode C (Restore) is DISABLED by default in config/settings.conf for safety." \
      "grep ENABLE_RESTORE_MODE \"${TOOLKIT_ROOT}/config/settings.conf\"" \
      "Complete Mode A (Diagnostic) and Mode B (Preparation). Only enable Mode C manually after full verification, or use Apple Configurator / Finder on a Mac host."
    print_official_apple_workflow
    return 1
  fi

  local backup_confirmed="false"
  if confirm_action "Have you backed up all important data on the target Mac mini M1?"; then
    backup_confirmed="true"
  fi

  local phrase=""
  if [[ "${DRY_RUN:-false}" == "true" ]]; then
    log_info "[DRY-RUN] Skipping interactive phrase prompt; evaluating gates in dry-run."
    phrase="DRY_RUN_NO_ERASE"
  elif [[ "${NON_INTERACTIVE:-false}" != "true" ]]; then
    printf '\n%bWARNING: DFU Restore will PERMANENTLY ERASE all data on the target Mac.%b\n' "${CLR_BOLD}${CLR_RED}" "${CLR_RESET}"
    printf 'To proceed, type exactly: %b%s%b\n' "${CLR_BOLD}" "${RESTORE_CONFIRMATION_PHRASE}" "${CLR_RESET}"
    read -r -p "> " phrase
  fi

  if ! evaluate_restore_gates \
    "${detected_model}" \
    "${upstream_supported}" \
    "${ipsw_verified}" \
    "${deps_verified}" \
    "${backup_confirmed}" \
    "${phrase}"; then
    log_warn "Restore Readiness Gate refused execution. No destructive action taken."
    return 1
  fi

  local idevicerestore_bin
  idevicerestore_bin="$(find_stack_binary idevicerestore)"
  if [[ -z "${idevicerestore_bin}" ]]; then
    report_error \
      "ERR_DEP_001" \
      "idevicerestore binary not found in PATH or isolated build prefix." \
      "command -v idevicerestore" \
      "Run scripts/build_stack.sh to build and verify idevicerestore."
    return 1
  fi

  if [[ "${DRY_RUN:-false}" == "true" ]]; then
    log_info "[DRY-RUN] Would execute: ${idevicerestore_bin} -d -e \"${ipsw_path}\""
    return 0
  fi

  log_warn "All 6 safety gates passed. Executing verified restore command:"
  log_info "Command: ${idevicerestore_bin} -d -e \"${ipsw_path}\""
  "${idevicerestore_bin}" -d -e "${ipsw_path}"
}
