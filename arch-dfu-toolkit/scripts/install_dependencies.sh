#!/usr/bin/env bash
# ==============================================================================
# Arch Linux DFU Restore Toolkit v1.0 - Arch Dependency Installer
# ==============================================================================
# Installs required Arch Linux packages ONLY after explicit user confirmation.
# Never uses sudo for source compilation; sudo is restricted strictly to pacman.
set -euo pipefail

TOOLKIT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=../lib/safety.sh
source "${TOOLKIT_ROOT}/lib/safety.sh"

ensure_toolkit_dirs

usage() {
  cat <<'EOF'
Usage: install_dependencies.sh [--dry-run] [--check]

Options:
  --dry-run   Show what packages would be installed without running pacman.
  --check     Only check missing packages and exit (read-only).
  -h, --help  Show this help message.
EOF
}

CHECK_ONLY="false"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN="true"; shift ;;
    --check)   CHECK_ONLY="true"; shift ;;
    -h|--help) usage; exit 0 ;;
    *)
      report_error "ERR_ARG_001" "Unknown argument: $1" "install_dependencies.sh --help" "Pass valid flags only."
      exit 1
      ;;
  esac
done

main() {
  log_section "ARCH LINUX DEPENDENCY CHECK & INSTALLER"

  if ! is_arch_linux; then
    report_error \
      "ERR_DEP_010" \
      "pacman dependency installation is only supported on Arch Linux." \
      "cat /etc/os-release" \
      "Install equivalent build tools and libusb/openssl/libzip development packages using your distribution's package manager."
    exit 1
  fi

  if ! has_cmd pacman; then
    report_error \
      "ERR_DEP_011" \
      "pacman command not found." \
      "command -v pacman" \
      "Verify Arch Linux PATH and system integrity."
    exit 1
  fi

  local missing_pkgs=()
  local pkg
  for pkg in "${ARCH_REQUIRED_PACKAGES[@]}"; do
    if pacman -Qi "${pkg}" >/dev/null 2>&1 || pacman -Qg "${pkg}" >/dev/null 2>&1; then
      printf '  %-16s [INSTALLED]\n' "${pkg}"
    else
      printf '  %-16s [MISSING]\n' "${pkg}"
      missing_pkgs+=("${pkg}")
    fi
  done

  if (( ${#missing_pkgs[@]} == 0 )); then
    log_ok "All required Arch Linux packages are already installed."
    exit 0
  fi

  log_warn "Missing Arch packages (${#missing_pkgs[@]}): ${missing_pkgs[*]}"

  if [[ "${CHECK_ONLY}" == "true" ]]; then
    log_info "Check-only mode: exiting without installing."
    exit 2
  fi

  if ! check_internet; then
    report_error \
      "ERR_NET_001" \
      "Internet connectivity check failed." \
      "curl -fsSLI https://archlinux.org" \
      "Verify network connection before running pacman."
    exit 1
  fi

  check_disk_space "/" 5 || exit 1

  printf '\nPlanned command (requires sudo ONLY for pacman):\n'
  printf '  sudo pacman -S --needed %s\n\n' "${missing_pkgs[*]}"

  if [[ "${DRY_RUN}" == "true" ]]; then
    log_info "[DRY-RUN] Would run: sudo pacman -S --needed ${missing_pkgs[*]}"
    exit 0
  fi

  if ! confirm_action "Approve installing the missing Arch packages with pacman?"; then
    log_info "Package installation cancelled by user."
    exit 0
  fi

  if ! sudo pacman -S --needed "${missing_pkgs[@]}"; then
    report_error \
      "ERR_DEP_012" \
      "pacman failed to install one or more required packages." \
      "sudo pacman -Sy --needed ${missing_pkgs[*]}" \
      "Check pacman mirrors, keyring status, and network connectivity."
    exit 1
  fi

  log_ok "Required Arch Linux packages installed successfully."
}

main
