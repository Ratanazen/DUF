# DUF

Arch Linux macOS Upgrade, USB/DFU Diagnostics, and Recovery Toolkits.

## Projects in This Repository

- **[`mac-dfu-toolkit/`](mac-dfu-toolkit/README.md)** — **Apple Silicon DFU Studio v2.0.0** (Native Rust + GTK4 + Libadwaita desktop GUI for Arch Linux `x86_64`, universal Apple USB inspector, IPSW Manager, USB Installer & PKG inspector, Task Manager, 12-stage recovery workflow, 23 integration tests)
- **[`arch-macos-toolkit/`](arch-macos-toolkit/README.md)** — **Arch macOS Upgrade & Recovery Toolkit v2.0.0** (Modular Python 3 CLI, dynamic official Apple Support research, Dynamic IPSW Manager, SHA-256 validation, 24 unit tests)
- **[`arch-dfu-toolkit/`](arch-dfu-toolkit/README.md)** — **Arch Linux DFU Restore Toolkit v1.0** (Bash diagnostic toolkit + optional read-only localhost Web UI, 22 tests)
- **[`arch-macos-gui/`](arch-macos-gui/README.md)** — Lightweight Rust `eframe`/`egui` read-only system inspector (4 tests)

> **Security & Activation Lock Policy**: All tools are read-only by default and do **not** support Activation Lock bypass. Official Apple Recovery documentation: https://support.apple.com/en-us/108900
