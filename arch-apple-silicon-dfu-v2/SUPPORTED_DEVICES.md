# Supported Devices & Compatibility Matrix

## Primary Target Hardware

| Field | Value |
|---|---|
| Marketing Name | **Mac mini (M1, 2020)** |
| Product Identifier | `Macmini9,1` |
| Board Configuration | `j274ap` |
| SoC / Chip | Apple M1 (`CPID: 0x8103`) |
| DFU Port | **Thunderbolt / USB 4 port closest to the Ethernet port** |

---

## Feature Compatibility for `Macmini9,1` on Arch Linux

| Operation | Status | Notes |
|---|---|---|
| USB Enumeration (`05ac:1227`, `05ac:1281`, `05ac:1901`) | **VERIFIED** | Works natively via kernel sysfs, `rios-usb-probe`, and `lsusb` |
| Least-Privilege R/W Node Access (`uaccess`) | **VERIFIED** | Verified via `70-rios-dfu-apple-usb.rules` (`getfacl` confirms active-seat `rw-`) |
| `libirecovery` Device Table Support (`Macmini9,1`) | **VERIFIED** | Verified when `libirecovery-1.0.so` contains `Macmini9,1` symbol |
| Read-Only DFU / Recovery Query (`irecovery -q`) | **VERIFIED** | Reads `CPID`, `ECID`, `BDID`, `PRODUCT`, `MODEL`, `MODE` when device is in DFU/Recovery |
| Official IPSW Lookup & `BuildManifest.plist` Verification | **VERIFIED** | Verifies `Macmini9,1` inside `SupportedProductTypes` and validates SHA-256 |
| Linux-Native DFU Revive (`idevicerestore` without `-e`) | **EXPERIMENTAL** | Not officially supported by Apple; preflight & diagnostics only in `rios-dfu` |
| Linux-Native DFU Restore (`idevicerestore -e`) | **EXPERIMENTAL** | High-risk destructive operation; auto-execution disabled; Apple Finder on macOS 14+ recommended |
| Official Revive / Restore (Apple Finder on macOS 14+) | **VERIFIED (Official Apple)** | Officially supported by Apple ([support.apple.com/en-us/108900](https://support.apple.com/en-us/108900)) |

---

## Apple USB Vendor/Product ID Classification

`rios-dfu` strictly separates Apple USB states and **never** treats booted or Recovery modes as DFU:

| VID:PID | Mode in `rios-dfu` | Meaning | Is DFU? |
|---|---|---|---|
| `05ac:1227` | `DFU_CANDIDATE` -> `DFU_VERIFIED` | Apple Mobile Device (DFU Mode; USB interface `fe:01:02`). Promoted to `DFU_VERIFIED` **only** after `irecovery -q` succeeds. | Yes (once verified) |
| `05ac:1281` | `RECOVERY` | Apple Recovery Mode (iBoot). | **No** |
| `05ac:1901` | `BOOTED_MAC_USB` | Booted macOS / recoveryOS USB Ethernet (`CDC-NCM`, interface `02:0d`). | **No** |
| `05ac:12a8` / `12ab` | `NORMAL_IOS` | Normal iPhone / iPad USB interface. | **No** |
| `05ac:other` | `APPLE_OTHER` | Other Apple USB peripheral or interface. | **No** |

---

## Other Apple Silicon Macs

Other Apple Silicon identifiers (e.g., `MacBookAir10,1`, `MacBookPro17,1`, `Mac14,3`) can be queried in **Firmware Manager** (`rios-dfu firmware list --model <Identifier>`) and inspected via `rios-dfu detect` / `rios-dfu inspect`, subject to `libirecovery` symbol availability and the same **EXPERIMENTAL** Linux flashing caveat.
