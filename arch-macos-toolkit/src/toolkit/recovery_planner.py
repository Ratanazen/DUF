"""Module H (Recovery Planner — 7 Workflows) & Module I (Activation Lock Diagnostics)."""

from __future__ import annotations

from dataclasses import dataclass

from .logger import FeatureStatus
from .safety import ACTIVATION_LOCK_WARNING


@dataclass(frozen=True)
class RecoveryWorkflow:
    workflow_id: int
    title: str
    data_loss_risk: str
    linux_support_status: FeatureStatus
    recommended_host: str
    summary: str
    steps: list[str]


def get_recovery_workflows(target_model: str = "Macmini9,1") -> list[RecoveryWorkflow]:
    """Return all 7 official/safe recovery workflows ordered from least to most destructive."""
    return [
        RecoveryWorkflow(
            workflow_id=1,
            title="Normal macOS Software Update",
            data_loss_risk="LOW (Preserves user data and apps; backup still recommended)",
            linux_support_status="UNSUPPORTED",
            recommended_host=f"Directly on target Mac ({target_model})",
            summary="Safest path for point/security maintenance updates within the current macOS major version.",
            steps=[
                "Back up important data (Time Machine or external drive).",
                "On the Mac, open System Settings -> General -> Software Update.",
                "Install the offered update and allow automatic restarts.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=2,
            title="Major macOS Upgrade",
            data_loss_risk="LOW–MEDIUM (Preserves user data; verify third-party app/driver compatibility first)",
            linux_support_status="UNSUPPORTED",
            recommended_host=f"Directly on target Mac ({target_model})",
            summary="Upgrades to a newer major macOS release using Apple's official Software Update or Full Installer.",
            steps=[
                "Back up all important data first.",
                "Verify app, peripheral, and Rosetta 2 compatibility.",
                "Run Software Update or `softwareupdate --fetch-full-installer` on the Mac.",
                "Keep AC power and stable internet connected during installation.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=3,
            title="macOS Recovery Reinstall",
            data_loss_risk="LOW (Reinstalls macOS system volume without erasing user data unless Disk Utility Erase is chosen)",
            linux_support_status="UNSUPPORTED",
            recommended_host=f"Directly on target Mac ({target_model}) via recoveryOS",
            summary="Repairs a damaged macOS installation without requiring a second computer.",
            steps=[
                "Shut down the Mac mini M1.",
                "Press and hold the Power button until 'Loading startup options' appears.",
                "Select Options -> Continue -> Reinstall macOS.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=4,
            title="DFU Revive (Firmware & recoveryOS Repair)",
            data_loss_risk="LOW (Designed to preserve user data while repairing firmware/recoveryOS)",
            linux_support_status="EXPERIMENTAL",
            recommended_host="Second Mac (e.g. MacBook Pro 2019 Intel) running Finder (Sonoma+) or Apple Configurator 2",
            summary="Preferred DFU option when recoveryOS or firmware is unresponsive. Always attempt Revive BEFORE Restore.",
            steps=[
                "Connect a data-capable USB-C cable to the leftmost Thunderbolt/USB-C port (closest to Ethernet) on Mac mini M1.",
                "Put the Mac mini M1 into DFU mode (unplug 10s, hold power while reconnecting, hold ~3s until amber light).",
                "On the host Mac, open Finder or Apple Configurator 2 and choose 'Revive Mac'.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=5,
            title="DFU Restore (Full Firmware + macOS Erase & Reinstall)",
            data_loss_risk="HIGH — PERMANENTLY ERASES ALL USER DATA ON INTERNAL SSD",
            linux_support_status="EXPERIMENTAL",
            recommended_host="Second Mac running Finder (Sonoma+) or Apple Configurator 2 (Restore is DISABLED by default on Linux)",
            summary="Erases internal storage and flashes fresh firmware + macOS. Use ONLY if Revive fails and data is backed up.",
            steps=[
                "Confirm all important data is backed up.",
                "Note: DFU Restore does NOT remove server-side Find My Activation Lock.",
                "Use Finder / Apple Configurator 2 on a host Mac and select 'Restore Mac'.",
                "On Arch Linux, Restore mode remains disabled unless exact hardware, IPSW, and upstream tooling are verified.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=6,
            title="USB Installer Troubleshooting (Mac-Host Workflow)",
            data_loss_risk="MEDIUM (Erases the target USB flash drive only — never select internal disks)",
            linux_support_status="UNSUPPORTED",
            recommended_host="Compatible Mac host (e.g. MacBook Pro 2019 Intel)",
            summary="Arch Linux cannot reproduce Apple's createinstallmedia / APFS bootable blessing. Prepare USB installers on a Mac.",
            steps=[
                "On the support Mac, download the official installer or run InstallAssistant.pkg to place Install macOS.app in /Applications.",
                "Format a 32GB+ USB drive as Mac OS Extended (Journaled) with GUID Partition Map.",
                "Run: `sudo /Applications/Install\\ macOS\\ Sequoia.app/Contents/Resources/createinstallmedia --volume /Volumes/<USB_NAME>`.",
                "On Mac mini M1, hold Power at boot for Startup Options. If USB does not appear, try another port/adapter or verify Startup Security Policy.",
            ],
        ),
        RecoveryWorkflow(
            workflow_id=7,
            title="Activation Lock Recovery Guidance (Legitimate Only)",
            data_loss_risk="NONE (Account/Ownership verification workflow)",
            linux_support_status="VERIFIED",
            recommended_host="iCloud.com / Find My / Apple Support",
            summary="Legitimate steps when Recovery Assistant reports Find My Activation Lock.",
            steps=[
                "Option A: Previous owner removes the Mac from Find My at https://www.icloud.com/find.",
                "Option B: Previous owner authenticates with their Apple Account directly on the Mac.",
                "Option C: Contact Apple Support with original proof of purchase (receipt/invoice with serial number).",
            ],
        ),
    ]


def get_activation_lock_diagnostics() -> dict[str, object]:
    """Module I: Activation Lock Diagnostics & Security Boundary Reference."""
    return {
        "warning": ACTIVATION_LOCK_WARNING,
        "status": "VERIFIED",
        "bypass_supported": False,
        "usb_detection_limitation": (
            "Server-side Find My Activation Lock status CANNOT be determined from a USB Vendor/Product ID (05ac:1227) on Linux."
        ),
        "distinctions": {
            "Activation Lock (Find My)": "Server-side Apple lock tied to the owner's Apple Account and hardware Secure Enclave. Persists across macOS reinstalls and DFU restores.",
            "Login Password / FileVault": "Local macOS user account credentials and volume encryption key. Can be reset via Recovery Key, Apple Account, or full erase if Activation Lock is not active.",
            "Recovery Assistant": "Apple Silicon recoveryOS utility that handles password reset, Startup Security, and Erase Mac. Seeing Recovery Assistant alone does not automatically mean Activation Lock is active unless it explicitly asks for the previous owner's Apple Account.",
            "Remote Management (MDM / ADE)": "Organization-enrolled Automated Device Enrollment profile tied to Apple Business/School Manager. Requires the organization's IT administrator to release the serial number.",
        },
        "legitimate_recovery": [
            "Previous owner removes the device from Find My (icloud.com/find).",
            "Previous owner signs in with their Apple Account on the Mac.",
            "Apple Support reviews original proof of purchase.",
        ],
    }
