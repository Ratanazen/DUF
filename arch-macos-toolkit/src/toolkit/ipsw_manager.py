"""Dynamic IPSW Manager for Arch macOS Upgrade & Recovery Toolkit v2.0.

Provides:
- Dynamic IPSW catalog search for exact Mac models (e.g. Macmini9,1)
- Apple CDN URL verification (prefers official updates.cdn-apple.com URLs)
- Explicit signing-status uncertainty reporting (third-party catalog != Apple TSS)
- Disk-space verification prior to download
- User-approved download with HTTP Range pause/resume via .part staging
- Local audit for incomplete, corrupted, duplicate, and obsolete downloads
- Archive integrity, BuildManifest.plist, and SHA-256 verification
- Dedicated metadata storage and Markdown/JSON report generation
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil
from typing import Any, Callable
import urllib.parse
import urllib.request

from . import TOOLKIT_ROOT
from .installer_inspector import InstallerInspectionResult, compute_sha256, inspect_installer_file
from .logger import FeatureStatus, ToolkitError, redact_secrets
from .macos_versions import parse_version_tuple
from .safety import ACTIVATION_LOCK_WARNING

DEFAULT_CATALOG_API_TEMPLATE = "https://api.ipsw.me/v4/device/{model}?type=ipsw"
VERIFIED_APPLE_CDN_HOSTS = frozenset(
    {
        "updates.cdn-apple.com",
        "updates-http.cdn-apple.com",
        "appldnld.apple.com",
    }
)


@dataclass(frozen=True)
class IPSWCatalogEntry:
    model_identifier: str
    version: str
    build_id: str
    release_date: str
    filesize_bytes: int
    catalog_signed: bool | None
    signing_status_label: str
    signing_authority: str
    download_url: str
    download_host: str
    is_verified_apple_cdn: bool
    sha256: str | None
    sha1: str | None
    filename: str
    catalog_source_url: str

    @property
    def version_tuple(self) -> tuple[int, int, int]:
        return parse_version_tuple(self.version)

    @property
    def size_gb(self) -> float:
        return round(self.filesize_bytes / (1024**3), 2)


@dataclass(frozen=True)
class IPSWCatalogResult:
    model_identifier: str
    device_name: str
    source_url: str
    retrieved_at_utc: str
    entries: list[IPSWCatalogEntry]
    latest_compatible: IPSWCatalogEntry | None
    status: FeatureStatus
    warnings: list[str] = field(default_factory=list)
    error: ToolkitError | None = None


@dataclass(frozen=True)
class DiskSpaceCheck:
    target_dir: str
    required_bytes: int
    available_bytes: int
    sufficient: bool
    error: ToolkitError | None = None


@dataclass(frozen=True)
class LocalIPSWFinding:
    path: str
    filename: str
    size_bytes: int
    category: str  # "VALID", "INCOMPLETE", "CORRUPTED", "DUPLICATE", "OBSOLETE", "UNVERIFIED"
    build_id: str | None
    product_version: str | None
    sha256: str | None
    details: str


@dataclass(frozen=True)
class DownloadResult:
    ok: bool
    entry: IPSWCatalogEntry
    destination_path: str
    metadata_path: str | None
    bytes_downloaded: int
    resumed: bool
    resume_supported: bool
    dry_run: bool
    validation: InstallerInspectionResult | None
    status: FeatureStatus
    warnings: list[str] = field(default_factory=list)
    error: ToolkitError | None = None


def is_verified_apple_cdn_url(url: str, allowed_hosts: frozenset[str] = VERIFIED_APPLE_CDN_HOSTS) -> tuple[bool, str]:
    parsed = urllib.parse.urlparse(url.strip())
    host = (parsed.hostname or "").lower()
    if parsed.scheme != "https":
        return False, host
    return host in allowed_hosts, host


def format_signing_status(catalog_signed: bool | None) -> str:
    if catalog_signed is True:
        return "SIGNED (Third-Party Catalog — NOT Apple TSS Confirmation; recheck before Restore)"
    if catalog_signed is False:
        return "UNSIGNED (Third-Party Catalog — Likely rejected by Apple TSS)"
    return "UNKNOWN (Signing status unavailable — recheck required)"


def fetch_json(url: str, timeout: int = 12) -> dict[str, Any]:
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "ArchMacOSToolkit/2.0", "Accept": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        if resp.status != 200:
            raise RuntimeError(f"HTTP {resp.status} from {url}")
        return json.loads(resp.read().decode("utf-8"))


def parse_ipsw_catalog_payload(
    payload: dict[str, Any],
    expected_model: str,
    source_url: str,
) -> IPSWCatalogResult:
    """Parse and strictly validate IPSW catalog JSON for exact model matching."""
    retrieved_at = datetime.now(timezone.utc).isoformat(timespec="seconds")
    returned_id = str(payload.get("identifier", "")).strip()
    device_name = str(payload.get("name", expected_model)).strip()
    warnings: list[str] = [
        "Catalog signing status is reported by a third-party index (ipsw.me) and is NOT official Apple TSS confirmation.",
        "An IPSW is a DFU firmware restore image — for normal macOS upgrades, use macOS Software Update directly on the Mac.",
    ]

    if returned_id and returned_id != expected_model:
        err = ToolkitError(
            code="ERR_IPSW_CAT_002",
            cause=f"Catalog returned mismatched model '{returned_id}' when '{expected_model}' was requested.",
            diagnostic_cmd=f"curl -fsSL '{source_url}' | head -c 300",
            recovery="Refuse mismatched firmware entries and verify the model identifier.",
            status="BLOCKED",
        )
        return IPSWCatalogResult(
            model_identifier=expected_model,
            device_name=device_name,
            source_url=source_url,
            retrieved_at_utc=retrieved_at,
            entries=[],
            latest_compatible=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    raw_list = payload.get("firmwares")
    if not isinstance(raw_list, list) or not raw_list:
        err = ToolkitError(
            code="ERR_IPSW_CAT_003",
            cause=f"No firmware entries found for '{expected_model}' at {source_url}.",
            diagnostic_cmd=f"curl -fsSL '{source_url}'",
            recovery="Confirm the model identifier is an Apple Silicon or T2 Mac with IPSW releases.",
            status="BLOCKED",
        )
        return IPSWCatalogResult(
            model_identifier=expected_model,
            device_name=device_name,
            source_url=source_url,
            retrieved_at_utc=retrieved_at,
            entries=[],
            latest_compatible=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    entries: list[IPSWCatalogEntry] = []
    for item in raw_list:
        if not isinstance(item, dict):
            continue
        item_model = str(item.get("identifier") or expected_model).strip()
        if item_model != expected_model:
            continue

        version = str(item.get("version") or "").strip()
        build_id = str(item.get("buildid") or "").strip()
        url = str(item.get("url") or "").strip()
        if not version or not build_id or not url:
            continue

        filesize = int(item.get("filesize") or 0)
        raw_signed = item.get("signed")
        signed_val: bool | None = raw_signed if isinstance(raw_signed, bool) else None
        release_date = str(item.get("releasedate") or item.get("uploaddate") or "UNKNOWN").strip()
        sha256 = str(item.get("sha256sum") or "").strip() or None
        sha1 = str(item.get("sha1sum") or "").strip() or None
        verified_cdn, host = is_verified_apple_cdn_url(url)
        fname = Path(urllib.parse.urlparse(url).path).name or f"UniversalMac_{version}_{build_id}_Restore.ipsw"

        entries.append(
            IPSWCatalogEntry(
                model_identifier=expected_model,
                version=version,
                build_id=build_id,
                release_date=release_date,
                filesize_bytes=filesize,
                catalog_signed=signed_val,
                signing_status_label=format_signing_status(signed_val),
                signing_authority="THIRD_PARTY_CATALOG (ipsw.me — NOT Apple TSS)",
                download_url=url,
                download_host=host,
                is_verified_apple_cdn=verified_cdn,
                sha256=sha256,
                sha1=sha1,
                filename=fname,
                catalog_source_url=source_url,
            )
        )

    # Sort newest version first, preferring verified Apple CDN & signed entries on ties
    entries.sort(
        key=lambda e: (e.version_tuple, bool(e.catalog_signed), e.is_verified_apple_cdn, e.build_id),
        reverse=True,
    )

    latest = select_latest_compatible_ipsw(entries)
    if latest is None:
        warnings.append("No catalog-signed Apple CDN IPSW was identified; verify signing status manually.")

    return IPSWCatalogResult(
        model_identifier=expected_model,
        device_name=device_name,
        source_url=source_url,
        retrieved_at_utc=retrieved_at,
        entries=entries,
        latest_compatible=latest,
        status="VERIFIED" if entries else "BLOCKED",
        warnings=warnings,
        error=None,
    )


def search_ipsw_catalog(
    model_identifier: str = "Macmini9,1",
    api_template: str = DEFAULT_CATALOG_API_TEMPLATE,
    fetcher: Callable[[str, int], dict[str, Any]] = fetch_json,
    timeout: int = 12,
) -> IPSWCatalogResult:
    """Search available IPSW releases dynamically for the exact Mac model."""
    url = api_template.format(model=urllib.parse.quote(model_identifier, safe=","))
    retrieved_at = datetime.now(timezone.utc).isoformat(timespec="seconds")
    try:
        payload = fetcher(url, timeout)
    except Exception as exc:
        err = ToolkitError(
            code="ERR_IPSW_CAT_001",
            cause=f"Failed to query IPSW catalog ({url}): {exc}",
            diagnostic_cmd=f"curl -fsSLI '{url}'",
            recovery="Check internet connectivity and TLS certificates. Do not fabricate IPSW URLs or signing status.",
            status="BLOCKED",
        )
        return IPSWCatalogResult(
            model_identifier=model_identifier,
            device_name=model_identifier,
            source_url=url,
            retrieved_at_utc=retrieved_at,
            entries=[],
            latest_compatible=None,
            status="BLOCKED",
            warnings=["IPSW catalog unreachable; no versions fabricated."],
            error=err,
        )

    return parse_ipsw_catalog_payload(payload, expected_model=model_identifier, source_url=url)


def select_latest_compatible_ipsw(entries: list[IPSWCatalogEntry]) -> IPSWCatalogEntry | None:
    """Identify the latest catalog-signed IPSW, preferring verified Apple CDN URLs."""
    signed_apple = [e for e in entries if e.catalog_signed is True and e.is_verified_apple_cdn]
    if signed_apple:
        return signed_apple[0]
    signed_any = [e for e in entries if e.catalog_signed is True]
    if signed_any:
        return signed_any[0]
    return None


def select_ipsw_version(
    entries: list[IPSWCatalogEntry],
    version: str | None = None,
    build_id: str | None = None,
) -> IPSWCatalogEntry | None:
    """Select a specific IPSW by build_id or macOS version, or latest compatible if omitted."""
    if build_id:
        for e in entries:
            if e.build_id.lower() == build_id.strip().lower():
                return e
        return None
    if version:
        for e in entries:
            if e.version == version.strip():
                return e
        return None
    return select_latest_compatible_ipsw(entries)


def recheck_signing_status(
    model_identifier: str,
    build_id: str,
    fetcher: Callable[[str, int], dict[str, Any]] = fetch_json,
) -> tuple[bool | None, str]:
    """Recheck catalog signing status prior to any Restore readiness evaluation."""
    res = search_ipsw_catalog(model_identifier=model_identifier, fetcher=fetcher)
    if res.error is not None:
        return None, f"UNKNOWN (Recheck failed: {res.error.code})"
    entry = select_ipsw_version(res.entries, build_id=build_id)
    if entry is None:
        return None, f"UNKNOWN (Build {build_id} not found in catalog for {model_identifier})"
    return entry.catalog_signed, entry.signing_status_label


def check_download_disk_space(
    dest_dir: Path,
    expected_bytes: int,
    headroom_gb: float = 2.0,
    disk_usage_fn: Callable[[Path], Any] = shutil.disk_usage,
) -> DiskSpaceCheck:
    """Verify sufficient free disk space (IPSW size + headroom) before downloading."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    usage = disk_usage_fn(dest_dir)
    headroom_bytes = int(headroom_gb * (1024**3))
    required = max(0, expected_bytes) + headroom_bytes
    avail = int(usage.free)

    if avail < required:
        err = ToolkitError(
            code="ERR_IPSW_DISK_001",
            cause=(
                f"Insufficient free disk space in {dest_dir}: "
                f"{avail / (1024**3):.2f} GiB available, {required / (1024**3):.2f} GiB required "
                f"(including {headroom_gb:.1f} GiB headroom)."
            ),
            diagnostic_cmd=f'df -h "{dest_dir}"',
            recovery="Free disk space or choose a destination directory on a larger volume.",
            status="BLOCKED",
        )
        return DiskSpaceCheck(
            target_dir=str(dest_dir),
            required_bytes=required,
            available_bytes=avail,
            sufficient=False,
            error=err,
        )

    return DiskSpaceCheck(
        target_dir=str(dest_dir),
        required_bytes=required,
        available_bytes=avail,
        sufficient=True,
        error=None,
    )


def save_ipsw_metadata(
    entry: IPSWCatalogEntry,
    dest_path: Path,
    metadata_dir: Path,
    validation: InstallerInspectionResult | None = None,
) -> Path:
    metadata_dir.mkdir(parents=True, exist_ok=True)
    meta_path = metadata_dir / f"{entry.filename}.meta.json"
    record = {
        "recorded_at_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "entry": asdict(entry),
        "local_path": str(dest_path),
        "validation": asdict(validation) if validation else None,
        "activation_lock_warning": ACTIVATION_LOCK_WARNING,
    }
    meta_path.write_text(redact_secrets(json.dumps(record, indent=2, default=str) + "\n"), encoding="utf-8")
    return meta_path


def download_ipsw(
    entry: IPSWCatalogEntry,
    dest_dir: Path | None = None,
    metadata_dir: Path | None = None,
    approved: bool = False,
    dry_run: bool = False,
    allow_unverified_cdn: bool = False,
    headroom_gb: float = 2.0,
    disk_usage_fn: Callable[[Path], Any] = shutil.disk_usage,
    urlopen_fn: Callable[..., Any] = urllib.request.urlopen,
    progress_cb: Callable[[int, int], None] | None = None,
) -> DownloadResult:
    """Download an IPSW safely after explicit user approval, with Range resume & verification."""
    dl_dir = dest_dir or (TOOLKIT_ROOT / "downloads")
    meta_dir = metadata_dir or (TOOLKIT_ROOT / "downloads" / "ipsw_metadata")
    dl_dir.mkdir(parents=True, exist_ok=True)
    final_path = dl_dir / entry.filename
    part_path = dl_dir / f"{entry.filename}.part"
    warnings: list[str] = [
        "Download success does NOT prove the IPSW is installable or currently signed by Apple TSS.",
        ACTIVATION_LOCK_WARNING,
    ]

    # 1. Verify Apple CDN policy
    if not entry.is_verified_apple_cdn and not allow_unverified_cdn:
        err = ToolkitError(
            code="ERR_IPSW_CDN_001",
            cause=f"Refused download from unverified host '{entry.download_host}' (expected verified Apple CDN).",
            diagnostic_cmd="N/A (Apple CDN allowlist enforced)",
            recovery="Select an IPSW hosted on updates.cdn-apple.com or appldnld.apple.com.",
            status="BLOCKED",
        )
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(final_path),
            metadata_path=None,
            bytes_downloaded=0,
            resumed=False,
            resume_supported=False,
            dry_run=dry_run,
            validation=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    # 2. Check existing completed file — never modify original IPSW!
    if final_path.is_file():
        existing_size = final_path.stat().st_size
        if entry.filesize_bytes and existing_size == entry.filesize_bytes:
            val = inspect_installer_file(
                final_path,
                target_model=entry.model_identifier,
                expected_sha256=entry.sha256,
                skip_size_threshold=(entry.filesize_bytes < 5 * 1024**3),
            )
            meta_p = save_ipsw_metadata(entry, final_path, meta_dir, val)
            warnings.append("Existing complete IPSW file preserved untouched (never overwritten).")
            return DownloadResult(
                ok=(val.status == "VERIFIED"),
                entry=entry,
                destination_path=str(final_path),
                metadata_path=str(meta_p),
                bytes_downloaded=existing_size,
                resumed=False,
                resume_supported=True,
                dry_run=dry_run,
                validation=val,
                status=val.status,
                warnings=warnings,
                error=val.error,
            )

    # 3. Disk space check (account for any existing .part bytes)
    existing_part_bytes = part_path.stat().st_size if part_path.is_file() else 0
    remaining_bytes = max(0, entry.filesize_bytes - existing_part_bytes)
    disk_check = check_download_disk_space(dl_dir, remaining_bytes, headroom_gb=headroom_gb, disk_usage_fn=disk_usage_fn)
    if not disk_check.sufficient:
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(final_path),
            metadata_path=None,
            bytes_downloaded=existing_part_bytes,
            resumed=False,
            resume_supported=False,
            dry_run=dry_run,
            validation=None,
            status="BLOCKED",
            warnings=warnings,
            error=disk_check.error,
        )

    # 4. Dry-run or missing approval
    if dry_run:
        warnings.append(f"[DRY-RUN] Would download {entry.download_url} -> {final_path}")
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(final_path),
            metadata_path=None,
            bytes_downloaded=existing_part_bytes,
            resumed=existing_part_bytes > 0,
            resume_supported=True,
            dry_run=True,
            validation=None,
            status="VERIFIED",
            warnings=warnings,
            error=None,
        )

    if not approved:
        err = ToolkitError(
            code="ERR_IPSW_APPROVAL_001",
            cause="IPSW download refused because explicit user approval was not provided.",
            diagnostic_cmd="Pass --approve-download after reviewing version, size, and Apple CDN URL.",
            recovery="Confirm the target IPSW and re-run with explicit approval.",
            status="BLOCKED",
        )
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(final_path),
            metadata_path=None,
            bytes_downloaded=existing_part_bytes,
            resumed=False,
            resume_supported=False,
            dry_run=False,
            validation=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    # 5. Perform streaming download with HTTP Range resume if server supports it
    headers = {"User-Agent": "ArchMacOSToolkit/2.0"}
    resumed = False
    resume_supported = False
    if existing_part_bytes > 0:
        headers["Range"] = f"bytes={existing_part_bytes}-"

    req = urllib.request.Request(entry.download_url, headers=headers)
    try:
        with urlopen_fn(req, timeout=30) as resp:
            status_code = getattr(resp, "status", 200)
            accept_ranges = ""
            if hasattr(resp, "headers") and resp.headers is not None:
                accept_ranges = str(resp.headers.get("Accept-Ranges", "")).lower()
            if status_code == 206 and existing_part_bytes > 0:
                resumed = True
                resume_supported = True
                mode = "ab"
                written = existing_part_bytes
            else:
                resume_supported = "bytes" in accept_ranges
                mode = "wb"
                written = 0

            with part_path.open(mode) as out_fh:
                while True:
                    chunk = resp.read(1024 * 1024)
                    if not chunk:
                        break
                    out_fh.write(chunk)
                    written += len(chunk)
                    if progress_cb:
                        progress_cb(written, entry.filesize_bytes)
    except Exception as exc:
        err = ToolkitError(
            code="ERR_IPSW_DL_002",
            cause=f"Download interrupted or failed for {entry.filename}: {exc}",
            diagnostic_cmd=f'ls -lh "{part_path}"',
            recovery="Re-run download to resume from the saved .part file if the server supports HTTP Range.",
            status="BLOCKED",
        )
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(part_path),
            metadata_path=None,
            bytes_downloaded=part_path.stat().st_size if part_path.is_file() else 0,
            resumed=resumed,
            resume_supported=resume_supported,
            dry_run=False,
            validation=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    # Verify exact expected byte size if catalog provided one
    actual_size = part_path.stat().st_size
    if entry.filesize_bytes > 0 and actual_size != entry.filesize_bytes:
        err = ToolkitError(
            code="ERR_IPSW_SIZE_003",
            cause=f"Downloaded size mismatch ({actual_size} bytes != expected {entry.filesize_bytes} bytes).",
            diagnostic_cmd=f'stat "{part_path}"',
            recovery="Keep .part file for resume or delete and re-download from verified Apple CDN.",
            status="BLOCKED",
        )
        return DownloadResult(
            ok=False,
            entry=entry,
            destination_path=str(part_path),
            metadata_path=None,
            bytes_downloaded=actual_size,
            resumed=resumed,
            resume_supported=resume_supported,
            dry_run=False,
            validation=None,
            status="BLOCKED",
            warnings=warnings,
            error=err,
        )

    # Atomically promote .part -> final .ipsw
    part_path.replace(final_path)

    # Validate archive integrity, BuildManifest.plist, and trusted SHA-256 if available
    validation = inspect_installer_file(
        final_path,
        target_model=entry.model_identifier,
        expected_sha256=entry.sha256,
        skip_size_threshold=(entry.filesize_bytes < 5 * 1024**3),
    )
    meta_path = save_ipsw_metadata(entry, final_path, meta_dir, validation)

    return DownloadResult(
        ok=(validation.status == "VERIFIED"),
        entry=entry,
        destination_path=str(final_path),
        metadata_path=str(meta_path),
        bytes_downloaded=actual_size,
        resumed=resumed,
        resume_supported=resume_supported,
        dry_run=False,
        validation=validation,
        status=validation.status,
        warnings=warnings + list(validation.warnings),
        error=validation.error,
    )


def audit_local_ipsws(
    download_dir: Path | None = None,
    target_model: str = "Macmini9,1",
    catalog_entries: list[IPSWCatalogEntry] | None = None,
    skip_size_threshold: bool = False,
) -> list[LocalIPSWFinding]:
    """Detect incomplete, corrupted, duplicate, and obsolete IPSW downloads (read-only)."""
    dl_dir = download_dir or (TOOLKIT_ROOT / "downloads")
    if not dl_dir.is_dir():
        return []

    by_build = {e.build_id: e for e in (catalog_entries or [])}
    latest = select_latest_compatible_ipsw(catalog_entries or []) if catalog_entries else None

    findings: list[LocalIPSWFinding] = []
    seen_hashes: dict[str, str] = {}
    seen_builds: dict[str, str] = {}

    for p in sorted(dl_dir.iterdir()):
        if not p.is_file():
            continue
        name = p.name
        size = p.stat().st_size

        if name.endswith(".ipsw.part"):
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="INCOMPLETE",
                    build_id=None,
                    product_version=None,
                    sha256=None,
                    details="Partial download (.ipsw.part). Resume download or remove safely.",
                )
            )
            continue

        if not name.lower().endswith(".ipsw"):
            continue

        if size == 0:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=0,
                    category="INCOMPLETE",
                    build_id=None,
                    product_version=None,
                    sha256=None,
                    details="0-byte empty IPSW file (incomplete download).",
                )
            )
            continue

        insp = inspect_installer_file(p, target_model=target_model, skip_size_threshold=skip_size_threshold)
        sha = insp.sha256 or compute_sha256(p)
        build_id = str(insp.metadata.get("build_version")) if insp.metadata.get("build_version") else None
        prod_ver = str(insp.metadata.get("product_version")) if insp.metadata.get("product_version") else None

        if not insp.archive_integrity_ok:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="CORRUPTED",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details=insp.error.cause if insp.error else "Archive integrity or BuildManifest.plist check failed.",
                )
            )
            continue

        # Size mismatch against catalog entry -> incomplete
        cat_match = by_build.get(build_id) if build_id else None
        if cat_match and cat_match.filesize_bytes > 0 and size != cat_match.filesize_bytes:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="INCOMPLETE",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details=f"File size ({size}) does not match catalog size ({cat_match.filesize_bytes}).",
                )
            )
            continue

        # Duplicate detection (by SHA-256 or build ID)
        if sha in seen_hashes:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="DUPLICATE",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details=f"Duplicate SHA-256 matching '{seen_hashes[sha]}'.",
                )
            )
            continue
        if build_id and build_id in seen_builds:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="DUPLICATE",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details=f"Duplicate build {build_id} already present in '{seen_builds[build_id]}'.",
                )
            )
            continue

        seen_hashes[sha] = name
        if build_id:
            seen_builds[build_id] = name

        # Obsolete detection (unsigned in catalog or older than latest compatible)
        if cat_match and cat_match.catalog_signed is False:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="OBSOLETE",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details="Build is marked UNSIGNED in catalog (likely obsolete for Apple TSS restore).",
                )
            )
            continue
        if latest and prod_ver and parse_version_tuple(prod_ver) < latest.version_tuple:
            findings.append(
                LocalIPSWFinding(
                    path=str(p),
                    filename=name,
                    size_bytes=size,
                    category="OBSOLETE",
                    build_id=build_id,
                    product_version=prod_ver,
                    sha256=sha,
                    details=f"Older than latest catalog-compatible release ({latest.version} / {latest.build_id}).",
                )
            )
            continue

        findings.append(
            LocalIPSWFinding(
                path=str(p),
                filename=name,
                size_bytes=size,
                category="VALID" if insp.status == "VERIFIED" else "UNVERIFIED",
                build_id=build_id,
                product_version=prod_ver,
                sha256=sha,
                details=f"Verified archive for {target_model} (macOS {prod_ver or 'UNKNOWN'}, build {build_id or 'UNKNOWN'}).",
            )
        )

    return findings


def generate_ipsw_report(
    catalog_result: IPSWCatalogResult | None,
    local_findings: list[LocalIPSWFinding],
    download_result: DownloadResult | None = None,
    reports_dir: Path | None = None,
) -> tuple[Path, Path]:
    """Generate timestamped Markdown and JSON IPSW download & validation reports."""
    out_dir = reports_dir or (TOOLKIT_ROOT / "reports")
    out_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.now(timezone.utc).strftime("%Y%m%d_%H%M%S")
    md_path = out_dir / f"ipsw_report_{ts}.md"
    json_path = out_dir / f"ipsw_report_{ts}.json"

    lines = [
        "# Dynamic IPSW Manager — Download & Validation Report",
        "",
        f"- **Generated (UTC)**: `{datetime.now(timezone.utc).isoformat(timespec='seconds')}`",
        "",
        "## Important Distinctions",
        "- **Normal macOS Upgrade**: Use **System Settings -> General -> Software Update** directly on the Mac mini M1.",
        "- **IPSW Restore**: A DFU firmware restore image used with Finder / Apple Configurator 2 (or experimental Linux tooling only when verified). DFU Restore erases all internal data.",
        f"- **{ACTIVATION_LOCK_WARNING}**",
        "",
    ]

    if catalog_result:
        lines.extend(
            [
                "## 1. IPSW Catalog Search",
                f"- **Target Model**: `{catalog_result.model_identifier}` ({catalog_result.device_name})",
                f"- **Source URL**: {catalog_result.source_url}",
                f"- **Status**: `{catalog_result.status}`",
                f"- **Total Catalog Entries**: `{len(catalog_result.entries)}`",
            ]
        )
        if catalog_result.latest_compatible:
            lat = catalog_result.latest_compatible
            lines.extend(
                [
                    f"- **Latest Compatible (Catalog)**: `macOS {lat.version}` (Build `{lat.build_id}`, `{lat.size_gb} GiB`)",
                    f"- **Signing Status**: {lat.signing_status_label}",
                    f"- **Apple CDN Verified**: `{lat.is_verified_apple_cdn}` (`{lat.download_host}`)",
                ]
            )
        lines.append("")

    if download_result:
        lines.extend(
            [
                "## 2. Download & Verification Result",
                f"- **Status**: `{download_result.status}` (ok=`{download_result.ok}`, dry_run=`{download_result.dry_run}`)",
                f"- **File**: `{download_result.destination_path}`",
                f"- **Bytes**: `{download_result.bytes_downloaded}` (resumed=`{download_result.resumed}`)",
                f"- **Metadata File**: `{download_result.metadata_path or 'N/A'}`",
                "",
            ]
        )

    lines.append("## 3. Local IPSW Audit (`downloads/`)")
    if not local_findings:
        lines.append("- No local `.ipsw` or `.ipsw.part` files found.")
    else:
        for f in local_findings:
            lines.append(
                f"- `{f.filename}` | **{f.category}** | {f.size_bytes} bytes | "
                f"macOS `{f.product_version or 'N/A'}` (`{f.build_id or 'N/A'}`) — {f.details}"
            )

    md_path.write_text(redact_secrets("\n".join(lines) + "\n"), encoding="utf-8")

    payload = {
        "generated_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "catalog": asdict(catalog_result) if catalog_result else None,
        "download": asdict(download_result) if download_result else None,
        "local_audit": [asdict(f) for f in local_findings],
        "activation_lock_warning": ACTIVATION_LOCK_WARNING,
    }
    json_path.write_text(redact_secrets(json.dumps(payload, indent=2, default=str) + "\n"), encoding="utf-8")
    return md_path, json_path
