#!/usr/bin/env bash
# ==============================================================================
# Apple Silicon DFU Studio - Dependency Checker (Read-Only)
# ==============================================================================
set -euo pipefail

echo "=== Apple Silicon DFU Studio — Dependency Check ==="
for cmd in rustc cargo pkg-config lsusb bsdtar journalctl irecovery idevicerestore; do
  if path="$(command -v "$cmd" 2>/dev/null)"; then
    printf "  %-16s [PASS]    %s\n" "$cmd" "$path"
  else
    printf "  %-16s [MISSING]\n" "$cmd"
  fi
done

echo ""
echo "=== pkg-config Libraries ==="
export PKG_CONFIG_PATH="/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
for lib in gtk4 libadwaita-1 libusb-1.0 libplist-2.0 libusbmuxd-2.0 libimobiledevice-1.0 libirecovery-1.0; do
  if ver="$(pkg-config --modversion "$lib" 2>/dev/null)"; then
    printf "  %-22s [PASS]    v%s\n" "$lib" "$ver"
  else
    printf "  %-22s [MISSING]\n" "$lib"
  fi
done
