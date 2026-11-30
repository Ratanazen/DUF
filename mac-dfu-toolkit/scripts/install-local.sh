#!/usr/bin/env bash
# ==============================================================================
# DFU Studio v2.2.0 — Clean Zero-Root Build & Local User Installer (Arch Linux)
# ==============================================================================
# Rebuilds target/release/mac-dfu-toolkit and updates:
#   ~/.local/bin/mac-dfu-toolkit
#   ~/.local/share/mac-dfu-toolkit/*.svg
#   ~/.local/share/applications/dfu-studio.desktop
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
DATA_DIR="${HOME}/.local/share/mac-dfu-toolkit"
APP_DIR="${HOME}/.local/share/applications"

cd "${ROOT}"
echo "=== [1/4] Building DFU Studio release binary ==="
cargo build --release

echo "=== [2/4] Installing binary to ${BIN_DIR}/mac-dfu-toolkit ==="
mkdir -p "${BIN_DIR}" "${DATA_DIR}" "${APP_DIR}"
install -m755 "${ROOT}/target/release/mac-dfu-toolkit" "${BIN_DIR}/mac-dfu-toolkit"

echo "=== [3/4] Installing SVG assets & GNOME desktop launcher ==="
install -m644 "${ROOT}/assets/"*.svg "${DATA_DIR}/"
cat > "${APP_DIR}/dfu-studio.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=DFU Studio
GenericName=Apple USB & DFU Diagnostics
Comment=Read-only Apple Silicon USB & DFU diagnostics, IPSW validation, and official recovery guide
Exec=${BIN_DIR}/mac-dfu-toolkit
Icon=${DATA_DIR}/mac-mini-hero.svg
Terminal=false
Categories=Utility;System;
Keywords=DFU;Apple;USB;Mac;IPSW;Diagnostics;
StartupNotify=true
EOF
chmod 644 "${APP_DIR}/dfu-studio.desktop"

echo "=== [4/4] Verifying installed binary (--probe-usb) ==="
ls -lh "${BIN_DIR}/mac-dfu-toolkit"
"${BIN_DIR}/mac-dfu-toolkit" --probe-usb
echo ""
echo "[PASS] DFU Studio v2.2.0 installed cleanly. Run 'mac-dfu-toolkit' or open 'DFU Studio' from Applications."
