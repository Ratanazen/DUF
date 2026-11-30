"""Typed domain models for Arch Linux Apple Silicon DFU Toolkit v2.0."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Any, Optional


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


class SupportLevel(str, Enum):
    VERIFIED = "VERIFIED"
    EXPERIMENTAL = "EXPERIMENTAL"
    UNSUPPORTED = "UNSUPPORTED"
    NOT_IMPLEMENTED = "NOT IMPLEMENTED"


class UsbMode(str, Enum):
    DISCONNECTED = "DISCONNECTED"
    DFU_VERIFIED = "DFU_VERIFIED"
    DFU_CANDIDATE = "DFU_CANDIDATE"
    RECOVERY = "RECOVERY"
    BOOTED_MAC_USB = "BOOTED_MAC_USB"
    NORMAL_IOS = "NORMAL_IOS"
    APPLE_OTHER = "APPLE_OTHER"
    STANDARD_USB = "STANDARD_USB"


class CheckStatus(str, Enum):
    PASS = "PASS"
    WARNING = "WARNING"
    FAIL = "FAIL"
    BLOCKED = "BLOCKED"
    NOT_TESTED = "NOT_TESTED"


@dataclass
class UsbPermissionInfo:
    node_path: Optional[str] = None
    exists: bool = False
    readable_writable: bool = False
    permission_denied: bool = False
    mode_octal: Optional[str] = None
    owner_uid: Optional[int] = None
    group_gid: Optional[int] = None
    message: str = "USB device node unavailable"
    remediation: str = ""

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class UsbInterfaceDescriptor:
    """USB interface descriptor read directly from Linux sysfs (e.g. DFU fe:01:02, CDC-NCM 02:0d)."""

    interface_dir: str
    interface_class: str
    interface_subclass: str
    interface_protocol: str
    interface_name: str = ""

    @property
    def triple(self) -> str:
        return f"{self.interface_class}:{self.interface_subclass}:{self.interface_protocol}"

    @property
    def is_usb_dfu_interface(self) -> bool:
        return self.interface_class.lower() == "fe" and self.interface_subclass.lower() == "01"

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["triple"] = self.triple
        data["is_usb_dfu_interface"] = self.is_usb_dfu_interface
        return data


@dataclass
class UsbDevice:
    vendor_id: str
    product_id: str
    bus: str
    device_num: str
    manufacturer: str = ""
    product: str = ""
    serial_masked: Optional[str] = None
    bcd_device: Optional[str] = None
    speed_mbps: Optional[str] = None
    sysfs_path: Optional[str] = None
    mode: UsbMode = UsbMode.STANDARD_USB
    source: str = "sysfs"
    permission: UsbPermissionInfo = field(default_factory=UsbPermissionInfo)
    interfaces: list[UsbInterfaceDescriptor] = field(default_factory=list)
    detected_at: str = field(default_factory=utc_now_iso)

    @property
    def has_dfu_usb_interface(self) -> bool:
        return any(iface.is_usb_dfu_interface for iface in self.interfaces)

    @property
    def vid_pid(self) -> str:
        return f"{self.vendor_id.lower()}:{self.product_id.lower()}"

    @property
    def is_apple(self) -> bool:
        return self.vendor_id.lower() == "05ac"

    @property
    def display_name(self) -> str:
        parts = [p for p in (self.manufacturer.strip(), self.product.strip()) if p]
        return " ".join(parts) if parts else f"USB Device ({self.vid_pid})"

    @property
    def stable_key(self) -> str:
        return f"{self.vid_pid}@{self.bus}:{self.device_num}"

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["mode"] = self.mode.value
        data["vid_pid"] = self.vid_pid
        data["display_name"] = self.display_name
        data["has_dfu_usb_interface"] = self.has_dfu_usb_interface
        data["interfaces"] = [i.to_dict() for i in self.interfaces]
        return data


@dataclass
class DeviceIdentity:
    """Hardware identity parsed strictly from protocol queries (never fabricated)."""

    connected: bool = False
    device_name: Optional[str] = None
    product_type: Optional[str] = None
    cpid: Optional[str] = None
    ecid_masked: Optional[str] = None
    bdid: Optional[str] = None
    board_config: Optional[str] = None
    mode_reported: Optional[str] = None
    vendor_id: Optional[str] = None
    product_id: Optional[str] = None
    dfu_state: UsbMode = UsbMode.DISCONNECTED
    connection_status: str = "Disconnected"
    verified_by_protocol: bool = False
    source: str = "none"
    permission: UsbPermissionInfo = field(default_factory=UsbPermissionInfo)
    notes: list[str] = field(default_factory=list)
    inspected_at: str = field(default_factory=utc_now_iso)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["dfu_state"] = self.dfu_state.value
        return data


@dataclass
class DfuMonitorEvent:
    timestamp: str
    event_type: str  # "connected", "disconnected", "mode_changed", "timeout", "error"
    device_key: str
    summary: str

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class DfuMonitorSnapshot:
    usb_detected: CheckStatus
    usb_detected_detail: str
    usb_accessible: CheckStatus
    usb_accessible_detail: str
    dfu_verified: CheckStatus
    dfu_verified_detail: str
    restore_supported: CheckStatus
    restore_supported_detail: str
    apple_devices: list[UsbDevice] = field(default_factory=list)
    primary_identity: Optional[DeviceIdentity] = None
    timed_out: bool = False
    error_message: Optional[str] = None
    checked_at: str = field(default_factory=utc_now_iso)

    def to_dict(self) -> dict[str, Any]:
        return {
            "usb_detected": {"status": self.usb_detected.value, "detail": self.usb_detected_detail},
            "usb_accessible": {
                "status": self.usb_accessible.value,
                "detail": self.usb_accessible_detail,
            },
            "dfu_verified": {"status": self.dfu_verified.value, "detail": self.dfu_verified_detail},
            "restore_supported": {
                "status": self.restore_supported.value,
                "detail": self.restore_supported_detail,
            },
            "apple_devices": [d.to_dict() for d in self.apple_devices],
            "primary_identity": self.primary_identity.to_dict() if self.primary_identity else None,
            "timed_out": self.timed_out,
            "error_message": self.error_message,
            "checked_at": self.checked_at,
        }


@dataclass
class FirmwareEntry:
    identifier: str
    version: str
    build_id: str
    filename: str
    download_url: str
    size_bytes: int
    sha256: Optional[str] = None
    sha1: Optional[str] = None
    release_date: str = ""
    catalog_signed: Optional[bool] = None
    catalog_source: str = "api.ipsw.me (third-party catalog; Apple CDN URL)"
    is_apple_cdn: bool = False

    @property
    def size_gib(self) -> float:
        return self.size_bytes / (1024**3)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["size_gib"] = round(self.size_gib, 2)
        return data


@dataclass
class FirmwareVerificationReport:
    path: str
    valid: bool
    size_bytes: int
    actual_allocated_bytes: int
    sha256: Optional[str]
    expected_sha256: Optional[str]
    sha256_matched: Optional[bool]
    zip_valid: bool
    has_build_manifest: bool
    product_version: Optional[str]
    build_version: Optional[str]
    supported_models: list[str] = field(default_factory=list)
    compatible_with_target: bool = False
    target_model: str = "Macmini9,1"
    errors: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    verified_at: str = field(default_factory=utc_now_iso)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class DependencyCheck:
    name: str
    status: CheckStatus
    version: str
    path_or_source: str
    supports_macmini9_1: SupportLevel
    notes: str

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["status"] = self.status.value
        data["supports_macmini9_1"] = self.supports_macmini9_1.value
        return data


@dataclass
class RecoveryPreflightAssessment:
    operation: str  # "revive" or "restore"
    support_level: SupportLevel
    can_proceed_safely: bool
    target_model: str
    device_verified: bool
    usb_accessible: bool
    ipsw_verified: bool
    erases_user_data: bool
    activation_lock_remains: bool
    blockers: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    recommended_workflow: list[str] = field(default_factory=list)
    cli_preview: Optional[str] = None
    checked_at: str = field(default_factory=utc_now_iso)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["support_level"] = self.support_level.value
        return data


@dataclass
class RestoreConfirmationRecord:
    target_device_summary: str
    ipsw_path: str
    ipsw_sha256: Optional[str]
    acknowledged_data_loss: bool
    acknowledged_activation_lock: bool
    typed_confirmation: str
    confirmed_at: str = field(default_factory=utc_now_iso)

    def is_valid(self, expected_phrase: str = "ERASE MACMINI9,1") -> bool:
        return (
            bool(self.target_device_summary.strip())
            and bool(self.ipsw_path.strip())
            and self.acknowledged_data_loss
            and self.acknowledged_activation_lock
            and self.typed_confirmation.strip() == expected_phrase
        )


@dataclass
class HistoryEntry:
    timestamp: str
    operation: str
    target: str
    status: str
    detail: str

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class AppSettings:
    theme: str = "dark"  # "dark", "light", "system"
    target_model: str = "Macmini9,1"
    target_macos_major: str = "15"  # macOS Sequoia 15 default filter
    download_dir: str = ""
    poll_interval_ms: int = 2000
    command_timeout_secs: int = 8
    network_timeout_secs: int = 15

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class DfuAssistantStep:
    number: int
    title: str
    instruction: str
    timing_hint: str
    critical_warning: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class DfuAssistantGuidance:
    target_model: str
    live_stage: str  # "WAITING_USB", "BOOTED_MAC_DETECTED", "RECOVERY_DETECTED", "PERMISSION_BLOCKED", "DFU_CANDIDATE", "DFU_VERIFIED"
    headline: str
    next_action: str
    troubleshooting: list[str] = field(default_factory=list)
    software_cannot_force_dfu_notice: str = (
        "Linux software CANNOT remotely force a Mac mini M1 into DFU Mode; "
        "the physical AC power + Power button sequence on the DFU port is strictly required."
    )
    steps: list[DfuAssistantStep] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["steps"] = [s.to_dict() for s in self.steps]
        return data


@dataclass
class ActivationLockFinding:
    detected_in_logs: bool
    matched_signals: list[str] = field(default_factory=list)
    explanation: str = ""
    official_steps: list[str] = field(default_factory=list)
    prohibited_actions: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class DiagnosticFinding:
    code: str
    category: str
    severity: CheckStatus
    title: str
    problem: str
    proposed_fix: str
    affected_files: list[str] = field(default_factory=list)
    requires_confirmation: bool = True
    can_auto_repair_user_local: bool = False
    repair_id: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["severity"] = self.severity.value
        return data


@dataclass
class RepairActionResult:
    repair_id: str
    applied: bool
    verified: bool
    summary: str
    affected_files: list[str] = field(default_factory=list)
    verification_detail: str = ""

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class TestRunSummary:
    suite: str  # "unit", "integration", "hardware", "all"
    simulated: bool
    passed: int
    failed: int
    skipped: int
    duration_secs: float
    details: list[str] = field(default_factory=list)
    ran_at: str = field(default_factory=utc_now_iso)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)
