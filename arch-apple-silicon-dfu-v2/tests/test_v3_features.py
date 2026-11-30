"""Unit tests for v3.0 features: USB interface parsing, reconnect tracking, DFU Entry Assistant,
macOS Sequoia 15 signing/filtering, Activation Lock log analyzer, 10-point Diagnostics & Repair, CLI."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu import cli  # noqa: E402
from rios_dfu.activation_lock import analyze_activation_lock_signals  # noqa: E402
from rios_dfu.dfu_assistant import evaluate_dfu_entry_state  # noqa: E402
from rios_dfu.diagnostics_repair import DiagnosticRepairService, check_udev_rules  # noqa: E402
from rios_dfu.firmware_manager import (  # noqa: E402
    FirmwareManager,
    filter_catalog,
    select_firmware_entry,
    signing_status_label,
)
from rios_dfu.models import (  # noqa: E402
    CheckStatus,
    DeviceIdentity,
    DfuMonitorSnapshot,
    FirmwareEntry,
    UsbDevice,
    UsbMode,
    UsbPermissionInfo,
)
from rios_dfu.usb_service import UsbConnectionTracker, scan_sysfs_usb  # noqa: E402


class TestV3Features(unittest.TestCase):
    def test_usb_interface_descriptor_dfu_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            sysfs = Path(tmp) / "sysfs"
            dev_dir = sysfs / "3-1"
            iface_dir = dev_dir / "3-1:1.0"
            iface_dir.mkdir(parents=True)
            (dev_dir / "idVendor").write_text("05ac\n", encoding="utf-8")
            (dev_dir / "idProduct").write_text("1227\n", encoding="utf-8")
            (dev_dir / "busnum").write_text("3\n", encoding="utf-8")
            (dev_dir / "devnum").write_text("5\n", encoding="utf-8")
            (iface_dir / "bInterfaceClass").write_text("fe\n", encoding="utf-8")
            (iface_dir / "bInterfaceSubClass").write_text("01\n", encoding="utf-8")
            (iface_dir / "bInterfaceProtocol").write_text("02\n", encoding="utf-8")
            (iface_dir / "interface").write_text("Apple Mobile Device DFU\n", encoding="utf-8")

            devs = scan_sysfs_usb(sysfs, Path(tmp) / "dev")
            self.assertEqual(len(devs), 1)
            self.assertTrue(devs[0].has_dfu_usb_interface)
            self.assertEqual(devs[0].interfaces[0].triple, "fe:01:02")

    def test_usb_connection_tracker_detects_reconnect(self) -> None:
        tracker = UsbConnectionTracker()
        dev1 = UsbDevice(vendor_id="05ac", product_id="1227", bus="003", device_num="004", mode=UsbMode.DFU_CANDIDATE)
        dev2 = UsbDevice(vendor_id="05ac", product_id="1227", bus="003", device_num="005", mode=UsbMode.DFU_CANDIDATE)

        ev1 = tracker.update([dev1])
        self.assertEqual(ev1[0].event_type, "connected")

        ev2 = tracker.update([])
        self.assertEqual(ev2[0].event_type, "disconnected")

        ev3 = tracker.update([dev2])
        self.assertEqual(ev3[0].event_type, "reconnected")

    def test_dfu_entry_assistant_states(self) -> None:
        booted_dev = UsbDevice(
            vendor_id="05ac",
            product_id="1901",
            bus="003",
            device_num="002",
            mode=UsbMode.BOOTED_MAC_USB,
            permission=UsbPermissionInfo(readable_writable=True, exists=True),
        )
        snap_booted = DfuMonitorSnapshot(
            usb_detected=CheckStatus.PASS,
            usb_detected_detail="YES",
            usb_accessible=CheckStatus.PASS,
            usb_accessible_detail="YES",
            dfu_verified=CheckStatus.WARNING,
            dfu_verified_detail="NO — Booted",
            restore_supported=CheckStatus.BLOCKED,
            restore_supported_detail="EXPERIMENTAL",
            apple_devices=[booted_dev],
        )
        guide_booted = evaluate_dfu_entry_state(snap_booted)
        self.assertEqual(guide_booted.live_stage, "BOOTED_MAC_DETECTED")
        self.assertIn("CANNOT remotely force", guide_booted.software_cannot_force_dfu_notice)

        snap_verified = DfuMonitorSnapshot(
            usb_detected=CheckStatus.PASS,
            usb_detected_detail="YES",
            usb_accessible=CheckStatus.PASS,
            usb_accessible_detail="YES",
            dfu_verified=CheckStatus.PASS,
            dfu_verified_detail="VERIFIED",
            restore_supported=CheckStatus.BLOCKED,
            restore_supported_detail="EXPERIMENTAL",
            primary_identity=DeviceIdentity(
                connected=True,
                product_type="Macmini9,1",
                cpid="0x8103",
                dfu_state=UsbMode.DFU_VERIFIED,
                verified_by_protocol=True,
            ),
        )
        guide_ok = evaluate_dfu_entry_state(snap_verified)
        self.assertEqual(guide_ok.live_stage, "DFU_VERIFIED")

    def test_sequoia_15_filtering_and_unsigned_blocking(self) -> None:
        entries = [
            FirmwareEntry(
                identifier="Macmini9,1",
                version="27.2.1",
                build_id="26B131",
                filename="UniversalMac_27.2.1_26B131_Restore.ipsw",
                download_url="https://updates.cdn-apple.com/27.ipsw",
                size_bytes=25 * 1024**3,
                catalog_signed=True,
                is_apple_cdn=True,
            ),
            FirmwareEntry(
                identifier="Macmini9,1",
                version="15.6.1",
                build_id="24G90",
                filename="UniversalMac_15.6.1_24G90_Restore.ipsw",
                download_url="https://updates.cdn-apple.com/15.6.1.ipsw",
                size_bytes=16 * 1024**3,
                catalog_signed=True,
                is_apple_cdn=True,
            ),
            FirmwareEntry(
                identifier="Macmini9,1",
                version="15.0",
                build_id="24A335",
                filename="UniversalMac_15.0_24A335_Restore.ipsw",
                download_url="https://updates.cdn-apple.com/15.0.ipsw",
                size_bytes=15 * 1024**3,
                catalog_signed=False,
                is_apple_cdn=True,
            ),
        ]

        seq = filter_catalog(entries, major_version="15", signed_only=True)
        self.assertEqual(len(seq), 1)
        self.assertEqual(seq[0].version, "15.6.1")
        self.assertIn("Catalog-Signed", signing_status_label(seq[0]))
        self.assertIn("UNSIGNED", signing_status_label(entries[2]))

        chosen = select_firmware_entry(entries, major_version="15")
        self.assertEqual(chosen.build_id, "24G90")

        with self.assertRaises(ValueError):
            select_firmware_entry(entries, version="15.0", require_signed=True)

        mgr = FirmwareManager()
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(ValueError):
                mgr.download_ipsw(entries[2], Path(tmp))

    def test_activation_lock_log_analyzer(self) -> None:
        # Policy banner text alone must NOT trigger false positive
        benign = analyze_activation_lock_signals(
            [
                "Activation Lock bypass is strictly unsupported.",
                "DFU Restore does NOT remove Find My Activation Lock.",
            ]
        )
        self.assertFalse(benign.detected_in_logs)

        real_err = analyze_activation_lock_signals(
            [
                "ERROR: Device activation failed — Activation Lock enabled (FMiP active on albert.apple.com)",
            ]
        )
        self.assertTrue(real_err.detected_in_logs)
        self.assertGreaterEqual(len(real_err.matched_signals), 1)

    def test_diagnostics_udev_safety_and_repair_confirmation_gate(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            # Missing udev dir
            f_missing = check_udev_rules(Path(tmp))
            self.assertEqual(f_missing.code, "UDEV_MISSING")

            # Unsafe 0666 udev rule detected
            bad_rule = Path(tmp) / "70-rios-dfu-apple-usb.rules"
            bad_rule.write_text('SUBSYSTEM=="usb", ATTR{idVendor}=="05ac", MODE="0666"\n', encoding="utf-8")
            f_bad = check_udev_rules(Path(tmp))
            self.assertEqual(f_bad.code, "UDEV_UNSAFE_MODE")
            self.assertEqual(f_bad.severity, CheckStatus.FAIL)

            # Safe repair refuses without explicit confirmation
            svc = DiagnosticRepairService()
            unconfirmed = svc.apply_safe_repair("ensure_download_dir", confirmed=False, download_dir=Path(tmp) / "dl")
            self.assertFalse(unconfirmed.applied)

            # Safe repair applies & verifies when explicitly confirmed
            confirmed = svc.apply_safe_repair("ensure_download_dir", confirmed=True, download_dir=Path(tmp) / "dl")
            self.assertTrue(confirmed.applied)
            self.assertTrue(confirmed.verified)
            self.assertTrue((Path(tmp) / "dl").is_dir())

    def test_v3_cli_dfu_monitor_and_diagnose(self) -> None:
        for argv in (["--json", "dfu-monitor", "--cycles", "1"], ["--json", "diagnose"]):
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = cli.main(argv)
            self.assertEqual(rc, 0, f"CLI failed: {argv}")
            self.assertIsNotNone(json.loads(buf.getvalue()))


if __name__ == "__main__":
    unittest.main()
