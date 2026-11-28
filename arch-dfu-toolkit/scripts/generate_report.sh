#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Full Diagnostic Report Generator
# ==============================================================================
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs
configure_build_env

main() {
  local ts
  ts="$(date '+%Y%m%d_%H%M%S')"
  local report_file="${TOOLKIT_ROOT}/reports/diagnostic_report_${ts}.md"

  log_section "GENERATING FULL DIAGNOSTIC REPORT (READ-ONLY)"

  {
    echo "# Arch Linux DFU Restore Toolkit — Diagnostic Report"
    echo ""
    echo "- **Generated**: $(date -Iseconds)"
    echo "- **Toolkit Version**: ${TOOLKIT_VERSION}"
    echo "- **Target**: ${TARGET_MODEL_NAME} (\`${TARGET_PRODUCT_TYPE}\`)"
    echo "- **Log File**: \`${TOOLKIT_LOG_FILE}\`"
    echo ""
    echo "## 1. System Diagnostics"
    echo '```text'
    NO_COLOR=1 "${TOOLKIT_ROOT}/scripts/detect_system.sh" 2>&1 || true
    echo '```'
    echo ""
    echo "## 2. USB Device Detection"
    echo '```text'
    NO_COLOR=1 "${TOOLKIT_ROOT}/scripts/detect_usb.sh" 2>&1 || true
    echo '```'
    echo ""
    echo "## 3. DFU Device Detection"
    echo '```text'
    NO_COLOR=1 "${TOOLKIT_ROOT}/scripts/detect_dfu.sh" 2>&1 || true
    echo '```'
    echo ""
    echo "## 4. Compatibility Check"
    echo '```text'
    NO_COLOR=1 "${TOOLKIT_ROOT}/scripts/compatibility_check.sh" 2>&1 || true
    echo '```'
    echo ""
    echo "## 5. Activation Lock Policy"
    echo ""
    echo "> ${ACTIVATION_LOCK_NOTICE}"
    echo ""
  } > "${report_file}"

  log_ok "Full diagnostic report generated: ${report_file}"
}

main "$@"
