#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - System Diagnostics (Read-Only)
# ==============================================================================
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/functions.sh
source "${TOOLKIT_ROOT}/lib/functions.sh"

ensure_toolkit_dirs
configure_build_env

main() {
  log_section "SYSTEM DIAGNOSTICS (READ-ONLY)"

  # 1. OS & Kernel
  log_info "Kernel: $(uname -a)"
  if [[ -r /etc/os-release ]]; then
    local pretty_name
    pretty_name="$(grep -E '^PRETTY_NAME=' /etc/os-release | cut -d= -f2- | tr -d '"')"
    log_info "Distribution: ${pretty_name:-Unknown}"
  fi

  if is_arch_linux; then
    log_ok "Verified Arch Linux host environment."
  else
    report_error \
      "ERR_SYS_001" \
      "Host OS is not detected as Arch Linux." \
      "cat /etc/os-release" \
      "This toolkit targets Arch Linux x86_64. Package installation commands may require adaptation."
  fi

  local arch
  arch="$(uname -m)"
  if [[ "${arch}" == "x86_64" ]]; then
    log_ok "CPU Architecture: ${arch}"
  else
    log_warn "CPU Architecture is ${arch} (expected x86_64)."
  fi

  # 2. Compilers & Core Build Tools
  log_section "TOOLCHAIN & DEPENDENCY STATUS"
  local tools=(
    bash python3 git gcc clang cmake meson ninja pkg-config
    autoconf automake libtool bsdtar unzip lsusb lsblk df curl
  )
  local tool path ver
  for tool in "${tools[@]}"; do
    if path="$(command -v "${tool}" 2>/dev/null)"; then
      ver="$("${tool}" --version 2>/dev/null | head -n 1 || echo "installed")"
      printf '  %-14s [OK]      %s (%s)\n' "${tool}" "${path}" "${ver}"
    else
      printf '  %-14s [MISSING]\n' "${tool}"
    fi
  done

  # 3. libimobiledevice / DFU Stack
  log_section "DFU / LIBIMOBILEDEVICE STACK"
  local stack_bins=(plistutil irecovery idevicerestore)
  for tool in "${stack_bins[@]}"; do
    if path="$(find_stack_binary "${tool}")" && [[ -n "${path}" ]]; then
      if [[ "${tool}" == "irecovery" ]]; then
        ver="$("${path}" -V 2>&1 | head -n 1 || echo "installed")"
      else
        ver="$("${path}" --version 2>&1 | head -n 1 || echo "installed")"
      fi
      printf '  %-16s [OK]      %s (%s)\n' "${tool}" "${path}" "${ver}"
    else
      printf '  %-16s [MISSING]\n' "${tool}"
    fi
  done

  # 4. pkg-config libraries
  log_info "Checking pkg-config libraries:"
  local libs=(
    libplist-2.0
    libimobiledevice-glue-1.0
    libtatsu-1.0
    libusbmuxd-2.0
    libimobiledevice-1.0
    libirecovery-1.0
    libusb-1.0
  )
  local lib libver
  for lib in "${libs[@]}"; do
    if has_cmd pkg-config && libver="$(pkg-config --modversion "${lib}" 2>/dev/null)"; then
      printf '  %-26s [OK]      v%s\n' "${lib}" "${libver}"
    else
      printf '  %-26s [MISSING]\n' "${lib}"
    fi
  done

  # 5. Disk Space & Block Devices (Read-Only)
  log_section "STORAGE & DISK SPACE (READ-ONLY)"
  df -h / "${TOOLKIT_ROOT}"
  check_disk_space "${TOOLKIT_ROOT}" "${MIN_DISK_SPACE_GB}" || true

  # 6. Local IPSW / macOS Package Scan (Read-Only)
  log_section "LOCAL IPSW DISCOVERY (${TOOLKIT_ROOT}/downloads)"
  local ipsw_found=0
  while IFS= read -r f; do
    ipsw_found=1
    local fsize
    fsize="$(stat -c%s "${f}" 2>/dev/null || echo 0)"
    log_info "Found IPSW: ${f} ($(format_bytes "${fsize}"))"
  done < <(find "${TOOLKIT_ROOT}/downloads" -maxdepth 2 -type f -iname "*.ipsw" 2>/dev/null || true)

  if (( ipsw_found == 0 )); then
    log_info "No .ipsw files found in ${TOOLKIT_ROOT}/downloads."
  fi

  log_ok "System diagnostics completed (read-only). Log: ${TOOLKIT_LOG_FILE}"
}

main "$@"
