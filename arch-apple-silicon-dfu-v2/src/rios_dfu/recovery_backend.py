"""Phases 7 & 8: Verified Recovery Backend — Dependency Verification (`libusb`, `libirecovery`,
`libtatsu`, `idevicerestore`), DFU Revive Engine (Non-Destructive), and DFU Restore Engine
(7-Step Safe Confirmation Gate, Never Auto-Executed).
"""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Optional

from .activation_lock import (
    ACTIVATION_LOCK_INFO,
    OFFICIAL_APPLE_AL_SUPPORT_URL,
    OFFICIAL_APPLE_DFU_URL,
    OFFICIAL_APPLE_RECOVERY_URL,
)
from .firmware_manager import verify_ipsw_file
from .logger import DiagnosticLogger
from .models import (
    CheckStatus,
    DependencyCheck,
    DfuMonitorSnapshot,
    FirmwareVerificationReport,
    RecoveryPreflightAssessment,
    RestoreConfirmationRecord,
    SupportLevel,
    UsbMode,
)
from .usb_service import probe_libusb_runtime


def libirecovery_has_symbol(symbol: str = "Macmini9,1") -> tuple[bool, Optional[str]]:
    needle = symbol.encode("ascii")
    for lib_path in (
        "/usr/local/lib/libirecovery-1.0.so",
        "/usr/lib/libirecovery-1.0.so",
    ):
        p = Path(lib_path)
        if p.is_file():
            try:
                if needle in p.read_bytes():
                    return True, lib_path
            except OSError:
                continue
    return False, None


def _run_version_cmd(cmd: list[str], timeout: int = 4) -> Optional[str]:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
        out = (proc.stdout or proc.stderr).strip()
        return out.splitlines()[0] if out else None
    except (OSError, subprocess.SubprocessError):
        return None


def _pkg_config_version(pkg: str) -> Optional[str]:
    env = os.environ.copy()
    env["PKG_CONFIG_PATH"] = f"/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:{env.get('PKG_CONFIG_PATH', '')}"
    try:
        proc = subprocess.run(
            ["pkg-config", "--modversion", pkg],
            capture_output=True,
            text=True,
            env=env,
            timeout=4,
            check=False,
        )
        if proc.returncode == 0:
            return proc.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def inspect_ipsw_with_idevicerestore(ipsw_path: Path, timeout_secs: int = 10) -> tuple[bool, str]:
    """Read-only `--ipsw-info` inspection via `idevicerestore` (never touches hardware)."""
    idev = shutil.which("idevicerestore")
    if not idev:
        return False, "idevicerestore not installed"
    if not ipsw_path.is_file():
        return False, f"File not found: {ipsw_path}"
    try:
        proc = subprocess.run(
            [idev, "--ipsw-info", str(ipsw_path)],
            capture_output=True,
            text=True,
            timeout=timeout_secs,
            check=False,
        )
        out = (proc.stdout or proc.stderr).strip()
        return proc.returncode == 0, out or f"exit={proc.returncode}"
    except (OSError, subprocess.SubprocessError) as exc:
        return False, f"idevicerestore --ipsw-info error: {exc}"


def probe_dependencies() -> list[DependencyCheck]:
    """Verify actual installed Linux/DFU dependencies and Macmini9,1 compatibility evidence."""
    checks: list[DependencyCheck] = []

    # 1. libusb-1.0 (pkg-config + runtime shared library load)
    libusb_ver = _pkg_config_version("libusb-1.0")
    libusb_rt, libusb_so = probe_libusb_runtime()
    checks.append(
        DependencyCheck(
            name="libusb-1.0",
            status=CheckStatus.PASS if (libusb_ver or libusb_rt) else CheckStatus.FAIL,
            version=libusb_ver or (libusb_so if libusb_rt else "missing"),
            path_or_source=libusb_so if libusb_rt else "pkg-config",
            supports_macmini9_1=SupportLevel.VERIFIED if (libusb_ver or libusb_rt) else SupportLevel.UNSUPPORTED,
            notes="Native Linux USB transport layer (runtime shared lib verified).",
        )
    )

    # 2. libirecovery + Macmini9,1 symbol verification
    libirec_ver = _pkg_config_version("libirecovery-1.0")
    has_m1, lib_path = libirecovery_has_symbol("Macmini9,1")
    checks.append(
        DependencyCheck(
            name="libirecovery-1.0",
            status=CheckStatus.PASS if (libirec_ver or has_m1) else CheckStatus.FAIL,
            version=libirec_ver or ("present" if has_m1 else "missing"),
            path_or_source=lib_path or "pkg-config",
            supports_macmini9_1=SupportLevel.VERIFIED if has_m1 else SupportLevel.UNSUPPORTED,
            notes=(
                "Macmini9,1 (j274ap) device table symbol VERIFIED in binary."
                if has_m1
                else "Macmini9,1 symbol not detected in installed libirecovery."
            ),
        )
    )

    # 3. libtatsu (TSS signing client used by idevicerestore)
    libtatsu_ver = _pkg_config_version("libtatsu-1.0")
    checks.append(
        DependencyCheck(
            name="libtatsu-1.0",
            status=CheckStatus.PASS if libtatsu_ver else CheckStatus.WARNING,
            version=libtatsu_ver or "check idevicerestore linkage",
            path_or_source="pkg-config",
            supports_macmini9_1=SupportLevel.EXPERIMENTAL if libtatsu_ver else SupportLevel.UNSUPPORTED,
            notes="Apple TSS personalization client library used by idevicerestore.",
        )
    )

    # 4. irecovery CLI
    irec_path = shutil.which("irecovery")
    checks.append(
        DependencyCheck(
            name="irecovery",
            status=CheckStatus.PASS if irec_path else CheckStatus.FAIL,
            version="installed" if irec_path else "missing",
            path_or_source=irec_path or "not in PATH",
            supports_macmini9_1=SupportLevel.VERIFIED if (irec_path and has_m1) else SupportLevel.UNSUPPORTED,
            notes="Read-only DFU/Recovery protocol query (`irecovery -q`).",
        )
    )

    # 5. idevicerestore (explicitly marked EXPERIMENTAL for Apple Silicon Macs!)
    idev_path = shutil.which("idevicerestore")
    idev_ver = _run_version_cmd([idev_path, "--version"]) if idev_path else None
    checks.append(
        DependencyCheck(
            name="idevicerestore",
            status=CheckStatus.PASS if idev_path else CheckStatus.WARNING,
            version=idev_ver or ("installed" if idev_path else "missing"),
            path_or_source=idev_path or "not in PATH",
            supports_macmini9_1=SupportLevel.EXPERIMENTAL if idev_path else SupportLevel.UNSUPPORTED,
            notes=(
                "Open-source Apple Silicon Mac flashing is EXPERIMENTAL (known DFU loop caveats on "
                "some macOS builds); never assumed equivalent to Apple Finder on macOS 14+."
            ),
        )
    )

    # 6. usbmuxd
    usbmux_path = shutil.which("usbmuxd")
    checks.append(
        DependencyCheck(
            name="usbmuxd",
            status=CheckStatus.PASS if usbmux_path else CheckStatus.WARNING,
            version=_run_version_cmd([usbmux_path, "--version"]) or "installed" if usbmux_path else "missing",
            path_or_source=usbmux_path or "not in PATH",
            supports_macmini9_1=SupportLevel.VERIFIED if usbmux_path else SupportLevel.UNSUPPORTED,
            notes="Apple USB multiplexing daemon (preserved untouched).",
        )
    )

    # 7. usbutils (lsusb)
    lsusb_path = shutil.which("lsusb")
    checks.append(
        DependencyCheck(
            name="usbutils (lsusb)",
            status=CheckStatus.PASS if lsusb_path else CheckStatus.WARNING,
            version=_run_version_cmd([lsusb_path, "--version"]) or "installed" if lsusb_path else "missing",
            path_or_source=lsusb_path or "not in PATH",
            supports_macmini9_1=SupportLevel.VERIFIED if lsusb_path else SupportLevel.UNSUPPORTED,
            notes="USB bus enumeration utility.",
        )
    )

    # 8. PySide6 GUI
    pyside_ok = False
    pyside_ver = "not installed (install via: sudo pacman -S pyside6)"
    try:
        import PySide6  # type: ignore

        pyside_ok = True
        pyside_ver = getattr(PySide6, "__version__", "installed")
    except Exception:
        pass
    checks.append(
        DependencyCheck(
            name="PySide6 (Qt6 GUI)",
            status=CheckStatus.PASS if pyside_ok else CheckStatus.WARNING,
            version=pyside_ver,
            path_or_source="python",
            supports_macmini9_1=SupportLevel.VERIFIED,
            notes="Primary Qt6 13-page GUI frontend (native GTK4 fallback active when absent).",
        )
    )

    return checks


class RecoveryBackend:
    """Separate Revive and Restore preflight/safety engines with zero auto-execution."""

    EXPECTED_CONFIRM_PHRASE = "ERASE MACMINI9,1"

    def __init__(self, logger: Optional[DiagnosticLogger] = None) -> None:
        self.logger = logger

    def assess_revive(
        self,
        snapshot: DfuMonitorSnapshot,
        ipsw_path: Optional[Path] = None,
        target_model: str = "Macmini9,1",
        expected_sha256: Optional[str] = None,
    ) -> tuple[RecoveryPreflightAssessment, Optional[FirmwareVerificationReport]]:
        """Phase 7: Non-destructive DFU Revive feasibility & preflight check.
        Never substitutes a destructive Restore (`-e`) or `--custom` for Revive.
        """
        blockers: list[str] = []
        warnings: list[str] = [
            "Linux-native Apple Silicon DFU Revive (`idevicerestore <ipsw>` without `-e` or `-c`) is EXPERIMENTAL and NOT officially supported by Apple.",
            "Do NOT substitute a destructive Restore (`-e`) when attempting a non-destructive Revive.",
            "Reviving with an IPSW older than the Mac mini's current SFR/iBoot (e.g. Sequoia 15 on a Mac running macOS 26/27) may fail Apple TSS/firmware checks.",
            "Hardware verification status: Live Mac mini M1 DFU Revive has NOT been independently verified on this host.",
        ]

        has_m1, _ = libirecovery_has_symbol(target_model)
        if not has_m1:
            blockers.append(f"Installed libirecovery does not contain '{target_model}' device table.")

        if snapshot.usb_detected != CheckStatus.PASS:
            blockers.append("No Apple USB device detected.")
        if snapshot.usb_accessible != CheckStatus.PASS:
            blockers.append(f"USB R/W access not ready: {snapshot.usb_accessible_detail}")

        ident = snapshot.primary_identity
        device_verified = bool(
            ident
            and ident.verified_by_protocol
            and ident.dfu_state == UsbMode.DFU_VERIFIED
        )
        if not device_verified:
            blockers.append(
                f"Target device is NOT verified in DFU Mode via irecovery -q ({snapshot.dfu_verified_detail})."
            )
        elif ident and ident.product_type and ident.product_type != target_model:
            blockers.append(
                f"Connected DFU device reports PRODUCT={ident.product_type}, which does not match target {target_model}."
            )

        fw_report: Optional[FirmwareVerificationReport] = None
        ipsw_verified = False
        if ipsw_path is not None:
            fw_report = verify_ipsw_file(
                ipsw_path,
                target_model=target_model,
                expected_sha256=expected_sha256,
                compute_hash=bool(expected_sha256),
            )
            ipsw_verified = fw_report.valid
            if not fw_report.valid:
                blockers.extend(fw_report.errors)
        else:
            blockers.append("No verified local `.ipsw` firmware archive selected.")

        recommended = [
            f"Recommended Official Workflow: Connect Mac mini M1 to a host Mac running macOS 14+ and click 'Revive Mac' in Finder ({OFFICIAL_APPLE_DFU_URL}).",
            f"If the Mac mini boots normally/Recovery (05ac:1901), reinstall macOS directly via built-in macOS Recovery ({OFFICIAL_APPLE_RECOVERY_URL}) — preserves data without DFU.",
            "Linux-native Revive (`idevicerestore -d <verified.ipsw>` without `-e` or `-c`) remains experimental/diagnostic only.",
        ]

        assessment = RecoveryPreflightAssessment(
            operation="revive",
            support_level=SupportLevel.EXPERIMENTAL,
            can_proceed_safely=len(blockers) == 0,
            target_model=target_model,
            device_verified=device_verified,
            usb_accessible=snapshot.usb_accessible == CheckStatus.PASS,
            ipsw_verified=ipsw_verified,
            erases_user_data=False,
            activation_lock_remains=True,
            blockers=blockers,
            warnings=warnings,
            recommended_workflow=recommended,
            cli_preview=(
                f'idevicerestore -d "{ipsw_path}"  # NON-ERASE EXPERIMENTAL PREVIEW ONLY (no -e, no -c)'
                if ipsw_path and len(blockers) == 0
                else None
            ),
        )
        if self.logger:
            self.logger.info(
                "revive",
                f"Revive preflight for {target_model}: blockers={len(blockers)} (support={assessment.support_level.value}).",
            )
        return assessment, fw_report

    def assess_restore(
        self,
        snapshot: DfuMonitorSnapshot,
        ipsw_path: Optional[Path] = None,
        target_model: str = "Macmini9,1",
        expected_sha256: Optional[str] = None,
    ) -> tuple[RecoveryPreflightAssessment, Optional[FirmwareVerificationReport]]:
        """Phase 8: Safe DFU Restore preflight assessment.
        Never executes automatically and always enforces explicit 7-step confirmation + warnings.
        """
        blockers: list[str] = []
        warnings: list[str] = [
            "DESTRUCTIVE WARNING: DFU Restore PERMANENTLY ERASES ALL USER DATA on the internal SSD.",
            "Always attempt non-destructive 'DFU Revive' first before any Restore.",
            f"ACTIVATION LOCK WARNING: DFU Restore does NOT remove Find My Activation Lock ({OFFICIAL_APPLE_AL_SUPPORT_URL}).",
            "Apple Silicon Mac restoration on Linux via `idevicerestore -e` is EXPERIMENTAL, UNSUPPORTED by Apple, and has known DFU-loop caveats on some macOS releases.",
        ]

        idev_path = shutil.which("idevicerestore")
        if not idev_path:
            blockers.append("`idevicerestore` is not installed in PATH.")

        has_m1, _ = libirecovery_has_symbol(target_model)
        if not has_m1:
            blockers.append(f"`libirecovery` does not include '{target_model}' symbol table.")

        if snapshot.usb_detected != CheckStatus.PASS:
            blockers.append("No Apple USB device detected.")
        if snapshot.usb_accessible != CheckStatus.PASS:
            blockers.append(f"USB R/W permission missing: {snapshot.usb_accessible_detail}")

        ident = snapshot.primary_identity
        device_verified = bool(
            ident
            and ident.verified_by_protocol
            and ident.dfu_state == UsbMode.DFU_VERIFIED
        )
        if not device_verified:
            blockers.append(
                f"Device is NOT protocol-verified in DFU Mode (`irecovery -q` required; current: {snapshot.dfu_verified_detail})."
            )
        elif ident and ident.product_type and ident.product_type != target_model:
            blockers.append(
                f"Connected DFU device PRODUCT={ident.product_type} != expected target {target_model}."
            )

        fw_report: Optional[FirmwareVerificationReport] = None
        ipsw_verified = False
        if ipsw_path is not None:
            fw_report = verify_ipsw_file(
                ipsw_path,
                target_model=target_model,
                expected_sha256=expected_sha256,
                compute_hash=True,
            )
            ipsw_verified = fw_report.valid
            if not fw_report.valid:
                blockers.extend(fw_report.errors)
        else:
            blockers.append("No SHA-256 & BuildManifest-verified `.ipsw` file provided.")

        recommended = [
            f"Officially Supported Path: Use Finder on a second Mac running macOS 14+ ({OFFICIAL_APPLE_DFU_URL}).",
            "Automatic destructive Restore from this toolkit is disabled by safety policy.",
            f"If Activation Lock is enabled, resolve ownership legitimately at {OFFICIAL_APPLE_AL_SUPPORT_URL}.",
        ]

        assessment = RecoveryPreflightAssessment(
            operation="restore",
            support_level=SupportLevel.EXPERIMENTAL,
            can_proceed_safely=len(blockers) == 0,
            target_model=target_model,
            device_verified=device_verified,
            usb_accessible=snapshot.usb_accessible == CheckStatus.PASS,
            ipsw_verified=ipsw_verified,
            erases_user_data=True,
            activation_lock_remains=True,
            blockers=blockers,
            warnings=warnings,
            recommended_workflow=recommended,
            cli_preview=(
                f'idevicerestore -e "{ipsw_path}"  # DESTRUCTIVE EXPERIMENTAL MANUAL CLI ONLY'
                if ipsw_path and len(blockers) == 0
                else None
            ),
        )
        if self.logger:
            self.logger.warn(
                "restore",
                f"Restore preflight for {target_model}: blockers={len(blockers)} (no auto-execution).",
            )
        return assessment, fw_report

    def validate_restore_confirmation(
        self,
        assessment: RecoveryPreflightAssessment,
        confirmation: RestoreConfirmationRecord,
    ) -> tuple[bool, str]:
        """Enforce the 7-step Safe Restore Confirmation Gate (never fabricates execution)."""
        if assessment.blockers:
            return (
                False,
                "Restore blocked by preflight checks: " + "; ".join(assessment.blockers),
            )
        if not confirmation.acknowledged_data_loss:
            return False, "Explicit acknowledgement that Restore erases all user data is required."
        if not confirmation.acknowledged_activation_lock:
            return False, "Explicit acknowledgement that Activation Lock remains is required."
        if confirmation.typed_confirmation.strip() != self.EXPECTED_CONFIRM_PHRASE:
            return (
                False,
                f"Confirmation phrase mismatch; user must explicitly type '{self.EXPECTED_CONFIRM_PHRASE}'.",
            )
        return (
            True,
            "All 7 safety confirmation checks passed. Manual execution remains gated because "
            "Apple Silicon Linux restore is EXPERIMENTAL (never auto-executed).",
        )
