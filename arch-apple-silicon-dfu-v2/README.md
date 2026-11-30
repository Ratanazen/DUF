# Arch Linux Apple Silicon DFU Toolkit v3.0 (`rios-dfu`)

A native **Arch Linux** diagnostic, USB/DFU monitoring, **Mac mini M1 (2020 — `Macmini9,1`)** DFU Entry Assistant, **macOS Sequoia 15** IPSW firmware manager, 10-point diagnostic/repair assistant, and safe recovery preflight toolkit.

No second Mac, no macOS VM, and no Docker container are required for core USB detection, DFU verification, IPSW management, or diagnostics.

---

## Capability Status Matrix (Honest Support Labels)

| Capability | Status | Details |
|---|---|---|
| Native USB & Interface Detection (`rios-usb-probe` + sysfs + `libusb-1.0` + `lsusb`) | **VERIFIED** | Independent of Restore tools; parses USB interface classes (e.g. DFU `fe:01:02`), tracks connect/disconnect/reconnect |
| Least-Privilege Apple USB Access (`70-rios-dfu-apple-usb.rules`, `TAG+="uaccess"`) | **VERIFIED** | Priority `< 73`; preserves `usbmuxd`; zero `0666` permissions |
| Interactive Mac mini M1 DFU Entry Assistant | **VERIFIED** | Exact port (closest to Ethernet), cable check, AC + Power timing, live USB diagnosis; never claims remote DFU forcing |
| Read-Only DFU / Recovery Identity (`irecovery -q` -> CPID, ECID, BDID, Product) | **VERIFIED** | Never fabricates unavailable fields or guesses model from `bcdDevice` |
| macOS Sequoia 15 IPSW Catalog, Resumable Download, Signing Check & SHA-256 | **VERIFIED** | Enforces Apple CDN URLs only, blocks unsigned firmware, detects `.aria2`/`.pkg`/corrupt ZIPs & low disk space |
| Activation Lock Status & Diagnostic Log Analyzer | **VERIFIED** | Detects activation/FMiP error signatures & links official Apple ownership recovery; zero bypass code |
| 10-Point Diagnostic & Safe Repair Assistant (`rios-dfu diagnose`) | **VERIFIED** | Proposes fixes with affected files; confirmation required; minimal user-local repairs only |
| 13-Page Desktop GUI (PySide6 primary + native GTK4/Libadwaita fallback) | **VERIFIED** | Dark/Light themes, live USB status, Test Center, non-root execution (GTK4 live-tested; PySide6 AST-verified) |
| Full CLI (`rios-dfu` 13 subcommands) | **VERIFIED** | Human-readable and `--json` output; all `--check` commands non-destructive |
| Linux-native Apple Silicon **DFU Revive** (`idevicerestore` without `-e`/`-c`) | **EXPERIMENTAL** | Preflight & non-erase guard verified; live flashing NOT verified on Mac mini M1 hardware |
| Linux-native Apple Silicon **DFU Restore** (`idevicerestore -e`) | **EXPERIMENTAL** | 7-step `ERASE MACMINI9,1` gate verified; **auto-execution disabled**; live flashing NOT verified |
| Full Apple Configurator / Finder Parity on Linux | **UNSUPPORTED** | Official Revive/Restore requires Finder on macOS 14+ ([Apple Support 108900](https://support.apple.com/en-us/108900)) |
| Activation Lock bypass, MDM bypass, unsigned/modified firmware, auto-erasure | **NOT IMPLEMENTED** | Strictly prohibited |

---

## Quick Start (Arch Linux)

```bash
cd "arch-apple-silicon-dfu-v2"
chmod +x install.sh uninstall.sh run.sh diagnostic.sh
./install.sh
```

### CLI Commands (`rios-dfu`)
```bash
rios-dfu status
rios-dfu detect --all
rios-dfu inspect
rios-dfu dfu-monitor --cycles 1
rios-dfu firmware list --model Macmini9,1 --major 15
rios-dfu firmware download --model Macmini9,1 --major 15 --dry-run
rios-dfu firmware verify /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw
rios-dfu revive --check
rios-dfu restore --check
rios-dfu diagnose
rios-dfu test --suite all
rios-dfu logs
rios-dfu gui     # or ./run.sh
```

---

## Documentation Index (12 Guides + Phase 1 Audit)

1. [README.md](README.md) — Overview & honest support matrix
2. [INSTALL.md](INSTALL.md) — Arch Linux installation, `pyside6`, and least-privilege udev rules
3. [ARCHITECTURE.md](ARCHITECTURE.md) — Layered system design & 13-page GUI map
4. [SUPPORTED_DEVICES.md](SUPPORTED_DEVICES.md) — Mac mini M1 (`Macmini9,1`) & USB interface/mode matrix
5. [DFU_GUIDE.md](DFU_GUIDE.md) — Physical DFU entry on Mac mini M1 & live verification
6. [IPSW_GUIDE.md](IPSW_GUIDE.md) — macOS Sequoia 15 catalog, signing status, resumable downloads & SHA-256
7. [REVIVE_GUIDE.md](REVIVE_GUIDE.md) — Non-destructive DFU Revive research, preflight & official Apple Finder path
8. [RESTORE_GUIDE.md](RESTORE_GUIDE.md) — Destructive DFU Restore warnings, 7-step safety gate & Activation Lock notice
9. [TROUBLESHOOTING.md](TROUBLESHOOTING.md) — `rios-dfu diagnose`, AMD xHCI enumeration, `EACCES`, `.aria2`, low disk space
10. [SECURITY.md](SECURITY.md) — Hard safety boundaries, least privilege, Activation Lock policy & 0600 logs
11. [TEST_REPORT.md](TEST_REPORT.md) — Real automated test results (Unit, Integration, Hardware Compatibility & GUI smoke)
12. [CHANGELOG.md](CHANGELOG.md) — Release history (v3.0.0 & v2.0.0)
- [AUDIT_REPORT.md](AUDIT_REPORT.md) — Phase 1 repository audit baseline
