# Apple Silicon DFU Studio v2.2.0 (`mac-dfu-toolkit`, GTK4 + Libadwaita, Rust)

Native Linux desktop application for **Arch Linux x86_64** that diagnoses Apple USB/DFU connections (4-state USB/R-W/DFU/Restore verification), browses macOS IPSW metadata (`Macmini9,1`), validates local `.ipsw`/`.pkg`/`.dmg` files (SHA-256 + ZIP/`BuildManifest.plist`), displays Mac HDMI output via USB UVC capture cards (`/dev/video*`), and guides users through Apple's official Mac mini M1 Finder recovery workflow.

> **Activation Lock Policy**
> Activation Lock is an ownership-protection mechanism. This application does **not** bypass Activation Lock, create unauthorized admin accounts, or modify `.AppleSetupDone` / Setup Assistant. Official Apple Support: https://al-support.apple.com/

## Arch Linux Dependencies

```bash
sudo pacman -S --needed rust gtk4 libadwaita pkgconf usbutils libarchive
```

Check all CLI binaries and `pkg-config` libraries:

```bash
./scripts/check-deps.sh
```

## Development, Test & Release Build

```bash
cd "mac-dfu-toolkit"

# Format, lint, test, and build release binary
./scripts/test.sh
./scripts/build.sh

# Launch GUI (run as standard user, never as root)
./target/release/mac-dfu-toolkit

# Or run CLI USB/DFU probe
./target/release/mac-dfu-toolkit --probe-usb
```

## Install / Uninstall (Zero-Root Local Install Recommended)

```bash
# Build release binary and install to ~/.local/bin + SVG assets + desktop launcher
./scripts/install-local.sh

# Optional: Install least-privilege priority-70 TAG+="uaccess" Apple USB udev rule
./scripts/install-udev-rule.sh --dry-run
sudo ./scripts/install-udev-rule.sh

# Optional: Roll back udev rule
sudo ./scripts/rollback-udev-rule.sh

# Uninstall local app files
rm -f ~/.local/bin/mac-dfu-toolkit ~/.local/share/applications/dfu-studio.desktop
rm -rf ~/.config/mac-dfu-toolkit ~/.local/share/mac-dfu-toolkit ~/.local/state/mac-dfu-toolkit
```

Optional packaging:
- Native Linux tarball (`dist/apple-silicon-dfu-studio-2.2.0-linux-x86_64.tar.gz`): `./scripts/package-linux.sh`
- Arch Linux [`PKGBUILD`](PKGBUILD): `BUILDDIR=/tmp/dfu-studio-pkg makepkg -si`

## Documentation

- [Installation Guide](docs/INSTALLATION.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Safety & Security](docs/SAFETY.md)
- [DFU & USB Permission Fix Report](docs/DFU_FIX_REPORT.md)
- [Known Limitations](docs/KNOWN_LIMITATIONS.md)
- [Official Restore Guide](docs/RESTORE_GUIDE.md)
- [Testing Guide](docs/TESTING.md)
- [Test Report](docs/TEST_REPORT.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [Implementation Plan](docs/IMPLEMENTATION_PLAN.md)

## Troubleshooting & Screenshots

- **Refused to run as root**: Launch as your regular Linux user; the GUI blocks running as `root` by design.
- **No Apple USB devices detected**: Use a verified USB-C data cable in the leftmost Thunderbolt/USB-C port (closest to Ethernet) on Mac mini M1.
- **USB permission denied (`EACCES`)**: Run `sudo ./scripts/install-udev-rule.sh` (grants active seat `uaccess` ACL without `0666` or stopping `usbmuxd`).
- **Screenshots**: Run `./target/release/mac-dfu-toolkit` and capture with `grim`/`slurp` (Wayland) or `gnome-screenshot` / `spectacle`.
