# Repository Audit Report — Phase 1 (Pre-v3.0 Baseline)

- **Audit Date**: 2026-11-28
- **Git Branch**: `feature/dfu-recovery-v3` (branched safely from `feature/apple-silicon-dfu-v2`; `main` untouched)
- **Host Environment**: Arch Linux `x86_64`, Kernel `7.3.6-arch1-1`, Python `3.14.10`, `rustc 1.99.1`, GNOME/Wayland
- **Storage Observation**: `/home` (`/dev/nvme0n1p4`) has **`1.3 GiB` free** (`360G / 381G` used). Avoid heavy Cargo rebuilds or pip wheels in `/home`.

---

## 1. Repository Inventory & Languages

| Directory | Languages | Role | Existing Test Status | Disposition for v3.0 |
|---|---|---|---|---|
| `arch-dfu-toolkit/` | Bash, Python | Legacy CLI DFU diagnostic scripts | `test_detection.sh`: **22/22 PASS** | Preserved untouched |
| `arch-macos-toolkit/` | Python | Legacy diagnostic/IPSW toolkit | `py_compile`: **PASS** | Preserved untouched |
| `arch-macos-gui/` | Rust | Legacy GUI prototype | Preserved | Preserved untouched |
| `mac-dfu-toolkit/` | Rust, GTK4/Adw | DFU Studio v2.2.0 native app | `cargo test --offline`: **PASS** (`9 + 4` binary/unit checks ok) | Preserved untouched |
| `arch-apple-silicon-dfu-v2/` | Python 3, Rust | `rios-dfu` v2.0.0 modular toolkit | `unittest`: **28/28 PASS** (`0.109s`) | **Upgraded in-place to v3.0.0** |

---

## 2. Dependency & Toolchain Audit

| Component | Status | Observed Version / Details |
|---|---|---|
| `python3` | PASS | `3.14.10` (`unittest`, `plistlib`, `zipfile`, `urllib`, `hashlib`, `gi 3.58.1`) |
| `rustc` | PASS | `1.99.1` (compiles stripped `bin/rios-usb-probe` in `376K`) |
| `libusb-1.0` | PASS | `1.0.30` (`pkg-config` verified) |
| `libirecovery-1.0` | PASS | `1.4.0-git-4b50afb` — **`Macmini9,1` symbol verified** in `/usr/local/lib/libirecovery-1.0.so` |
| `irecovery` | PASS | `/usr/local/bin/irecovery` |
| `idevicerestore` | PASS (EXPERIMENTAL) | `1.0.0-git-5815eed` (linked with `libtatsu 1.1.1`, `libirecovery 1.4.0-git-4b50afb`); supports `--ipsw-info` and `-n` |
| `usbmuxd` | PASS | `1.1.1` (currently `inactive` while no Apple USB device connected; socket-activated on plug-in) |
| `usbutils` (`lsusb`) | PASS | `020` |
| `PySide6` | **MISSING** | Not installed in Arch system Python (`sudo pacman -S pyside6`); GTK4/Libadwaita fallback active |
| `pytest` | **MISSING** | Not installed (`unittest` used; tests remain pytest-compatible) |

---

## 3. Code Quality, Gaps & Security Audit (v2.0 -> v3.0 Requirements)

### Security Findings
- **Zero prohibited bypass/exploit code found** across the repository (`grep` confirmed only explicit policy refusals).
- **Zero `0666`/`0777` udev rules** in `arch-apple-silicon-dfu-v2/packaging/udev/70-rios-dfu-apple-usb.rules`.
- **No broken Python imports** detected (`py_compile` passed on all modules).
- **Existing local firmware issue detected**: `/home/reny/Music/mac-bypass/ipsw/UniversalMac_15.6.1_24G90_Restore.ipsw` is an incomplete sparse `aria2` download (`1.86 GiB` allocated of `14.78 GiB`) caused by `/home` disk exhaustion.

### Functional Gaps to Close in v3.0 (Phases 2–13)
1. **USB Interface-Class Parsing**: `rust/rios_usb_probe.rs` and `usb_service.py` inspect VID/PID and `/dev/bus/usb` permissions, but do not yet extract sysfs USB interface classes (`bInterfaceClass:bInterfaceSubClass:bInterfaceProtocol`, e.g., `fe:01:02` DFU vs `02:0d` CDC-NCM) or expose `libusb-1.0` library load verification.
2. **Interactive DFU Entry Assistant**: Missing dedicated `dfu_assistant.py` module for Mac mini M1 port/cable/power-button/timing workflow and live transition diagnosis.
3. **Continuous `dfu-monitor` CLI & Reconnect Handling**: Missing `rios-dfu dfu-monitor` CLI subcommand and structured reconnect/disconnect transition tracker.
4. **macOS Sequoia 15 Filtering & CLI Firmware Download**: `firmware_manager.py` lacks major-version filtering (`--major 15` for macOS Sequoia 15), explicit signing-status gate blocking unsigned IPSWs from being treated as installable, and `rios-dfu firmware download` CLI subcommand.
   - *Live `api.ipsw.me` finding (2026-11-28)*: 80 `Macmini9,1` IPSWs listed; **13 macOS Sequoia 15.x builds** (`15.6.1` Build `24G90`, `15.66 GiB` latest Sequoia) reported `signed=True` in catalog metadata (live Apple TSS personalization via `libtatsu` still required at restore time).
5. **Dedicated Activation Lock Status Module**: Needs standalone `activation_lock.py` module capable of detecting activation/FMiP error signatures in diagnostic logs alongside official ownership guidance.
6. **Automatic Diagnostic & Repair Assistant**: Missing `diagnostics_repair.py` (10-point host/USB/udev/IPSW/network/backend detector + safe proposed fixes with affected files, confirmation gate, minimal user-safe apply, and post-fix verification) + `rios-dfu diagnose` CLI command.
7. **Test Runner & Hardware Compatibility Suite**: Missing `rios-dfu test` CLI command, dedicated integration tests (`test_integration_workflows.py`), and honest hardware compatibility test module (`test_hardware_compatibility.py`) strictly separating simulated vs live Mac mini M1 tests.
8. **13-Page Desktop GUI**: v2.0 has 9 pages; v3.0 requires all **13 pages** (`Dashboard`, `USB Device Manager`, `DFU Entry Assistant`, `DFU Monitor`, `Device Inspector`, `IPSW Version Manager`, `Firmware Verification`, `DFU Revive`, `DFU Restore`, `Diagnostics`, `Test Center`, `Logs`, `Settings`) across both PySide6 and GTK4 fallback.
9. **12 Documentation Files**: Missing `IPSW_GUIDE.md`, `REVIVE_GUIDE.md`, and `TEST_REPORT.md` (plus v3.0 updates to the other 9 docs).
