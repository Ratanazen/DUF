# Revive & Restore Guide — Mac mini (M1, 2020 — `Macmini9,1`)

> **CRITICAL SAFETY NOTICE**
> - **DFU Revive** updates system firmware and recoveryOS while preserving user data (when supported).
> - **DFU Restore** **PERMANENTLY ERASES ALL USER DATA** on the internal SSD and reinstalls macOS from scratch.
> - **Neither Revive nor Restore removes Find My Activation Lock.**
> - On Linux, `idevicerestore` support for Apple Silicon Macs is **EXPERIMENTAL / UNSUPPORTED by Apple**. `rios-dfu` **never** auto-executes destructive restores.

---

## 1. Decision Tree: Which Recovery Path Should You Use?

1. **Can the Mac mini M1 boot to Startup Options / macOS Recovery?**
   - Hold the Power button on boot until **Loading startup options** appears.
   - Follow Apple's official guide: [Use macOS Recovery on a Mac with Apple silicon](https://support.apple.com/en-us/102655).
   - No second computer and no DFU cable required.
2. **Do you have access to another Mac running macOS 14 Sonoma or later?**
   - **Recommended Official Workflow**: Connect the Mac mini M1 DFU port to the host Mac, open **Finder**, select the Mac in the sidebar, and click **Revive Mac** first (only use **Restore Mac** if Revive fails).
   - Official documentation: [How to revive or restore Mac firmware (Apple Support 108900)](https://support.apple.com/en-us/108900).
3. **Working strictly on Arch Linux (`rios-dfu`)?**
   - Use `rios-dfu` to verify USB detection, udev permissions, `irecovery -q` DFU identity, official Apple CDN IPSW download, `BuildManifest.plist` compatibility, and SHA-256 checksums before considering any experimental Linux CLI invocation.

---

## 2. Step-by-Step Verification Before Any Revive or Restore

### Step A — Verify Firmware Integrity (`VERIFIED`)
See [IPSW_GUIDE.md](IPSW_GUIDE.md) for macOS Sequoia 15 catalog filtering and resumable download instructions:
```bash
rios-dfu firmware list --model Macmini9,1 --major 15 --limit 5
rios-dfu firmware verify /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw --sha256 <expected_sha256>
```

### Step B — Run Non-Destructive DFU Revive Preflight (`EXPERIMENTAL`)
See [REVIVE_GUIDE.md](REVIVE_GUIDE.md) for non-destructive Revive details:
```bash
rios-dfu revive --check --ipsw /path/to/UniversalMac_15.6.1_24G90_Restore.ipsw
```
`rios-dfu` verifies:
- `libirecovery` contains the `Macmini9,1` device table.
- Apple USB device is detected and accessible read/write (`USB Accessible: PASS`).
- `irecovery -q` confirms `MODE: DFU` and `PRODUCT: Macmini9,1`.
- Provided IPSW passes integrity and compatibility checks.
- **Guarantee**: `rios-dfu` never substitutes a destructive Restore (`-e`) for Revive.

### Step C — 7-Step Safe Restore Confirmation Gate (`EXPERIMENTAL`, Manual Only)
Before any destructive Restore can be considered, `rios-dfu` enforces all 7 checks:
1. Detect the connected Apple USB device.
2. Verify device identity via live `irecovery -q` (`DFU_VERIFIED`, `PRODUCT=Macmini9,1`).
3. Display the exact target device and verified IPSW path/SHA-256.
4. Warn explicitly that Restore **erases all user data**.
5. Warn explicitly that **Activation Lock remains enforced by Apple servers**.
6. Require explicit user confirmation checkboxes and exact typed phrase `ERASE MACMINI9,1`.
7. Never trigger automatically on USB connect; only displays a reviewed manual preview after all blockers clear.

---

## 3. Activation Lock Notice

Activation Lock is enforced server-side by Apple via Find My. Neither DFU Revive nor DFU Restore disables it. Legitimate ownership recovery options:
- Recover your Apple Account password: <https://iforgot.apple.com/>
- Ask the previous owner to remove the device in Find My: <https://www.icloud.com/find>
- Submit original proof of purchase with Serial Number to Apple Support: <https://al-support.apple.com/>
