# DFU Revive Guide — Mac mini (M1, 2020 — `Macmini9,1`)

> **CRITICAL RULE**: **DFU Revive** is designed to repair system firmware (iBoot) and recoveryOS while **preserving user data**. `rios-dfu` **never** substitutes a destructive Restore (`-e`) or custom exploit flag (`-c`) for Revive.

---

## 1. Honest Support Status on Arch Linux

| Path | Support Status | User Data | Notes |
|---|---|---|---|
| Built-in macOS Recovery (if Mac mini boots / `05ac:1901`) | **VERIFIED (Official Apple)** | Preserved (reinstall macOS) | No DFU or second computer required ([Apple Support 102655](https://support.apple.com/en-us/102655)) |
| Apple Finder on a host Mac running macOS 14+ (`Revive Mac`) | **VERIFIED (Official Apple)** | Preserved | Recommended official DFU Revive path ([Apple Support 108900](https://support.apple.com/en-us/108900)) |
| Linux-native `idevicerestore <verified.ipsw>` (no `-e`, no `-c`) | **EXPERIMENTAL** | Intended non-erase | Community open-source implementation; NOT verified on live Mac mini M1 hardware on this host |

---

## 2. Upstream Open-Source Research Summary (Phase 7)

- **`libirecovery` (`1.4.0-git-4b50afb`)**: Confirmed `Macmini9,1` (`j274ap`, `CPID 0x8103`) device table entry compiled into `/usr/local/lib/libirecovery-1.0.so`.
- **`idevicerestore` (`1.0.0-git-5815eed`, linked with `libtatsu 1.1.1`)**:
  - Without `-e` (`--erase`), `idevicerestore` runs an Update/Revive flow rather than an erase restore.
  - **NEVER** pass `-c` (`--custom`) — per `idevicerestore --help`, `-c` is strictly for custom firmware requiring a bootrom exploit and does NOT apply to Apple Silicon Macs.
  - Known upstream caveats: some macOS releases loop back to DFU after sending `restoreKernelCache` unless `libirecovery`, `libtatsu`, and `idevicerestore` match current Apple protocol changes.
  - **Version downgrade warning**: Reviving with macOS Sequoia 15 when the Mac mini already has newer macOS 26/27 firmware/SFR can fail firmware compatibility checks.

---

## 3. Running Non-Destructive Revive Preflight (`rios-dfu`)

```bash
# Non-destructive preflight verification
rios-dfu revive --check --ipsw /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw
```

`rios-dfu revive --check` verifies:
1. `libirecovery-1.0.so` contains `Macmini9,1`.
2. Apple USB device is detected and accessible read/write (`uaccess` verified).
3. `irecovery -q` confirms live `MODE: DFU` and `PRODUCT: Macmini9,1`.
4. Provided `.ipsw` passes ZIP, `BuildManifest.plist`, and compatibility verification.
5. Outputs transparent blockers and official Apple workflow recommendations — never auto-flashes and never substitutes `-e`.
