#!/usr/bin/env bash
# ==============================================================================
# Apple Silicon DFU Studio - Linux Native Package Builder
# ==============================================================================
# Produces a Linux x86_64 release tarball (NOT a macOS .pkg).
# For an Arch Linux pacman package, run `makepkg -si` with the included PKGBUILD.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT}/dist"
VERSION="2.2.0"
PKG_NAME="apple-silicon-dfu-studio-${VERSION}-linux-x86_64"

DRY_RUN="false"
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN="true"
fi

if [[ ! -x "${ROOT}/target/release/mac-dfu-toolkit" ]]; then
  echo "[BLOCKED] Release binary missing. Run scripts/build.sh first." >&2
  exit 1
fi

if [[ "${DRY_RUN}" == "true" ]]; then
  echo "[DRY-RUN] Would stage ${PKG_NAME}.tar.gz into ${DIST_DIR}/"
  exit 0
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "${STAGE}"' EXIT

mkdir -p "${STAGE}/${PKG_NAME}/bin" "${STAGE}/${PKG_NAME}/assets" "${STAGE}/${PKG_NAME}/docs" "${STAGE}/${PKG_NAME}/udev" "${STAGE}/${PKG_NAME}/scripts" "${DIST_DIR}"
cp "${ROOT}/target/release/mac-dfu-toolkit" "${STAGE}/${PKG_NAME}/bin/"
cp "${ROOT}/assets/"*.svg "${ROOT}/assets/dfu-studio.desktop" "${STAGE}/${PKG_NAME}/assets/"
cp "${ROOT}/packaging/udev/70-dfu-studio-apple-usb.rules" "${STAGE}/${PKG_NAME}/udev/"
cp "${ROOT}/scripts/install-udev-rule.sh" "${ROOT}/scripts/rollback-udev-rule.sh" "${STAGE}/${PKG_NAME}/scripts/"
cp "${ROOT}/README.md" "${ROOT}/LICENSE" "${STAGE}/${PKG_NAME}/"
cp "${ROOT}/docs/"*.md "${STAGE}/${PKG_NAME}/docs/"

tar -czf "${DIST_DIR}/${PKG_NAME}.tar.gz" -C "${STAGE}" "${PKG_NAME}"
sha256sum "${DIST_DIR}/${PKG_NAME}.tar.gz" > "${DIST_DIR}/${PKG_NAME}.tar.gz.sha256"
echo "[PASS] Created Linux package: ${DIST_DIR}/${PKG_NAME}.tar.gz"
cat "${DIST_DIR}/${PKG_NAME}.tar.gz.sha256"
