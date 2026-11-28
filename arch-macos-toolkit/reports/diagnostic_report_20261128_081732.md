# Arch macOS Upgrade & Recovery Toolkit — Diagnostic Report

- **Toolkit Version**: `2.0.0`
- **Generated (UTC)**: `2026-11-28T08:17:32+00:00`
- **Operating Mode**: `READ-ONLY (Diagnostic)`

## 1. Host System Information
- **Distribution**: Arch Linux (`Arch=True`)
- **Kernel / Arch**: `7.2.15-arch1-1` / `x86_64`
- **Python**: `3.14.10`
- **Disk Space (/home/reny/DUF mac/arch-macos-toolkit)**: `54.13 GiB` free / `380.61 GiB` total
- **Internet**: `True` (HTTPS reachable (200) at https://support.apple.com/en-us/100100)
- **Running as Root**: `False`

## 2. Target Device & Identification Confidence
- **Target Model**: `Macmini9,1` (Mac mini (M1, 2020))
- **Identification Method**: Manual User Entry (Cross-Host)
- **Confidence**: USER-REPORTED (Unverified over USB)
- **Current macOS**: `15.1`
- **Target macOS**: `macOS Golden Gate 27.2.1`

## 3. Official Apple Version Research
- **Status**: `VERIFIED`
- **Source URL**: https://support.apple.com/en-us/100100
- **Retrieved (UTC)**: `2026-11-28T08:17:27+00:00`
- **Latest Major Release**: `macOS Golden Gate 27.2.1`
- **Latest Maintenance Release**: `macOS Tahoe 26.7.3`
- **Compatibility Note**: Verified Mac mini (2020 / M1 / Macmini9,1) is listed on Apple's official compatibility page (https://support.apple.com/en-us/120282). Latest published major release is macOS Golden Gate 27.2.1 and latest maintenance release is macOS Tahoe 26.7.3. Actual offered build on the target Mac must still be confirmed via macOS Software Update.

## 4. Installer Integrity Results
- No installer file inspected in this run.

## 5. Dependency Status
- **Overall Status**: `VERIFIED`
- `plistutil` (binary): `OK` — plistutil 2.8.1
- `irecovery` (binary): `OK` — irecovery 1.4.0-git-4b50afb (readline)
- `idevicerestore` (binary): `OK` — idevicerestore 1.0.0-git-5815eed (libirecovery 1.4.0-git-4b50afb, libtatsu 1.1.1)
- `libusb` (library): `OK` — 1.0.30
- `libplist` (library): `OK` — 2.8.1
- `libimobiledevice-glue` (library): `OK` — 1.3.3
- `libtatsu` (library): `OK` — 1.1.1
- `libusbmuxd` (library): `OK` — 2.1.1
- `libimobiledevice` (library): `OK` — 1.4.0
- `libirecovery` (library): `OK` — 1.4.0-git-4b50afb

## 6. USB & DFU Diagnostics
- **Total USB Devices**: `9`
- **Apple USB Candidates (05ac)**: `0`
- **DFU Detected (05ac:1227)**: `False`
- **Exact Target Match (Macmini9,1)**: `False`
- **libirecovery Target Support**: `True` (`/usr/local/lib/libirecovery-1.0.so`)
- **Linux DFU Restore Capability**: `EXPERIMENTAL`

## 7. Upgrade Readiness & Recommended Next Steps
- **Readiness Status**: `VERIFIED`
- **Disk Space Note**: Target Mac free disk space is UNKNOWN from Arch Linux. Official macOS upgrade storage requirements vary by source version and target release (typically ~25–45 GB free on the Mac's APFS volume); verify directly in macOS System Settings -> General -> Storage.
- **Backup Status**: NOT CONFIRMED — Create a Time Machine or external backup before upgrading.
- 1. Back up all data on the Mac mini M1 (Time Machine or external drive).
- 2. Confirm current macOS version via `sw_vers` on the Mac.
- 3. Open System Settings -> General -> Software Update on the Mac mini M1.
- 4. Download and install the officially offered macOS update; expect multiple automatic restarts.
- 5. If offline installation is needed, create a bootable USB installer on a compatible Mac using `createinstallmedia`.

## 8. Limitations, Risks & Activation Lock Warning
> **WARNING: macOS upgrades and DFU firmware restores do NOT guarantee removal of server-side Find My Activation Lock or Remote Management (MDM).**

- Arch Linux cannot natively run Apple's `createinstallmedia` or `pkgutil --check-signature`.
- DFU Restore mode is disabled by default; prefer non-destructive Software Update, Recovery Reinstall, or Mac-host DFU Revive.
