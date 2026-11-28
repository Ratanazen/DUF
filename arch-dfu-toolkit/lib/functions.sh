#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Shared Utility Functions
# ==============================================================================

if [[ -n "${_TOOLKIT_FUNCTIONS_LOADED:-}" ]]; then
  return 0
fi
readonly _TOOLKIT_FUNCTIONS_LOADED=1

TOOLKIT_ROOT="${TOOLKIT_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"

# shellcheck source=../config/settings.conf
source "${TOOLKIT_ROOT}/config/settings.conf"
# shellcheck source=./logger.sh
source "${TOOLKIT_ROOT}/lib/logger.sh"

# Ensure standard runtime directories exist
ensure_toolkit_dirs() {
  mkdir -p \
    "${TOOLKIT_ROOT}/logs" \
    "${TOOLKIT_ROOT}/reports" \
    "${TOOLKIT_ROOT}/downloads" \
    "${TOOLKIT_ROOT}/builds"
}

# Prepend local isolated build prefix to PATH / PKG_CONFIG_PATH / LD_LIBRARY_PATH
configure_build_env() {
  local local_prefix="${TOOLKIT_ROOT}/builds/prefix"
  export PATH="${local_prefix}/bin:/usr/local/bin:${PATH}"
  export PKG_CONFIG_PATH="${local_prefix}/lib/pkgconfig:${local_prefix}/lib64/pkgconfig:/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
  export LD_LIBRARY_PATH="${local_prefix}/lib:${local_prefix}/lib64:/usr/local/lib:${LD_LIBRARY_PATH:-}"
}

# Check if a command exists
has_cmd() {
  command -v "$1" >/dev/null 2>&1
}

# Check available disk space in GiB for a given path
get_avail_disk_gb() {
  local target_path="${1:-${TOOLKIT_ROOT}}"
  df -BG --output=avail "${target_path}" 2>/dev/null | tail -n 1 | tr -dc '0-9'
}

# Verify minimum disk space
check_disk_space() {
  local target_path="${1:-${TOOLKIT_ROOT}}"
  local required_gb="${2:-${MIN_DISK_SPACE_GB}}"
  local avail_gb
  avail_gb="$(get_avail_disk_gb "${target_path}")"

  if [[ -z "${avail_gb}" ]]; then
    report_error \
      "ERR_DISK_001" \
      "Unable to determine available disk space for ${target_path}." \
      "df -h \"${target_path}\"" \
      "Verify filesystem mount status and permissions on ${target_path}."
    return 1
  fi

  if (( avail_gb < required_gb )); then
    report_error \
      "ERR_DISK_002" \
      "Insufficient disk space on ${target_path}: ${avail_gb} GiB available, ${required_gb} GiB required." \
      "df -h \"${target_path}\"" \
      "Free at least $((required_gb - avail_gb)) GiB before downloading IPSW files or building source repositories."
    return 1
  fi

  log_ok "Disk space check passed: ${avail_gb} GiB available (>= ${required_gb} GiB required) at ${target_path}"
  return 0
}

# Check whether the host is Arch Linux
is_arch_linux() {
  local os_release="${1:-/etc/os-release}"
  if [[ ! -r "${os_release}" ]]; then
    return 1
  fi
  grep -Eq '^ID="?arch"?$' "${os_release}"
}

# Check internet connectivity safely (read-only HEAD request)
check_internet() {
  if has_cmd curl; then
    if curl -fsSLI --max-time 8 "https://github.com" >/dev/null 2>&1; then
      return 0
    fi
  elif has_cmd git; then
    if git ls-remote --exit-code "https://github.com/libimobiledevice/libplist.git" HEAD >/dev/null 2>&1; then
      return 0
    fi
  fi
  return 1
}

# Locate binary across isolated prefix, /usr/local/bin, and system PATH
find_stack_binary() {
  local bin_name="$1"
  configure_build_env
  command -v "${bin_name}" 2>/dev/null || true
}

# Check whether libirecovery explicitly includes target product type (e.g., Macmini9,1)
verify_libirecovery_target_support() {
  local target_product="${1:-${TARGET_PRODUCT_TYPE}}"
  local candidate_libs=()

  local local_prefix="${TOOLKIT_ROOT}/builds/prefix"
  for dir in "${local_prefix}/lib" "${local_prefix}/lib64" "/usr/local/lib" "/usr/lib"; do
    if [[ -d "${dir}" ]]; then
      while IFS= read -r libfile; do
        candidate_libs+=("${libfile}")
      done < <(find "${dir}" -maxdepth 1 -name 'libirecovery*.so*' 2>/dev/null || true)
    fi
  done

  if (( ${#candidate_libs[@]} == 0 )); then
    return 1
  fi

  local lib
  for lib in "${candidate_libs[@]}"; do
    if has_cmd strings && strings "${lib}" 2>/dev/null | grep -F "${target_product}" >/dev/null 2>&1; then
      printf '%s\n' "${lib}"
      return 0
    fi
  done
  return 1
}

# Human-readable byte formatter using Python 3
format_bytes() {
  local bytes="${1:-0}"
  python3 -c '
import sys
b = int(sys.argv[1])
for unit in ["B", "KiB", "MiB", "GiB", "TiB"]:
    if b < 1024 or unit == "TiB":
        print(f"{b:.2f} {unit}" if unit != "B" else f"{b} B")
        break
    b /= 1024.0
' "${bytes}"
}

# Print Activation Lock policy notice (Section 9)
print_activation_lock_notice() {
  printf '\n%b------------------------------------------------------------%b\n' "${CLR_YELLOW}" "${CLR_RESET}"
  printf '%b ACTIVATION LOCK POLICY%b\n' "${CLR_BOLD}${CLR_YELLOW}" "${CLR_RESET}"
  printf ' %s\n' "${ACTIVATION_LOCK_NOTICE}"
  printf ' Legitimate recovery options:\n'
  printf '  - Previous owner removes the Mac from Find My.\n'
  printf '  - Previous owner authenticates with their Apple Account.\n'
  printf '  - Apple Support reviews original proof of purchase.\n'
  printf '%b------------------------------------------------------------%b\n' "${CLR_YELLOW}" "${CLR_RESET}"
}

# Print official Apple Configurator / Finder workflow fallback
print_official_apple_workflow() {
  cat <<'EOF'

============================================================
 OFFICIAL APPLE-SUPPORTED RECOVERY WORKFLOW (RECOMMENDED)
============================================================
If Linux DFU restore is not verified or encounters protocol
issues on your macOS version, use a second Mac (such as a
MacBook Pro 2019 Intel running macOS Sonoma/Sequoia):

1. Connect the host Mac to the Mac mini M1 (2020) using a
   data-capable USB-C cable into the LEFTMOST Thunderbolt/USB-C
   port (nearest the Ethernet port on the rear of the Mac mini).
2. Put the Mac mini M1 into DFU mode:
   - Unplug the Mac mini power cord for 10 seconds.
   - Hold the power button while plugging the power cord back in.
   - Continue holding the power button for ~3 seconds after the
     amber status light appears, then release.
3. On the host Mac:
   - Open Finder (macOS Sonoma 14+) or Apple Configurator 2.
   - Select the Mac in DFU Mode.
   - Choose "Revive Mac" first (preserves user data, repairs firmware).
   - Only choose "Restore Mac" if Revive fails and data is backed up.

For a legitimate macOS Sequoia USB installer (Mac host only):
  sudo /Applications/Install\ macOS\ Sequoia.app/Contents/Resources/createinstallmedia \
    --volume /Volumes/<USB_VOLUME_NAME>

Note: DFU Restore reinstalls firmware and macOS. It does not
remove server-side Find My Activation Lock.
============================================================
EOF
}
