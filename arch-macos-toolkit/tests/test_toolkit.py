"""Comprehensive Automated Test Suite for Arch macOS Upgrade & Recovery Toolkit v2.0.

Covers all 14 required test areas (Section 8) without requiring a connected Mac
and without executing any destructive operations.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import plistlib
import tempfile
import unittest
import zipfile

from toolkit import load_settings, validate_settings
from toolkit.compatibility import assess_upgrade_readiness
from toolkit.dependencies import inspect_dependencies
from toolkit.dfu_diagnostics import diagnose_dfu
from toolkit.installer_inspector import compute_sha256, inspect_installer_file
from toolkit.logger import ToolkitError, redact_secrets
from toolkit.macos_versions import (
    parse_apple_security_releases_html,
    research_latest_macos,
)
from toolkit.recovery_planner import get_activation_lock_diagnostics, get_recovery_workflows
from toolkit.reporting import generate_full_report
from toolkit.safety import (
    CONFIRMATION_PHRASE,
    RestoreGateInput,
    evaluate_restore_safety,
    guard_no_automatic_disk_format,
    request_approval,
    verify_confirmation_phrase,
)
from toolkit.system_info import (
    collect_system_diagnostics,
    detect_arch_linux,
    identify_current_macos,
)
from toolkit.usb_detector import parse_lsusb_output, scan_usb_devices


class TestArchMacOSToolkit(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    # 1. Arch Linux detection
    def test_arch_linux_detection(self) -> None:
        arch_file = self.tmp_dir / "os-arch"
        arch_file.write_text('NAME="Arch Linux"\nPRETTY_NAME="Arch Linux"\nID=arch\n', encoding="utf-8")
        is_arch, name, distro_id = detect_arch_linux(arch_file)
        self.assertTrue(is_arch)
        self.assertEqual(name, "Arch Linux")
        self.assertEqual(distro_id, "arch")

        other_file = self.tmp_dir / "os-debian"
        other_file.write_text('NAME="Debian"\nID=debian\n', encoding="utf-8")
        is_arch2, _, distro_id2 = detect_arch_linux(other_file)
        self.assertFalse(is_arch2)
        self.assertEqual(distro_id2, "debian")

    # 2. Dependency availability
    def test_dependency_availability_report(self) -> None:
        dep = inspect_dependencies(include_arch_packages=False)
        lib_names = {item.name for item in dep.libraries}
        bin_names = {item.name for item in dep.binaries}
        self.assertIn("libusb", lib_names)
        self.assertIn("libplist", lib_names)
        self.assertIn("libirecovery", lib_names)
        self.assertIn("idevicerestore", bin_names)
        self.assertTrue(len(dep.dry_run_plan) >= 1)

    # 3. macOS version parsing (including beta filtering)
    def test_macos_version_parsing_filters_betas(self) -> None:
        sample_html = """
        <html><body>
          <td>macOS Tahoe 26.7.3</td>
          <td>macOS Sequoia 15.8.3</td>
          <td>macOS Future 27.0 beta 1</td>
          <td>macOS Sonoma 14.7.5</td>
        </body></html>
        """
        releases = parse_apple_security_releases_html(sample_html, allow_beta=False)
        versions = [r.version for r in releases]
        self.assertEqual(versions[0], "26.7.3")
        self.assertIn("15.8.3", versions)
        self.assertNotIn("27.0", versions)

    # 4. Official source failures
    def test_official_source_failure_handling(self) -> None:
        def broken_fetcher(_url: str, _timeout: int) -> str:
            raise ConnectionError("Simulated Apple support outage")

        res = research_latest_macos(target_model="Macmini9,1", fetcher=broken_fetcher)
        self.assertEqual(res.verification_status, "BLOCKED")
        self.assertIsNone(res.latest_major_release)
        self.assertIsNotNone(res.error)
        self.assertEqual(res.error.code, "ERR_NET_APPLE_001")

    # 5. Compatibility matching
    def test_compatibility_matching(self) -> None:
        def mock_fetcher(url: str, _timeout: int) -> str:
            if "100100" in url:
                return "macOS Tahoe 26.7.3 and macOS Sequoia 15.8.3"
            return "Mac mini (2020) and later are compatible."

        vr = research_latest_macos(target_model="Macmini9,1", fetcher=mock_fetcher)
        self.assertEqual(vr.verification_status, "VERIFIED")
        self.assertTrue(vr.target_listed_compatible)

        readiness = assess_upgrade_readiness(
            target_model="Macmini9,1",
            current_macos="14.6.1",
            version_research=vr,
        )
        self.assertEqual(readiness.status, "VERIFIED")
        self.assertTrue(readiness.upgrade_needed)

        unknown_readiness = assess_upgrade_readiness(
            target_model="UnknownMac99,9",
            current_macos="14.6.1",
            version_research=vr,
        )
        self.assertEqual(unknown_readiness.status, "UNSUPPORTED")

    # 6. Invalid and incomplete installer files
    def test_invalid_and_incomplete_installer_files(self) -> None:
        # Missing file
        missing = inspect_installer_file(self.tmp_dir / "missing.ipsw")
        self.assertEqual(missing.status, "BLOCKED")
        self.assertFalse(missing.exists)

        # Empty (0-byte incomplete) file
        empty = self.tmp_dir / "incomplete.ipsw"
        empty.write_bytes(b"")
        res_empty = inspect_installer_file(empty)
        self.assertEqual(res_empty.status, "BLOCKED")
        self.assertEqual(res_empty.error.code, "ERR_INST_002")

        # Spoofed non-ZIP file named .ipsw
        fake = self.tmp_dir / "UniversalMac_15.8.3_Restore.ipsw"
        fake.write_bytes(b"NOT A ZIP ARCHIVE")
        res_fake = inspect_installer_file(fake, skip_size_threshold=True)
        self.assertEqual(res_fake.status, "BLOCKED")
        self.assertEqual(res_fake.error.code, "ERR_IPSW_005")

        # Valid synthetic IPSW for Macmini9,1 vs incompatible iPhone IPSW
        good_ipsw = self.tmp_dir / "good.ipsw"
        manifest = {
            "ProductVersion": "15.8.3",
            "ProductBuildVersion": "24G100",
            "SupportedProductTypes": ["Macmini9,1"],
            "BuildIdentities": [{"Info": {"DeviceClass": "j274ap"}}],
        }
        with zipfile.ZipFile(good_ipsw, "w") as zf:
            zf.writestr("BuildManifest.plist", plistlib.dumps(manifest))

        res_good = inspect_installer_file(good_ipsw, target_model="Macmini9,1", skip_size_threshold=True)
        self.assertEqual(res_good.status, "VERIFIED")
        self.assertTrue(res_good.archive_integrity_ok)
        self.assertTrue(res_good.metadata["target_model_compatible"])

        res_mismatch = inspect_installer_file(good_ipsw, target_model="Mac16,10", skip_size_threshold=True)
        self.assertEqual(res_mismatch.status, "UNSUPPORTED")

    # 7. SHA-256 verification
    def test_sha256_verification(self) -> None:
        sample = self.tmp_dir / "sample.dmg"
        payload = b"legitimate-test-payload"
        sample.write_bytes(payload)
        expected = hashlib.sha256(payload).hexdigest()

        self.assertEqual(compute_sha256(sample), expected)

        ok_res = inspect_installer_file(sample, expected_sha256=expected)
        self.assertEqual(ok_res.status, "VERIFIED")
        self.assertEqual(ok_res.sha256, expected)

        bad_res = inspect_installer_file(sample, expected_sha256="0" * 64)
        self.assertEqual(bad_res.status, "BLOCKED")
        self.assertEqual(bad_res.error.code, "ERR_INST_003")

    # 8. USB enumeration parsing
    def test_usb_enumeration_parsing(self) -> None:
        sample_lsusb = "\n".join(
            [
                "Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub",
                "Bus 002 Device 005: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)",
                "Bus 002 Device 006: ID 05ac:1281 Apple, Inc. Recovery Mode",
            ]
        )
        devices = parse_lsusb_output(sample_lsusb)
        self.assertEqual(len(devices), 3)
        self.assertEqual(devices[1].candidate_mode, "DFU_CANDIDATE")
        self.assertEqual(devices[2].candidate_mode, "RECOVERY_CANDIDATE")

        scan = scan_usb_devices(lsusb_output_override=sample_lsusb)
        self.assertEqual(len(scan.apple_candidates), 2)

    # 9. Unsupported DFU devices
    def test_unsupported_dfu_device_rejected(self) -> None:
        lsusb_dfu = "Bus 002 Device 005: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)"
        scan = scan_usb_devices(lsusb_output_override=lsusb_dfu)
        irec_iphone = "CPID: 0x8110\nBDID: 0x0e\nECID: 0x0011223344556677\nPRODUCT: iPhone14,5\nMODE: DFU\n"

        diag = diagnose_dfu(
            target_model="Macmini9,1",
            usb_scan=scan,
            irecovery_output_override=irec_iphone,
            libirecovery_support_override=(True, "/usr/local/lib/libirecovery.so"),
        )
        self.assertTrue(diag.usb_dfu_detected)
        self.assertFalse(diag.exact_target_match)
        self.assertEqual(diag.restore_capability_status, "UNSUPPORTED")
        self.assertIsNotNone(diag.error)
        self.assertEqual(diag.error.code, "ERR_DFU_TARGET_005")

    # 10. Dry-run mode
    def test_dry_run_blocks_execution(self) -> None:
        self.assertFalse(request_approval("Install packages?", dry_run=True))

        decision = evaluate_restore_safety(
            RestoreGateInput(
                target_model_expected="Macmini9,1",
                detected_model="Macmini9,1",
                upstream_dfu_verified=True,
                installer_verified=True,
                dependencies_verified=True,
                backup_confirmed=True,
                restore_mode_enabled=True,
                confirmation_phrase=CONFIRMATION_PHRASE,
                dry_run=True,
            )
        )
        self.assertFalse(decision.allowed)
        self.assertIn("DRY-RUN", decision.summary)

    # 11. Safety confirmation & raw disk guard
    def test_safety_confirmation_and_disk_guard(self) -> None:
        self.assertTrue(verify_confirmation_phrase("ERASE AND RESTORE MAC"))
        self.assertFalse(verify_confirmation_phrase("erase and restore mac"))
        self.assertFalse(verify_confirmation_phrase("yes"))

        disk_err = guard_no_automatic_disk_format("/dev/sda")
        self.assertIsNotNone(disk_err)
        self.assertEqual(disk_err.code, "ERR_SAFE_DISK_001")
        self.assertIsNone(guard_no_automatic_disk_format("/home/user/test.ipsw"))

        blocked = evaluate_restore_safety(
            RestoreGateInput(
                target_model_expected="Macmini9,1",
                detected_model="Macmini9,1",
                upstream_dfu_verified=True,
                installer_verified=True,
                dependencies_verified=True,
                backup_confirmed=True,
                restore_mode_enabled=False,
                confirmation_phrase=CONFIRMATION_PHRASE,
            )
        )
        self.assertFalse(blocked.allowed)
        self.assertTrue(any(e.code == "ERR_SAFE_MODE_001" for e in blocked.errors))

    # 12. Report generation
    def test_report_generation(self) -> None:
        sys_diag = collect_system_diagnostics(check_network=False, target_path=self.tmp_dir)
        ident = identify_current_macos(manual_model="Macmini9,1", manual_version="15.1", host_system_override="Linux")
        readiness = assess_upgrade_readiness(target_model="Macmini9,1", current_macos="15.1")
        dep = inspect_dependencies(include_arch_packages=False)
        usb = scan_usb_devices(lsusb_output_override="Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub")
        dfu = diagnose_dfu(target_model="Macmini9,1", usb_scan=usb, libirecovery_support_override=(True, "/mock/lib.so"))

        md_path, json_path = generate_full_report(
            sys_diag=sys_diag,
            target_identity=ident,
            version_research=None,
            readiness=readiness,
            installer_result=None,
            dep_report=dep,
            usb_scan=usb,
            dfu_diag=dfu,
            reports_dir=self.tmp_dir,
        )
        self.assertTrue(md_path.is_file())
        self.assertTrue(json_path.is_file())
        parsed = json.loads(json_path.read_text(encoding="utf-8"))
        self.assertEqual(parsed["toolkit_version"], "2.0.0")
        self.assertFalse(parsed["activation_lock"]["bypass_supported"])

    # 13. Error handling & recovery planner
    def test_error_handling_and_recovery_workflows(self) -> None:
        err = ToolkitError(
            code="ERR_TEST_999",
            cause="Synthetic failure with token=ghp_1234567890123456789012345",
            diagnostic_cmd="echo diag",
            recovery="Safe recovery step",
            status="BLOCKED",
        )
        formatted = err.format_text()
        self.assertIn("ERR_TEST_999", formatted)
        self.assertIn("Diagnostic Command:", formatted)
        self.assertIn("Safe Recovery:", formatted)
        self.assertNotIn("ghp_1234567890123456789012345", formatted)

        workflows = get_recovery_workflows("Macmini9,1")
        self.assertEqual(len(workflows), 7)
        act = get_activation_lock_diagnostics()
        self.assertFalse(act["bypass_supported"])

    # 14. Secret redaction
    def test_secret_redaction(self) -> None:
        raw = (
            "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret "
            "api_key=supersecret123 "
            "user@example.com "
            "ghp_abcdefghijklmnopqrstuvwxyz123456 "
            "sk-1234567890abcdef123456"
        )
        redacted = redact_secrets(raw)
        self.assertNotIn("eyJhbGciOiJIUzI1NiJ9.secret", redacted)
        self.assertNotIn("supersecret123", redacted)
        self.assertNotIn("user@example.com", redacted)
        self.assertNotIn("ghp_abcdefghijklmnopqrstuvwxyz123456", redacted)
        self.assertNotIn("sk-1234567890abcdef123456", redacted)
        self.assertIn("[REDACTED]", redacted)
        self.assertIn("[REDACTED_EMAIL]", redacted)

    # 15. Configuration validation
    def test_config_validation(self) -> None:
        settings = load_settings()
        self.assertEqual(validate_settings(settings), [])

        bad = json.loads(json.dumps(settings))
        bad["safety"]["allow_automatic_disk_selection"] = True
        bad["apple_sources"]["security_releases_url"] = "http://untrusted.example.com"
        errs = validate_settings(bad)
        self.assertGreaterEqual(len(errs), 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)
