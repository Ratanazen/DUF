"""Integration tests (SIMULATED): USB enumeration -> disconnect -> reconnect -> DFU verification,
resumable IPSW download + SHA-256 verification, permission handling, and 7-step restore safety gate."""

from __future__ import annotations

import hashlib
import io
import os
import plistlib
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.controller import ApplicationController  # noqa: E402
from rios_dfu.models import CheckStatus, FirmwareEntry, RestoreConfirmationRecord, UsbMode  # noqa: E402
from rios_dfu.usb_service import UsbDetectionService  # noqa: E402


class _FakeHttpResponse:
    def __init__(self, payload: bytes, status: int = 200) -> None:
        self._buf = io.BytesIO(payload)
        self.status = status
        self.headers = {"Content-Length": str(len(payload))}

    def read(self, n: int = -1) -> bytes:
        return self._buf.read(n)

    def __enter__(self) -> "_FakeHttpResponse":
        return self

    def __exit__(self, *_args: object) -> None:
        return None


def _make_mock_ipsw_bytes(models: list[str]) -> bytes:
    buf = io.BytesIO()
    manifest = {
        "ProductVersion": "15.6.1",
        "ProductBuildVersion": "24G90",
        "SupportedProductTypes": models,
    }
    with zipfile.ZipFile(buf, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("BuildManifest.plist", plistlib.dumps(manifest))
    return buf.getvalue()


class TestIntegrationWorkflows(unittest.TestCase):
    def test_simulated_usb_connect_disconnect_reconnect_and_permission_flow(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            sysfs = p / "sysfs"
            dev_usb = p / "dev_usb"
            sysfs.mkdir()
            dev_usb.mkdir()

            ctrl = ApplicationController(
                settings_path=p / "settings.json",
                history_path=p / "history.json",
                log_path=p / "diag.jsonl",
                usb_service=UsbDetectionService(sysfs_root=sysfs, dev_usb_root=dev_usb),
            )

            # 1. Start disconnected
            s0 = ctrl.monitor_snapshot()
            self.assertEqual(s0.usb_detected, CheckStatus.NOT_TESTED)

            # 2. Simulate Mac mini M1 plugging in with DFU PID 1227 + EACCES (0444)
            d1 = sysfs / "3-1"
            (d1 / "3-1:1.0").mkdir(parents=True)
            (d1 / "idVendor").write_text("05ac\n", encoding="utf-8")
            (d1 / "idProduct").write_text("1227\n", encoding="utf-8")
            (d1 / "busnum").write_text("3\n", encoding="utf-8")
            (d1 / "devnum").write_text("4\n", encoding="utf-8")
            (d1 / "3-1:1.0" / "bInterfaceClass").write_text("fe\n", encoding="utf-8")
            (d1 / "3-1:1.0" / "bInterfaceSubClass").write_text("01\n", encoding="utf-8")
            (d1 / "3-1:1.0" / "bInterfaceProtocol").write_text("02\n", encoding="utf-8")
            node = dev_usb / "003" / "004"
            node.parent.mkdir(parents=True, exist_ok=True)
            node.write_bytes(b"")
            os.chmod(node, 0o444)

            try:
                with mock.patch("shutil.which", return_value=None):
                    s1 = ctrl.monitor_snapshot()
                    self.assertEqual(s1.usb_detected, CheckStatus.PASS)
                    if os.geteuid() != 0:
                        self.assertEqual(s1.usb_accessible, CheckStatus.BLOCKED)
                    self.assertTrue(s1.apple_devices[0].has_dfu_usb_interface)

                # 3. Simulate disconnect
                for f in (d1 / "3-1:1.0").iterdir():
                    f.unlink()
                (d1 / "3-1:1.0").rmdir()
                for f in d1.iterdir():
                    f.unlink()
                d1.rmdir()
                s2 = ctrl.monitor_snapshot()
                self.assertEqual(s2.usb_detected, CheckStatus.NOT_TESTED)
                self.assertTrue(any(e.event_type == "disconnected" for e in ctrl.events))

                # 4. Simulate reconnect on Bus 003 Dev 005 with uaccess R/W (0600) + verified irecovery -q
                d2 = sysfs / "3-2"
                d2.mkdir()
                (d2 / "idVendor").write_text("05ac\n", encoding="utf-8")
                (d2 / "idProduct").write_text("1227\n", encoding="utf-8")
                (d2 / "busnum").write_text("3\n", encoding="utf-8")
                (d2 / "devnum").write_text("5\n", encoding="utf-8")
                node2 = dev_usb / "003" / "005"
                node2.write_bytes(b"")
                os.chmod(node2, 0o600)

                irec_ok = subprocess.CompletedProcess(
                    args=["irecovery", "-q"],
                    returncode=0,
                    stdout="CPID: 0x8103\nBDID: 0x22\nECID: 0x0011223344556677\nMODE: DFU\nPRODUCT: Macmini9,1\nMODEL: j274ap\n",
                    stderr="",
                )
                with mock.patch("shutil.which", return_value="/usr/local/bin/irecovery"), mock.patch(
                    "subprocess.run", return_value=irec_ok
                ):
                    s3 = ctrl.monitor_snapshot()
                    self.assertEqual(s3.usb_detected, CheckStatus.PASS)
                    self.assertEqual(s3.usb_accessible, CheckStatus.PASS)
                    self.assertEqual(s3.dfu_verified, CheckStatus.PASS)
                    self.assertTrue(any(e.event_type == "reconnected" for e in ctrl.events))
                    assert s3.primary_identity is not None
                    self.assertEqual(s3.primary_identity.product_type, "Macmini9,1")
                    self.assertEqual(s3.primary_identity.dfu_state, UsbMode.DFU_VERIFIED)
            finally:
                if node.exists():
                    os.chmod(node, 0o600)

    def test_simulated_resumable_download_verify_and_restore_gate(self) -> None:
        raw_ipsw = _make_mock_ipsw_bytes(["Macmini9,1"])
        digest = hashlib.sha256(raw_ipsw).hexdigest()
        split_at = len(raw_ipsw) // 2

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            dl_dir = p / "ipsw"
            dl_dir.mkdir()
            part_file = dl_dir / "UniversalMac_15.6.1_24G90_Restore.ipsw.part"
            part_file.write_bytes(raw_ipsw[:split_at])

            entry = FirmwareEntry(
                identifier="Macmini9,1",
                version="15.6.1",
                build_id="24G90",
                filename="UniversalMac_15.6.1_24G90_Restore.ipsw",
                download_url="https://updates.cdn-apple.com/2025/UniversalMac_15.6.1_24G90_Restore.ipsw",
                size_bytes=len(raw_ipsw),
                sha256=digest,
                catalog_signed=True,
                is_apple_cdn=True,
            )

            ctrl = ApplicationController(
                settings_path=p / "settings.json",
                history_path=p / "history.json",
                log_path=p / "diag.jsonl",
                usb_service=UsbDetectionService(sysfs_root=p / "sysfs", dev_usb_root=p / "dev"),
            )

            progress_ticks: list[tuple[int, int]] = []
            with mock.patch(
                "rios_dfu.firmware_manager.query_disk_space_bytes",
                return_value=(100 * 1024**3, 50 * 1024**3),
            ), mock.patch(
                "urllib.request.urlopen",
                return_value=_FakeHttpResponse(raw_ipsw[split_at:], status=206),
            ):
                saved = ctrl.firmware_manager.download_ipsw(
                    entry, dl_dir, progress_cb=lambda d, t: progress_ticks.append((d, t))
                )

            self.assertTrue(saved.is_file())
            self.assertFalse(part_file.exists())
            self.assertGreaterEqual(len(progress_ticks), 1)
            self.assertEqual(progress_ticks[-1][0], len(raw_ipsw))

            rep = ctrl.verify_firmware(saved, expected_sha256=digest, compute_hash=True)
            self.assertTrue(rep.valid)
            self.assertTrue(rep.sha256_matched)
            self.assertEqual(rep.product_version, "15.6.1")

            # Verify Restore Gate blocks when no real DFU device connected even with valid IPSW
            assessment, _ = ctrl.check_restore(saved)
            self.assertFalse(assessment.can_proceed_safely)
            rec = RestoreConfirmationRecord(
                target_device_summary="Macmini9,1",
                ipsw_path=str(saved),
                ipsw_sha256=digest,
                acknowledged_data_loss=True,
                acknowledged_activation_lock=True,
                typed_confirmation="ERASE MACMINI9,1",
            )
            ok, msg = ctrl.recovery_backend.validate_restore_confirmation(assessment, rec)
            self.assertFalse(ok)
            self.assertIn("blocked", msg.lower())


if __name__ == "__main__":
    unittest.main()
