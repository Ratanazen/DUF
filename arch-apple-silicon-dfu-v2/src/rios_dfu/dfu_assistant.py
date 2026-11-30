"""Section 5: Interactive DFU Entry Assistant for Mac mini (M1, 2020 — Macmini9,1).

Guides the operator through physical port selection, USB cable verification, AC power + Power
button timing, and real-time USB/DFU verification. Never claims software can remotely force
DFU Mode without the physical button sequence.
"""

from __future__ import annotations

from .models import CheckStatus, DfuAssistantGuidance, DfuAssistantStep, DfuMonitorSnapshot, UsbMode

MACMINI_M1_DFU_STEPS: list[DfuAssistantStep] = [
    DfuAssistantStep(
        number=1,
        title="Verify Correct DFU Port on Mac mini M1",
        instruction=(
            "Locate the two Thunderbolt / USB 4 ports on the rear of the Mac mini (M1, 2020). "
            "Plug your USB cable into the Thunderbolt port CLOSEST TO THE ETHERNET PORT."
        ),
        timing_hint="Before applying power",
        critical_warning="The Thunderbolt port closest to HDMI is NOT the DFU port.",
    ),
    DfuAssistantStep(
        number=2,
        title="Verify Data-Capable USB Cable & Direct Host Port",
        instruction=(
            "Use a certified data-capable USB-C to USB-C cable or a USB-A (Linux host) to USB-C "
            "(Mac mini DFU port) data cable plugged directly into the Linux host (avoid hubs)."
        ),
        timing_hint="Before entering DFU",
        critical_warning=(
            "If an AMD xHCI Linux laptop logs 'unable to enumerate USB device' over USB-C-to-USB-C, "
            "switch to a USB-A to USB-C data cable to avoid USB-C PD negotiation hangs."
        ),
    ),
    DfuAssistantStep(
        number=3,
        title="Disconnect AC Power Completely",
        instruction="Unplug the AC power cord from the Mac mini M1 and leave it disconnected.",
        timing_hint="Wait at least 10 seconds",
        critical_warning=None,
    ),
    DfuAssistantStep(
        number=4,
        title="Hold Power Button While Reconnecting AC Power",
        instruction=(
            "Press and hold the rear Power button firmly. While STILL holding the Power button, "
            "plug the AC power cord firmly back into the Mac mini."
        ),
        timing_hint="Hold continuously without releasing while plugging AC power in",
        critical_warning=(
            "Software on Linux CANNOT remotely force DFU entry; this physical sequence is mandatory."
        ),
    ),
    DfuAssistantStep(
        number=5,
        title="Hold Until Front Status Light Turns Amber",
        instruction=(
            "Continue holding the Power button for 3 to 5 seconds (up to 10 seconds on some units) "
            "until the front status LED turns solid or flashing AMBER, then release the Power button."
        ),
        timing_hint="Hold 3–5 seconds until amber LED appears",
        critical_warning="The HDMI display will remain blank — a blank screen alone never proves DFU.",
    ),
    DfuAssistantStep(
        number=6,
        title="Confirm DFU Mode via Live USB + `irecovery -q`",
        instruction=(
            "Watch the live DFU Monitor below (or run `rios-dfu dfu-monitor`). "
            "DFU Mode is verified ONLY when Linux enumerates `05ac:1227` AND `irecovery -q` "
            "confirms `MODE: DFU` and `PRODUCT: Macmini9,1`."
        ),
        timing_hint="Verify within 5–10 seconds of releasing Power",
        critical_warning=None,
    ),
]


def evaluate_dfu_entry_state(
    snapshot: DfuMonitorSnapshot,
    target_model: str = "Macmini9,1",
) -> DfuAssistantGuidance:
    """Analyze live USB/DFU snapshot and produce real-time troubleshooting guidance."""
    steps = list(MACMINI_M1_DFU_STEPS)

    if snapshot.dfu_verified == CheckStatus.PASS:
        ident = snapshot.primary_identity
        prod = ident.product_type if ident else None
        cpid = ident.cpid if ident else None
        return DfuAssistantGuidance(
            target_model=target_model,
            live_stage="DFU_VERIFIED",
            headline=f"DFU Mode VERIFIED ({prod or 'Apple Silicon'}, CPID={cpid or 'verified'})",
            next_action=(
                "Mac mini is confirmed in real DFU Mode via irecovery -q. "
                "Proceed to Device Inspector, Firmware Verification, or DFU Revive/Restore preflight."
            ),
            troubleshooting=[],
            steps=steps,
        )

    if snapshot.usb_detected == CheckStatus.PASS and snapshot.usb_accessible == CheckStatus.BLOCKED:
        return DfuAssistantGuidance(
            target_model=target_model,
            live_stage="PERMISSION_BLOCKED",
            headline="Apple USB Detected, but Permission Denied (EACCES)",
            next_action=(
                "Install least-privilege udev rule `70-rios-dfu-apple-usb.rules` (TAG+=\"uaccess\"), "
                "reload udev rules, and reconnect the USB cable."
            ),
            troubleshooting=[
                "Run: sudo install -m 0644 packaging/udev/70-rios-dfu-apple-usb.rules /etc/udev/rules.d/70-rios-dfu-apple-usb.rules",
                "Run: sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=usb",
                "Do NOT use world-writable 0666 rules and do NOT disable usbmuxd.",
            ],
            steps=steps,
        )

    primary = snapshot.apple_devices[0] if snapshot.apple_devices else None
    if primary is not None:
        if primary.mode == UsbMode.DFU_CANDIDATE:
            return DfuAssistantGuidance(
                target_model=target_model,
                live_stage="DFU_CANDIDATE",
                headline="DFU Candidate USB ID (05ac:1227) Detected — Awaiting `irecovery -q` Confirmation",
                next_action=(
                    "USB ID 05ac:1227 is present, but `irecovery -q` has not confirmed identity yet. "
                    "Check USB permissions, verify `irecovery` is installed, and click Refresh."
                ),
                troubleshooting=[
                    f"Detail: {snapshot.dfu_verified_detail}",
                    "Check `rios-dfu diagnose` for libirecovery or USB permission issues.",
                    "If `irecovery -q` timed out, unplug USB and repeat Steps 3–5.",
                ],
                steps=steps,
            )

        if primary.mode == UsbMode.BOOTED_MAC_USB:
            return DfuAssistantGuidance(
                target_model=target_model,
                live_stage="BOOTED_MAC_DETECTED",
                headline="Mac Mini Booted Normal / recoveryOS (05ac:1901) — NOT DFU Mode",
                next_action=(
                    "The Mac booted macOS or built-in recoveryOS instead of entering DFU. "
                    "Either reinstall macOS directly inside built-in macOS Recovery (no DFU needed), "
                    "or unplug AC power for 10s and hold Power BEFORE reconnecting AC power (Steps 3–5)."
                ),
                troubleshooting=[
                    "USB 05ac:1901 is Apple CDC-NCM USB Ethernet (booted Mac), NOT DFU (05ac:1227).",
                    "If holding Power after plugging AC in, the Mac boots instead of entering DFU.",
                    "Ensure you are using the Thunderbolt port closest to Ethernet.",
                ],
                steps=steps,
            )

        if primary.mode == UsbMode.RECOVERY:
            return DfuAssistantGuidance(
                target_model=target_model,
                live_stage="RECOVERY_DETECTED",
                headline="Apple Recovery Mode (05ac:1281) Detected — NOT DFU Mode",
                next_action=(
                    "Device is in iBoot Recovery Mode (05ac:1281), not DFU Mode (05ac:1227). "
                    "Repeat Steps 3–5 carefully if true DFU Mode is required."
                ),
                troubleshooting=[
                    "Do not confuse Recovery Mode (05ac:1281) with DFU Mode (05ac:1227).",
                    "Release Power as soon as the amber status LED appears (3–5s).",
                ],
                steps=steps,
            )

    return DfuAssistantGuidance(
        target_model=target_model,
        live_stage="WAITING_USB",
        headline="Waiting for Mac mini M1 (No Apple USB Vendor 05ac Detected)",
        next_action=(
            "Follow Steps 1–5 on the Mac mini M1 DFU port (closest to Ethernet), then click Refresh "
            "or enable Live Monitor."
        ),
        troubleshooting=[
            "Verify the cable is a data-capable USB cable (not charge-only).",
            "Try a USB-A (Linux host) to USB-C (Mac mini DFU port) cable on AMD xHCI laptops.",
            "Check `journalctl -k | grep -iE 'usb|xhci|05ac'` for 'unable to enumerate USB device'.",
            "Remember: a blank screen alone never confirms DFU Mode.",
        ],
        steps=steps,
    )
