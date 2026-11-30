# Known Limitations — DFU Studio v2.2.0 (Arch Linux x86_64)

1. **No Official Apple Silicon Linux Restore Workflow**:
   - Apple officially supports Apple Silicon DFU Revive/Restore only via **Finder (macOS Sonoma 14+)** or **Apple Configurator 2** on a second Mac (`https://support.apple.com/en-us/108900`).
   - Linux `idevicerestore` support for Apple Silicon Macs (`Macmini9,1`) is upstream-dependent and marked **EXPERIMENTAL / BLOCKED** for automatic execution in this GUI.
2. **USB Mode & Permissions**:
   - A connected Mac mini M1 booted into macOS/recoveryOS enumerates as `05ac:1901` (CDC-NCM), **not** DFU Mode (`05ac:1227`).
   - `/dev/bus/usb/BBB/DDD` is typically owned by `usbmux:root` (`0664`), meaning standard users have read-only sysfs visibility unless a udev rule grants R/W permissions.
3. **macOS `.pkg` vs `.ipsw` & Bootable USB**:
   - `.pkg` (`InstallAssistant.pkg`) and `.ipsw` (DFU firmware restore image) are distinct formats and not interchangeable.
   - Arch Linux cannot run Apple's `createinstallmedia` / APFS bootable blessing natively; use a compatible Mac host.
4. **Activation Lock**:
   - Neither macOS upgrades nor DFU Revive/Restore remove server-side Find My Activation Lock (`https://al-support.apple.com/`).
5. **UI Fidelity**:
   - **DFU Studio** is inspired by Apple Configurator's layout (device grid/list, action toolbar, live inspector) using original non-proprietary GTK4/Libadwaita assets; it does not claim pixel-identical Apple proprietary artwork.
