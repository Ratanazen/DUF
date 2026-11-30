# DFU Mode Guide — Mac mini (M1, 2020 — `Macmini9,1`)

> **IMPORTANT**: A blank/black display alone **never proves** that a Mac mini M1 is in DFU Mode. Only USB enumeration of `05ac:1227` **confirmed by `irecovery -q`** verifies DFU Mode.

---

## 1. Required Cable & Physical Port

1. Use a **data-capable USB-C to USB-C** (or USB-A to USB-C **data**) cable.
   - Do **not** use a charge-only USB-C cable.
   - Avoid unpowered hubs or flaky adapters; connect directly to a rear/native USB host port.
   - On some AMD xHCI Linux laptops, a **USB-A (host) to USB-C (Mac mini DFU port)** cable avoids USB-C Power Delivery (PD) negotiation failures that cause `unable to enumerate USB device`.
2. On the **Mac mini (M1, 2020)**, plug the cable into the **DFU port**:
   - **Thunderbolt / USB 4 port closest to the Ethernet port**.
   - The second Thunderbolt port (closest to HDMI) is **not** the DFU port.

---

## 2. Entering DFU Mode on Mac mini M1

Follow Apple's documented timing sequence ([Apple Support 108900](https://support.apple.com/en-us/108900)):

1. **Disconnect the AC power cord** from the Mac mini and wait ~10 seconds.
2. Connect the data USB cable between the **Linux host** and the Mac mini's **DFU port** (closest to Ethernet).
3. **Press and hold the Power button** on the back of the Mac mini.
4. While continuing to hold the Power button, **plug the AC power cord back in**.
5. Keep holding the Power button for **~3–5 seconds** until the front status indicator light turns **solid amber** (or flashes amber).
6. Release the Power button. The display remains blank.

---

## 3. Verifying DFU Mode on Arch Linux

Run `rios-dfu` (or open **DFU Entry Assistant** / **DFU Monitor** in the 13-page GUI):

```bash
rios-dfu dfu-monitor --cycles 0   # continuous live monitoring (Ctrl+C to stop)
rios-dfu detect
rios-dfu inspect
```

### Interpreting Results

- **`05ac:1227` + `irecovery -q` succeeds (`DFU_VERIFIED`)**:
  - Real DFU Mode verified! `rios-dfu inspect` shows `PRODUCT: Macmini9,1`, `CPID: 0x8103`, masked `ECID`, and `MODE: DFU`.
- **`05ac:1227` detected, but `irecovery -q` fails (`DFU_CANDIDATE`)**:
  - Check `USB Accessible`: if `PERMISSION DENIED`, install `packaging/udev/70-rios-dfu-apple-usb.rules` and reconnect.
- **`05ac:1901` (`BOOTED_MAC_USB`)**:
  - The Mac mini booted macOS or built-in recoveryOS instead of entering DFU Mode.
  - Note: If the Mac mini boots into built-in macOS Recovery (hold Power on startup until "Loading startup options"), you can reinstall macOS directly on the Mac without DFU!
- **No Apple device detected (`NO`)**:
  - Check `journalctl -k | grep -iE 'usb|xhci|05ac'` for port reset / `unable to enumerate` messages and retry with a direct USB-A to USB-C data cable.

---

## 4. Exiting DFU Mode Safely (Without Modifying Data)

If you entered DFU Mode solely for diagnostics:
1. Unplug the USB cable.
2. Disconnect AC power for 10 seconds, reconnect AC power, and press the Power button once to boot normally.
