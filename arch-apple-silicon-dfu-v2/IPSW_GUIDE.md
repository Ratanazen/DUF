# IPSW Firmware Guide — Mac mini M1 (`Macmini9,1`) & macOS Sequoia 15

## 1. Official Firmware Policy

- **Only official Apple CDN IPSW files** (`updates.cdn-apple.com`, `swcdn.apple.com`, `appldnld.apple.com`, `mesu.apple.com`) are accepted.
- **Unsigned or modified firmware is blocked**: `rios-dfu` rejects entries marked `signed: false` and rejects non-Apple download URLs.
- **Downloaded ≠ Guaranteed Installable**: Local ZIP, `BuildManifest.plist`, and SHA-256 verification confirm archive integrity and hardware compatibility, but **live Apple TSS personalization** (`gs.apple.com` via `libtatsu`) is still required at restore time.

---

## 2. Listing Official macOS Sequoia 15 IPSWs for `Macmini9,1`

```bash
# Default: filter macOS Sequoia 15 for Macmini9,1
rios-dfu firmware list --model Macmini9,1 --major 15 --limit 10

# Show only catalog-signed entries across all macOS major releases
rios-dfu firmware list --model Macmini9,1 --major all --signed-only --limit 10
```

Live catalog verification on `2026-11-28` (`api.ipsw.me` -> Apple CDN):
- Latest **macOS Sequoia 15** for `Macmini9,1`: **`macOS 15.6.1` (Build `24G90`, `15.66 GiB`, released `2025-08-20`)** — `AppleCDN=True`, `Catalog-Signed`.
- Latest overall macOS for `Macmini9,1`: **`macOS 27.2.1` (Build `26B131`, `23.84 GiB`, released `2026-11-09`)**.

---

## 3. Resumable Download & Disk-Space Verification

Always check storage readiness first (macOS Sequoia 15 requires **~17.7 GiB** including 2 GiB headroom; macOS 27 requires **~26 GiB**):

```bash
# Dry-run selection, signing, Apple CDN & disk-space preflight
rios-dfu firmware download --model Macmini9,1 --major 15 --dry-run

# Download to an external drive or partition with sufficient free space
rios-dfu firmware download --model Macmini9,1 --version 15.6.1 --dest /mnt/usb-ssd/ipsw
```

Safety features:
- Streams to `<filename>.part` and resumes automatically via HTTP `Range` headers if interrupted.
- Refuses to start if free space is below `remaining_size + 2 GiB`.
- Verifies ZIP structure, `BuildManifest.plist` (`Macmini9,1` in `SupportedProductTypes`), and SHA-256 before atomically moving `.part` -> `.ipsw`.

---

## 4. Verifying a Local IPSW File

```bash
rios-dfu firmware verify /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw --sha256 <expected_sha256>

# Optional read-only cross-check with installed idevicerestore
rios-dfu firmware verify /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw --idevicerestore-info
```

Detected defects:
- Companion `.aria2` incomplete sparse downloads (reports actual allocated GiB vs nominal size)
- `.pkg` installers (not DFU `.ipsw` restore archives)
- Truncated/corrupt ZIP archives or missing `BuildManifest.plist`
- Missing `Macmini9,1` in `SupportedProductTypes`
- SHA-256 digest mismatches
