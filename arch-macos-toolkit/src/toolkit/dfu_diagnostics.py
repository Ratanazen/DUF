"""Module F (Part 2): Apple Silicon DFU Diagnostics & Capability Verification."""

from __future__ import annotations

from dataclasses import dataclass, field
import os
from pathlib import Path
import shutil
import subprocess

from . import TOOLKIT_ROOT
from .logger import FeatureStatus, ToolkitError
from .usb_detector import USBScanResult, scan_usb_devices

MACMINI9_1_DFU_INSTRUCTIONS = [
    "Unplug the Mac mini M1 (2020) power cord and wait 10 seconds.",
    "Connect a verified data-capable USB-C cable to the LEFTMOST Thunderbolt/USB-C port (closest to the Ethernet port on the rear).",
    "Press and hold the power button while plugging the power cord back in.",
    "Continue holding the power button for ~3 seconds after the status light glows amber, then release.",
    "Verify enumeration on Linux with `lsusb | grep -i 05ac:1227`.",
]


@dataclass(frozen=True)
class DFUDiagnosticResult:
    target_model: str
    usb_dfu_detected: bool
    usb_recovery_detected: bool
    detected_product: str | None
    detected_cpid: str | None
    detected_bdid: str | None
    detected_mode: str | None
    detected_ecid_redacted: str | None
    exact_target_match: bool
    libirecovery_supports_target: bool
    libirecovery_path: str | None
    restore_capability_status: FeatureStatus
    dfu_entry_steps: list[str]
    recommendations: list[str]
    warnings: list[str] = field(default_factory=list)
    error: ToolkitError | None = None


def parse_irecovery_query(raw_output: str) -> dict[str, str]:
    parsed: dict[str, str] = {}
    for line in raw_output.splitlines():
        if ": " in line:
            k, v = line.split(": ", 1)
            parsed[k.strip().upper()] = v.strip()
    return parsed


def check_libirecovery_target_support(
    target_model: str = "Macmini9,1",
    search_dirs: list[Path] | None = None,
) -> tuple[bool, str | None]:
    """Check whether installed libirecovery shared library explicitly contains target_model."""
    dirs = search_dirs or [
        TOOLKIT_ROOT / "builds" / "prefix" / "lib",
        TOOLKIT_ROOT / "builds" / "prefix" / "lib64",
        Path("/usr/local/lib"),
        Path("/usr/lib"),
    ]
    needle = target_model.encode("ascii")
    for d in dirs:
        if not d.is_dir():
            continue
        for lib in sorted(d.glob("libirecovery*.so*")):
            try:
                if needle in lib.read_bytes():
                    return True, str(lib)
            except OSError:
                continue
    return False, None


def _find_irecovery_bin() -> str | None:
    local_bin = TOOLKIT_ROOT / "builds" / "prefix" / "bin"
    search_path = f"{local_bin}:/usr/local/bin:{os.environ.get('PATH', '')}"
    return shutil.which("irecovery", path=search_path)


def diagnose_dfu(
    target_model: str = "Macmini9,1",
    usb_scan: USBScanResult | None = None,
    irecovery_output_override: str | None = None,
    libirecovery_support_override: tuple[bool, str | None] | None = None,
) -> DFUDiagnosticResult:
    """Diagnose DFU device presence, exact hardware match, and actual restore capability."""
    scan = usb_scan if usb_scan is not None else scan_usb_devices()
    dfu_present = any(d.candidate_mode == "DFU_CANDIDATE" for d in scan.apple_candidates)
    rec_present = any(d.candidate_mode == "RECOVERY_CANDIDATE" for d in scan.apple_candidates)

    if libirecovery_support_override is not None:
        lib_ok, lib_path = libirecovery_support_override
    else:
        lib_ok, lib_path = check_libirecovery_target_support(target_model)

    recommendations = [
        "Device detection over USB does NOT guarantee end-to-end macOS DFU restore works for every macOS build on Linux.",
        "For highest reliability—and to attempt non-destructive DFU Revive before erasing data—use Apple Configurator 2 or Finder (macOS Sonoma 14+) on a compatible Mac host (e.g. MacBook Pro 2019 Intel).",
    ]

    if not dfu_present:
        err = ToolkitError(
            code="ERR_DFU_002" if rec_present else "ERR_DFU_001",
            cause=(
                "Apple device detected in Recovery Mode (05ac:1281), not DFU Mode (05ac:1227)."
                if rec_present
                else "No Apple DFU Mode device (05ac:1227) detected on USB."
            ),
            diagnostic_cmd="lsusb | grep -i 05ac",
            recovery="Connect Mac mini M1 via the leftmost USB-C port with a data-capable cable and follow the DFU entry sequence.",
            status="BLOCKED",
        )
        return DFUDiagnosticResult(
            target_model=target_model,
            usb_dfu_detected=False,
            usb_recovery_detected=rec_present,
            detected_product=None,
            detected_cpid=None,
            detected_bdid=None,
            detected_mode="Recovery" if rec_present else None,
            detected_ecid_redacted=None,
            exact_target_match=False,
            libirecovery_supports_target=lib_ok,
            libirecovery_path=lib_path,
            restore_capability_status="EXPERIMENTAL" if lib_ok else "UNSUPPORTED",
            dfu_entry_steps=MACMINI9_1_DFU_INSTRUCTIONS,
            recommendations=recommendations,
            warnings=["No DFU device currently connected."],
            error=err,
        )

    # Query irecovery -q
    if irecovery_output_override is not None:
        q_out = irecovery_output_override
        q_rc = 0
    else:
        irec_bin = _find_irecovery_bin()
        if not irec_bin:
            err = ToolkitError(
                code="ERR_DEP_IREC_001",
                cause="irecovery binary is not installed; cannot identify connected DFU hardware.",
                diagnostic_cmd="command -v irecovery",
                recovery="Build or verify libirecovery/irecovery via the Dependency Manager.",
                status="BLOCKED",
            )
            return DFUDiagnosticResult(
                target_model=target_model,
                usb_dfu_detected=True,
                usb_recovery_detected=rec_present,
                detected_product=None,
                detected_cpid=None,
                detected_bdid=None,
                detected_mode="DFU (Unverified)",
                detected_ecid_redacted=None,
                exact_target_match=False,
                libirecovery_supports_target=lib_ok,
                libirecovery_path=lib_path,
                restore_capability_status="BLOCKED",
                dfu_entry_steps=MACMINI9_1_DFU_INSTRUCTIONS,
                recommendations=recommendations,
                error=err,
            )
        proc = subprocess.run([irec_bin, "-q"], capture_output=True, text=True, timeout=10, check=False)
        q_rc = proc.returncode
        q_out = (proc.stdout or proc.stderr).strip()

    if q_rc != 0 or not q_out:
        perm = any(tok in q_out.lower() for tok in ("permission", "access denied", "unable to open"))
        err = ToolkitError(
            code="ERR_DFU_PERM_003" if perm else "ERR_DFU_QUERY_004",
            cause=(
                "Permission denied opening Apple DFU USB interface."
                if perm
                else f"irecovery -q failed (exit {q_rc}): {q_out}"
            ),
            diagnostic_cmd="irecovery -q",
            recovery=(
                "Configure a udev rule for 05ac:1227 (MODE=0660) or run read-only `sudo irecovery -q`."
                if perm
                else "Reconnect using a direct data-capable USB-C cable (avoid unpowered hubs)."
            ),
            status="BLOCKED",
        )
        return DFUDiagnosticResult(
            target_model=target_model,
            usb_dfu_detected=True,
            usb_recovery_detected=rec_present,
            detected_product=None,
            detected_cpid=None,
            detected_bdid=None,
            detected_mode="DFU (Query Failed)",
            detected_ecid_redacted=None,
            exact_target_match=False,
            libirecovery_supports_target=lib_ok,
            libirecovery_path=lib_path,
            restore_capability_status="BLOCKED",
            dfu_entry_steps=MACMINI9_1_DFU_INSTRUCTIONS,
            recommendations=recommendations,
            error=err,
        )

    info = parse_irecovery_query(q_out)
    product = info.get("PRODUCT")
    cpid = info.get("CPID")
    bdid = info.get("BDID")
    mode = info.get("MODE")
    raw_ecid = info.get("ECID")
    redacted_ecid = f"{raw_ecid[:6]}...{raw_ecid[-4:]}" if raw_ecid and len(raw_ecid) > 10 else raw_ecid
    exact_match = product == target_model

    warnings: list[str] = []
    err = None
    if not exact_match:
        err = ToolkitError(
            code="ERR_DFU_TARGET_005",
            cause=f"Connected DFU device '{product or 'UNKNOWN'}' does NOT match expected target '{target_model}'.",
            diagnostic_cmd="irecovery -q",
            recovery="Disconnect non-target devices (e.g. iPhone/iPad/other Mac). Restore is BLOCKED on mismatched hardware.",
            status="UNSUPPORTED",
        )
        warnings.append(f"Unsupported or mismatched DFU device detected: {product or 'UNKNOWN'}.")

    cap_status: FeatureStatus = "UNSUPPORTED"
    if exact_match and lib_ok:
        cap_status = "EXPERIMENTAL"
        warnings.append(
            "libirecovery explicitly recognizes Macmini9,1, but Linux idevicerestore support for newer macOS IPSW builds "
            "remains EXPERIMENTAL and upstream-dependent."
        )

    return DFUDiagnosticResult(
        target_model=target_model,
        usb_dfu_detected=True,
        usb_recovery_detected=rec_present,
        detected_product=product,
        detected_cpid=cpid,
        detected_bdid=bdid,
        detected_mode=mode,
        detected_ecid_redacted=redacted_ecid,
        exact_target_match=exact_match,
        libirecovery_supports_target=lib_ok,
        libirecovery_path=lib_path,
        restore_capability_status=cap_status,
        dfu_entry_steps=MACMINI9_1_DFU_INSTRUCTIONS,
        recommendations=recommendations,
        warnings=warnings,
        error=err,
    )
