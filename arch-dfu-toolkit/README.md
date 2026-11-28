# Arch Linux DFU Restore Toolkit v1.0

A production-quality, read-only-by-default diagnostic, IPSW validation, upstream dependency build, and DFU restore readiness toolkit for **Arch Linux x86_64**, targeting the **Apple Silicon Mac mini M1 (2020)** (`Macmini9,1`, board `j274ap`, CPID `0x8103`).

> **Activation Lock Policy**
> **DFU Restore reinstalls firmware and macOS. It does not remove server-side Find My Activation Lock.**
> This toolkit does **not** support Activation Lock bypass, MDM bypass, Apple Account removal, or Setup Assistant modification.

---

## Verified vs. Experimental Features

| Category | Status | Details |
|---|---|---|
| Arch Linux host & toolchain diagnostics | **Verified** | Read-only inspection of OS, kernel, compilers, disk space, USB, and block devices |
| Isolated upstream `libimobiledevice` stack build | **Verified** | Clones official GitHub repos, records commit hashes, builds into `builds/prefix` without `sudo` |
| USB & DFU device identification (`irecovery -q`) | **Verified** | Distinguishes DFU (`05ac:1227`) vs. Recovery (`05ac:1281`) and verifies exact `PRODUCT` (`Macmini9,1`) |
| IPSW ZIP & `BuildManifest.plist` validation | **Verified** | Verifies size, ZIP CRC integrity, `ProductVersion`, `ProductBuildVersion`, `SupportedProductTypes`, and `j274ap` |
| 6-Gate Mode C Restore Readiness & Confirmation | **Verified** | Disabled by default; requires exact model, verified stack, valid IPSW, backup confirmation, and typing `ERASE AND RESTORE MAC` |
| End-to-end Apple Silicon macOS DFU Restore on Linux | **Experimental / Upstream-Dependent** | Upstream `libirecovery` includes `Macmini9,1`, and `idevicerestore` can flash Apple Silicon Macs, but newer macOS IPSW releases may stall or loop to DFU depending on Apple TSS/restore protocol changes |
| macOS Sequoia Bootable USB Installer on Arch Linux | **Not Supported on Linux** | Requires Apple's `createinstallmedia` (`hdiutil`/`asr`/APFS bootable blessing) on a macOS host (e.g., MacBook Pro 2019 Intel) |

---

## Requirements

- **OS**: Arch Linux (`x86_64`)
- **Shell & Runtime**: Bash 5+, Python 3
- **Build Tools**: `base-devel`, `git`, `cmake`, `meson`, `ninja`, `pkgconf`, `autoconf`, `automake`, `libtool`
- **Libraries & Utilities**: `libusb`, `openssl`, `curl`, `libzip`, `readline`, `usbutils`, `unzip`, `libarchive`
- **Disk Space**: At least **20 GiB** free for macOS Universal IPSW storage and source builds
- **Hardware Cable**: Verified data-capable USB-C cable (charge-only cables will fail DFU enumeration)

---

## Architecture

```text
arch-dfu-toolkit/
├── toolkit.sh                   # Interactive terminal menu & CLI launcher
├── config/
│   └── settings.conf            # Target hardware, upstream repos, safe defaults
├── scripts/
│   ├── detect_system.sh         # Read-only OS, toolchain, storage, IPSW discovery
│   ├── install_dependencies.sh  # User-approved Arch pacman installer (sudo only for pacman)
│   ├── build_stack.sh           # Non-root isolated upstream libimobiledevice builder
│   ├── detect_usb.sh            # Read-only lsusb / lsusb -t / lsblk inspection
│   ├── detect_dfu.sh            # Read-only DFU detection & irecovery -q verification
│   ├── validate_ipsw.sh         # Read-only IPSW ZIP & BuildManifest.plist validator
│   ├── compatibility_check.sh   # Generates reports/compatibility_report.md
│   └── generate_report.sh       # Generates timestamped full diagnostic reports
├── lib/
│   ├── logger.sh                # Timestamped logging & structured error codes
│   ├── functions.sh             # Shared read-only checks & official Apple fallback
│   └── safety.sh                # 6-gate Mode C restore safety enforcement
├── logs/                        # Execution logs
├── reports/                     # Compatibility, dependency, and diagnostic reports
├── downloads/                   # Place official Apple UniversalMac_*.ipsw files here
├── builds/                      # Isolated source clones (builds/src) & prefix (builds/prefix)
├── tests/
│   └── test_detection.sh        # Hardware-free automated verification test suite
└── README.md
```

---

## Installation & Quick Start

```bash
cd arch-dfu-toolkit
chmod +x toolkit.sh scripts/*.sh tests/*.sh

# Launch interactive menu (safe read-only diagnostic mode by default)
./toolkit.sh

# Or run dry-run mode
./toolkit.sh --dry-run

# Run automated hardware-free tests
./tests/test_detection.sh
```

---

## Build Instructions (Upstream Stack)

1. Check and install missing Arch packages (prompts for approval; uses `sudo` **only** for `pacman`):
   ```bash
   ./scripts/install_dependencies.sh --check
   ./scripts/install_dependencies.sh
   ```
2. Build verified upstream repositories (`libplist`, `libimobiledevice-glue`, `libtatsu`, `libusbmuxd`, `libimobiledevice`, `libirecovery`, `idevicerestore`) as a **non-root user** into `builds/prefix`:
   ```bash
   ./scripts/build_stack.sh --dry-run
   ./scripts/build_stack.sh
   ```
3. Verify the installed stack and `Macmini9,1` table entry:
   ```bash
   ./scripts/build_stack.sh --check
   ```

---

## USB & DFU Detection

```bash
./scripts/detect_usb.sh
./scripts/detect_dfu.sh
```

- **Important**: USB ID `05ac:1227` (*Apple Mobile Device (DFU Mode)*) is shared across iPhones, iPads, and Apple Silicon Macs. The toolkit never assumes an Apple DFU device is a Mac mini M1 until `irecovery -q` confirms `PRODUCT: Macmini9,1` and `CPID: 0x8103`.
- **Mac mini M1 (2020) DFU Port**: Always connect the USB-C cable to the **leftmost Thunderbolt/USB-C port** (closest to the Ethernet port on the rear).

---

## IPSW Validation

```bash
./scripts/validate_ipsw.sh downloads/UniversalMac_15.x_xxxx_Restore.ipsw
```

Checks performed (strictly read-only):
- File existence and minimum size sanity check (detects truncated/incomplete downloads)
- Full ZIP CRC integrity check (`zipfile.testzip()`)
- Parses `BuildManifest.plist` to verify `ProductVersion`, `ProductBuildVersion`, `SupportedProductTypes` (`Macmini9,1`), and `DeviceClass` (`j274ap`)
- Never accepts an IPSW based solely on its filename

---

## Operating Modes & Safety Gates

- **Mode A (Diagnostic — Default)**: Strictly read-only inspection.
- **Mode B (Preparation)**: Build dependencies, validate IPSW, generate readiness reports.
- **Mode C (Restore — Disabled by Default)**: Requires manually setting `ENABLE_RESTORE_MODE="true"` in `config/settings.conf` AND passing all 6 runtime gates:
  1. Exact Mac model (`Macmini9,1`) verified via `irecovery -q`
  2. Upstream `libirecovery` verified to include `Macmini9,1`
  3. IPSW integrity and `Macmini9,1` compatibility verified
  4. Host dependencies (`idevicerestore`, `irecovery`, `plistutil`) verified
  5. Explicit user confirmation that data is backed up
  6. Exact confirmation phrase typed: `ERASE AND RESTORE MAC`

---

## Known Limitations & Troubleshooting

- **Permission denied on DFU USB device (`ERR_PERM_002`)**: Add a udev rule for `ATTRS{idVendor}=="05ac", ATTRS{idProduct}=="1227"` with `MODE="0660", GROUP="wheel"` and reload udev, rather than running the entire build as root.
- **Restore loops back to DFU**: Some newer macOS IPSW builds experience handshake or `restoreKernelCache` loops with `idevicerestore` on Linux. If this occurs, switch to the official Apple Configurator / Finder workflow on your support Mac.
- **macOS Sequoia Bootable USB Installer**: Linux lacks Apple's `createinstallmedia`, `hdiutil`, and APFS bootable volume blessing. To create a legitimate macOS Sequoia USB installer, run `InstallAssistant.pkg` on your **MacBook Pro 2019 Intel** to produce `/Applications/Install macOS Sequoia.app`, then run:
  ```bash
  sudo /Applications/Install\ macOS\ Sequoia.app/Contents/Resources/createinstallmedia \
    --volume /Volumes/<YOUR_USB_VOLUME>
  ```

---

## Official Apple Recovery Procedure (Mac Host)

When using a second Mac (e.g., MacBook Pro 2019 Intel running macOS Sonoma/Sequoia):

1. Connect a data-capable USB-C cable to the **leftmost Thunderbolt/USB-C port** (nearest Ethernet) on the Mac mini M1.
2. Put the Mac mini M1 into DFU mode:
   - Disconnect power for 10 seconds.
   - Hold the power button while reconnecting power.
   - Continue holding for ~3 seconds until the status light flashes/glows amber, then release.
3. Open **Finder** (macOS Sonoma 14+) or **Apple Configurator 2** on the host Mac.
4. Select the Mac in DFU mode and choose **Revive Mac** first (preserves user data and repairs firmware/recoveryOS).
5. Only choose **Restore Mac** if Revive fails and all important data is backed up.

### Legitimate Activation Lock Recovery
If Recovery Assistant reports **Activation Lock**:
- Have the previous owner remove the Mac from **Find My** (`icloud.com/find`).
- Have the previous owner sign in with their Apple Account on the Mac.
- Contact **Apple Support** with original proof of purchase.
