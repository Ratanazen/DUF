"""Module D: macOS Upgrade Readiness & Compatibility Assessment."""

from __future__ import annotations

from dataclasses import dataclass, field

from .logger import FeatureStatus
from .macos_versions import VersionResearchResult, parse_version_tuple

# Known Apple Silicon & T2 baseline model compatibility reference
KNOWN_MODELS: dict[str, dict[str, str]] = {
    "Macmini9,1": {
        "name": "Mac mini (M1, 2020)",
        "architecture": "Apple Silicon (M1 / t8103)",
        "board_config": "j274ap",
        "cpid": "0x8103",
        "bdid": "0x22",
        "min_macos": "11.0",
    },
    "MacBookAir10,1": {
        "name": "MacBook Air (M1, 2020)",
        "architecture": "Apple Silicon (M1 / t8103)",
        "board_config": "j313ap",
        "cpid": "0x8103",
        "bdid": "0x26",
        "min_macos": "11.0",
    },
    "MacBookPro17,1": {
        "name": "MacBook Pro (13-inch, M1, 2020)",
        "architecture": "Apple Silicon (M1 / t8103)",
        "board_config": "j293ap",
        "cpid": "0x8103",
        "bdid": "0x24",
        "min_macos": "11.0",
    },
    "MacBookPro16,1": {
        "name": "MacBook Pro (16-inch, 2019, Intel + T2)",
        "architecture": "Intel x86_64 + Apple T2",
        "board_config": "j152fap",
        "cpid": "0x8012",
        "bdid": "0x0e",
        "min_macos": "10.15.1",
    },
}


@dataclass(frozen=True)
class UpgradeReadinessReport:
    target_model: str
    model_name: str
    model_compatible: bool | None
    current_macos: str
    target_macos: str
    upgrade_needed: bool | None
    disk_space_note: str
    backup_status: str
    power_network_requirements: list[str]
    compatibility_concerns: list[str]
    installer_status: str
    required_steps: list[str]
    status: FeatureStatus
    warnings: list[str] = field(default_factory=list)


def assess_upgrade_readiness(
    target_model: str = "Macmini9,1",
    current_macos: str | None = None,
    version_research: VersionResearchResult | None = None,
    target_free_gb: float | None = None,
    backup_confirmed: bool = False,
    installer_validated: bool = False,
) -> UpgradeReadinessReport:
    """Assess readiness to upgrade the target Mac to the latest compatible macOS."""
    model_info = KNOWN_MODELS.get(target_model)
    model_name = model_info["name"] if model_info else f"Unknown Model ({target_model})"

    target_release = version_research.latest_major_release if version_research else None
    target_macos_str = (
        f"{target_release.name} {target_release.version}"
        if target_release
        else "UNKNOWN (Run Apple Version Research online)"
    )

    warnings: list[str] = []
    upgrade_needed: bool | None = None

    if current_macos and target_release:
        cur_t = parse_version_tuple(current_macos)
        tgt_t = target_release.version_tuple
        upgrade_needed = cur_t < tgt_t
        if cur_t > tgt_t:
            warnings.append(
                f"Reported current macOS ({current_macos}) is newer than parsed target ({target_release.version}); "
                "verify whether the Mac is running a beta or newer build."
            )
    elif not current_macos:
        warnings.append(
            "Current macOS version on the target Mac is unknown. Run `sw_vers` on the Mac and pass --current-macos."
        )

    # Disk space guidance without inventing a universal fixed threshold
    if target_free_gb is None:
        disk_note = (
            "Target Mac free disk space is UNKNOWN from Arch Linux. Official macOS upgrade storage requirements "
            "vary by source version and target release (typically ~25–45 GB free on the Mac's APFS volume); "
            "verify directly in macOS System Settings -> General -> Storage."
        )
    else:
        disk_note = (
            f"User-reported target Mac free space: {target_free_gb:.1f} GB. "
            "Exact official requirement depends on current-to-target macOS jump; ensure ample APFS headroom "
            "for installer download, extraction, and snapshot creation."
        )

    model_compatible: bool | None = None
    if model_info is None:
        model_compatible = False
        warnings.append(f"Model '{target_model}' is not in the verified local hardware table.")
    elif (
        version_research
        and version_research.target_model == target_model
        and version_research.target_listed_compatible is not None
    ):
        model_compatible = version_research.target_listed_compatible

    status: FeatureStatus = "VERIFIED"
    if version_research is None or version_research.verification_status != "VERIFIED":
        status = "BLOCKED"
    elif model_compatible is False:
        status = "UNSUPPORTED"

    return UpgradeReadinessReport(
        target_model=target_model,
        model_name=model_name,
        model_compatible=model_compatible,
        current_macos=current_macos or "UNKNOWN (Not reported)",
        target_macos=target_macos_str,
        upgrade_needed=upgrade_needed,
        disk_space_note=disk_note,
        backup_status="Confirmed by user" if backup_confirmed else "NOT CONFIRMED — Create a Time Machine or external backup before upgrading.",
        power_network_requirements=[
            "Keep Mac mini M1 connected to reliable AC power (use a UPS if available).",
            "Maintain a stable, unmetered broadband connection (Ethernet preferred) for Apple Software Update / TSS signing.",
        ],
        compatibility_concerns=[
            "Verify third-party audio/video drivers, kernel/system extensions, and critical apps support the target macOS release.",
            "Apple Silicon Macs require Rosetta 2 for x86_64 applications; re-check after major upgrades.",
            "Do not install beta or developer-preview builds on production machines.",
        ],
        installer_status=(
            "Validated local installer/IPSW present."
            if installer_validated
            else "No validated local installer selected (standard Software Update on the Mac does not require a manual file)."
        ),
        required_steps=[
            "1. Back up all data on the Mac mini M1 (Time Machine or external drive).",
            "2. Confirm current macOS version via `sw_vers` on the Mac.",
            "3. Open System Settings -> General -> Software Update on the Mac mini M1.",
            "4. Download and install the officially offered macOS update; expect multiple automatic restarts.",
            "5. If offline installation is needed, create a bootable USB installer on a compatible Mac using `createinstallmedia`.",
        ],
        status=status,
        warnings=warnings,
    )
