"""Tests for Phase 2: Native Linux USB Detection, Disconnect Diffing, Permissions, Rust Probe & udev Rules."""

from __future__ import annotations

import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.models import UsbDevice, UsbMode  # noqa: E402
from rios_dfu.usb_service import (  # noqa: E402
    UsbDetectionService,
    classify_apple_usb_mode,
    compute_usb_diff,
    inspect_usb_node_permission,
    parse_lsusb_output,
    scan_sysfs_usb,
)


def _create_mock_sysfs_device(
    sysfs_root: Path,
    dev_root: Path,
    name: str,
    vid: str,
    pid: str,
    bus: int,
    dev: int,
    manufacturer: str = "Apple Inc.",
    product: str = "Apple Mobile Device (DFU Mode)",
    serial: str = "C02TEST1234567890",
    bcd_device: str = "0901",
    node_mode: int | None = 0o600,
) -> Path:
    entry = sysfs_root / name
    entry.mkdir(parents=True, exist_ok=True)
    (entry / "idVendor").write_text(vid + "\n", encoding="utf-8")
    (entry / "idProduct").write_text(pid + "\n", encoding="utf-8")
    (entry / "busnum").write_text(f"{bus}\n", encoding="utf-8")
    (entry / "devnum").write_text(f"{dev}\n", encoding="utf-8")
    (entry / "manufacturer").write_text(manufacturer + "\n", encoding="utf-8")
    (entry / "product").write_text(product + "\n", encoding="utf-8")
    (entry / "serial").write_text(serial + "\n", encoding="utf-8")
    (entry / "bcdDevice").write_text(bcd_device + "\n", encoding="utf-8")
    (entry / "speed").write_text("480\n", encoding="utf-8")

    node = dev_root / f"{bus:03d}" / f"{dev:03d}"
    if node_mode is not None:
        node.parent.mkdir(parents=True, exist_ok=True)
        node.write_bytes(b"")
        os.chmod(node, node_mode)
    return node


class TestUsbDetection(unittest.TestCase):
    def test_classify_apple_modes(self) -> None:
        self.assertEqual(classify_apple_usb_mode("05ac", "1227"), UsbMode.DFU_CANDIDATE)
        self.assertEqual(classify_apple_usb_mode("05ac", "1281"), UsbMode.RECOVERY)
        self.assertEqual(classify_apple_usb_mode("05ac", "1901"), UsbMode.BOOTED_MAC_USB)
        self.assertEqual(classify_apple_usb_mode("05ac", "12a8"), UsbMode.NORMAL_IOS)
        self.assertEqual(classify_apple_usb_mode("05ac", "9999"), UsbMode.APPLE_OTHER)
        self.assertEqual(classify_apple_usb_mode("1d6b", "0002"), UsbMode.STANDARD_USB)

    def test_sysfs_scan_and_permissions(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            sysfs = Path(tmp) / "sysfs"
            dev_usb = Path(tmp) / "dev_usb"
            sysfs.mkdir()
            dev_usb.mkdir()

            rw_node = _create_mock_sysfs_device(
                sysfs, dev_usb, "1-1", "05ac", "1227", 1, 5, node_mode=0o600
            )
            ro_node = _create_mock_sysfs_device(
                sysfs,
                dev_usb,
                "1-2",
                "05ac",
                "1901",
                1,
                6,
                product="Mac mini",
                node_mode=0o444,
            )
            _create_mock_sysfs_device(
                sysfs,
                dev_usb,
                "1-3",
                "1d6b",
                "0003",
                1,
                1,
                manufacturer="Linux",
                product="xHCI Root Hub",
                node_mode=0o600,
            )

            try:
                devices = scan_sysfs_usb(sysfs, dev_usb)
                self.assertEqual(len(devices), 3)
                by_pid = {d.product_id: d for d in devices}

                dfu_dev = by_pid["1227"]
                self.assertEqual(dfu_dev.mode, UsbMode.DFU_CANDIDATE)
                self.assertTrue(dfu_dev.permission.readable_writable)
                self.assertFalse(dfu_dev.permission.permission_denied)
                self.assertEqual(dfu_dev.serial_masked, "C02T...7890")

                booted_dev = by_pid["1901"]
                self.assertEqual(booted_dev.mode, UsbMode.BOOTED_MAC_USB)
                if os.geteuid() != 0:
                    self.assertFalse(booted_dev.permission.readable_writable)
                    self.assertTrue(booted_dev.permission.permission_denied)
                    self.assertIn("70-rios-dfu-apple-usb.rules", booted_dev.permission.remediation)
            finally:
                os.chmod(ro_node, 0o600)
                os.chmod(rw_node, 0o600)

    def test_invalid_sysfs_resilience(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            sysfs = Path(tmp) / "sysfs"
            sysfs.mkdir()
            bad = sysfs / "bad-entry"
            bad.mkdir()
            (bad / "idVendor").write_text("05ac\n", encoding="utf-8")
            (bad / "busnum").write_text("not-an-int\n", encoding="utf-8")
            (bad / "devnum").write_text("NaN\n", encoding="utf-8")

            # Also ensure non-existent sysfs returns empty cleanly
            self.assertEqual(scan_sysfs_usb(Path(tmp) / "missing", Path(tmp)), [])
            devs = scan_sysfs_usb(sysfs, Path(tmp))
            self.assertEqual(len(devs), 1)
            self.assertEqual(devs[0].bus, "000")
            self.assertFalse(devs[0].permission.readable_writable)

    def test_usb_connect_disconnect_and_mode_change_events(self) -> None:
        dev_booted = UsbDevice(
            vendor_id="05ac",
            product_id="1901",
            bus="003",
            device_num="004",
            manufacturer="Apple Inc.",
            product="Mac mini",
            mode=UsbMode.BOOTED_MAC_USB,
        )
        dev_dfu = UsbDevice(
            vendor_id="05ac",
            product_id="1901",
            bus="003",
            device_num="004",
            manufacturer="Apple Inc.",
            product="Mac mini",
            mode=UsbMode.DFU_VERIFIED,
        )

        ev_connect = compute_usb_diff([], [dev_booted])
        self.assertEqual(len(ev_connect), 1)
        self.assertEqual(ev_connect[0].event_type, "connected")

        ev_mode = compute_usb_diff([dev_booted], [dev_dfu])
        self.assertEqual(len(ev_mode), 1)
        self.assertEqual(ev_mode[0].event_type, "mode_changed")

        ev_disconnect = compute_usb_diff([dev_dfu], [])
        self.assertEqual(len(ev_disconnect), 1)
        self.assertEqual(ev_disconnect[0].event_type, "disconnected")

    def test_parse_lsusb_output(self) -> None:
        sample = (
            "Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub\n"
            "Bus 003 Device 007: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)\n"
        )
        with tempfile.TemporaryDirectory() as tmp:
            devs = parse_lsusb_output(sample, Path(tmp))
            self.assertEqual(len(devs), 2)
            apple = [d for d in devs if d.is_apple]
            self.assertEqual(len(apple), 1)
            self.assertEqual(apple[0].vid_pid, "05ac:1227")
            self.assertEqual(apple[0].mode, UsbMode.DFU_CANDIDATE)

    def test_permission_node_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            perm = inspect_usb_node_permission(Path(tmp) / "001" / "099")
            self.assertFalse(perm.exists)
            self.assertFalse(perm.readable_writable)

    def test_rust_probe_binary_if_compiled(self) -> None:
        rust_bin = ROOT / "bin" / "rios-usb-probe"
        if not (rust_bin.is_file() and os.access(rust_bin, os.X_OK)):
            self.skipTest("Rust probe not compiled yet; run ./install.sh first.")

        with tempfile.TemporaryDirectory() as tmp:
            sysfs = Path(tmp) / "sysfs"
            dev_usb = Path(tmp) / "dev_usb"
            sysfs.mkdir()
            dev_usb.mkdir()
            _create_mock_sysfs_device(
                sysfs,
                dev_usb,
                "3-1",
                "05ac",
                "1227",
                3,
                11,
                serial="ÉÈÀÜ1234567890",
                node_mode=0o600,
            )
            svc = UsbDetectionService(sysfs_root=sysfs, dev_usb_root=dev_usb, rust_probe_bin=rust_bin)
            apple = svc.scan_apple_devices()
            self.assertEqual(len(apple), 1)
            self.assertEqual(apple[0].source, "rust-usb-probe")
            self.assertEqual(apple[0].vid_pid, "05ac:1227")
            self.assertTrue(apple[0].permission.readable_writable)
            self.assertEqual(apple[0].serial_masked, "ÉÈÀÜ...7890")

    def test_udev_rule_least_privilege_policy(self) -> None:
        rule_path = ROOT / "packaging" / "udev" / "70-rios-dfu-apple-usb.rules"
        self.assertTrue(rule_path.is_file())
        priority = int(rule_path.name.split("-", 1)[0])
        self.assertLess(priority, 73, "Rule priority must be < 73 to run before 73-seat-late.rules")

        active_lines = [
            line.strip()
            for line in rule_path.read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.strip().startswith("#")
        ]
        self.assertEqual(len(active_lines), 3)
        for pid in ("1227", "1281", "1901"):
            self.assertTrue(
                any(f'ATTR{{idProduct}}=="{pid}"' in ln for ln in active_lines),
                f"Missing Apple PID {pid} rule",
            )
        for ln in active_lines:
            self.assertIn('ATTR{idVendor}=="05ac"', ln)
            self.assertIn('TAG+="uaccess"', ln)
            self.assertNotIn("0666", ln)
            self.assertNotIn("0777", ln)
            self.assertNotIn("MODE=", ln)


if __name__ == "__main__":
    unittest.main()
