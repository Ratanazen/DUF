#!/usr/bin/env bash
# ==============================================================================
# DFU Studio — Build & Run Open-Source Linux DFU Diagnostic Container
# ==============================================================================
# Strictly read-only default (never runs destructive restore automatically).
# Supports Docker or Podman. Uses least-privilege USB device mapping when possible.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE_NAME="dfu-studio-linux-diag:fedora"

DRY_RUN="false"
SHELL_MODE="false"
for arg in "$@"; do
  case "${arg}" in
    --dry-run) DRY_RUN="true" ;;
    --shell) SHELL_MODE="true" ;;
    *)
      echo "Usage: $0 [--dry-run] [--shell]" >&2
      exit 2
      ;;
  esac
done

ENGINE=""
if command -v docker >/dev/null 2>&1; then
  ENGINE="docker"
elif command -v podman >/dev/null 2>&1; then
  ENGINE="podman"
fi

if [[ "${DRY_RUN}" == "true" ]]; then
  echo "[DRY-RUN] Detected container engine: ${ENGINE:-none (install docker or podman)}"
  echo "[DRY-RUN] Would build image '${IMAGE_NAME}' from ${SCRIPT_DIR}/Dockerfile"
  echo "[DRY-RUN] Would run read-only diagnostics mounting /dev/bus/usb (no auto-erase/flash)"
  exit 0
fi

if [[ -z "${ENGINE}" ]]; then
  echo "[BLOCKED] Neither 'docker' nor 'podman' is installed on this Arch Linux host." >&2
  echo "Install one first (after freeing disk space on /home):" >&2
  echo "  sudo pacman -S --needed docker && sudo systemctl enable --now docker" >&2
  echo "  # OR rootless podman:" >&2
  echo "  sudo pacman -S --needed podman" >&2
  echo "" >&2
  echo "NOTE: Native Arch Linux already has irecovery, idevicerestore, usbmuxd, and" >&2
  echo "      mac-dfu-toolkit installed directly — no container is required for diagnostics." >&2
  exit 1
fi

echo "=== [1/2] Building ${IMAGE_NAME} via ${ENGINE} ==="
"${ENGINE}" build -t "${IMAGE_NAME}" "${SCRIPT_DIR}"

echo "=== [2/2] Running ${IMAGE_NAME} (read-only diagnostics default) ==="
if [[ "${SHELL_MODE}" == "true" ]]; then
  exec "${ENGINE}" run --rm -it \
    --device=/dev/bus/usb:/dev/bus/usb \
    -v "${PWD}:/workspace:ro" \
    "${IMAGE_NAME}" /bin/bash
else
  exec "${ENGINE}" run --rm \
    --device=/dev/bus/usb:/dev/bus/usb \
    -v "${PWD}:/workspace:ro" \
    "${IMAGE_NAME}"
fi
