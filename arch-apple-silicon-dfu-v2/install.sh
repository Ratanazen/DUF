#!/usr/bin/env bash
# Arch Linux Apple Silicon DFU Toolkit v3.0 (rios-dfu) — Safe Non-Root Installer
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$SCRIPT_DIR/bin"
LOCAL_BIN="${HOME}/.local/bin"
CONFIG_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/rios-dfu/settings.json"
RUST_SRC="$SCRIPT_DIR/rust/rios_usb_probe.rs"
RUST_BIN="$BIN_DIR/rios-usb-probe"
UDEV_SRC="$SCRIPT_DIR/packaging/udev/70-rios-dfu-apple-usb.rules"

if [[ "$(id -u)" -eq 0 ]]; then
  echo "[BLOCKED] Do not run install.sh as root (UID 0)." >&2
  echo "Run as your normal desktop user; system packages and udev rules are printed as manual sudo steps." >&2
  exit 1
fi

echo "=== Arch Linux Apple Silicon DFU Toolkit v3.0 (rios-dfu) Installer ==="
echo "Project root : $SCRIPT_DIR"

# 1. Detect Arch Linux
if [[ -f /etc/arch-release ]]; then
  echo "[PASS] Arch Linux detected (Kernel: $(uname -r), Arch: $(uname -m))"
else
  echo "[WARN] /etc/arch-release not found; proceeding in generic Linux compatibility mode."
fi

# 2. Check Python 3.11+
if ! command -v python3 >/dev/null 2>&1; then
  echo "[FAIL] python3 is required. Install with: sudo pacman -S python" >&2
  exit 1
fi

PY_VER="$(python3 -c 'import sys; print(f"{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}")')"
if ! python3 -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 11) else 1)'; then
  echo "[FAIL] Python 3.11+ required (found $PY_VER)." >&2
  exit 1
fi
echo "[PASS] Python $PY_VER"

# 3. Check USB & DFU dependencies (read-only audit, never auto-installs with sudo)
echo ""
echo "--- Checking USB & DFU Dependencies ---"
MISSING_PACMAN=()

check_cmd() {
  local name="$1"
  local pkg_hint="$2"
  if command -v "$name" >/dev/null 2>&1; then
    echo "[PASS] $name -> $(command -v "$name")"
  else
    echo "[WARN] $name not found (Arch package/source: $pkg_hint)"
    MISSING_PACMAN+=("$pkg_hint")
  fi
}

check_cmd lsusb usbutils
check_cmd usbmuxd usbmuxd
check_cmd irecovery "libirecovery (AUR / upstream source)"
check_cmd idevicerestore "idevicerestore (AUR / upstream source, EXPERIMENTAL for Apple Silicon)"

if PKG_CONFIG_PATH="/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:${PKG_CONFIG_PATH:-}" pkg-config --exists libusb-1.0 2>/dev/null; then
  echo "[PASS] libusb-1.0 -> $(PKG_CONFIG_PATH="/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:${PKG_CONFIG_PATH:-}" pkg-config --modversion libusb-1.0)"
else
  echo "[WARN] libusb-1.0 pkg-config metadata not found (Arch package: libusb)"
fi

# Check GUI toolkit availability
if python3 -c 'import PySide6' 2>/dev/null; then
  echo "[PASS] PySide6 (Qt6 primary GUI) available"
elif python3 -c 'import gi; gi.require_version("Gtk","4.0"); gi.require_version("Adw","1"); from gi.repository import Gtk, Adw' 2>/dev/null; then
  echo "[WARN] PySide6 not installed; GTK4 + Libadwaita fallback GUI is available."
  echo "       Optional Qt6 frontend: sudo pacman -S pyside6"
else
  echo "[WARN] Neither PySide6 nor GTK4/PyGObject detected. CLI works; for GUI run: sudo pacman -S pyside6"
fi

# 4. Compile zero-bloat native Rust USB scanner (no Cargo target/ directory!)
echo ""
echo "--- Building Native Rust USB Scanner ---"
mkdir -p "$BIN_DIR"
if command -v rustc >/dev/null 2>&1; then
  rustc -O -C strip=symbols "$RUST_SRC" -o "$RUST_BIN"
  chmod 0755 "$RUST_BIN"
  echo "[PASS] Compiled $RUST_BIN ($(du -h "$RUST_BIN" | cut -f1))"
else
  echo "[WARN] rustc not found; rios-dfu will use native Python sysfs/lsusb fallback."
fi

# 5. Install non-root CLI wrapper into ~/.local/bin (preserves existing user config!)
echo ""
echo "--- Installing User CLI Wrapper ---"
mkdir -p "$LOCAL_BIN"

cat > "$LOCAL_BIN/rios-dfu" <<EOF
#!/usr/bin/env bash
set -euo pipefail
export PYTHONPATH="$SCRIPT_DIR/src\${PYTHONPATH:+:\$PYTHONPATH}"
exec python3 -m rios_dfu.cli "\$@"
EOF
chmod 0755 "$LOCAL_BIN/rios-dfu"
echo "[PASS] Installed $LOCAL_BIN/rios-dfu"

if [[ -x "$RUST_BIN" ]]; then
  ln -sf "$RUST_BIN" "$LOCAL_BIN/rios-usb-probe"
  echo "[PASS] Linked $LOCAL_BIN/rios-usb-probe -> $RUST_BIN"
fi

# 6. Verify existing user configuration is preserved untouched
if [[ -f "$CONFIG_FILE" ]]; then
  echo "[PASS] Preserved existing user configuration: $CONFIG_FILE"
else
  echo "[INFO] No existing config at $CONFIG_FILE (defaults will apply on first launch)."
fi

# 7. Check least-privilege udev rules (informational only; never invokes sudo automatically)
echo ""
echo "--- Checking Least-Privilege Apple USB udev Rule ---"
if [[ -f /etc/udev/rules.d/70-rios-dfu-apple-usb.rules || -f /etc/udev/rules.d/70-dfu-studio-apple-usb.rules ]]; then
  echo "[PASS] Least-privilege priority-70 Apple USB uaccess rule detected in /etc/udev/rules.d/"
else
  echo "[INFO] Optional least-privilege udev rule not yet installed in /etc/udev/rules.d/."
  echo "       To grant active-seat R/W access without 0666 or stopping usbmuxd, run:"
  echo "         sudo install -m 0644 \"$UDEV_SRC\" /etc/udev/rules.d/70-rios-dfu-apple-usb.rules"
  echo "         sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=usb"
fi

# 8. PATH reminder
case ":${PATH}:" in
  *":${LOCAL_BIN}:"*) ;;
  *)
    echo ""
    echo "[NOTE] Add ~/.local/bin to your PATH to run 'rios-dfu' directly:"
    echo "       export PATH=\"\$HOME/.local/bin:\$PATH\""
    ;;
esac

echo ""
echo "Installation complete. Quick checks:"
echo "  rios-dfu status"
echo "  rios-dfu detect"
echo "  ./run.sh"
