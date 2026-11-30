# Changelog — Arch Linux Apple Silicon DFU Toolkit (`rios-dfu`)

## v3.0.0 — 2026-11-28 (`feature/dfu-recovery-v3`)

### Major New Capabilities
- **USB Interface Descriptor & Reconnect Tracking**:
  - Upgraded `rust/rios_usb_probe.rs` (`384K` stripped) and `usb_service.py` to parse sysfs USB interface classes (`bInterfaceClass:bInterfaceSubClass:bInterfaceProtocol`, e.g., `fe:01:02` DFU vs `02:0d` CDC-NCM), verify live `libusb-1.0` runtime loading, and track disconnect -> reconnect events (`UsbConnectionTracker`).
- **Interactive Mac mini M1 DFU Entry Assistant (`src/rios_dfu/dfu_assistant.py`)**:
  - Added 6-step physical port (closest to Ethernet), cable, AC power + Power button timing guide with live USB state classification and explicit notice that software cannot remotely force DFU.
- **macOS Sequoia 15 IPSW Manager Upgrades (`src/rios_dfu/firmware_manager.py`)**:
  - Added major-version filtering (`--major 15` default for Sequoia 15), explicit signing status labeling (`Catalog-Signed (live Apple TSS still required)` vs `UNSIGNED (BLOCKED)`), unsigned download blocking, `rios-dfu firmware download` (with `--dry-run` disk/CDN check), and read-only `idevicerestore --ipsw-info` cross-check.
- **Dedicated Activation Lock Status Module (`src/rios_dfu/activation_lock.py`)**:
  - Added read-only Activation Lock / FMiP error signal detection in diagnostic logs (ignoring internal policy notices) and official Apple ownership recovery guidance.
- **10-Point Automatic Diagnostic & Safe Repair Assistant (`src/rios_dfu/diagnostics_repair.py`)**:
  - Detects missing dependencies, Python environment issues, Rust probe state, `EACCES` USB errors, missing/unsafe udev rules, low disk space / invalid IPSWs, network catalog reachability, kernel xHCI USB errors (`journalctl -k`), and experimental restore backend limits.
  - Enforces explicit confirmation for minimal user-local repairs and runs post-fix verification.
- **13-Page Apple Configurator-Inspired Desktop GUI**:
  - Upgraded both PySide6 (`pyside6_window.py`) and native GTK4/Libadwaita (`gtk4_fallback.py`) frontends to all 13 pages (`Dashboard`, `USB Device Manager`, `DFU Entry Assistant`, `DFU Monitor`, `Device Inspector`, `IPSW Version Manager`, `Firmware Verification`, `DFU Revive`, `DFU Restore`, `Diagnostics`, `Test Center`, `Logs`, `Settings`).
- **Expanded CLI (`rios-dfu`)**:
  - Added `dfu-monitor`, `firmware download`, `diagnose`, and `test` subcommands alongside `status`, `detect`, `inspect`, `firmware list`, `firmware verify`, `revive --check`, `restore --check`, `logs`, and `gui`.
- **Unit, Integration & Hardware Compatibility Tests + Documentation**:
  - Expanded test suite to **41 tests** (`35` unit, `2` integration, `4` live host/hardware tests with honest skip when Mac mini M1 is disconnected) and generated all 12 documentation files plus `AUDIT_REPORT.md`.

---

## v2.0.0 — 2026-11-28 (`feature/apple-silicon-dfu-v2`)
- Initial modular Python 3 + native Rust USB scanner architecture (`rios-dfu`), 4-state DFU monitor, IPSW manager, Revive/Restore preflight separation, 7-step confirmation gate, 9-page PySide6 + GTK4 GUI, least-privilege `70-rios-dfu-apple-usb.rules`, and initial 28 automated tests.
