"""Automated Tests for Dynamic IPSW Manager (Arch macOS Upgrade & Recovery Toolkit v2.0)."""

from __future__ import annotations

from collections import namedtuple
import hashlib
import io
import json
from pathlib import Path
import plistlib
import tempfile
import unittest
import zipfile

from toolkit.ipsw_manager import (
    audit_local_ipsws,
    check_download_disk_space,
    download_ipsw,
    format_signing_status,
    generate_ipsw_report,
    is_verified_apple_cdn_url,
    parse_ipsw_catalog_payload,
    recheck_signing_status,
    search_ipsw_catalog,
    select_ipsw_version,
)

DiskUsage = namedtuple("DiskUsage", ["total", "used", "free"])


def _make_synthetic_ipsw(path: Path, version: str, build_id: str, models: list[str]) -> bytes:
    manifest = {
        "ProductVersion": version,
        "ProductBuildVersion": build_id,
        "SupportedProductTypes": models,
        "BuildIdentities": [{"Info": {"DeviceClass": "j274ap"}}],
    }
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", compression=zipfile.ZIP_STORED) as zf:
        zf.writestr("BuildManifest.plist", plistlib.dumps(manifest))
    data = buf.getvalue()
    path.write_bytes(data)
    return data


class _FakeResponse:
    def __init__(self, data: bytes, status: int = 200, headers: dict[str, str] | None = None) -> None:
        self._buf = io.BytesIO(data)
        self.status = status
        self.headers = headers or {"Accept-Ranges": "bytes"}

    def read(self, size: int = -1) -> bytes:
        return self._buf.read(size)

    def __enter__(self) -> _FakeResponse:
        return self

    def __exit__(self, *args: object) -> None:
        return None


class TestIPSWManager(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _sample_payload(self, ipsw_bytes: bytes | None = None) -> dict:
        size = len(ipsw_bytes) if ipsw_bytes else 20_000_000_000
        sha256 = hashlib.sha256(ipsw_bytes).hexdigest() if ipsw_bytes else "a" * 64
        return {
            "name": "Mac mini (M1, Late 2020)",
            "identifier": "Macmini9,1",
            "firmwares": [
                {
                    "identifier": "Macmini9,1",
                    "version": "15.8.3",
                    "buildid": "24G100",
                    "releasedate": "2026-09-10T17:00:00Z",
                    "filesize": size,
                    "signed": True,
                    "sha256sum": sha256,
                    "url": "https://updates.cdn-apple.com/2026/UniversalMac_15.8.3_24G100_Restore.ipsw",
                },
                {
                    "identifier": "Macmini9,1",
                    "version": "26.7.3",
                    "buildid": "25G200",
                    "releasedate": "2026-11-01T17:00:00Z",
                    "filesize": size,
                    "signed": True,
                    "sha256sum": sha256,
                    "url": "https://updates.cdn-apple.com/2026/UniversalMac_26.7.3_25G200_Restore.ipsw",
                },
                {
                    "identifier": "Macmini9,1",
                    "version": "14.0",
                    "buildid": "23A344",
                    "releasedate": "2023-09-26T17:00:00Z",
                    "filesize": size,
                    "signed": False,
                    "sha256sum": "b" * 64,
                    "url": "https://updates.cdn-apple.com/2023/UniversalMac_14.0_23A344_Restore.ipsw",
                },
            ],
        }

    # 1. Version parsing, sorting & dynamic latest selection
    def test_version_parsing_and_latest_selection(self) -> None:
        res = parse_ipsw_catalog_payload(self._sample_payload(), "Macmini9,1", "https://api.ipsw.me/v4/device/Macmini9,1")
        self.assertEqual(res.status, "VERIFIED")
        self.assertEqual(len(res.entries), 3)
        self.assertEqual(res.latest_compatible.version, "26.7.3")
        self.assertEqual(res.latest_compatible.build_id, "25G200")

        specific = select_ipsw_version(res.entries, build_id="24G100")
        self.assertIsNotNone(specific)
        self.assertEqual(specific.version, "15.8.3")

    # 2. Strict model matching (rejects mismatched model)
    def test_model_mismatch_blocked(self) -> None:
        bad_payload = self._sample_payload()
        bad_payload["identifier"] = "iPhone16,1"
        res = parse_ipsw_catalog_payload(bad_payload, "Macmini9,1", "https://api.ipsw.me/v4/device/Macmini9,1")
        self.assertEqual(res.status, "BLOCKED")
        self.assertEqual(res.error.code, "ERR_IPSW_CAT_002")

    # 3. Apple CDN URL verification
    def test_verified_apple_cdn_url_enforcement(self) -> None:
        self.assertTrue(is_verified_apple_cdn_url("https://updates.cdn-apple.com/path/test.ipsw")[0])
        self.assertFalse(is_verified_apple_cdn_url("http://updates.cdn-apple.com/path/test.ipsw")[0])
        self.assertFalse(is_verified_apple_cdn_url("https://evil-mirror.example.com/test.ipsw")[0])

    # 4. Signing-status uncertainty & recheck
    def test_signing_status_uncertainty_and_recheck(self) -> None:
        self.assertIn("NOT Apple TSS", format_signing_status(True))
        self.assertIn("UNKNOWN", format_signing_status(None))

        def mock_fetcher(_url: str, _timeout: int) -> dict:
            return self._sample_payload()

        signed, label = recheck_signing_status("Macmini9,1", "25G200", fetcher=mock_fetcher)
        self.assertTrue(signed)
        self.assertIn("NOT Apple TSS", label)

        def fail_fetcher(_url: str, _timeout: int) -> dict:
            raise ConnectionError("offline")

        signed_fail, label_fail = recheck_signing_status("Macmini9,1", "25G200", fetcher=fail_fetcher)
        self.assertIsNone(signed_fail)
        self.assertIn("UNKNOWN", label_fail)

    # 5. Disk space check
    def test_disk_space_check_blocks_insufficient_space(self) -> None:
        low_disk = lambda _p: DiskUsage(total=50 * 1024**3, used=45 * 1024**3, free=5 * 1024**3)
        chk = check_download_disk_space(self.tmp_dir, expected_bytes=20 * 1024**3, headroom_gb=2.0, disk_usage_fn=low_disk)
        self.assertFalse(chk.sufficient)
        self.assertEqual(chk.error.code, "ERR_IPSW_DISK_001")

    # 6. Safety controls: approval required, dry-run, untrusted CDN blocked
    def test_download_safety_controls(self) -> None:
        res = parse_ipsw_catalog_payload(self._sample_payload(), "Macmini9,1", "https://api.ipsw.me/v4/device/Macmini9,1")
        entry = res.latest_compatible
        plenty = lambda _p: DiskUsage(total=500 * 1024**3, used=100 * 1024**3, free=400 * 1024**3)

        # Without approval -> BLOCKED
        unapproved = download_ipsw(entry, dest_dir=self.tmp_dir, approved=False, dry_run=False, disk_usage_fn=plenty)
        self.assertFalse(unapproved.ok)
        self.assertEqual(unapproved.error.code, "ERR_IPSW_APPROVAL_001")

        # Dry-run -> safe, no file created
        dry = download_ipsw(entry, dest_dir=self.tmp_dir, approved=True, dry_run=True, disk_usage_fn=plenty)
        self.assertTrue(dry.dry_run)
        self.assertFalse((self.tmp_dir / entry.filename).exists())

    # 7. Download with resume, checksum validation, metadata persistence, and failure handling
    def test_download_resume_and_checksum_validation(self) -> None:
        src_ipsw = self.tmp_dir / "source.ipsw"
        raw = _make_synthetic_ipsw(src_ipsw, "26.7.3", "25G200", ["Macmini9,1"])
        payload = self._sample_payload(ipsw_bytes=raw)
        cat = parse_ipsw_catalog_payload(payload, "Macmini9,1", "https://api.ipsw.me/v4/device/Macmini9,1")
        entry = cat.latest_compatible

        dl_dir = self.tmp_dir / "dl"
        meta_dir = self.tmp_dir / "meta"
        dl_dir.mkdir()
        plenty = lambda _p: DiskUsage(total=100 * 1024**3, used=10 * 1024**3, free=90 * 1024**3)

        # Pre-seed partial .part file to test HTTP 206 resume
        split_at = len(raw) // 2
        (dl_dir / f"{entry.filename}.part").write_bytes(raw[:split_at])

        def fake_urlopen(req, timeout=30):
            rng = req.headers.get("Range")
            self.assertEqual(rng, f"bytes={split_at}-")
            return _FakeResponse(raw[split_at:], status=206)

        dl = download_ipsw(
            entry,
            dest_dir=dl_dir,
            metadata_dir=meta_dir,
            approved=True,
            disk_usage_fn=plenty,
            urlopen_fn=fake_urlopen,
        )
        self.assertTrue(dl.ok)
        self.assertTrue(dl.resumed)
        self.assertEqual(dl.status, "VERIFIED")
        self.assertTrue(Path(dl.destination_path).is_file())
        self.assertTrue(Path(dl.metadata_path).is_file())

        # Download failure preserves .part and returns ERR_IPSW_DL_002
        dl_fail_dir = self.tmp_dir / "dl_fail"
        def broken_urlopen(_req, timeout=30):
            raise ConnectionResetError("connection dropped")

        fail_res = download_ipsw(
            entry,
            dest_dir=dl_fail_dir,
            metadata_dir=meta_dir,
            approved=True,
            disk_usage_fn=plenty,
            urlopen_fn=broken_urlopen,
        )
        self.assertFalse(fail_res.ok)
        self.assertEqual(fail_res.error.code, "ERR_IPSW_DL_002")

    # 8. Local audit (incomplete, corrupted, duplicate, obsolete) + Report generation
    def test_local_audit_and_report_generation(self) -> None:
        dl_dir = self.tmp_dir / "audit_dl"
        dl_dir.mkdir()

        # Valid latest
        raw_latest = _make_synthetic_ipsw(dl_dir / "a_latest.ipsw", "26.7.3", "25G200", ["Macmini9,1"])
        # Duplicate of latest
        (dl_dir / "b_duplicate.ipsw").write_bytes(raw_latest)
        # Incomplete .part
        (dl_dir / "c_partial.ipsw.part").write_bytes(b"partial")
        # Corrupted non-ZIP
        (dl_dir / "d_corrupt.ipsw").write_bytes(b"NOT A ZIP")
        # Obsolete older build
        raw_obsolete = _make_synthetic_ipsw(dl_dir / "e_obsolete.ipsw", "14.0", "23A344", ["Macmini9,1"])

        payload = self._sample_payload(ipsw_bytes=raw_latest)
        payload["firmwares"][2]["filesize"] = len(raw_obsolete)
        cat = parse_ipsw_catalog_payload(
            payload,
            "Macmini9,1",
            "https://api.ipsw.me/v4/device/Macmini9,1",
        )
        findings = audit_local_ipsws(dl_dir, target_model="Macmini9,1", catalog_entries=cat.entries, skip_size_threshold=True)
        cats = {f.filename: f.category for f in findings}
        self.assertEqual(cats["a_latest.ipsw"], "VALID")
        self.assertEqual(cats["b_duplicate.ipsw"], "DUPLICATE")
        self.assertEqual(cats["c_partial.ipsw.part"], "INCOMPLETE")
        self.assertEqual(cats["d_corrupt.ipsw"], "CORRUPTED")
        self.assertEqual(cats["e_obsolete.ipsw"], "OBSOLETE")

        md_p, json_p = generate_ipsw_report(cat, findings, reports_dir=self.tmp_dir)
        self.assertTrue(md_p.is_file())
        self.assertTrue(json_p.is_file())
        parsed = json.loads(json_p.read_text(encoding="utf-8"))
        self.assertEqual(len(parsed["local_audit"]), 5)

    # 9. Catalog network failure handling
    def test_catalog_network_failure(self) -> None:
        def err_fetch(_url: str, _timeout: int) -> dict:
            raise TimeoutError("timed out")

        res = search_ipsw_catalog("Macmini9,1", fetcher=err_fetch)
        self.assertEqual(res.status, "BLOCKED")
        self.assertEqual(res.error.code, "ERR_IPSW_CAT_001")


if __name__ == "__main__":
    unittest.main(verbosity=2)
