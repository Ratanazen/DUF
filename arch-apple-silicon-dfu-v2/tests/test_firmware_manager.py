"""Tests for Phase 4: IPSW Catalog, Apple CDN Trust, SHA-256, BuildManifest Compatibility & Disk Space."""

from __future__ import annotations

import hashlib
import json
import plistlib
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.firmware_manager import (  # noqa: E402
    FirmwareManager,
    is_trusted_apple_cdn_url,
    parse_ipsw_me_catalog,
    sanitize_filename,
    verify_ipsw_file,
)
from rios_dfu.models import FirmwareEntry  # noqa: E402


def build_mock_ipsw(path: Path, models: list[str], version: str = "15.6.1", build: str = "24G90") -> str:
    manifest = {
        "ProductVersion": version,
        "ProductBuildVersion": build,
        "SupportedProductTypes": models,
    }
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("BuildManifest.plist", plistlib.dumps(manifest))
        zf.writestr("Restore.plist", plistlib.dumps({"ProductVersion": version}))
    return hashlib.sha256(path.read_bytes()).hexdigest()


class TestFirmwareManager(unittest.TestCase):
    def test_apple_cdn_validation_and_filename_sanitization(self) -> None:
        self.assertTrue(
            is_trusted_apple_cdn_url("https://updates.cdn-apple.com/2026/UniversalMac_27.2.1_Restore.ipsw")
        )
        self.assertTrue(is_trusted_apple_cdn_url("https://swcdn.apple.com/content/test.ipsw"))
        self.assertFalse(is_trusted_apple_cdn_url("https://updates.cdn-apple.com.evil.example/bad.ipsw"))
        self.assertFalse(is_trusted_apple_cdn_url("ftp://updates.cdn-apple.com/bad.ipsw"))
        self.assertFalse(is_trusted_apple_cdn_url("https://mirror.example.org/custom.ipsw"))

        self.assertEqual(sanitize_filename("UniversalMac_15.6.1_Restore.ipsw"), "UniversalMac_15.6.1_Restore.ipsw")
        for bad in ("../evil.ipsw", "sub/file.ipsw", "sub\\file.ipsw", ""):
            with self.assertRaises(ValueError):
                sanitize_filename(bad)

    def test_parse_ipsw_me_catalog(self) -> None:
        payload = json.dumps(
            {
                "name": "Mac mini (M1, 2020)",
                "identifier": "Macmini9,1",
                "firmwares": [
                    {
                        "identifier": "Macmini9,1",
                        "version": "27.2.1",
                        "buildid": "26B131",
                        "url": "https://updates.cdn-apple.com/2026/UniversalMac_27.2.1_26B131_Restore.ipsw",
                        "filesize": 25600000000,
                        "sha256sum": "A" * 64,
                        "releasedate": "2026-11-09T18:00:00Z",
                        "signed": True,
                    }
                ],
            }
        )
        entries = parse_ipsw_me_catalog(payload, "Macmini9,1")
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0].version, "27.2.1")
        self.assertEqual(entries[0].build_id, "26B131")
        self.assertTrue(entries[0].is_apple_cdn)
        self.assertTrue(entries[0].catalog_signed)
        self.assertEqual(entries[0].sha256, "a" * 64)

    def test_verify_valid_ipsw_and_sha256_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipsw = Path(tmp) / "UniversalMac_15.6.1_24G90_Restore.ipsw"
            digest = build_mock_ipsw(ipsw, ["Macmini9,1", "MacBookAir10,1"])

            ok = verify_ipsw_file(ipsw, target_model="Macmini9,1", expected_sha256=digest)
            self.assertTrue(ok.valid)
            self.assertTrue(ok.zip_valid)
            self.assertTrue(ok.has_build_manifest)
            self.assertTrue(ok.compatible_with_target)
            self.assertTrue(ok.sha256_matched)
            self.assertEqual(ok.product_version, "15.6.1")
            self.assertEqual(ok.build_version, "24G90")

            bad_sha = verify_ipsw_file(ipsw, target_model="Macmini9,1", expected_sha256="0" * 64)
            self.assertFalse(bad_sha.valid)
            self.assertFalse(bad_sha.sha256_matched)
            self.assertTrue(any("SHA-256 mismatch" in e for e in bad_sha.errors))

    def test_reject_incompatible_model_pkg_aria2_and_corrupt_zip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            # 1. Incompatible model
            incompat = Path(tmp) / "OtherMac.ipsw"
            build_mock_ipsw(incompat, ["MacBookPro18,1"])
            rep_incompat = verify_ipsw_file(incompat, target_model="Macmini9,1", compute_hash=False)
            self.assertFalse(rep_incompat.valid)
            self.assertFalse(rep_incompat.compatible_with_target)

            # 2. .pkg installer rejected
            pkg = Path(tmp) / "InstallAssistant.pkg"
            pkg.write_bytes(b"not an ipsw")
            rep_pkg = verify_ipsw_file(pkg, target_model="Macmini9,1", compute_hash=False)
            self.assertFalse(rep_pkg.valid)
            self.assertTrue(any(".pkg" in e for e in rep_pkg.errors))

            # 3. Companion .aria2 incomplete download detected
            aria_ipsw = Path(tmp) / "Incomplete.ipsw"
            build_mock_ipsw(aria_ipsw, ["Macmini9,1"])
            Path(f"{aria_ipsw}.aria2").write_bytes(b"aria2-state")
            rep_aria = verify_ipsw_file(aria_ipsw, target_model="Macmini9,1", compute_hash=False)
            self.assertFalse(rep_aria.valid)
            self.assertTrue(any("aria2" in e for e in rep_aria.errors))

            # 4. Corrupt ZIP
            corrupt = Path(tmp) / "Corrupt.ipsw"
            corrupt.write_bytes(b"PK\x03\x04truncated")
            rep_bad = verify_ipsw_file(corrupt, target_model="Macmini9,1", compute_hash=False)
            self.assertFalse(rep_bad.valid)
            self.assertFalse(rep_bad.zip_valid)

    def test_download_blocks_untrusted_host_and_low_disk_space(self) -> None:
        mgr = FirmwareManager()
        with tempfile.TemporaryDirectory() as tmp:
            untrusted = FirmwareEntry(
                identifier="Macmini9,1",
                version="15.6.1",
                build_id="24G90",
                filename="bad.ipsw",
                download_url="https://untrusted.example.com/bad.ipsw",
                size_bytes=1024,
                is_apple_cdn=False,
            )
            with self.assertRaises(ValueError):
                mgr.download_ipsw(untrusted, Path(tmp))

            huge = FirmwareEntry(
                identifier="Macmini9,1",
                version="27.2.1",
                build_id="26B131",
                filename="UniversalMac_27.2.1_26B131_Restore.ipsw",
                download_url="https://updates.cdn-apple.com/UniversalMac_27.2.1_26B131_Restore.ipsw",
                size_bytes=25 * 1024**3,
                is_apple_cdn=True,
            )
            with mock.patch("rios_dfu.firmware_manager.query_disk_space_bytes", return_value=(100 * 1024**3, 1 * 1024**3)):
                with self.assertRaises(OSError):
                    mgr.download_ipsw(huge, Path(tmp))


if __name__ == "__main__":
    unittest.main()
