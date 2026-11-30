"""Tests for Phases 5, 6 & CLI: Revive, Restore 7-Step Confirmation, Logger Security, Config & CLI."""

from __future__ import annotations

import contextlib
import io
import json
import plistlib
import stat
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu import cli  # noqa: E402
from rios_dfu.config import append_history, load_history, load_settings, save_settings  # noqa: E402
from rios_dfu.logger import DiagnosticLogger, sanitize_log_message  # noqa: E402
from rios_dfu.models import (  # noqa: E402
    AppSettings,
    CheckStatus,
    DeviceIdentity,
    DfuMonitorSnapshot,
    HistoryEntry,
    RestoreConfirmationRecord,
    SupportLevel,
    UsbMode,
)
from rios_dfu.recovery_backend import RecoveryBackend  # noqa: E402


def _make_verified_dfu_snapshot() -> DfuMonitorSnapshot:
    ident = DeviceIdentity(
        connected=True,
        device_name="Mac mini (M1, 2020)",
        product_type="Macmini9,1",
        cpid="0x8103",
        ecid_masked="0x00...BCDE",
        bdid="0x22",
        board_config="j274ap",
        mode_reported="DFU",
        vendor_id="05ac",
        product_id="1227",
        dfu_state=UsbMode.DFU_VERIFIED,
        connection_status="Connected (DFU)",
        verified_by_protocol=True,
        source="irecovery -q",
    )
    return DfuMonitorSnapshot(
        usb_detected=CheckStatus.PASS,
        usb_detected_detail="YES — Apple Mobile Device (05ac:1227)",
        usb_accessible=CheckStatus.PASS,
        usb_accessible_detail="USB Open: YES",
        dfu_verified=CheckStatus.PASS,
        dfu_verified_detail="VERIFIED — Macmini9,1 DFU",
        restore_supported=CheckStatus.BLOCKED,
        restore_supported_detail="EXPERIMENTAL",
        primary_identity=ident,
    )


def _make_valid_ipsw(path: Path) -> None:
    manifest = {
        "ProductVersion": "27.2.1",
        "ProductBuildVersion": "26B131",
        "SupportedProductTypes": ["Macmini9,1"],
    }
    with zipfile.ZipFile(path, "w") as zf:
        zf.writestr("BuildManifest.plist", plistlib.dumps(manifest))


class TestRecoveryAndCli(unittest.TestCase):
    def test_revive_never_substitutes_restore(self) -> None:
        backend = RecoveryBackend()
        with tempfile.TemporaryDirectory() as tmp:
            ipsw = Path(tmp) / "UniversalMac.ipsw"
            _make_valid_ipsw(ipsw)
            with mock.patch("rios_dfu.recovery_backend.libirecovery_has_symbol", return_value=(True, "/usr/local/lib/libirecovery-1.0.so")):
                assessment, report = backend.assess_revive(_make_verified_dfu_snapshot(), ipsw_path=ipsw)
                self.assertEqual(assessment.operation, "revive")
                self.assertEqual(assessment.support_level, SupportLevel.EXPERIMENTAL)
                self.assertFalse(assessment.erases_user_data)
                self.assertTrue(assessment.activation_lock_remains)
                self.assertTrue(assessment.can_proceed_safely)
                self.assertIsNotNone(report)
                assert assessment.cli_preview is not None
                self.assertNotIn(" -e ", assessment.cli_preview)

    def test_restore_7_step_confirmation_gate(self) -> None:
        backend = RecoveryBackend()
        with tempfile.TemporaryDirectory() as tmp:
            ipsw = Path(tmp) / "UniversalMac.ipsw"
            _make_valid_ipsw(ipsw)

            with mock.patch("shutil.which", return_value="/usr/local/bin/idevicerestore"), mock.patch(
                "rios_dfu.recovery_backend.libirecovery_has_symbol",
                return_value=(True, "/usr/local/lib/libirecovery-1.0.so"),
            ):
                assessment, _ = backend.assess_restore(_make_verified_dfu_snapshot(), ipsw_path=ipsw)
                self.assertTrue(assessment.erases_user_data)
                self.assertTrue(assessment.activation_lock_remains)
                self.assertTrue(assessment.can_proceed_safely)

                # Missing data-loss acknowledgement -> rejected
                rec_no_data = RestoreConfirmationRecord(
                    target_device_summary="Macmini9,1",
                    ipsw_path=str(ipsw),
                    ipsw_sha256="abc",
                    acknowledged_data_loss=False,
                    acknowledged_activation_lock=True,
                    typed_confirmation="ERASE MACMINI9,1",
                )
                ok, _ = backend.validate_restore_confirmation(assessment, rec_no_data)
                self.assertFalse(ok)

                # Missing Activation Lock acknowledgement -> rejected
                rec_no_al = RestoreConfirmationRecord(
                    target_device_summary="Macmini9,1",
                    ipsw_path=str(ipsw),
                    ipsw_sha256="abc",
                    acknowledged_data_loss=True,
                    acknowledged_activation_lock=False,
                    typed_confirmation="ERASE MACMINI9,1",
                )
                ok, _ = backend.validate_restore_confirmation(assessment, rec_no_al)
                self.assertFalse(ok)

                # Wrong phrase -> rejected
                rec_bad_phrase = RestoreConfirmationRecord(
                    target_device_summary="Macmini9,1",
                    ipsw_path=str(ipsw),
                    ipsw_sha256="abc",
                    acknowledged_data_loss=True,
                    acknowledged_activation_lock=True,
                    typed_confirmation="erase macmini9,1",
                )
                ok, _ = backend.validate_restore_confirmation(assessment, rec_bad_phrase)
                self.assertFalse(ok)

                # Exact valid 7-step confirmation -> accepted (manual-only)
                rec_ok = RestoreConfirmationRecord(
                    target_device_summary="Macmini9,1",
                    ipsw_path=str(ipsw),
                    ipsw_sha256="abc",
                    acknowledged_data_loss=True,
                    acknowledged_activation_lock=True,
                    typed_confirmation="ERASE MACMINI9,1",
                )
                ok, msg = backend.validate_restore_confirmation(assessment, rec_ok)
                self.assertTrue(ok)
                self.assertIn("never auto-executed", msg)

    def test_logger_redaction_and_0600_permissions(self) -> None:
        cleaned = sanitize_log_message(
            "Auth password=supersecret token=abc123 user@example.com ghp_1234567890abcdef"
        )
        self.assertNotIn("supersecret", cleaned)
        self.assertNotIn("abc123", cleaned)
        self.assertNotIn("user@example.com", cleaned)
        self.assertNotIn("ghp_1234567890abcdef", cleaned)

        with tempfile.TemporaryDirectory() as tmp:
            log_file = Path(tmp) / "diagnostics.jsonl"
            logger = DiagnosticLogger(log_path=log_file)
            logger.info("test", "api_key=MYSECRETKEY123 hello")
            mode = stat.S_IMODE(log_file.stat().st_mode)
            self.assertEqual(mode, 0o600)
            tail = logger.read_persisted_tail(limit=5)
            self.assertEqual(len(tail), 1)
            self.assertNotIn("MYSECRETKEY123", tail[0].message)

    def test_config_and_history_roundtrip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg_path = Path(tmp) / "settings.json"
            hist_path = Path(tmp) / "history.json"
            s = AppSettings(theme="light", target_model="Macmini9,1", download_dir=tmp, poll_interval_ms=3000)
            save_settings(s, cfg_path)
            loaded = load_settings(cfg_path)
            self.assertEqual(loaded.theme, "light")
            self.assertEqual(loaded.poll_interval_ms, 3000)

            append_history(
                HistoryEntry(
                    timestamp="2026-11-28T00:00:00Z",
                    operation="revive_check",
                    target="Macmini9,1",
                    status="BLOCKED",
                    detail="No device connected",
                ),
                path=hist_path,
            )
            hist = load_history(hist_path)
            self.assertEqual(len(hist), 1)
            self.assertEqual(hist[0].operation, "revive_check")

    def test_cli_commands_json_output(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipsw = Path(tmp) / "Mock_Macmini9_1.ipsw"
            _make_valid_ipsw(ipsw)

            commands = [
                ["--json", "status"],
                ["--json", "detect"],
                ["--json", "inspect"],
                ["--json", "firmware", "verify", str(ipsw)],
                ["--json", "revive", "--check"],
                ["--json", "restore", "--check"],
                ["--json", "logs", "--tail", "5"],
            ]
            for argv in commands:
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rc = cli.main(argv)
                self.assertEqual(rc, 0, f"CLI failed for {argv}")
                parsed = json.loads(buf.getvalue())
                self.assertIsNotNone(parsed)


if __name__ == "__main__":
    unittest.main()
