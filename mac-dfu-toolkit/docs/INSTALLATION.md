# Installation Guide — Apple Silicon DFU Studio (Arch Linux)

## 1. Install Arch Linux Packages

```bash
sudo pacman -S --needed rust gtk4 libadwaita pkgconf usbutils libarchive
```

## 2. Verify Dependencies

```bash
./scripts/check-deps.sh
```

## 3. Build & Test

```bash
./scripts/test.sh
./scripts/build.sh
```

## 4. Build & Install Locally (Recommended — No Root Required)

Installs `mac-dfu-toolkit` into `~/.local/bin/`, SVG assets into `~/.local/share/mac-dfu-toolkit/`, and the **DFU Studio** GNOME desktop entry into `~/.local/share/applications/`:

```bash
./scripts/install-local.sh
```

Then launch from terminal or GNOME Applications menu (never run GUI as root):

```bash
mac-dfu-toolkit
# Or check USB / DFU status in terminal:
mac-dfu-toolkit --probe-usb
```

## 5. Optional Linux Packaging

```bash
./scripts/package-linux.sh
# Or build a native Arch Linux package safely (isolated BUILDDIR avoids colliding with Rust's src/):
BUILDDIR=/tmp/dfu-studio-pkg makepkg -si
```
