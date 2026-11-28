# Arch macOS Upgrade & Recovery Toolkit v2.0

A modular, read-only-by-default **Arch Linux (`x86_64`)** diagnostic, dynamic Apple macOS compatibility research, installer validation, USB/DFU inspection, and recovery planning toolkit targeting **Mac mini M1 (2020)** (`Macmini9,1`).

> **Activation Lock & Security Policy**
> **macOS upgrades and DFU firmware restores do NOT guarantee removal of server-side Find My Activation Lock or Remote Management (MDM).**
> This toolkit does **not** bypass Activation Lock, MDM, Apple Account authentication, or device security.

---

## Verified vs. Experimental vs. Unsupported Features

| Capability | Status | Notes |
|---|---|---|
| Arch Linux host, toolchain, disk & USB diagnostics | `VERIFIED` | Strictly read-only inspection (`system_info.py`) |
| Dynamic macOS version research from official Apple Support | `VERIFIED` | Fetches `https://support.apple.com/en-us/100100` & `120282` with strict TLS verification; excludes betas |
| Cross-host macOS identification (`sw_vers` / manual entry) | `VERIFIED` | Never pretends Linux USB enumeration reveals installed macOS version |
| PKG / DMG / IPSW read-only inspection & SHA-256 verification | `VERIFIED` | Computes SHA-256, checks ZIP CRC & `BuildManifest.plist`, inspects PKG with `bsdtar -tf` without running scripts |
| USB enumeration & DFU hardware verification (`irecovery -q`) | `VERIFIED` | Distinguishes `05ac:1227` (DFU) vs `05ac:1281` (Recovery) and rejects mismatched models |
| Timestamped Markdown + JSON reports with secret redaction | `VERIFIED` | Redacts bearer tokens, API keys, passwords, private keys, and email addresses |
| Linux DFU restore via `idevicerestore` on `Macmini9,1` | `EXPERIMENTAL` | `libirecovery` includes `Macmini9,1`, but end-to-end macOS IPSW restore on Linux is upstream-dependent; **Restore mode is DISABLED by default** |
| Native Linux creation of macOS Sequoia bootable USB (`createinstallmedia`) | `UNSUPPORTED` | Requires a compatible Mac host running Apple's `createinstallmedia` |
| Activation Lock / MDM bypass | `UNSUPPORTED` | Strictly prohibited; legitimate recovery guidance only |

---

## Upgrading an Existing Mac vs. Preparing an Installer from Linux

- **Upgrading an Existing Mac**: Performed directly on the Mac mini M1 via **System Settings -> General -> Software Update** (or `softwareupdate --fetch-full-installer` in macOS Terminal). This is the safest, officially supported path and preserves user data.
- **Preparing from Arch Linux**: Arch Linux can **verify** downloaded `.pkg`, `.dmg`, and `.ipsw` files (integrity, SHA-256, `BuildManifest.plist`), **diagnose** USB/DFU hardware connections, and **research** official Apple compatibility — but it **cannot** natively execute Apple's `createinstallmedia`, `pkgutil --check-signature`, or APFS bootable volume blessing. To build a legitimate macOS USB installer, transfer verified files to a compatible Mac host (such as a MacBook Pro 2019 Intel).

---

## Requirements

- **Host OS**: Arch Linux (`x86_64`)
- **Python**: Python 3.11+ (uses stdlib only: `tomllib`, `hashlib`, `zipfile`, `plistlib`, `urllib.request`, `unittest`)
- **Host Utilities**: `bash`, `git`, `lsusb` (`usbutils`), `lsblk`, `bsdtar` (`libarchive`), `pkg-config`
- **Scoped DFU Stack (optional for DFU queries)**: `libusb`, `libplist`, `libusbmuxd`, `libimobiledevice`, `libirecovery`, `libtatsu`, `idevicerestore`

---

## Quick Start & CLI Commands

```bash
cd "/home/reny/DUF mac/arch-macos-toolkit"
chmod +x toolkit.sh

# Launch interactive 12-action terminal menu (READ-ONLY default)
./toolkit.sh

# Run specific actions non-interactively
./toolkit.sh --action 1 --non-interactive                          # System Diagnostics
./toolkit.sh --action 2 --non-interactive                          # Check Latest macOS Compatibility (live Apple Support)
./toolkit.sh --action 3 --current-macos 15.1 --non-interactive     # Identify Current macOS
./toolkit.sh --action 4 --current-macos 15.1 --non-interactive     # Upgrade Readiness
./toolkit.sh --action 5 --file /path/to/file.ipsw --non-interactive # Inspect PKG / DMG / IPSW
./toolkit.sh --action 6 --file /path/to/file.ipsw --sha256 <hash>  # Validate Installer + SHA-256
./toolkit.sh --action 7 --non-interactive                          # Detect USB Devices
./toolkit.sh --action 8 --non-interactive                          # Diagnose DFU
./toolkit.sh --action 9 --non-interactive                          # Check Dependencies
./toolkit.sh --action 10 --non-interactive                         # Generate Recovery Plan
./toolkit.sh --action 11 --non-interactive                         # Generate Full Diagnostic Report
./toolkit.sh --action 12 --non-interactive                         # View Redacted Logs
```

---

## System Architecture

```text
arch-macos-toolkit/
├── toolkit.sh                   # One-command launcher
├── pyproject.toml               # Zero-dependency Python 3 package metadata
├── config/settings.toml         # Target model, Apple source URLs, safety defaults
├── src/toolkit/
│   ├── cli.py                   # Interactive 12-action TUI + non-interactive CLI
│   ├── system_info.py           # Module A (System Diagnostics) + Module C (Current macOS ID)
│   ├── macos_versions.py        # Module B (Dynamic official Apple version research)
│   ├── compatibility.py         # Module D (Upgrade readiness & compatibility)
│   ├── installer_inspector.py   # Module E (PKG/DMG/IPSW read-only inspection & SHA-256)
│   ├── usb_detector.py          # Module F.1 (USB enumeration & Apple candidate detection)
│   ├── dfu_diagnostics.py       # Module F.2 (DFU diagnostics & libirecovery check)
│   ├── dependencies.py          # Module G (Scoped dependency inspector & dry-run plan)
│   ├── recovery_planner.py      # Module H (7 Recovery Workflows) + Module I (Activation Lock)
│   ├── safety.py                # Operating modes, raw disk guard, 6-gate confirmation
│   ├── logger.py                # Structured errors, status tags, secret redaction
│   └── reporting.py             # Module J (Timestamped Markdown & JSON reports)
├── tests/test_toolkit.py        # Hardware-free automated test suite (14 test categories)
├── logs/                        # Redacted execution logs
├── reports/                     # Timestamped diagnostic reports (.md and .json)
├── downloads/                   # Local installer / IPSW workspace
├── builds/                      # Isolated non-root build directories
├── README.md
└── SECURITY.md
```

---

## Recovery Workflows Summary

1. **Normal macOS Software Update** (lowest risk — on target Mac)
2. **Major macOS Upgrade** (low–medium risk — on target Mac)
3. **macOS Recovery Reinstall** (low risk — hold Power button on Mac mini M1)
4. **DFU Revive** (low risk — repairs firmware/recoveryOS without erasing data; preferred over Restore)
5. **DFU Restore** (high risk — erases all data; disabled by default on Linux; use Finder/Apple Configurator 2 on a host Mac)
6. **USB Installer Troubleshooting** (use Mac-host `createinstallmedia`)
7. **Activation Lock Recovery Guidance** (previous owner removes from Find My, authenticates, or Apple Support reviews proof of purchase)

---

## Running Tests

```bash
cd "/home/reny/DUF mac/arch-macos-toolkit"
PYTHONPATH=src python3 -m unittest discover -s tests -v
```

Tests run completely hardware-free with mocked external sources and synthetic archives; they never touch connected devices or disks.

---

## Security Precautions & Troubleshooting

See [SECURITY.md](SECURITY.md) for full safety guarantees, disk guards, and secret redaction rules.
- **DFU Permission Denied (`ERR_DFU_PERM_003`)**: Add a udev rule for `05ac:1227` rather than running builds as root.
- **Apple Source Unreachable (`ERR_NET_APPLE_001`)**: Verify internet connectivity and system CA certificates (`ca-certificates` on Arch). The toolkit never disables TLS verification and never fabricates offline versions.
