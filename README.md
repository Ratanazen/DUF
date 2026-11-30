# DUF

Arch Linux macOS Upgrade, USB/DFU Diagnostics, and Recovery Toolkits.

## Projects in This Repository

- **[`arch-apple-silicon-dfu-v2/`](arch-apple-silicon-dfu-v2/README.md)** — **Arch Linux Apple Silicon DFU Toolkit v3.0 (`rios-dfu`)** (Python 3.11+ + zero-bloat Rust `rios-usb-probe`, 13-subcommand CLI + 13-page PySide6/GTK4 GUI, interactive Mac mini M1 DFU Entry Assistant, macOS Sequoia 15 IPSW Manager, Activation Lock log analyzer, 10-point diagnostic & safe repair assistant, least-privilege `70-rios-dfu-apple-usb.rules`, 41 automated tests: 40 passed, 1 hardware-gated skipped)
- **[`mac-dfu-toolkit/`](mac-dfu-toolkit/README.md)** — **Apple Silicon DFU Studio v2.2.0** (Native Rust + GTK4 + Libadwaita desktop GUI for Arch Linux `x86_64`, Apple Configurator–style multi-device workspace, 4-state USB/R-W/DFU/Restore diagnostics, live DFU watch, IPSW Manager, Mac Display HDMI capture viewer, USB Installer & PKG inspector, interactive Task Manager (`+ Add Task`), least-privilege `70-dfu-studio-apple-usb.rules`, 32 integration tests)
- **[`arch-macos-toolkit/`](arch-macos-toolkit/README.md)** — **Arch macOS Upgrade & Recovery Toolkit v2.0.0** (Modular Python 3 CLI, dynamic official Apple Support research, Dynamic IPSW Manager, SHA-256 validation, 24 unit tests)
- **[`arch-dfu-toolkit/`](arch-dfu-toolkit/README.md)** — **Arch Linux DFU Restore Toolkit v1.0** (Bash diagnostic toolkit + optional read-only localhost Web UI, 22 tests)
- **[`arch-macos-gui/`](arch-macos-gui/README.md)** — Lightweight Rust `eframe`/`egui` read-only system inspector (4 tests)

> **Security & Activation Lock Policy**: All tools are read-only by default, refuse root GUI execution, and do **not** support Activation Lock or MDM bypass. Official Apple Recovery documentation: https://support.apple.com/en-us/108900
