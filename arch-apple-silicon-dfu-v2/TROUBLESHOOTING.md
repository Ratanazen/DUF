# Troubleshooting Guide — Arch Linux (`rios-dfu` v3.0)

Run `rios-dfu diagnose` (the 10-point diagnostic & safe repair assistant) or `./diagnostic.sh` first to collect a complete read-only snapshot of your host, USB devices, permissions, storage, and kernel USB messages.

---

## 1. Mac mini M1 Shows Amber Light, But Linux Logs `unable to enumerate USB device`

**Observed Symptom (`journalctl -k`):**
```text
usb usb3-port1: attempt power cycle
usb usb3-port1: unable to enumerate USB device
```

**Causes & Fixes:**
1. **AMD xHCI USB-C PD negotiation quirk**: Many AMD Linux laptops fail to enumerate Apple Silicon DFU over USB-C-to-USB-C cables. Try a **USB-A (Linux host) to USB-C (Mac mini DFU port)** data cable.
2. **Wrong Thunderbolt port on Mac mini M1**: Use ONLY the Thunderbolt port **closest to the Ethernet port**.
3. **Charge-only cable or USB hub**: Replace with a certified high-speed data cable plugged directly into the laptop/desktop chassis.
4. **Stale running kernel after Arch `pacman -Syu`**: If `uname -r` does not match `/usr/lib/modules/`, reboot so xHCI kernel modules match the running kernel.

---

## 2. `USB Open: PERMISSION DENIED` (`EACCES` on `/dev/bus/usb/BBB/DDD`)

**Cause:**
The device node exists, but your active desktop session lacks read/write ACL access.

**Fix (Least-Privilege, No `0666`, Preserves `usbmuxd`):**
```bash
sudo install -m 0644 packaging/udev/70-rios-dfu-apple-usb.rules /etc/udev/rules.d/70-rios-dfu-apple-usb.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=usb
```
Reconnect the USB cable and verify with:
```bash
rios-dfu detect
getfacl /dev/bus/usb/<BUS>/<DEV>
```
You should see `user:<your_username>:rw-` while `owner` remains `usbmux` (when `usbmuxd` is active).

---

## 3. Device Appears as `05ac:1901` (`BOOTED_MAC_USB`) Instead of `05ac:1227`

**Cause:**
The Mac mini booted macOS or built-in recoveryOS (`CDC-NCM` USB Ethernet) rather than DFU Mode.

**Fix:**
- If you want to reinstall macOS without DFU, connect a monitor/keyboard and use built-in macOS Recovery.
- If you specifically need DFU Mode, unplug AC power for 10 seconds, hold the Power button **before** reconnecting AC power, and keep holding for 3–5 seconds until the amber LED appears (see [DFU_GUIDE.md](DFU_GUIDE.md)).

---

## 4. IPSW Verification Fails: `Incomplete aria2 download detected` or `BadZipFile`

**Cause:**
An `.ipsw` file with a companion `.ipsw.aria2` control file is a sparse/incomplete download (for example, `1.86 GiB` allocated out of `14.78 GiB`), often caused by `/home` running out of disk space.

**Fix:**
1. Check free space: `df -h /home`
2. Free at least **30 GiB** (or select an external drive / larger partition in **Settings → Download Directory**).
3. Delete the corrupted incomplete file and re-download cleanly via `rios-dfu` **Firmware Manager** (which validates disk space and checks ZIP/`BuildManifest.plist` + SHA-256 before moving `.part` -> `.ipsw`).

---

## 5. `PySide6 not installed; launching native GTK4 fallback GUI`

**Explanation:**
This is informational, not an error. `rios-dfu` ships with both a **PySide6 (Qt6)** primary GUI and a **GTK4 + Libadwaita** fallback GUI.
- To use the primary PySide6 Qt6 UI on Arch Linux:
  ```bash
  sudo pacman -S --needed pyside6
  ```
- Note: Avoid `pip install pyside6` into `/home` if your `/home` partition is nearly full; the Arch system package `pyside6` uses shared system Qt6 libraries.

---

## 6. `irecovery -q` Timed Out or Command Not Found

- **Not found**: Install `libirecovery` with Apple Silicon (`Macmini9,1`) support and verify with `rios-dfu status`.
- **Timed out**: Unplug the USB cable, power-cycle the Mac mini M1, and check `journalctl -k` for xHCI hangs before retrying.
