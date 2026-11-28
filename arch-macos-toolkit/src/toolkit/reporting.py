"""Module J: Timestamped Diagnostic Reporting with Secret Redaction."""

from __future__ import annotations

from dataclasses import asdict
from datetime import datetime, timezone
import json
from pathlib import Path
from typing import Any

from . import TOOLKIT_ROOT, __version__
from .compatibility import UpgradeReadinessReport
from .dependencies import DependencyReport
from .dfu_diagnostics import DFUDiagnosticResult
from .installer_inspector import InstallerInspectionResult
from .logger import redact_secrets
from .macos_versions import VersionResearchResult
from .recovery_planner import get_activation_lock_diagnostics
from .system_info import SystemDiagnostics, TargetMacIdentity
from .usb_detector import USBScanResult


def generate_full_report(
    sys_diag: SystemDiagnostics,
    target_identity: TargetMacIdentity,
    version_research: VersionResearchResult | None,
    readiness: UpgradeReadinessReport,
    installer_result: InstallerInspectionResult | None,
    dep_report: DependencyReport,
    usb_scan: USBScanResult,
    dfu_diag: DFUDiagnosticResult,
    reports_dir: Path | None = None,
) -> tuple[Path, Path]:
    """Write timestamped Markdown and JSON diagnostic reports with secret redaction."""
    out_dir = reports_dir or (TOOLKIT_ROOT / "reports")
    out_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.now(timezone.utc).strftime("%Y%m%d_%H%M%S")
    md_path = out_dir / f"diagnostic_report_{ts}.md"
    json_path = out_dir / f"diagnostic_report_{ts}.json"

    act_lock = get_activation_lock_diagnostics()

    lines: list[str] = [
        "# Arch macOS Upgrade & Recovery Toolkit — Diagnostic Report",
        "",
        f"- **Toolkit Version**: `{__version__}`",
        f"- **Generated (UTC)**: `{datetime.now(timezone.utc).isoformat(timespec='seconds')}`",
        f"- **Operating Mode**: `READ-ONLY (Diagnostic)`",
        "",
        "## 1. Host System Information",
        f"- **Distribution**: {sys_diag.distro_name} (`Arch={sys_diag.is_arch_linux}`)",
        f"- **Kernel / Arch**: `{sys_diag.kernel}` / `{sys_diag.architecture}`",
        f"- **Python**: `{sys_diag.python_version}`",
        f"- **Disk Space ({sys_diag.disk_path})**: `{sys_diag.disk_free_gb} GiB` free / `{sys_diag.disk_total_gb} GiB` total",
        f"- **Internet**: `{sys_diag.internet_reachable}` ({sys_diag.internet_status_detail})",
        f"- **Running as Root**: `{sys_diag.is_root}`",
        "",
        "## 2. Target Device & Identification Confidence",
        f"- **Target Model**: `{target_identity.model_identifier}` ({readiness.model_name})",
        f"- **Identification Method**: {target_identity.method}",
        f"- **Confidence**: {target_identity.confidence}",
        f"- **Current macOS**: `{target_identity.macos_version or 'UNKNOWN'}`",
        f"- **Target macOS**: `{readiness.target_macos}`",
        "",
        "## 3. Official Apple Version Research",
    ]

    if version_research:
        lines.extend(
            [
                f"- **Status**: `{version_research.verification_status}`",
                f"- **Source URL**: {version_research.source_url}",
                f"- **Retrieved (UTC)**: `{version_research.retrieved_at_utc}`",
                f"- **Latest Major Release**: `{version_research.latest_major_release.name} {version_research.latest_major_release.version}`"
                if version_research.latest_major_release
                else "- **Latest Major Release**: `UNAVAILABLE`",
                f"- **Latest Maintenance Release**: `{version_research.latest_maintenance_release.name} {version_research.latest_maintenance_release.version}`"
                if version_research.latest_maintenance_release
                else "- **Latest Maintenance Release**: `NONE / UNAVAILABLE`",
                f"- **Compatibility Note**: {version_research.compatibility_note}",
            ]
        )
    else:
        lines.append("- **Status**: `SKIPPED / NOT RUN`")

    lines.extend(
        [
            "",
            "## 4. Installer Integrity Results",
        ]
    )
    if installer_result:
        lines.extend(
            [
                f"- **File**: `{installer_result.filename}` (`{installer_result.file_type}`)",
                f"- **Classification**: {installer_result.classification}",
                f"- **Status**: `{installer_result.status}`",
                f"- **SHA-256**: `{installer_result.sha256 or 'N/A'}`",
                f"- **Archive Integrity**: `{installer_result.archive_integrity_ok}`",
                f"- **Signature Status**: {installer_result.signature_status}",
            ]
        )
    else:
        lines.append("- No installer file inspected in this run.")

    lines.extend(
        [
            "",
            "## 5. Dependency Status",
            f"- **Overall Status**: `{dep_report.status}`",
        ]
    )
    for item in dep_report.binaries + dep_report.libraries:
        lines.append(f"- `{item.name}` ({item.kind}): `{'OK' if item.installed else 'MISSING'}` — {item.version}")

    lines.extend(
        [
            "",
            "## 6. USB & DFU Diagnostics",
            f"- **Total USB Devices**: `{len(usb_scan.devices)}`",
            f"- **Apple USB Candidates (05ac)**: `{len(usb_scan.apple_candidates)}`",
            f"- **DFU Detected (05ac:1227)**: `{dfu_diag.usb_dfu_detected}`",
            f"- **Exact Target Match ({dfu_diag.target_model})**: `{dfu_diag.exact_target_match}`",
            f"- **libirecovery Target Support**: `{dfu_diag.libirecovery_supports_target}` (`{dfu_diag.libirecovery_path or 'N/A'}`)",
            f"- **Linux DFU Restore Capability**: `{dfu_diag.restore_capability_status}`",
            "",
            "## 7. Upgrade Readiness & Recommended Next Steps",
            f"- **Readiness Status**: `{readiness.status}`",
            f"- **Disk Space Note**: {readiness.disk_space_note}",
            f"- **Backup Status**: {readiness.backup_status}",
        ]
    )
    for step in readiness.required_steps:
        lines.append(f"- {step}")

    lines.extend(
        [
            "",
            "## 8. Limitations, Risks & Activation Lock Warning",
            f"> **{act_lock['warning']}**",
            "",
            "- Arch Linux cannot natively run Apple's `createinstallmedia` or `pkgutil --check-signature`.",
            "- DFU Restore mode is disabled by default; prefer non-destructive Software Update, Recovery Reinstall, or Mac-host DFU Revive.",
        ]
    )

    md_text = redact_secrets("\n".join(lines) + "\n")
    md_path.write_text(md_text, encoding="utf-8")

    payload: dict[str, Any] = {
        "toolkit_version": __version__,
        "generated_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "system_diagnostics": asdict(sys_diag),
        "target_identity": asdict(target_identity),
        "version_research": asdict(version_research) if version_research else None,
        "upgrade_readiness": asdict(readiness),
        "installer_inspection": asdict(installer_result) if installer_result else None,
        "dependencies": asdict(dep_report),
        "usb_scan": asdict(usb_scan),
        "dfu_diagnostics": asdict(dfu_diag),
        "activation_lock": act_lock,
    }
    json_text = redact_secrets(json.dumps(payload, indent=2, default=str) + "\n")
    json_path.write_text(json_text, encoding="utf-8")
    return md_path, json_path
