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

## 4. Launch (Standard User Only — Never Run GUI as Root)

```bash
./target/release/mac-dfu-toolkit
```

## 5. Optional Linux Packaging

```bash
./scripts/package-linux.sh
# Or build a native Arch Linux package with PKGBUILD:
makepkg -si
```
