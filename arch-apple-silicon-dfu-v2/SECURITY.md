# Security & Safety Policy — Arch Linux Apple Silicon DFU Toolkit v3.0

## 1. Hard Safety Boundaries (Strictly Prohibited)

`rios-dfu` **will never implement or facilitate**:
- Activation Lock bypass or Apple Account ownership removal
- MDM (Mobile Device Management) bypass
- Unauthorized credential extraction or activation record modification
- Firmware modification, unsigned firmware downloads, or security/signing downgrade
- Exploitation of Apple's activation or personalization servers
- Unauthorized macOS VM images
- Automatic disk formatting, automatic destructive flashing, or unconfirmed system/root modifications

Official Apple ownership & recovery resources:
- Revive or restore Mac firmware: <https://support.apple.com/en-us/108900>
- macOS Recovery on Apple silicon: <https://support.apple.com/en-us/102655>
- Activation Lock support (proof of purchase): <https://al-support.apple.com/>
- Apple Account recovery: <https://iforgot.apple.com/>
- Find My device removal: <https://www.icloud.com/find>

---

## 2. Least-Privilege Execution & USB Permissions

- **Non-Root Enforcement**: Both `run.sh`, `install.sh`, and `rios_dfu.gui.app.launch_gui()` explicitly refuse to run as `UID 0` (`root`).
- **Least-Privilege udev Rule (`packaging/udev/70-rios-dfu-apple-usb.rules`)**:
  - Uses priority `70` (before `/usr/lib/udev/rules.d/73-seat-late.rules`) with `TAG+="uaccess"`.
  - Grants dynamic read/write POSIX ACLs **only** to the locally logged-in desktop seat user.
  - Strictly scoped to Apple VID `05ac` and PIDs `1227` (DFU), `1281` (Recovery), and `1901` (Booted/recoveryOS Mac USB).
  - Never sets world-writable permissions (`0666` / `0777`) and never disables `usbmuxd`.
  - Automatically verified by our test suite (`tests/test_usb_detection.py`).

---

## 3. Firmware Supply-Chain Integrity

- **Trusted Apple CDN Enforcement**: `FirmwareManager.download_ipsw()` accepts downloads **only** from official Apple CDN hosts (`updates.cdn-apple.com`, `swcdn.apple.com`, `appldnld.apple.com`, `mesu.apple.com`).
- **Path Traversal Protection**: `sanitize_filename()` rejects `/`, `\`, and `..` sequences in firmware filenames.
- **Atomic Verification**: Downloads stream to `<file>.part` and must pass ZIP integrity, `BuildManifest.plist` target-model verification (`SupportedProductTypes`), and SHA-256 verification before renaming to `.ipsw`.

---

## 4. Privacy & Diagnostic Log Hardening

- **Private Log Permissions**: Diagnostic logs at `~/.local/state/rios-dfu/diagnostics.jsonl` are created with mode `0600` (owner read/write only).
- **Secret Redaction**: `sanitize_log_message()` automatically redacts `password=...`, `token=...`, `secret=...`, `api_key=...`, GitHub/API key tokens (`ghp_*`, `sk-*`), and email addresses before persisting or displaying logs.
- **Identifier Masking**: USB serial numbers and hardware `ECID` values are masked (`XXXX...YYYY`) in diagnostic summaries.
