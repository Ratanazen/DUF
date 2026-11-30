# System Architecture — Arch Linux Apple Silicon DFU Toolkit v3.0

## 1. Design Principles

1. **Decoupled USB & Recovery Layers**: Native USB scanning (`rust/rios_usb_probe.rs` + `usb_service.py` + `libusb-1.0` runtime verification) runs completely independently of `idevicerestore` and `recovery_backend.py`.
2. **Read-Only Default & Non-Root Enforcement**: Every CLI diagnostic command and GUI startup is read-only; root (`UID 0`) execution is refused.
3. **Zero Fabricated Hardware State**: `CPID`, `ECID`, `BDID`, `BoardConfig`, and `PRODUCT` (`Macmini9,1`) come strictly from live `irecovery -q` protocol output — never inferred from `bcdDevice` or a blank display.
4. **4 Strictly Separated Diagnostic States**: `USB Detected`, `USB Accessible`, `DFU Verified`, `Restore Supported`.

---

## 2. Module Map (v3.0)

| File | Layer | Responsibility |
|---|---|---|
| `rust/rios_usb_probe.rs` | Native Scanner | Zero-dep Rust sysfs + USB interface descriptor (`bInterfaceClass/SubClass/Protocol`) + `/dev/bus/usb` R/W probe (`384K` stripped) |
| `src/rios_dfu/models.py` | Domain Models | Typed dataclasses for USB devices, interface descriptors, DFU identity, firmware entries, diagnostics, repairs & test summaries |
| `src/rios_dfu/usb_service.py` | USB Engine | Runs `rios-usb-probe` with sysfs/`lsusb` fallbacks, verifies `libusb-1.0` via `ctypes`, tracks connect/disconnect/reconnect (`UsbConnectionTracker`) |
| `src/rios_dfu/dfu_monitor.py` | DFU Monitor | Timeout-protected `irecovery -q` parsing and 4-state `DfuMonitorSnapshot` |
| `src/rios_dfu/dfu_assistant.py` | DFU Entry Assistant | Interactive 6-step Mac mini M1 guide + live stage classifier (`WAITING_USB`, `BOOTED_MAC_DETECTED`, `RECOVERY_DETECTED`, `PERMISSION_BLOCKED`, `DFU_CANDIDATE`, `DFU_VERIFIED`) |
| `src/rios_dfu/firmware_manager.py` | IPSW Manager | Official `api.ipsw.me` lookup, macOS Sequoia 15 filtering, signing enforcement, trusted Apple CDN check, resumable `.part` download, disk check, `.aria2`/`.pkg` detection, `BuildManifest.plist` & SHA-256 |
| `src/rios_dfu/activation_lock.py` | Activation Lock | Ownership explanation, log signal analyzer (`FMiP`/`ActivationLock`/server errors) & official Apple links (zero bypasses) |
| `src/rios_dfu/recovery_backend.py` | Recovery Engine | Dependency checks (`libusb`, `libirecovery` `Macmini9,1` symbol, `libtatsu`, `idevicerestore`), non-erase Revive preflight, 7-step Safe Restore gate & read-only `idevicerestore --ipsw-info` |
| `src/rios_dfu/diagnostics_repair.py` | Auto-Diagnostic & Repair | 10-point host/USB/udev/IPSW/network/kernel/backend scanner + user-confirmed minimal user-local repairs with post-fix verification |
| `src/rios_dfu/test_runner.py` | Test Center | Programmatic runner separating Simulated Unit, Simulated Integration, and Live Hardware Compatibility tests |
| `src/rios_dfu/controller.py` | Controller | Unified façade shared by CLI, PySide6 GUI, and GTK4 fallback GUI |
| `src/rios_dfu/cli.py` | CLI | All 13 `rios-dfu` subcommands with `--json` output |
| `src/rios_dfu/gui/` | Desktop UI | Non-root `app.py`, 13-page PySide6 `pyside6_window.py`, 13-page GTK4/Adw `gtk4_fallback.py` |

---

## 3. 13-Page Desktop GUI Map

Both `pyside6_window.py` and `gtk4_fallback.py` expose the exact same 13 pages:
1. **Dashboard**
2. **USB Device Manager**
3. **DFU Entry Assistant**
4. **DFU Monitor**
5. **Device Inspector**
6. **IPSW Version Manager**
7. **Firmware Verification**
8. **DFU Revive**
9. **DFU Restore**
10. **Diagnostics**
11. **Test Center**
12. **Logs**
13. **Settings**
