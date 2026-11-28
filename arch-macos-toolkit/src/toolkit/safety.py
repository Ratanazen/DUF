"""Safety controls, operating modes, disk guards, and restore confirmation gates."""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
import re
from typing import Callable

from .logger import ToolkitError

CONFIRMATION_PHRASE = "ERASE AND RESTORE MAC"
ACTIVATION_LOCK_WARNING = (
    "WARNING: macOS upgrades and DFU firmware restores do NOT guarantee removal "
    "of server-side Find My Activation Lock or Remote Management (MDM)."
)

# Forbidden automatic disk targets (Section 7)
_RAW_DISK_PATTERN = re.compile(r"^/dev/(sd[a-z]\d*|nvme\d+n\d+(p\d+)?|mmcblk\d+(p\d+)?|vd[a-z]\d*)$")


class OperatingMode(str, Enum):
    DIAGNOSTIC = "diagnostic"      # Default: strictly read-only
    PREPARATION = "preparation"    # Build stack, validate files, generate reports
    INSTALL = "install"            # Explicitly approved, non-destructive host package setup
    RESTORE = "restore"            # Disabled by default; requires all safety gates


@dataclass(frozen=True)
class RestoreGateInput:
    target_model_expected: str
    detected_model: str | None
    upstream_dfu_verified: bool
    installer_verified: bool
    dependencies_verified: bool
    backup_confirmed: bool
    restore_mode_enabled: bool
    confirmation_phrase: str
    dry_run: bool = False


@dataclass(frozen=True)
class SafetyDecision:
    allowed: bool
    passed_gates: list[str]
    errors: list[ToolkitError]
    summary: str


def is_raw_block_device(path: str) -> bool:
    """Return True if path looks like a raw Linux block device (/dev/sda, /dev/nvme0n1, etc.)."""
    return bool(_RAW_DISK_PATTERN.match(path.strip()))


def guard_no_automatic_disk_format(path: str) -> ToolkitError | None:
    """Block any attempt to automatically target a raw block device."""
    if is_raw_block_device(path):
        return ToolkitError(
            code="ERR_SAFE_DISK_001",
            cause=f"Refused automatic operation on block device '{path}'.",
            diagnostic_cmd="lsblk -o NAME,SIZE,TRAN,RM,MODEL,FSTYPE,MOUNTPOINTS",
            recovery="Never format or overwrite block devices automatically. Use a Mac host with createinstallmedia.",
            status="BLOCKED",
        )
    return None


def verify_confirmation_phrase(user_input: str, expected: str = CONFIRMATION_PHRASE) -> bool:
    return user_input == expected


def evaluate_restore_safety(gate_input: RestoreGateInput) -> SafetyDecision:
    """Evaluate all mandatory safety gates before any destructive restore action."""
    passed: list[str] = []
    errors: list[ToolkitError] = []

    if not gate_input.restore_mode_enabled:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_MODE_001",
                cause="Restore mode is DISABLED by default in config/settings.toml.",
                diagnostic_cmd="grep restore_mode_enabled config/settings.toml",
                recovery="Keep restore disabled unless exact hardware and upstream support are verified, or use Finder/Apple Configurator on a Mac host.",
                status="BLOCKED",
            )
        )
    else:
        passed.append("Restore mode explicitly enabled in configuration.")

    if gate_input.detected_model != gate_input.target_model_expected:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_MODEL_002",
                cause=(
                    f"Exact target Mac model not verified "
                    f"(detected={gate_input.detected_model!r}, expected={gate_input.target_model_expected!r})."
                ),
                diagnostic_cmd="./toolkit.sh --action 8",
                recovery="Connect the target Mac in DFU mode and verify exact model identity before proceeding.",
                status="BLOCKED",
            )
        )
    else:
        passed.append(f"Exact target model verified ({gate_input.detected_model}).")

    if not gate_input.upstream_dfu_verified:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_UPSTREAM_003",
                cause="Upstream Linux DFU restore support is not verified for this target.",
                diagnostic_cmd="./toolkit.sh --action 9",
                recovery="Use Apple's official Finder (macOS Sonoma+) or Apple Configurator 2 on a compatible Mac host.",
                status="UNSUPPORTED",
            )
        )
    else:
        passed.append("Upstream libirecovery/idevicerestore target support verified.")

    if not gate_input.installer_verified:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_IPSW_004",
                cause="IPSW firmware archive integrity and target compatibility are not verified.",
                diagnostic_cmd="./toolkit.sh --validate <path-to.ipsw>",
                recovery="Validate an official Apple Universal IPSW matching the target model.",
                status="BLOCKED",
            )
        )
    else:
        passed.append("IPSW integrity and model compatibility verified.")

    if not gate_input.dependencies_verified:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_DEPS_005",
                cause="Required host DFU dependencies are missing or unverified.",
                diagnostic_cmd="./toolkit.sh --action 9",
                recovery="Verify or build libplist, libusbmuxd, libimobiledevice, libirecovery, libtatsu, and idevicerestore.",
                status="BLOCKED",
            )
        )
    else:
        passed.append("Host DFU dependencies verified.")

    if not gate_input.backup_confirmed:
        errors.append(
            ToolkitError(
                code="ERR_SAFE_BACKUP_006",
                cause="User has not confirmed that important data is backed up.",
                diagnostic_cmd="N/A (User confirmation required)",
                recovery="Back up all user data first, or attempt non-destructive DFU Revive on a Mac host.",
                status="BLOCKED",
            )
        )
    else:
        passed.append("Data backup confirmed by user.")

    if not verify_confirmation_phrase(gate_input.confirmation_phrase):
        errors.append(
            ToolkitError(
                code="ERR_SAFE_PHRASE_007",
                cause="Explicit erasure confirmation phrase did not match.",
                diagnostic_cmd=f"Required exact phrase: {CONFIRMATION_PHRASE}",
                recovery="Operation aborted safely. No device or disk was modified.",
                status="BLOCKED",
            )
        )
    else:
        passed.append("Explicit erasure confirmation phrase verified.")

    if errors:
        return SafetyDecision(
            allowed=False,
            passed_gates=passed,
            errors=errors,
            summary=f"BLOCKED: {len(errors)} safety gate(s) failed. No destructive action permitted.",
        )

    if gate_input.dry_run:
        return SafetyDecision(
            allowed=False,
            passed_gates=passed,
            errors=[],
            summary="DRY-RUN: All safety gates passed, but execution is skipped in dry-run mode.",
        )

    return SafetyDecision(
        allowed=True,
        passed_gates=passed,
        errors=[],
        summary="ALL SAFETY GATES PASSED.",
    )


def request_approval(
    prompt: str,
    dry_run: bool = False,
    non_interactive: bool = False,
    input_fn: Callable[[str], str] = input,
) -> bool:
    """Request explicit user approval before any host-modifying action."""
    if dry_run:
        return False
    if non_interactive:
        return False
    reply = input_fn(f"{prompt} [y/N]: ").strip().lower()
    return reply in {"y", "yes"}
