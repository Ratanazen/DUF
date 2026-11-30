"""Tests for Phase 3: DFU Monitor, `irecovery -q` Parsing, Never-Invent Policy & Timeouts."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.dfu_monitor import (  # noqa: E402
    DfuMonitorService,
    build_identity_from_usb,
    parse_irecovery_query,
)
from rios_dfu.models import CheckStatus, UsbDevice, UsbMode, UsbPermissionInfo  # noqa: E402
from rios_dfu.usb_service import UsbDetectionService  # noqa: E402


class TestDfuMonitor(unittest.TestCase):
    def test_parse_irecovery_dfu_macmini9_1(self) -> None:
        sample = (
            "CPID: 0x8103\n"
            "CPRV: 0x12\n"
            "BDID: 0x22\n"
            "ECID: 0x00123456789ABCDE\n"
            "MODE: DFU\n"
            "PRODUCT: Macmini9,1\n"
            "MODEL: j274ap\n"
            "NAME: Mac mini (M1, 2020)\n"
        )
        ident = parse_irecovery_query(sample)
        self.assertIsNotNone(ident)
        assert ident is not None
        self.assertTrue(ident.connected)
        self.assertTrue(ident.verified_by_protocol)
        self.assertEqual(ident.dfu_state, UsbMode.DFU_VERIFIED)
        self.assertEqual(ident.product_type, "Macmini9,1")
        self.assertEqual(ident.cpid, "0x8103")
        self.assertEqual(ident.bdid, "0x22")
        self.assertEqual(ident.board_config, "j274ap")
        self.assertEqual(ident.ecid_masked, "0x00...BCDE")
        self.assertEqual(ident.product_id, "1227")

    def test_parse_irecovery_recovery_and_invalid(self) -> None:
        rec = parse_irecovery_query("CPID: 0x8103\nMODE: Recovery\nPRODUCT: Macmini9,1\n")
        self.assertIsNotNone(rec)
        assert rec is not None
        self.assertEqual(rec.dfu_state, UsbMode.RECOVERY)
        self.assertEqual(rec.product_id, "1281")
        self.assertIsNone(rec.ecid_masked)  # Missing field stays None, never invented

        self.assertIsNone(parse_irecovery_query("ERROR: Unable to connect to device"))
        self.assertIsNone(parse_irecovery_query(""))

    def test_build_identity_never_invents_from_bcd_device(self) -> None:
        dev = UsbDevice(
            vendor_id="05ac",
            product_id="1901",
            bus="003",
            device_num="004",
            manufacturer="Apple Inc.",
            product="Mac mini",
            bcd_device="0901",
            mode=UsbMode.BOOTED_MAC_USB,
        )
        ident = build_identity_from_usb(dev)
        self.assertTrue(ident.connected)
        self.assertFalse(ident.verified_by_protocol)
        self.assertIsNone(ident.product_type)
        self.assertIsNone(ident.cpid)
        self.assertIsNone(ident.ecid_masked)
        self.assertIsNone(ident.bdid)
        self.assertIsNone(ident.board_config)
        self.assertEqual(ident.dfu_state, UsbMode.BOOTED_MAC_USB)

    def test_snapshot_disconnected_and_4_states(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            svc = UsbDetectionService(sysfs_root=Path(tmp), dev_usb_root=Path(tmp))
            mon = DfuMonitorService(svc)
            snap = mon.snapshot()
            self.assertEqual(snap.usb_detected, CheckStatus.NOT_TESTED)
            self.assertEqual(snap.usb_accessible, CheckStatus.NOT_TESTED)
            self.assertEqual(snap.dfu_verified, CheckStatus.NOT_TESTED)
            self.assertEqual(snap.restore_supported, CheckStatus.BLOCKED)

    def test_snapshot_dfu_verified_and_timeout_handling(self) -> None:
        fake_dfu = UsbDevice(
            vendor_id="05ac",
            product_id="1227",
            bus="003",
            device_num="009",
            manufacturer="Apple Inc.",
            product="Apple Mobile Device (DFU Mode)",
            mode=UsbMode.DFU_CANDIDATE,
            permission=UsbPermissionInfo(
                node_path="/dev/bus/usb/003/009",
                exists=True,
                readable_writable=True,
                message="USB Open: YES",
            ),
        )
        svc = mock.MagicMock(spec=UsbDetectionService)
        svc.scan_apple_devices.return_value = [fake_dfu]
        mon = DfuMonitorService(svc)

        ok_proc = subprocess.CompletedProcess(
            args=["irecovery", "-q"],
            returncode=0,
            stdout="CPID: 0x8103\nMODE: DFU\nPRODUCT: Macmini9,1\nMODEL: j274ap\n",
            stderr="",
        )
        with mock.patch("shutil.which", return_value="/usr/local/bin/irecovery"), mock.patch(
            "subprocess.run", return_value=ok_proc
        ):
            snap = mon.snapshot()
            self.assertEqual(snap.usb_detected, CheckStatus.PASS)
            self.assertEqual(snap.usb_accessible, CheckStatus.PASS)
            self.assertEqual(snap.dfu_verified, CheckStatus.PASS)
            self.assertEqual(snap.restore_supported, CheckStatus.BLOCKED)
            self.assertFalse(snap.timed_out)
            assert snap.primary_identity is not None
            self.assertEqual(snap.primary_identity.product_type, "Macmini9,1")

        # Now test timeout error handling
        fake_dfu.mode = UsbMode.DFU_CANDIDATE
        with mock.patch("shutil.which", return_value="/usr/local/bin/irecovery"), mock.patch(
            "subprocess.run", side_effect=subprocess.TimeoutExpired(cmd=["irecovery", "-q"], timeout=5)
        ):
            snap_to = mon.snapshot(timeout_secs=5)
            self.assertTrue(snap_to.timed_out)
            self.assertEqual(snap_to.dfu_verified, CheckStatus.WARNING)
            self.assertIn("timed out", snap_to.error_message or "")


if __name__ == "__main__":
    unittest.main()
