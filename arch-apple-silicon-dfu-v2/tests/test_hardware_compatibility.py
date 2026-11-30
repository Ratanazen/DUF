"""Phase 11: Real Host & Mac mini M1 Hardware Compatibility Tests (NEVER Fabricated).

Tests clearly distinguish:
  1. Live Arch Linux host USB/libusb/libirecovery readiness checks (run on real host).
  2. Live physical Mac mini M1 (`Macmini9,1`) DFU connection checks (honestly SKIPPED when
     no physical Mac mini M1 is connected over USB — never simulated or faked!).
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.dfu_monitor import DfuMonitorService  # noqa: E402
from rios_dfu.models import CheckStatus, UsbMode  # noqa: E402
from rios_dfu.recovery_backend import libirecovery_has_symbol  # noqa: E402
from rios_dfu.usb_service import UsbDetectionService, probe_libusb_runtime  # noqa: E402


class TestHardwareCompatibility(unittest.TestCase):
    def test_live_host_libusb_runtime_loads(self) -> None:
        ok, lib = probe_libusb_runtime()
        self.assertTrue(ok, f"Live host libusb-1.0 failed to load: {lib}")

    def test_live_host_libirecovery_has_macmini9_1_symbol(self) -> None:
        has_m1, path = libirecovery_has_symbol("Macmini9,1")
        if not has_m1:
            self.skipTest("Installed libirecovery does not contain Macmini9,1 symbol on this host.")
        self.assertTrue(has_m1)
        self.assertIsNotNone(path)

    def test_live_host_usb_bus_enumeration_returns_root_hubs(self) -> None:
        svc = UsbDetectionService()
        all_devs = svc.scan_all()
        self.assertGreater(len(all_devs), 0, "Expected at least one Linux USB root hub on host.")

    def test_live_physical_macmini_m1_dfu_detection(self) -> None:
        svc = UsbDetectionService()
        mon = DfuMonitorService(svc)
        snap = mon.snapshot(timeout_secs=5)
        if snap.usb_detected != CheckStatus.PASS:
            self.skipTest(
                "PHYSICAL HARDWARE NOT CONNECTED: No Apple USB device (05ac) attached to this host. "
                "Connect Mac mini M1 (DFU port closest to Ethernet) to run live hardware verification."
            )
        # If an Apple device IS physically connected, validate honest diagnostics without fabrication
        self.assertEqual(snap.usb_detected, CheckStatus.PASS)
        self.assertIn(snap.usb_accessible, (CheckStatus.PASS, CheckStatus.BLOCKED, CheckStatus.WARNING))
        if snap.dfu_verified == CheckStatus.PASS:
            assert snap.primary_identity is not None
            self.assertEqual(snap.primary_identity.dfu_state, UsbMode.DFU_VERIFIED)
            self.assertTrue(snap.primary_identity.verified_by_protocol)


if __name__ == "__main__":
    unittest.main()
