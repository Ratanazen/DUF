# DFU & USB Permission Fix Report — DFU Studio v2.2.0 (Arch Linux x86_64)

- **Date**: 2026-11-28
- **Host OS**: Arch Linux `x86_64`, Kernel `7.2.15-arch1-1`, GNOME / Wayland (`seat0`, user `reny`, UID `1000`)
- **Target Profile**: Apple Mac mini M1 (`Macmini9,1`)
- **Safety Policy**: Read-only diagnostics by default; GUI refuses root (`UID 0`); automatic Linux DFU Restore is `BLOCKED`; Activation Lock bypass is **NOT supported**.

---

## 1. Live Hardware & Permission Forensics (Observed Evidence)

Collected directly from the connected Apple device via `lsusb`, `/sys/bus/usb/devices/1-1`, `stat`, `getfacl`, `udevadm info`, and `systemctl status usbmuxd`:

| Property | Observed Value |
|---|---|
| `lsusb` | `Bus 001 Device 013: ID 05ac:1901 Apple, Inc. Mac mini` |
| Sysfs Path | `/sys/bus/usb/devices/1-1` |
| Vendor ID / Product ID | `05ac` (`Apple Inc.`) / `1901` (`Mac mini`) |
| `bcdDevice` | `0901` (raw USB revision only — **not** used to infer `Macmini9,1` or DFU mode) |
| USB Interfaces (`udevadm`) | `ID_USB_INTERFACES=:020d00:0a0001:` (**CDC-NCM** booted/recoveryOS Mac USB, **not** DFU `05ac:1227`) |
| Device Node | `/dev/bus/usb/001/013` (`c 189:12`) |
| Permissions (`stat`) | `mode=0664` (`crw-rw-r--`) |
| Owner / Group | `owner=usbmux(140)`, `group=root(0)` |
| POSIX ACLs (`getfacl`) | `user::rw-`, `group::rw-`, `other::r--` (**no `uaccess` ACL for `reny`**) |
| `udev` Tags | `TAGS=:systemd:seat:` (**missing `uaccess`**) |
| Active Logind Session | Session `3`: `reny` (UID `1000`) on `seat0` |
| `usbmuxd.service` | Active (`PID 91016`, `/usr/bin/usbmuxd --user usbmux --systemd`, `/var/run/usbmuxd` `srw-rw-rw-`) |
| `irecovery -q` | Exit `255`: `ERROR: Unable to connect to device` (expected — device is in `05ac:1901`, not DFU `05ac:1227`) |

---

## 2. Root-Cause Trace (Code Paths & Linux udev Ordering)

1. **Application Code Paths**:
   - `src/services/apple_device.rs`:
     - `list_all_apple_sysfs_in()` enumerates `/sys/bus/usb/devices/*` (read-only, succeeds without root).
     - `inspect_usb_node_access_at()` probes R/W access with `OpenOptions::new().read(true).write(true).open("/dev/bus/usb/001/013")` — returning `EACCES` (`PermissionDenied`) because `reny` (UID `1000`) is neither `usbmux` (UID `140`) nor `root` (GID `0`) and has no POSIX ACL.
   - `src/services/usb.rs`: `enumerate_usb_devices()` via `lsusb` + sysfs fallback (read-only).
   - `src/services/dfu_probe.rs`: `probe_irecovery_query()` invokes `irecovery -q` (uses `libusb_open`, which requires R/W permission on `/dev/bus/usb/BBB/DDD` when `05ac:1227` / `05ac:1281` is connected).
2. **Where the Failure Comes From**:
   - **udev permission policy (primary cause)**:
     - `/etc/udev/rules.d/99-usbmuxd-apple-silicon.rules` sets `OWNER="usbmux"` on `5ac/190[1-4]/*` without `TAG+="uaccess"`.
     - Neither `/usr/lib/udev/rules.d/39-usbmuxd.rules` nor `99-usbmuxd-apple-silicon.rules` grants `TAG+="uaccess"` on Apple DFU (`05ac:1227`) or Recovery (`05ac:1281`).
     - **Critical systemd ordering detail verified in `/usr/lib/udev/rules.d/73-seat-late.rules`**:
       ```udev
       TAG=="uaccess|xaccess-*", ENV{MAJOR}!="", RUN{builtin}+="uaccess"
       ```
       Because `RUN{builtin}+="uaccess"` executes in **`73-seat-late.rules`**, any custom `TAG+="uaccess"` rule MUST be numbered **`< 73`** (e.g. **`70-dfu-studio-apple-usb.rules`**). A rule numbered `99-*` runs too late for systemd's `uaccess` builtin to grant the ACL.
   - **NOT a conflicting process to kill**: `usbmuxd.service` is legitimately managing `05ac:1901` CDC-NCM / Apple USB multiplexing and must **not** be stopped or killed.

---

## 3. Implemented Fixes

1. **Least-Privilege udev Rule (`packaging/udev/70-dfu-studio-apple-usb.rules`)**:
   - Priority `70` (runs before `73-seat-late.rules`), scoped strictly to `SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="05ac"` and verified Apple PIDs `1227` (DFU candidate), `1281` (Recovery), and `1901` (Mac USB CDC-NCM).
   - Grants `TAG+="uaccess"` ONLY to the active physical desktop seat user via dynamic systemd-logind ACL (`user:<seat-user>:rw-`).
   - Strictly avoids broad permissions (`0666`/`0777`/`MODE=`), preserves `OWNER="usbmux"` and `usbmuxd.service`, and never requires running the GUI as root.
2. **Install & Rollback Scripts**:
   - `scripts/install-udev-rule.sh` (includes safety check rejecting broad world-writable modes, `--dry-run`, `udevadm control --reload-rules`, and `udevadm trigger --subsystem-match=usb --attr-match=idVendor=05ac`).
   - `scripts/rollback-udev-rule.sh` (cleanly removes `/etc/udev/rules.d/70-dfu-studio-apple-usb.rules` and reloads udev without touching unrelated rules or `usbmuxd`).
   - Packaged into both `PKGBUILD` (`/usr/lib/udev/rules.d/70-dfu-studio-apple-usb.rules`) and `scripts/package-linux.sh`.
3. **4 Strictly Separated Diagnostic States (`DeviceDiagnosticStates` in `src/services/apple_device.rs`, `src/ui/configurator.rs`, `src/ui/dfu.rs`, `src/main.rs`)**:
   - `1. USB Detected` — raw USB enumeration (`05ac:*` + Bus/Dev)
   - `2. USB Accessible (R/W)` — live `stat` mode/UID/GID + R/W open test + actionable udev remediation + structured `usb_permissions` logging
   - `3. DFU Verified (irecovery -q)` — `PASS` **only** when protocol-confirmed by `irecovery -q` (`MODE: DFU`); raw `05ac:1227` without `irecovery -q` is reported strictly as `CANDIDATE ONLY`
   - `4. Restore Supported (Linux)` — `BLOCKED` (Apple Silicon restoration requires Apple Finder on macOS 14+ per `https://support.apple.com/en-us/108900`; Activation Lock bypass is not supported)
4. **Removed `bcdDevice` Model Inference (`src/services/apple_device.rs`)**:
   - Eliminated inferring `Macmini9,1` from `product == "Mac mini"` + `bcdDevice == "0901"`. Raw USB descriptors now explicitly state `exact Mac model unverified over raw USB`.
5. **Aligned Recovery Guide (`src/ui/restore_guide.rs`)**:
   - Updated official Apple Support HT213662 desktop DFU steps (unplug all other USB ports, USB-C data cable — not Thunderbolt 3, hold Power up to 10s while plugging power in, 60 GB host Mac storage, network access to `17.0.0.0/8`).

---

## 4. Verification Matrix (Actual Observed Results)

| Verification Item | Status | Observed Output / Notes |
|---|---|---|
| `bash -n scripts/install-udev-rule.sh` & `scripts/rollback-udev-rule.sh` | **PASS** | 0 syntax errors |
| `./scripts/install-udev-rule.sh --dry-run` & `rollback-udev-rule.sh --dry-run` | **PASS** | Safety guard passed (no `0666`/`0777`/`MODE=`); verified staging commands |
| `cargo fmt --check` | **PASS** | 0 formatting diffs |
| `cargo check --all-targets --all-features` | **PASS** | Clean compilation (`v2.2.0`) |
| `cargo clippy --all-targets --all-features -- -D warnings` | **PASS** | 0 warnings, 0 errors |
| `cargo test` (`./scripts/test.sh`) | **PASS** | **28/28 passed, 0 failed** (including `test_four_separate_diagnostic_states_and_udev_rule_policy`, `test_usb_node_permission_denied_and_rw_checks`, and no-`bcdDevice`-inference assertions) |
| `./scripts/install-local.sh` | **PASS** | Built release binary (`8.3M`) and installed to `/home/reny/.local/bin/mac-dfu-toolkit` |
| `./scripts/package-linux.sh` | **PASS** | Built native Linux `x86_64` tarball including `udev/70-dfu-studio-apple-usb.rules` + install/rollback scripts |
| Live GUI Smoke Test (`timeout 3 mac-dfu-toolkit`) | **PASS** | `GUI_EXIT=124`, 0 `Gtk-WARNING`s |
| Live `/etc/udev/rules.d/70-dfu-studio-apple-usb.rules` Installation & Post-udev R/W Re-Check | **PASS** | User applied `sudo ./scripts/install-udev-rule.sh`; verified `getfacl /dev/bus/usb/001/017` (`owner: usbmux`, `group: root`, `other::r--`, `user:reny:rw-` via `uaccess`), `usbmuxd` remains `active`, and `mac-dfu-toolkit --probe-usb` reports `2. USB Accessible: [PASS] USB Open: YES (Read/Write access OK)` |
| Live Hardware DFU (`05ac:1227`) `irecovery -q` Verification | **BLOCKED** | Connected Mac mini is currently in `05ac:1901` (CDC-NCM Booted/recoveryOS), not DFU Mode (`05ac:1227`) |

---

## 5. User Install & Rollback Instructions

### Install Least-Privilege udev Rule (One-Time, Interactive `sudo`)
```bash
cd "/home/reny/DUF mac/mac-dfu-toolkit"
sudo ./scripts/install-udev-rule.sh
```
Then reconnect the USB-C cable (if needed) and verify:
```bash
getfacl /dev/bus/usb/001/* 2>/dev/null | grep -E "file:|owner:|user:reny:"
mac-dfu-toolkit --probe-usb
```
In **DFU Studio**, click **Refresh** — `2. USB Accessible (R/W)` will transition from `[BLOCKED] PERMISSION DENIED` to `[PASS] USB Open: YES`.

### Rollback (Clean Removal)
```bash
cd "/home/reny/DUF mac/mac-dfu-toolkit"
sudo ./scripts/rollback-udev-rule.sh
```
Reconnect the USB cable to restore default device-node ACLs. Neither install nor rollback modifies `usbmuxd.service` or unrelated udev rules.
