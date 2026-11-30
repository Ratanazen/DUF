"""Phase 6: IPSW Firmware Manager (Catalog Discovery, Sequoia 15 Filtering, Signing Status,
Resumable Apple CDN Download, Storage Verification, SHA-256 & BuildManifest Compatibility).

Enforces trusted Apple CDN URLs, blocks unsigned/modified firmware, detects incomplete
`.aria2`/`.part` sparse downloads, checks disk space before downloading, and never assumes
an IPSW is installable merely because it downloaded successfully.
"""

from __future__ import annotations

import hashlib
import json
import plistlib
import shutil
import threading
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path
from typing import Callable, Optional

from .logger import DiagnosticLogger
from .models import FirmwareEntry, FirmwareVerificationReport

TRUSTED_APPLE_CDN_SUFFIXES = (
    "updates.cdn-apple.com",
    "swcdn.apple.com",
    "appldnld.apple.com",
    "mesu.apple.com",
)


def is_trusted_apple_cdn_url(url: str) -> bool:
    try:
        parsed = urllib.parse.urlparse(url)
    except ValueError:
        return False
    if parsed.scheme not in ("https", "http") or not parsed.hostname:
        return False
    host = parsed.hostname.lower()
    return any(host == suffix or host.endswith(f".{suffix}") for suffix in TRUSTED_APPLE_CDN_SUFFIXES)


def sanitize_filename(name: str) -> str:
    clean = name.strip()
    if not clean or "/" in clean or "\\" in clean or ".." in clean:
        raise ValueError(f"Unsafe firmware filename rejected: {name!r}")
    return clean


def signing_status_label(entry: FirmwareEntry) -> str:
    if entry.catalog_signed is True:
        return "Catalog-Signed (live Apple TSS still required at restore)"
    if entry.catalog_signed is False:
        return "UNSIGNED (BLOCKED — not installable)"
    return "Signing Status Unknown (verify before use)"


def filter_catalog(
    entries: list[FirmwareEntry],
    major_version: Optional[str] = None,
    signed_only: bool = False,
    apple_cdn_only: bool = True,
) -> list[FirmwareEntry]:
    """Filter IPSW catalog by macOS major version (e.g. '15' for Sequoia), signing, and Apple CDN."""
    result: list[FirmwareEntry] = []
    norm_major = (major_version or "").strip().lower()
    for e in entries:
        if apple_cdn_only and not e.is_apple_cdn:
            continue
        if signed_only and e.catalog_signed is not True:
            continue
        if norm_major and norm_major != "all":
            ver_major = e.version.split(".", 1)[0].strip().lower()
            if ver_major != norm_major:
                continue
        result.append(e)
    return result


def select_firmware_entry(
    entries: list[FirmwareEntry],
    version: Optional[str] = None,
    build_id: Optional[str] = None,
    major_version: Optional[str] = "15",
    require_signed: bool = True,
) -> FirmwareEntry:
    """Select an official compatible IPSW entry (defaults to latest signed macOS Sequoia 15)."""
    candidates = filter_catalog(
        entries,
        major_version=None if (version or build_id) else major_version,
        signed_only=False,
        apple_cdn_only=True,
    )
    if version:
        candidates = [e for e in candidates if e.version == version.strip()]
    if build_id:
        candidates = [e for e in candidates if e.build_id.lower() == build_id.strip().lower()]

    if not candidates:
        raise ValueError(
            f"No official Apple CDN IPSW matched (version={version or '*'}, "
            f"build={build_id or '*'}, major={major_version or 'all'})."
        )

    chosen = candidates[0]
    if require_signed and chosen.catalog_signed is False:
        raise ValueError(
            f"Blocked unsigned firmware: macOS {chosen.version} ({chosen.build_id}) is NOT signed by Apple."
        )
    return chosen


def parse_ipsw_me_catalog(raw_json: str, identifier: str = "Macmini9,1") -> list[FirmwareEntry]:
    data = json.loads(raw_json)
    if not isinstance(data, dict):
        raise ValueError("Invalid catalog payload: expected JSON object.")
    firmwares = data.get("firmwares")
    if not isinstance(firmwares, list) or not firmwares:
        raise ValueError(f"No firmware entries returned for {identifier}.")

    entries: list[FirmwareEntry] = []
    for item in firmwares:
        if not isinstance(item, dict):
            continue
        version = str(item.get("version") or "").strip()
        build_id = str(item.get("buildid") or "").strip()
        url = str(item.get("url") or "").strip()
        if not (version and build_id and url):
            continue
        filename = (
            urllib.parse.urlparse(url).path.rsplit("/", 1)[-1]
            or f"UniversalMac_{version}_{build_id}_Restore.ipsw"
        )
        size_bytes = int(item.get("filesize") or 0)
        sha256 = item.get("sha256sum") or None
        sha1 = item.get("sha1sum") or None
        signed = item.get("signed")
        entries.append(
            FirmwareEntry(
                identifier=str(item.get("identifier") or identifier),
                version=version,
                build_id=build_id,
                filename=filename,
                download_url=url,
                size_bytes=size_bytes,
                sha256=str(sha256).lower() if sha256 else None,
                sha1=str(sha1).lower() if sha1 else None,
                release_date=str(item.get("releasedate") or ""),
                catalog_signed=bool(signed) if isinstance(signed, bool) else None,
                is_apple_cdn=is_trusted_apple_cdn_url(url),
            )
        )
    if not entries:
        raise ValueError(f"Catalog response for {identifier} contained no valid firmware records.")
    return entries


def query_disk_space_bytes(path: Path) -> tuple[int, int]:
    """Return `(total_bytes, free_bytes)` walking upward to the nearest existing ancestor."""
    probe = path
    while not probe.exists() and probe != probe.parent:
        probe = probe.parent
    usage = shutil.disk_usage(probe)
    return usage.total, usage.free


def compute_sha256(
    path: Path,
    progress_cb: Optional[Callable[[int, int], None]] = None,
    cancel_event: Optional[threading.Event] = None,
) -> str:
    total = path.stat().st_size
    hasher = hashlib.sha256()
    read_bytes = 0
    with path.open("rb") as fh:
        while True:
            if cancel_event and cancel_event.is_set():
                raise InterruptedError("SHA-256 verification cancelled by user.")
            chunk = fh.read(1024 * 1024)
            if not chunk:
                break
            hasher.update(chunk)
            read_bytes += len(chunk)
            if progress_cb:
                progress_cb(read_bytes, total)
    return hasher.hexdigest()


def verify_ipsw_file(
    path: Path,
    target_model: str = "Macmini9,1",
    expected_sha256: Optional[str] = None,
    compute_hash: bool = True,
    progress_cb: Optional[Callable[[int, int], None]] = None,
    cancel_event: Optional[threading.Event] = None,
) -> FirmwareVerificationReport:
    """Verify local `.ipsw` integrity, `.aria2`/`.part` completeness, BuildManifest compatibility, and SHA-256."""
    errors: list[str] = []
    warnings: list[str] = []

    if not path.is_file():
        return FirmwareVerificationReport(
            path=str(path),
            valid=False,
            size_bytes=0,
            actual_allocated_bytes=0,
            sha256=None,
            expected_sha256=expected_sha256,
            sha256_matched=None,
            zip_valid=False,
            has_build_manifest=False,
            product_version=None,
            build_version=None,
            target_model=target_model,
            errors=["Firmware file does not exist."],
        )

    st = path.stat()
    size_bytes = st.st_size
    actual_allocated = getattr(st, "st_blocks", 0) * 512 if hasattr(st, "st_blocks") else size_bytes

    if size_bytes == 0:
        errors.append("IPSW file is 0 bytes (empty or aborted download).")

    aria2_companion = Path(f"{path}.aria2")
    if aria2_companion.is_file():
        errors.append(
            f"Incomplete aria2 download detected: companion '{aria2_companion.name}' exists "
            f"({actual_allocated / (1024**3):.2f} GiB allocated of {size_bytes / (1024**3):.2f} GiB)."
        )

    if path.suffix.lower() == ".part":
        warnings.append("File has '.part' extension (incomplete/resumable download staging file).")

    if path.suffix.lower() == ".pkg":
        errors.append(
            "Selected file is a macOS '.pkg' installer, NOT an Apple Silicon '.ipsw' DFU restore image."
        )

    zip_valid = False
    has_manifest = False
    product_version: Optional[str] = None
    build_version: Optional[str] = None
    supported_models: list[str] = []
    compatible = False

    if not errors:
        try:
            with zipfile.ZipFile(path, "r") as zf:
                zip_valid = True
                if "BuildManifest.plist" in zf.namelist():
                    has_manifest = True
                    raw_plist = zf.read("BuildManifest.plist")
                    manifest = plistlib.loads(raw_plist)
                    product_version = str(manifest.get("ProductVersion") or "") or None
                    build_version = str(manifest.get("ProductBuildVersion") or "") or None
                    raw_models = manifest.get("SupportedProductTypes") or []
                    supported_models = [str(m) for m in raw_models]
                    compatible = target_model in supported_models
                    if not compatible:
                        errors.append(
                            f"Target model '{target_model}' is NOT listed in BuildManifest.plist "
                            f"SupportedProductTypes ({len(supported_models)} models present)."
                        )
                else:
                    errors.append("BuildManifest.plist is missing from IPSW archive.")
        except (zipfile.BadZipFile, OSError, plistlib.InvalidFileException) as exc:
            errors.append(f"Invalid or incomplete ZIP/IPSW archive: {exc}")

    actual_sha256: Optional[str] = None
    sha256_matched: Optional[bool] = None
    if compute_hash and not errors:
        actual_sha256 = compute_sha256(path, progress_cb=progress_cb, cancel_event=cancel_event)
        if expected_sha256:
            norm_exp = expected_sha256.strip().lower()
            sha256_matched = actual_sha256 == norm_exp
            if not sha256_matched:
                errors.append(f"SHA-256 mismatch! Expected {norm_exp}, got {actual_sha256}.")
        else:
            warnings.append(
                "No trusted reference SHA-256 provided; computed local SHA-256 only. "
                "Local verification alone does not prove Apple TSS signing is active."
            )

    if not errors:
        warnings.append(
            "Installability note: live Apple TSS personalization is still required at restore time."
        )

    return FirmwareVerificationReport(
        path=str(path),
        valid=len(errors) == 0,
        size_bytes=size_bytes,
        actual_allocated_bytes=actual_allocated,
        sha256=actual_sha256,
        expected_sha256=expected_sha256.strip().lower() if expected_sha256 else None,
        sha256_matched=sha256_matched,
        zip_valid=zip_valid,
        has_build_manifest=has_manifest,
        product_version=product_version,
        build_version=build_version,
        supported_models=supported_models,
        compatible_with_target=compatible,
        target_model=target_model,
        errors=errors,
        warnings=warnings,
    )


class FirmwareManager:
    """Catalog discovery, Sequoia 15 filtering, resumable `.part` download, storage check & IPSW verification."""

    def __init__(self, logger: Optional[DiagnosticLogger] = None) -> None:
        self.logger = logger

    def fetch_catalog(self, identifier: str = "Macmini9,1", timeout_secs: int = 15) -> list[FirmwareEntry]:
        url = f"https://api.ipsw.me/v4/device/{urllib.parse.quote(identifier)}?type=ipsw"
        req = urllib.request.Request(
            url,
            headers={"User-Agent": "rios-dfu/3.0 (Arch Linux; read-only diagnostics)"},
        )
        with urllib.request.urlopen(req, timeout=timeout_secs) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
        entries = parse_ipsw_me_catalog(raw, identifier=identifier)
        if self.logger:
            self.logger.info("firmware", f"Fetched {len(entries)} IPSW catalog entries for {identifier}.")
        return entries

    def download_ipsw(
        self,
        entry: FirmwareEntry,
        dest_dir: Path,
        timeout_secs: int = 30,
        progress_cb: Optional[Callable[[int, int], None]] = None,
        cancel_event: Optional[threading.Event] = None,
    ) -> Path:
        if not entry.is_apple_cdn:
            raise ValueError(f"Blocked untrusted download host: {entry.download_url}")
        if entry.catalog_signed is False:
            raise ValueError(
                f"Blocked unsigned firmware: macOS {entry.version} ({entry.build_id}) is not signed by Apple."
            )
        filename = sanitize_filename(entry.filename)
        dest_dir.mkdir(parents=True, exist_ok=True)
        final_path = dest_dir / filename
        part_path = dest_dir / f"{filename}.part"

        existing_bytes = part_path.stat().st_size if part_path.is_file() else 0
        required_bytes = max(entry.size_bytes - existing_bytes, 0) + (2 * 1024**3)
        _, free_bytes = query_disk_space_bytes(dest_dir)
        if entry.size_bytes > 0 and free_bytes < required_bytes:
            raise OSError(
                f"Insufficient disk space in {dest_dir}: {free_bytes / (1024**3):.2f} GiB free, "
                f"need at least {required_bytes / (1024**3):.2f} GiB (file + 2 GiB headroom)."
            )

        headers = {"User-Agent": "rios-dfu/3.0"}
        mode = "wb"
        if existing_bytes > 0:
            headers["Range"] = f"bytes={existing_bytes}-"
            mode = "ab"

        req = urllib.request.Request(entry.download_url, headers=headers)
        with urllib.request.urlopen(req, timeout=timeout_secs) as resp:
            status = getattr(resp, "status", 200)
            if existing_bytes > 0 and status != 206:
                existing_bytes = 0
                mode = "wb"
            written = existing_bytes
            total = entry.size_bytes or (int(resp.headers.get("Content-Length") or 0) + existing_bytes)

            with part_path.open(mode) as fh:
                while True:
                    if cancel_event and cancel_event.is_set():
                        if self.logger:
                            self.logger.warn(
                                "firmware", f"Download cancelled; preserved partial file {part_path}."
                            )
                        raise InterruptedError("Download cancelled by user.")
                    chunk = resp.read(256 * 1024)
                    if not chunk:
                        break
                    fh.write(chunk)
                    written += len(chunk)
                    if progress_cb:
                        progress_cb(written, total)

        report = verify_ipsw_file(
            part_path,
            target_model=entry.identifier,
            expected_sha256=entry.sha256,
            compute_hash=bool(entry.sha256),
            cancel_event=cancel_event,
        )
        if not report.valid:
            raise ValueError(f"Downloaded IPSW failed integrity check: {'; '.join(report.errors)}")

        part_path.replace(final_path)
        if self.logger:
            self.logger.info("firmware", f"Downloaded and verified {final_path}.")
        return final_path
