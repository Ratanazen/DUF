"""Application Controller v3.0 decoupling GUI and CLI from USB, DFU Monitor, DFU Entry Assistant,
IPSW Manager, Activation Lock Status, Recovery Backend, Diagnostic/Repair Service, and Test Center."""

from __future__ import annotations

import platform
from pathlib import Path
from typing import Optional

from .activation_lock import ACTIVATION_LOCK_INFO, analyze_activation_lock_signals
from .config import append_history, load_history, load_settings, save_settings
from .dfu_assistant import evaluate_dfu_entry_state
from .dfu_monitor import DfuMonitorService
from .diagnostics_repair import DiagnosticRepairService
from .firmware_manager import (
    FirmwareManager,
    filter_catalog,
    query_disk_space_bytes,
    verify_ipsw_file,
)
from .logger import DiagnosticLogger
from .models import (
    ActivationLockFinding,
    AppSettings,
    DependencyCheck,
    DfuAssistantGuidance,
    DfuMonitorEvent,
    DfuMonitorSnapshot,
    DiagnosticFinding,
    FirmwareEntry,
    FirmwareVerificationReport,
    HistoryEntry,
    RecoveryPreflightAssessment,
    RepairActionResult,
    TestRunSummary,
    UsbDevice,
    utc_now_iso,
)
from .recovery_backend import RecoveryBackend, probe_dependencies
from .test_runner import run_test_suite
from .usb_service import UsbConnectionTracker, UsbDetectionService


class ApplicationController:
    """Central v3.0 orchestrator preserving strict separation between USB detection and Recovery backend."""

    def __init__(
        self,
        settings_path: Optional[Path] = None,
        history_path: Optional[Path] = None,
        log_path: Optional[Path] = None,
        usb_service: Optional[UsbDetectionService] = None,
    ) -> None:
        self.settings_path = settings_path
        self.history_path = history_path
        self.logger = DiagnosticLogger(log_path=log_path)
        self.settings: AppSettings = load_settings(settings_path)
        self.usb_service = usb_service or UsbDetectionService()
        self.dfu_monitor = DfuMonitorService(self.usb_service, logger=self.logger)
        self.firmware_manager = FirmwareManager(logger=self.logger)
        self.recovery_backend = RecoveryBackend(logger=self.logger)
        self.diagnostic_service = DiagnosticRepairService(logger=self.logger)
        self._tracker = UsbConnectionTracker()
        self.events: list[DfuMonitorEvent] = []
        self.logger.info(
            "controller",
            "Initialized Arch Linux Apple Silicon DFU Toolkit v3.0 (read-only default; Target: Macmini9,1 / macOS Sequoia 15).",
        )

    def host_summary(self) -> dict[str, object]:
        dl_dir = Path(self.settings.download_dir)
        total_b, free_b = query_disk_space_bytes(dl_dir)
        os_name = "Linux"
        os_rel = Path("/etc/os-release")
        if os_rel.is_file():
            for line in os_rel.read_text(encoding="utf-8", errors="replace").splitlines():
                if line.startswith("PRETTY_NAME="):
                    os_name = line.split("=", 1)[1].strip().strip('"')
                    break
        return {
            "os": os_name,
            "kernel": platform.release(),
            "arch": platform.machine(),
            "python": platform.python_version(),
            "download_dir": str(dl_dir),
            "disk_free_gib": round(free_b / (1024**3), 2),
            "disk_total_gib": round(total_b / (1024**3), 2),
            "target_model": self.settings.target_model,
            "target_macos_major": self.settings.target_macos_major,
        }

    def detect_usb(self, apple_only: bool = False) -> list[UsbDevice]:
        devices = (
            self.usb_service.scan_apple_devices(timeout_secs=self.settings.command_timeout_secs)
            if apple_only
            else self.usb_service.scan_all(timeout_secs=self.settings.command_timeout_secs)
        )
        apple_now = [d for d in devices if d.is_apple]
        for ev in self._tracker.update(apple_now):
            self.events.append(ev)
            self.logger.info("usb", ev.summary)
        return devices

    def monitor_snapshot(self, force_irecovery: bool = False) -> DfuMonitorSnapshot:
        snap = self.dfu_monitor.snapshot(
            timeout_secs=self.settings.command_timeout_secs,
            force_irecovery=force_irecovery,
        )
        for ev in self._tracker.update(snap.apple_devices):
            self.events.append(ev)
            self.logger.info("usb", ev.summary)
        return snap

    def dfu_entry_guidance(self, snapshot: Optional[DfuMonitorSnapshot] = None) -> DfuAssistantGuidance:
        snap = snapshot or self.monitor_snapshot(force_irecovery=False)
        return evaluate_dfu_entry_state(snap, target_model=self.settings.target_model)

    def list_dependencies(self) -> list[DependencyCheck]:
        return probe_dependencies()

    def fetch_firmware_catalog(
        self,
        identifier: Optional[str] = None,
        major_version: Optional[str] = None,
        signed_only: bool = False,
    ) -> list[FirmwareEntry]:
        target = identifier or self.settings.target_model
        entries = self.firmware_manager.fetch_catalog(
            identifier=target,
            timeout_secs=self.settings.network_timeout_secs,
        )
        if major_version or signed_only:
            return filter_catalog(entries, major_version=major_version, signed_only=signed_only)
        return entries

    def verify_firmware(
        self,
        ipsw_path: Path,
        expected_sha256: Optional[str] = None,
        compute_hash: bool = True,
    ) -> FirmwareVerificationReport:
        report = verify_ipsw_file(
            ipsw_path,
            target_model=self.settings.target_model,
            expected_sha256=expected_sha256,
            compute_hash=compute_hash,
        )
        self.record_history(
            operation="firmware_verify",
            target=str(ipsw_path),
            status="PASS" if report.valid else "FAIL",
            detail=(
                f"macOS {report.product_version} ({report.build_version})"
                if report.valid
                else "; ".join(report.errors)
            ),
        )
        return report

    def check_revive(
        self,
        ipsw_path: Optional[Path] = None,
        expected_sha256: Optional[str] = None,
    ) -> tuple[RecoveryPreflightAssessment, Optional[FirmwareVerificationReport]]:
        snap = self.monitor_snapshot(force_irecovery=False)
        assessment, fw = self.recovery_backend.assess_revive(
            snap,
            ipsw_path=ipsw_path,
            target_model=self.settings.target_model,
            expected_sha256=expected_sha256,
        )
        self.record_history(
            operation="revive_check",
            target=self.settings.target_model,
            status="READY_EXPERIMENTAL" if assessment.can_proceed_safely else "BLOCKED",
            detail="; ".join(assessment.blockers) if assessment.blockers else "Preflight passed (experimental).",
        )
        return assessment, fw

    def check_restore(
        self,
        ipsw_path: Optional[Path] = None,
        expected_sha256: Optional[str] = None,
    ) -> tuple[RecoveryPreflightAssessment, Optional[FirmwareVerificationReport]]:
        snap = self.monitor_snapshot(force_irecovery=False)
        assessment, fw = self.recovery_backend.assess_restore(
            snap,
            ipsw_path=ipsw_path,
            target_model=self.settings.target_model,
            expected_sha256=expected_sha256,
        )
        self.record_history(
            operation="restore_check",
            target=self.settings.target_model,
            status="PREFLIGHT_OK_MANUAL_ONLY" if assessment.can_proceed_safely else "BLOCKED",
            detail="; ".join(assessment.blockers) if assessment.blockers else "Preflight passed (no auto-exec).",
        )
        return assessment, fw

    def run_diagnostics(
        self,
        ipsw_path: Optional[Path] = None,
        check_network: bool = False,
    ) -> list[DiagnosticFinding]:
        snap = self.monitor_snapshot(force_irecovery=False)
        return self.diagnostic_service.run_diagnostics(
            snapshot=snap,
            download_dir=Path(self.settings.download_dir),
            target_model=self.settings.target_model,
            ipsw_path=ipsw_path,
            check_network=check_network,
        )

    def apply_safe_repair(self, repair_id: str, confirmed: bool = False) -> RepairActionResult:
        res = self.diagnostic_service.apply_safe_repair(
            repair_id=repair_id,
            confirmed=confirmed,
            download_dir=Path(self.settings.download_dir),
        )
        self.record_history(
            operation="safe_repair",
            target=repair_id,
            status="APPLIED_VERIFIED" if (res.applied and res.verified) else ("APPLIED" if res.applied else "BLOCKED"),
            detail=res.summary,
        )
        return res

    def check_activation_lock_logs(self) -> ActivationLockFinding:
        entries = self.logger.read_persisted_tail(limit=200) or self.logger.entries(limit=200)
        return analyze_activation_lock_signals([e.format_line() for e in entries])

    def run_tests(self, suite: str = "all") -> TestRunSummary:
        summary = run_test_suite(suite=suite)
        self.record_history(
            operation=f"test_{suite}",
            target="rios-dfu",
            status="PASS" if summary.failed == 0 else "FAIL",
            detail=f"passed={summary.passed}, failed={summary.failed}, skipped={summary.skipped} ({summary.duration_secs}s)",
        )
        return summary

    def save_user_settings(self, updated: AppSettings) -> Path:
        self.settings = updated
        path = save_settings(updated, self.settings_path)
        self.logger.info("settings", f"Saved settings to {path}")
        return path

    def get_history(self) -> list[HistoryEntry]:
        return load_history(self.history_path)

    def record_history(self, operation: str, target: str, status: str, detail: str) -> None:
        append_history(
            HistoryEntry(
                timestamp=utc_now_iso(),
                operation=operation,
                target=target,
                status=status,
                detail=detail,
            ),
            path=self.history_path,
        )

    @staticmethod
    def activation_lock_info() -> dict[str, object]:
        return ACTIVATION_LOCK_INFO
