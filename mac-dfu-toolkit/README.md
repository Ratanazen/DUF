# Mac DFU Toolkit (GTK4 + Libadwaita, Rust)

Native Linux desktop application for **Arch Linux x86_64** that diagnoses Apple USB/DFU connections, browses macOS IPSW metadata (`Macmini9,1`), validates local `.ipsw`/`.pkg`/`.dmg` files (SHA-256 + ZIP/`BuildManifest.plist`), and guides users through Apple's official Mac mini M1 Finder recovery workflow.

> **Activation Lock Policy**
> Activation Lock is an ownership-protection mechanism. This application does **not** bypass Activation Lock, create unauthorized admin accounts, or modify `.AppleSetupDone` / Setup Assistant. Official Apple Support: https://al-support.apple.com/

## Arch Linux Dependencies

```bash
sudo pacman -S --needed rust gtk4 libadwaita pkgconf usbutils libarchive
```

## Development & Release Build

```bash
cd "/home/reny/DUF mac/mac-dfu-toolkit"

# Format, lint, test, and build release binary
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release

# Launch GUI (run as standard user, never as root)
./target/release/mac-dfu-toolkit
```

## Install / Uninstall (Optional)

```bash
# Install release binary to ~/.local/bin
install -Dm755 target/release/mac-dfu-toolkit ~/.local/bin/mac-dfu-toolkit

# Uninstall
rm -f ~/.local/bin/mac-dfu-toolkit
rm -rf ~/.config/mac-dfu-toolkit ~/.local/share/mac-dfu-toolkit ~/.local/state/mac-dfu-toolkit
```

An optional Arch Linux [`PKGBUILD`](PKGBUILD) is included for local packaging (`makepkg -si`).

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Safety & Security](docs/SAFETY.md)
- [Official Restore Guide](docs/RESTORE_GUIDE.md)
- [Testing Guide](docs/TESTING.md)

## Troubleshooting & Screenshots

- **Refused to run as root**: Launch as your regular Linux user; the GUI blocks running as `root` by design.
- **No Apple USB devices detected**: Use a verified USB-C data cable in the leftmost Thunderbolt/USB-C port on Mac mini M1.
- **Screenshots**: Run `./target/release/mac-dfu-toolkit` and capture with `grim`/`slurp` (Wayland) or `gnome-screenshot` / `spectacle`.
