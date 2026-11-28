# Arch Linux DFU Restore Toolkit — Compatibility Report

- **Generated**: 2026-11-28T15:06:41+07:00
- **Toolkit Version**: 1.0.0
- **Host Kernel**: `Linux Reny 7.2.15-arch1-1 #1 SMP PREEMPT_DYNAMIC Tue, 03 Nov 2026 12:37:21 +0000 x86_64 GNU/Linux`
- **Target Device**: Apple Silicon Mac mini M1 (2020) (`Macmini9,1`, board `j274ap`, CPID `0x8103`)

## 1. Host & Tooling Matrix

| Check | Status | Details |
|---|---|---|
| Host OS | VERIFIED (Arch Linux x86_64) | Arch Linux x86_64 target |
| `idevicerestore` | INSTALLED | `idevicerestore 1.0.0-git-5815eed (libirecovery 1.4.0-git-4b50afb, libtatsu 1.1.1)` |
| `irecovery` | INSTALLED | `irecovery 1.4.0-git-4b50afb (readline)` |
| `plistutil` | INSTALLED | `plistutil 2.8.1` |
| `libirecovery` `Macmini9,1` Entry | VERIFIED IN LIBIRECOVERY (/usr/local/lib/libirecovery-1.0.so) | Verified via binary symbol/table inspection |
| Connected DFU Device | NOT CONNECTED | Read-only USB inspection |
| Free Disk Space | 55 GiB | Minimum recommended: 20 GiB |
| Local IPSW Files (`downloads/`) | 0 found | Must pass `validate_ipsw.sh` |
| Mode C (Restore) | `ENABLE_RESTORE_MODE=false` | Disabled by default for safety |

## 2. Verified vs. Experimental Capabilities

- **Verified on Arch Linux**:
  - Read-only host diagnostics, USB/DFU presence detection, `irecovery -q` hardware identification, IPSW ZIP & `BuildManifest.plist` validation, isolated upstream source builds.
  - Upstream `libirecovery` explicitly defines `Macmini9,1` (`j274ap`, *Mac mini (M1, 2020)*).
- **Experimental / Upstream-Dependent**:
  - End-to-end Apple Silicon macOS DFU restore via `idevicerestore` on Linux depends on Apple's TSS signing and restore protocol for the exact macOS IPSW version. Some newer macOS releases can stall or loop back to DFU after `restoreKernelCache`.
  - **macOS Sequoia Bootable USB Creation**: Arch Linux does NOT have Apple's `hdiutil`, `asr`, or `createinstallmedia`. Creating a legitimate macOS Sequoia bootable USB installer requires a Mac host (e.g., MacBook Pro 2019 Intel) running `createinstallmedia`.

## 3. Activation Lock Policy

> **DFU Restore reinstalls firmware and macOS. It does not remove server-side Find My Activation Lock.**

Legitimate recovery options:
1. Previous owner removes the Mac from Find My (iCloud.com / Find My app).
2. Previous owner authenticates with their Apple Account on the device.
3. Apple Support reviews original proof of purchase.

## 4. Recommended Official Fallback Workflow

If Linux DFU restore is unverified for your target macOS build or encounters errors, use a second Mac (such as a MacBook Pro 2019 Intel) with **Finder** (macOS Sonoma 14+) or **Apple Configurator 2**:
1. Connect via data-capable USB-C cable to the **leftmost Thunderbolt/USB-C port** (nearest Ethernet) on the Mac mini M1.
2. Enter DFU mode and attempt **Revive Mac** first (preserves data) before **Restore Mac**.
