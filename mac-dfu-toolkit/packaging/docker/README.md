# Linux Open-Source DFU Diagnostic Container (`packaging/docker`)

This directory provides a clean, open-source **Fedora Rawhide** container (`Dockerfile` + `run-dfu-container.sh`) containing the upstream `libimobiledevice` stack (`libirecovery`, `idevicerestore`, `usbmuxd`, `usbutils`).

## Important Scope & Safety Notes
- **NOT a macOS VM**: This is a standard open-source Linux container. Apple's macOS license restricts macOS / Finder to Apple hardware only.
- **Read-Only Default**: Running `./run-dfu-container.sh` performs read-only `lsusb` and `irecovery -q` inspection only — it never triggers automatic erasing or flashing, and does not support Activation Lock bypass (`https://al-support.apple.com/`).
- **Host Kernel Shared**: Containers share your Arch Linux host kernel (`7.3.6-arch1-1`) and USB hardware (`xhci_hcd`). If a USB cable or port fails to enumerate on the host, it will also fail inside Docker/Podman.
- **Native Arch Linux Is Already Ready**: Your host already has native `irecovery`, `idevicerestore`, `usbmuxd`, `70-dfu-studio-apple-usb.rules`, and `mac-dfu-toolkit` installed without container overhead.

## Usage
```bash
# Dry-run check (no Docker/Podman required)
./packaging/docker/run-dfu-container.sh --dry-run

# Install Docker or Podman on Arch Linux (free >= 5 GiB first)
sudo pacman -S --needed podman

# Build & run read-only diagnostic check inside the container
./packaging/docker/run-dfu-container.sh

# Open an interactive shell inside the container (workspace mounted read-only)
./packaging/docker/run-dfu-container.sh --shell
```
