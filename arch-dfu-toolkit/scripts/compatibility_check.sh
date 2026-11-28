#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Compatibility & Readiness Check
# ==============================================================================
# Verifies Arch Linux host, upstream libimobiledevice/libirecovery/idevicerestore
# support for Macmini9,1, and writes reports/compatibility_report.md.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs
configure_build_env

REPORT_OUT="${TOOLKIT_ROOT}/reports/compatibility_report.md"

main() {
  log_section "RESTORE COMPATIBILITY & READINESS CHECK (READ-ONLY)"

  local os_status="UNSUPPORTED"
  if is_arch_linux; then
    os_status="VERIFIED (Arch Linux $(uname -m))"
  fi

  local idev_bin irec_bin plist_bin
  idev_bin="$(find_stack_binary idevicerestore)"
  irec_bin="$(find_stack_binary irecovery)"
  plist_bin="$(find_stack_binary plistutil)"

  local idev_ver="MISSING"
  local irec_ver="MISSING"
  local plist_ver="MISSING"
  [[ -n "${idev_bin}" ]] && idev_ver="$("${idev_bin}" --version 2>&1 | head -n 1 || echo "installed")"
  [[ -n "${irec_bin}" ]] && irec_ver="$("${irec_bin}" -V 2>&1 | head -n 1 || echo "installed")"
  [[ -n "${plist_bin}" ]] && plist_ver="$("${plist_bin}" --version 2>&1 | head -n 1 || echo "installed")"

  local irec_target_lib=""
  local upstream_macmini_status="NOT VERIFIED"
  if irec_target_lib="$(verify_libirecovery_target_support "${TARGET_PRODUCT_TYPE}")"; then
    upstream_macmini_status="VERIFIED IN LIBIRECOVERY (${irec_target_lib})"
  fi

  local dfu_usb_status="NOT CONNECTED"
  if has_cmd lsusb && lsusb 2>/dev/null | grep -qi "ID ${APPLE_DFU_USB_ID}"; then
    dfu_usb_status="APPLE DFU USB PRESENT (${APPLE_DFU_USB_ID}) — run detect_dfu.sh to verify model"
  fi

  local avail_gb
  avail_gb="$(get_avail_disk_gb "${TOOLKIT_ROOT}")"

  local ipsw_count
  ipsw_count="$(find "${TOOLKIT_ROOT}/downloads" -maxdepth 2 -type f -iname "*.ipsw" 2>/dev/null | wc -l | tr -d ' ')"

  printf '  Host OS                : %s\n' "${os_status}"
  printf '  Target Hardware        : %s (%s / %s / CPID %s)\n' \
    "${TARGET_MODEL_NAME}" "${TARGET_PRODUCT_TYPE}" "${TARGET_BOARD_CONFIG}" "${TARGET_CPID}"
  printf '  idevicerestore         : %s\n' "${idev_ver}"
  printf '  irecovery              : %s\n' "${irec_ver}"
  printf '  plistutil              : %s\n' "${plist_ver}"
  printf '  Macmini9,1 Table Check : %s\n' "${upstream_macmini_status}"
  printf '  DFU USB Device         : %s\n' "${dfu_usb_status}"
  printf '  Available Disk Space   : %s GiB\n' "${avail_gb:-UNKNOWN}"
  printf '  IPSWs in downloads/    : %s\n' "${ipsw_count}"
  printf '  Mode C (Restore)       : %s (safe default: disabled)\n' "${ENABLE_RESTORE_MODE}"

  cat > "${REPORT_OUT}" <<EOF
# Arch Linux DFU Restore Toolkit — Compatibility Report

- **Generated**: $(date -Iseconds)
- **Toolkit Version**: ${TOOLKIT_VERSION}
- **Host Kernel**: \`$(uname -a)\`
- **Target Device**: ${TARGET_MODEL_NAME} (\`${TARGET_PRODUCT_TYPE}\`, board \`${TARGET_BOARD_CONFIG}\`, CPID \`${TARGET_CPID}\`)

## 1. Host & Tooling Matrix

| Check | Status | Details |
|---|---|---|
| Host OS | ${os_status} | Arch Linux x86_64 target |
| \`idevicerestore\` | $( [[ -n "${idev_bin}" ]] && echo "INSTALLED" || echo "MISSING" ) | \`${idev_ver}\` |
| \`irecovery\` | $( [[ -n "${irec_bin}" ]] && echo "INSTALLED" || echo "MISSING" ) | \`${irec_ver}\` |
| \`plistutil\` | $( [[ -n "${plist_bin}" ]] && echo "INSTALLED" || echo "MISSING" ) | \`${plist_ver}\` |
| \`libirecovery\` \`${TARGET_PRODUCT_TYPE}\` Entry | ${upstream_macmini_status} | Verified via binary symbol/table inspection |
| Connected DFU Device | ${dfu_usb_status} | Read-only USB inspection |
| Free Disk Space | ${avail_gb:-UNKNOWN} GiB | Minimum recommended: ${MIN_DISK_SPACE_GB} GiB |
| Local IPSW Files (\`downloads/\`) | ${ipsw_count} found | Must pass \`validate_ipsw.sh\` |
| Mode C (Restore) | \`ENABLE_RESTORE_MODE=${ENABLE_RESTORE_MODE}\` | Disabled by default for safety |

## 2. Verified vs. Experimental Capabilities

- **Verified on Arch Linux**:
  - Read-only host diagnostics, USB/DFU presence detection, \`irecovery -q\` hardware identification, IPSW ZIP & \`BuildManifest.plist\` validation, isolated upstream source builds.
  - Upstream \`libirecovery\` explicitly defines \`Macmini9,1\` (\`j274ap\`, *Mac mini (M1, 2020)*).
- **Experimental / Upstream-Dependent**:
  - End-to-end Apple Silicon macOS DFU restore via \`idevicerestore\` on Linux depends on Apple's TSS signing and restore protocol for the exact macOS IPSW version. Some newer macOS releases can stall or loop back to DFU after \`restoreKernelCache\`.
  - **macOS Sequoia Bootable USB Creation**: Arch Linux does NOT have Apple's \`hdiutil\`, \`asr\`, or \`createinstallmedia\`. Creating a legitimate macOS Sequoia bootable USB installer requires a Mac host (e.g., MacBook Pro 2019 Intel) running \`createinstallmedia\`.

## 3. Activation Lock Policy

> **${ACTIVATION_LOCK_NOTICE}**

Legitimate recovery options:
1. Previous owner removes the Mac from Find My (iCloud.com / Find My app).
2. Previous owner authenticates with their Apple Account on the device.
3. Apple Support reviews original proof of purchase.

## 4. Recommended Official Fallback Workflow

If Linux DFU restore is unverified for your target macOS build or encounters errors, use a second Mac (such as a MacBook Pro 2019 Intel) with **Finder** (macOS Sonoma 14+) or **Apple Configurator 2**:
1. Connect via data-capable USB-C cable to the **leftmost Thunderbolt/USB-C port** (nearest Ethernet) on the Mac mini M1.
2. Enter DFU mode and attempt **Revive Mac** first (preserves data) before **Restore Mac**.
EOF

  log_ok "Compatibility report written to: ${REPORT_OUT}"
  print_activation_lock_notice
}

main "$@"
