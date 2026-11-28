#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Structured Logging & Error Handling
# ==============================================================================

if [[ -n "${_TOOLKIT_LOGGER_LOADED:-}" ]]; then
  return 0
fi
readonly _TOOLKIT_LOGGER_LOADED=1

# Resolve toolkit root if not already set
TOOLKIT_ROOT="${TOOLKIT_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
LOG_DIR="${LOG_DIR:-${TOOLKIT_ROOT}/logs}"
mkdir -p "${LOG_DIR}"

if [[ -z "${TOOLKIT_LOG_FILE:-}" ]]; then
  TOOLKIT_LOG_FILE="${LOG_DIR}/toolkit_$(date '+%Y%m%d_%H%M%S').log"
  export TOOLKIT_LOG_FILE
fi

# Terminal colors (disabled automatically when output is not a TTY)
if [[ -t 1 && -z "${NO_COLOR:-}" ]]; then
  CLR_RESET='\033[0m'
  CLR_BOLD='\033[1m'
  CLR_DIM='\033[2m'
  CLR_RED='\033[0;31m'
  CLR_GREEN='\033[0;32m'
  CLR_YELLOW='\033[0;33m'
  CLR_BLUE='\033[0;34m'
  CLR_CYAN='\033[0;36m'
else
  CLR_RESET=''
  CLR_BOLD=''
  CLR_DIM=''
  CLR_RED=''
  CLR_GREEN=''
  CLR_YELLOW=''
  CLR_BLUE=''
  CLR_CYAN=''
fi

_log_write() {
  local level="$1"
  shift
  local msg="$*"
  local ts
  ts="$(date '+%Y-%m-%d %H:%M:%S')"
  printf '[%s] [%s] %s\n' "${ts}" "${level}" "${msg}" >> "${TOOLKIT_LOG_FILE}"
}

log_info() {
  _log_write "INFO" "$*"
  printf '%b[INFO]%b  %s\n' "${CLR_CYAN}" "${CLR_RESET}" "$*"
}

log_ok() {
  _log_write "OK" "$*"
  printf '%b[OK]%b    %s\n' "${CLR_GREEN}" "${CLR_RESET}" "$*"
}

log_warn() {
  _log_write "WARN" "$*"
  printf '%b[WARN]%b  %s\n' "${CLR_YELLOW}" "${CLR_RESET}" "$*" >&2
}

log_error() {
  _log_write "ERROR" "$*"
  printf '%b[ERROR]%b %s\n' "${CLR_RED}" "${CLR_RESET}" "$*" >&2
}

log_section() {
  local title="$1"
  _log_write "SECTION" "=== ${title} ==="
  printf '\n%b============================================================%b\n' "${CLR_BOLD}${CLR_BLUE}" "${CLR_RESET}"
  printf '%b %s%b\n' "${CLR_BOLD}${CLR_BLUE}" "${title}" "${CLR_RESET}"
  printf '%b============================================================%b\n' "${CLR_BOLD}${CLR_BLUE}" "${CLR_RESET}"
}

# Standardized structured error reporter (Section 10)
# Usage: report_error <ERR_CODE> <CAUSE> <DIAGNOSTIC_CMD> <SAFE_RECOVERY_SUGGESTION>
report_error() {
  local err_code="$1"
  local cause="$2"
  local diag_cmd="$3"
  local recovery="$4"

  _log_write "ERROR" "Code=${err_code} | Cause=${cause} | Diag=${diag_cmd} | Recovery=${recovery}"

  printf '\n%b[ERROR %s]%b\n' "${CLR_BOLD}${CLR_RED}" "${err_code}" "${CLR_RESET}" >&2
  printf '  Cause:               %s\n' "${cause}" >&2
  printf '  Diagnostic Command:  %s\n' "${diag_cmd}" >&2
  printf '  Safe Recovery:       %s\n\n' "${recovery}" >&2
}
