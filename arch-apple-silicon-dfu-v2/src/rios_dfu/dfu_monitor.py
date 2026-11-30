"""Phase 3: DFU & Recovery Monitor with `irecovery -q` protocol parsing and real-time polling.

Never invents CPID/ECID/BDID/BoardConfig, never infers Macmini9,1 from bcdDevice alone,
and never claims DFU mode from a black display alone.
"""

from __future__ import annotations

import shutil
import subprocess
from typing import Optional

from .logger import DiagnosticLogger
from .models import (
    CheckStatus,
    DeviceIdentity,
    DfuMonitorSnapshot,
    UsbDevice,
    UsbMode,
    UsbPermissionInfo,
)
from .usb_service import UsbDetectionService, mask_identifier


def parse_irecovery_query(raw: str) -> Optional[DeviceIdentity]:
    """Parse `irecovery -q` key-value output without fabricating missing fields."""
    fields: dict[str, str] = {}
    for line in raw.splitlines():
        if ":" not in line:
            continue
        k, v = line.split(":", 1)
        key = k.strip().upper()
        val = v.strip()
        if key and val and val.upper() != "N/A":
            fields[key] = val

    if not fields or not any(k in fields for k in ("PRODUCT", "CPID", "MODE", "ECID")):
        return None

    mode_str = fields.get("MODE", "")
    mode_low = mode_str.lower()
    if "dfu" in mode_low:
        dfu_state = UsbMode.DFU_VERIFIED
        pid = "1227"
    elif "recovery" in mode_low:
        dfu_state = UsbMode.RECOVERY
        pid = "1281"
    else:
        dfu_state = UsbMode.APPLE_OTHER
        pid = None

    ecid_raw = fields.get("ECID")
    return DeviceIdentity(
        connected=True,
        device_name=fields.get("NAME"),
        product_type=fields.get("PRODUCT"),
        cpid=fields.get("CPID"),
        ecid_masked=mask_identifier(ecid_raw) if ecid_raw else None,
        bdid=fields.get("BDID"),
        board_config=fields.get("MODEL") or fields.get("BOARD"),
        mode_reported=mode_str or None,
        vendor_id="05ac",
        product_id=pid,
        dfu_state=dfu_state,
        connection_status=f"Connected ({mode_str or 'Protocol Verified'})",
        verified_by_protocol=True,
        source="irecovery -q",
        notes=["Hardware identifiers verified directly from live irecovery -q query."],
    )


def build_identity_from_usb(dev: UsbDevice) -> DeviceIdentity:
    """Build honest read-only identity strictly from USB descriptors without inventing CPID/ECID/model."""
    notes = [
        "Raw USB descriptors only — CPID, ECID, and Board Config are unavailable until DFU/Recovery protocol query (`irecovery -q`).",
        "Exact Mac model identifier (e.g. Macmini9,1) is NOT inferred from bcdDevice alone.",
    ]
    if dev.mode == UsbMode.DFU_CANDIDATE:
        status = "Candidate DFU USB ID (05ac:1227 — unverified; run irecovery -q)"
    elif dev.mode == UsbMode.RECOVERY:
        status = "Recovery Mode USB ID (05ac:1281 — NOT DFU)"
    elif dev.mode == UsbMode.BOOTED_MAC_USB:
        status = "Booted / recoveryOS Mac USB (05ac:1901 CDC-NCM — NOT DFU)"
    else:
        status = f"Apple USB Connected ({dev.vid_pid})"

    return DeviceIdentity(
        connected=True,
        device_name=dev.display_name,
        product_type=None,  # Explicitly None — never invented from raw USB/bcdDevice!
        cpid=None,
        ecid_masked=None,
        bdid=None,
        board_config=None,
        mode_reported=dev.mode.value,
        vendor_id=dev.vendor_id,
        product_id=dev.product_id,
        dfu_state=dev.mode,
        connection_status=status,
        verified_by_protocol=False,
        source=dev.source,
        permission=dev.permission,
        notes=notes,
    )


class DfuMonitorService:
    """Real-time DFU & Recovery monitor integrating USB detection + `irecovery -q`."""

    def __init__(
        self,
        usb_service: UsbDetectionService,
        logger: Optional[DiagnosticLogger] = None,
    ) -> None:
        self.usb_service = usb_service
        self.logger = logger

    def query_irecovery(self, timeout_secs: int = 5) -> tuple[Optional[DeviceIdentity], bool, Optional[str]]:
        """Run `irecovery -q` with timeout protection. Returns `(identity, timed_out, error_msg)`."""
        irec_bin = shutil.which("irecovery")
        if not irec_bin:
            return None, False, "irecovery executable not found in PATH"
        try:
            proc = subprocess.run(
                [irec_bin, "-q"],
                capture_output=True,
                text=True,
                timeout=timeout_secs,
                check=False,
            )
            if proc.returncode == 0:
                ident = parse_irecovery_query(proc.stdout)
                return ident, False, None
            err = (proc.stderr or proc.stdout).strip()
            return None, False, err or f"irecovery -q exited with status {proc.returncode}"
        except subprocess.TimeoutExpired:
            msg = f"irecovery -q timed out after {timeout_secs}s (USB hang or unresponsive DFU endpoint)"
            if self.logger:
                self.logger.warn("dfu_monitor", msg)
            return None, True, msg
        except OSError as exc:
            return None, False, f"Failed to execute irecovery: {exc}"

    def snapshot(self, timeout_secs: int = 5, force_irecovery: bool = False) -> DfuMonitorSnapshot:
        apple_devs = self.usb_service.scan_apple_devices(timeout_secs=timeout_secs)
        restore_detail = (
            "Linux Apple Silicon (Macmini9,1) DFU Restore is EXPERIMENTAL / UNVERIFIED by Apple. "
            "Automatic destructive restore is BLOCKED; official workflow requires Finder on macOS 14+ "
            "(https://support.apple.com/en-us/108900). Activation Lock bypass is strictly unsupported."
        )

        if not apple_devs and not force_irecovery:
            return DfuMonitorSnapshot(
                usb_detected=CheckStatus.NOT_TESTED,
                usb_detected_detail="NO — No Apple USB device (Vendor 05ac) connected.",
                usb_accessible=CheckStatus.NOT_TESTED,
                usb_accessible_detail="N/A — No Apple USB device node.",
                dfu_verified=CheckStatus.NOT_TESTED,
                dfu_verified_detail="NO — No device connected (a blank display alone never proves DFU).",
                restore_supported=CheckStatus.BLOCKED,
                restore_supported_detail=restore_detail,
                apple_devices=[],
                primary_identity=DeviceIdentity(),
            )

        primary_usb = apple_devs[0] if apple_devs else None
        should_query_irec = force_irecovery or any(
            d.mode in (UsbMode.DFU_CANDIDATE, UsbMode.RECOVERY) for d in apple_devs
        )

        timed_out = False
        err_msg: Optional[str] = None
        identity: Optional[DeviceIdentity] = None

        if should_query_irec:
            identity, timed_out, err_msg = self.query_irecovery(timeout_secs=timeout_secs)
            if identity and primary_usb:
                identity.permission = primary_usb.permission
                if identity.dfu_state == UsbMode.DFU_VERIFIED:
                    primary_usb.mode = UsbMode.DFU_VERIFIED

        if identity is None and primary_usb is not None:
            identity = build_identity_from_usb(primary_usb)

        # Evaluate 4 strictly separated diagnostic states
        if primary_usb is not None:
            usb_det = CheckStatus.PASS
            usb_det_detail = (
                f"YES — {primary_usb.display_name} ({primary_usb.vid_pid}, "
                f"Bus {primary_usb.bus} Dev {primary_usb.device_num})"
            )
            perm = primary_usb.permission
        elif identity and identity.connected:
            usb_det = CheckStatus.PASS
            usb_det_detail = f"YES — {identity.device_name or identity.product_type or 'Apple DFU Device'}"
            perm = UsbPermissionInfo(
                readable_writable=True,
                message="USB Open: YES (irecovery -q succeeded)",
            )
        else:
            usb_det = CheckStatus.NOT_TESTED
            usb_det_detail = "NO — No Apple USB device detected."
            perm = UsbPermissionInfo()

        if usb_det != CheckStatus.PASS:
            usb_acc = CheckStatus.NOT_TESTED
            usb_acc_detail = "N/A — No Apple USB device node."
        elif perm.readable_writable:
            usb_acc = CheckStatus.PASS
            usb_acc_detail = perm.message
        elif perm.permission_denied:
            usb_acc = CheckStatus.BLOCKED
            usb_acc_detail = f"{perm.message} | {perm.remediation}"
        else:
            usb_acc = CheckStatus.WARNING
            usb_acc_detail = perm.message

        if identity and identity.dfu_state == UsbMode.DFU_VERIFIED and identity.verified_by_protocol:
            dfu_ver = CheckStatus.PASS
            dfu_ver_detail = (
                f"VERIFIED — Confirmed DFU via irecovery -q "
                f"(PRODUCT={identity.product_type or 'unknown'}, CPID={identity.cpid or 'unknown'})"
            )
        elif primary_usb and primary_usb.mode == UsbMode.DFU_CANDIDATE:
            dfu_ver = CheckStatus.WARNING
            dfu_ver_detail = (
                "CANDIDATE ONLY — USB ID 05ac:1227 detected, but irecovery -q did not confirm DFU identity"
                + (f" ({err_msg})" if err_msg else ".")
            )
        elif primary_usb and primary_usb.mode == UsbMode.RECOVERY:
            dfu_ver = CheckStatus.WARNING
            dfu_ver_detail = "NO — Recovery Mode (05ac:1281), NOT DFU Mode."
        elif primary_usb and primary_usb.mode == UsbMode.BOOTED_MAC_USB:
            dfu_ver = CheckStatus.WARNING
            dfu_ver_detail = (
                "NO — Booted / recoveryOS Mac USB Mode (05ac:1901 CDC-NCM), NOT DFU Mode."
            )
        else:
            dfu_ver = CheckStatus.NOT_TESTED
            dfu_ver_detail = "NO — Not in DFU Mode."

        return DfuMonitorSnapshot(
            usb_detected=usb_det,
            usb_detected_detail=usb_det_detail,
            usb_accessible=usb_acc,
            usb_accessible_detail=usb_acc_detail,
            dfu_verified=dfu_ver,
            dfu_verified_detail=dfu_ver_detail,
            restore_supported=CheckStatus.BLOCKED,
            restore_supported_detail=restore_detail,
            apple_devices=apple_devs,
            primary_identity=identity,
            timed_out=timed_out,
            error_message=err_msg,
        )
