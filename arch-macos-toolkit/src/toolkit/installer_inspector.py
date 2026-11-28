"""Module E: Official macOS Installer Preparation & Read-Only File Validation."""

from __future__ import annotations

from dataclasses import dataclass, field
import hashlib
from pathlib import Path
import plistlib
import shutil
import subprocess
import zipfile

from .logger import FeatureStatus, ToolkitError

# Sanity floor for full Apple Silicon macOS Universal IPSW (~5 GiB)
MIN_MACOS_IPSW_BYTES = 5 * 1024**3


@dataclass(frozen=True)
class InstallerInspectionResult:
    path: str
    filename: str
    file_type: str  # PKG, DMG, IPSW, UNKNOWN
    classification: str  # Full Installer vs Firmware Restore Image vs Disk Image
    exists: bool
    size_bytes: int
    sha256: str | None
    archive_integrity_ok: bool
    signature_status: str
    metadata: dict[str, object] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)
    official_mac_workflows: list[str] = field(default_factory=list)
    status: FeatureStatus = "VERIFIED"
    error: ToolkitError | None = None


def compute_sha256(file_path: Path, chunk_size: int = 1024 * 1024) -> str:
    h = hashlib.sha256()
    with file_path.open("rb") as fh:
        while True:
            chunk = fh.read(chunk_size)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _run_readonly(cmd: list[str], timeout: int = 15) -> tuple[int, str, str]:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
        return proc.returncode, proc.stdout.strip(), proc.stderr.strip()
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        return 127, "", str(exc)


def _official_mac_workflows() -> list[str]:
    return [
        "macOS Software Update (Recommended): System Settings -> General -> Software Update",
        "macOS Terminal Official Download: softwareupdate --list-full-installers && softwareupdate --fetch-full-installer",
        "macOS Bootable USB (Mac Host Only): sudo /Applications/Install\\ macOS\\ <Name>.app/Contents/Resources/createinstallmedia --volume /Volumes/<USB_NAME>",
        "macOS Recovery Reinstall: Hold Power button on Mac mini M1 until 'Loading startup options' -> Options -> Reinstall macOS",
    ]


def inspect_installer_file(
    file_path: str | Path,
    target_model: str = "Macmini9,1",
    expected_sha256: str | None = None,
    skip_size_threshold: bool = False,
) -> InstallerInspectionResult:
    """Inspect and validate a .pkg, .dmg, or .ipsw file strictly read-only."""
    p = Path(file_path).expanduser()
    if not p.is_file():
        err = ToolkitError(
            code="ERR_INST_001",
            cause=f"File does not exist or is not a regular file: {p}",
            diagnostic_cmd=f'ls -la "{p}"',
            recovery="Provide a valid path to an official .pkg, .dmg, or .ipsw file.",
            status="BLOCKED",
        )
        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type="UNKNOWN",
            classification="Missing File",
            exists=False,
            size_bytes=0,
            sha256=None,
            archive_integrity_ok=False,
            signature_status="Not Checked",
            status="BLOCKED",
            error=err,
        )

    size_bytes = p.stat().st_size
    ext = p.suffix.lower()
    warnings: list[str] = []

    if size_bytes == 0:
        err = ToolkitError(
            code="ERR_INST_002",
            cause=f"File is empty (0 bytes) — incomplete or failed download: {p.name}",
            diagnostic_cmd=f'stat "{p}"',
            recovery="Re-download the official file from Apple and re-run validation.",
            status="BLOCKED",
        )
        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type=ext.lstrip(".").upper() or "UNKNOWN",
            classification="Incomplete / Empty File",
            exists=True,
            size_bytes=0,
            sha256=None,
            archive_integrity_ok=False,
            signature_status="Failed (0 bytes)",
            status="BLOCKED",
            error=err,
        )

    sha256_hex = compute_sha256(p)
    if expected_sha256 and sha256_hex.lower() != expected_sha256.strip().lower():
        err = ToolkitError(
            code="ERR_INST_003",
            cause=f"SHA-256 mismatch for {p.name} (computed={sha256_hex}, expected={expected_sha256}).",
            diagnostic_cmd=f'sha256sum "{p}"',
            recovery="Do not use this file. Re-download from an official Apple source.",
            status="BLOCKED",
        )
        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type=ext.lstrip(".").upper() or "UNKNOWN",
            classification="Checksum Mismatch",
            exists=True,
            size_bytes=size_bytes,
            sha256=sha256_hex,
            archive_integrity_ok=False,
            signature_status="FAILED (SHA-256 mismatch)",
            status="BLOCKED",
            error=err,
        )

    _, file_magic, _ = _run_readonly(["file", "-b", str(p)], timeout=6)

    # ---- IPSW ----
    if ext == ".ipsw":
        if not skip_size_threshold and size_bytes < MIN_MACOS_IPSW_BYTES:
            warnings.append(
                f"File size ({size_bytes / (1024**3):.2f} GiB) is below 5 GiB; "
                "verify it is a complete macOS Universal IPSW and not a truncated or iOS IPSW."
            )

        if not zipfile.is_zipfile(p):
            err = ToolkitError(
                code="ERR_IPSW_005",
                cause=f"{p.name} is not a valid ZIP/IPSW archive (cannot trust filename alone).",
                diagnostic_cmd=f'unzip -t "{p}"',
                recovery="Re-download an authentic Apple UniversalMac IPSW.",
                status="BLOCKED",
            )
            return InstallerInspectionResult(
                path=str(p),
                filename=p.name,
                file_type="IPSW",
                classification="Invalid IPSW Archive",
                exists=True,
                size_bytes=size_bytes,
                sha256=sha256_hex,
                archive_integrity_ok=False,
                signature_status="Invalid ZIP",
                metadata={"file_magic": file_magic},
                warnings=warnings,
                official_mac_workflows=_official_mac_workflows(),
                status="BLOCKED",
                error=err,
            )

        try:
            with zipfile.ZipFile(p, "r") as zf:
                bad_member = zf.testzip()
                if bad_member is not None:
                    raise zipfile.BadZipFile(f"Corrupt member: {bad_member}")
                names = set(zf.namelist())
                if "BuildManifest.plist" not in names:
                    raise KeyError("BuildManifest.plist missing from IPSW")
                with zf.open("BuildManifest.plist", "r") as mf:
                    manifest = plistlib.load(mf)
        except Exception as exc:
            err = ToolkitError(
                code="ERR_IPSW_006",
                cause=f"IPSW archive validation failed: {exc}",
                diagnostic_cmd=f'unzip -t "{p}"',
                recovery="Re-download the complete IPSW archive and verify SHA-256.",
                status="BLOCKED",
            )
            return InstallerInspectionResult(
                path=str(p),
                filename=p.name,
                file_type="IPSW",
                classification="Corrupt or Incomplete IPSW",
                exists=True,
                size_bytes=size_bytes,
                sha256=sha256_hex,
                archive_integrity_ok=False,
                signature_status="Archive Integrity Failed",
                metadata={"file_magic": file_magic},
                warnings=warnings,
                official_mac_workflows=_official_mac_workflows(),
                status="BLOCKED",
                error=err,
            )

        supported_types = list(manifest.get("SupportedProductTypes", []))
        identities = manifest.get("BuildIdentities", [])
        boards = sorted(
            {
                i.get("Info", {}).get("DeviceClass")
                for i in identities
                if isinstance(i, dict) and i.get("Info", {}).get("DeviceClass")
            }
        )
        target_compatible = target_model in supported_types
        if not target_compatible:
            warnings.append(f"Target model '{target_model}' is NOT listed in SupportedProductTypes.")
        warnings.append(
            "An IPSW is an Apple Silicon DFU firmware restore image — it is NOT a normal bootable USB installer."
        )

        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type="IPSW",
            classification="Apple Silicon Firmware Restore Image (DFU IPSW — NOT a bootable USB installer)",
            exists=True,
            size_bytes=size_bytes,
            sha256=sha256_hex,
            archive_integrity_ok=True,
            signature_status="Cryptographic signing is verified online by Apple TSS during restore.",
            metadata={
                "file_magic": file_magic,
                "product_version": manifest.get("ProductVersion", "UNKNOWN"),
                "build_version": manifest.get("ProductBuildVersion", "UNKNOWN"),
                "supported_product_types": supported_types,
                "board_configs": boards,
                "target_model_compatible": target_compatible,
            },
            warnings=warnings,
            official_mac_workflows=_official_mac_workflows(),
            status="VERIFIED" if target_compatible else "UNSUPPORTED",
            error=None,
        )

    # ---- PKG ----
    if ext == ".pkg":
        entries: list[str] = []
        integrity_ok = False
        if shutil.which("bsdtar"):
            rc, out, err_txt = _run_readonly(["bsdtar", "-tf", str(p)], timeout=15)
            if rc == 0:
                integrity_ok = True
                entries = out.splitlines()[:60]
            else:
                warnings.append(f"bsdtar read-only listing failed: {err_txt}")
        else:
            warnings.append("bsdtar not installed; cannot list PKG XAR members safely.")

        is_install_assistant = any("InstallAssistant" in e or "SharedSupport.dmg" in e for e in entries)
        warnings.append(
            "Arch Linux cannot execute Apple pkgutil --check-signature or run createinstallmedia. "
            "Verify signature on macOS with `pkgutil --check-signature InstallAssistant.pkg`."
        )
        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type="PKG",
            classification=(
                "Full macOS Installer Package (InstallAssistant.pkg)"
                if is_install_assistant
                else "macOS XAR Package (.pkg)"
            ),
            exists=True,
            size_bytes=size_bytes,
            sha256=sha256_hex,
            archive_integrity_ok=integrity_ok,
            signature_status="UNVERIFIED ON LINUX (Run `pkgutil --check-signature` on macOS)",
            metadata={
                "file_magic": file_magic,
                "is_install_assistant": is_install_assistant,
                "entries_preview": entries[:30],
            },
            warnings=warnings,
            official_mac_workflows=_official_mac_workflows(),
            status="VERIFIED" if integrity_ok else "BLOCKED",
            error=None,
        )

    # ---- DMG ----
    if ext == ".dmg":
        warnings.append(
            "Do NOT raw-write a macOS .dmg directly to USB with `dd` for Apple Silicon Macs; "
            "create a legitimate USB installer on a Mac host using `createinstallmedia`."
        )
        return InstallerInspectionResult(
            path=str(p),
            filename=p.name,
            file_type="DMG",
            classification="Apple Disk Image (.dmg)",
            exists=True,
            size_bytes=size_bytes,
            sha256=sha256_hex,
            archive_integrity_ok=bool(file_magic),
            signature_status="UNVERIFIED ON LINUX (Verify with `hdiutil verify` / `codesign` on macOS)",
            metadata={"file_magic": file_magic},
            warnings=warnings,
            official_mac_workflows=_official_mac_workflows(),
            status="VERIFIED",
            error=None,
        )

    return InstallerInspectionResult(
        path=str(p),
        filename=p.name,
        file_type="UNKNOWN",
        classification="Unrecognized File Type (expected .pkg, .dmg, or .ipsw)",
        exists=True,
        size_bytes=size_bytes,
        sha256=sha256_hex,
        archive_integrity_ok=False,
        signature_status="Not Applicable",
        metadata={"file_magic": file_magic},
        warnings=["Unsupported extension for macOS installer inspection."],
        official_mac_workflows=_official_mac_workflows(),
        status="UNSUPPORTED",
        error=None,
    )
