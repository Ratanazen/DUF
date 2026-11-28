"""Module F (Part 1): Read-Only USB Enumeration & Apple Device Candidate Detection."""

from __future__ import annotations

from dataclasses import dataclass, field
import re
import subprocess

from .logger import FeatureStatus, ToolkitError

APPLE_VENDOR_ID = "05ac"
APPLE_DFU_PID = "1227"
APPLE_RECOVERY_PID = "1281"

_LSUSB_LINE_RE = re.compile(
    r"^Bus\s+(?P<bus>\d+)\s+Device\s+(?P<device>\d+):\s+ID\s+(?P<vid>[0-9a-fA-F]{4}):(?P<pid>[0-9a-fA-F]{4})\s*(?P<desc>.*)$"
)


@dataclass(frozen=True)
class USBDevice:
    bus: str
    device: str
    vendor_id: str
    product_id: str
    description: str
    is_apple: bool
    candidate_mode: str  # "DFU_CANDIDATE", "RECOVERY_CANDIDATE", "APPLE_OTHER", "NON_APPLE"

    @property
    def vid_pid(self) -> str:
        return f"{self.vendor_id}:{self.product_id}"


@dataclass(frozen=True)
class USBScanResult:
    devices: list[USBDevice]
    apple_candidates: list[USBDevice]
    topology: str
    status: FeatureStatus
    warnings: list[str] = field(default_factory=list)
    error: ToolkitError | None = None


def parse_lsusb_output(raw_output: str) -> list[USBDevice]:
    devices: list[USBDevice] = []
    for line in raw_output.splitlines():
        m = _LSUSB_LINE_RE.match(line.strip())
        if not m:
            continue
        vid = m.group("vid").lower()
        pid = m.group("pid").lower()
        is_apple = vid == APPLE_VENDOR_ID
        if is_apple and pid == APPLE_DFU_PID:
            mode = "DFU_CANDIDATE"
        elif is_apple and pid == APPLE_RECOVERY_PID:
            mode = "RECOVERY_CANDIDATE"
        elif is_apple:
            mode = "APPLE_OTHER"
        else:
            mode = "NON_APPLE"

        devices.append(
            USBDevice(
                bus=m.group("bus"),
                device=m.group("device"),
                vendor_id=vid,
                product_id=pid,
                description=m.group("desc").strip(),
                is_apple=is_apple,
                candidate_mode=mode,
            )
        )
    return devices


def scan_usb_devices(
    lsusb_output_override: str | None = None,
    topology_override: str | None = None,
) -> USBScanResult:
    """Enumerate connected USB devices strictly read-only."""
    if lsusb_output_override is not None:
        raw = lsusb_output_override
        topo = topology_override or ""
    else:
        try:
            proc = subprocess.run(["lsusb"], capture_output=True, text=True, timeout=6, check=False)
            if proc.returncode != 0:
                err = ToolkitError(
                    code="ERR_USB_001",
                    cause=f"lsusb exited with code {proc.returncode}: {proc.stderr.strip()}",
                    diagnostic_cmd="lsusb",
                    recovery="Verify usbutils is installed and USB subsystem is healthy.",
                    status="BLOCKED",
                )
                return USBScanResult([], [], "", "BLOCKED", error=err)
            raw = proc.stdout
        except FileNotFoundError:
            err = ToolkitError(
                code="ERR_USB_000",
                cause="lsusb command not found (usbutils package missing).",
                diagnostic_cmd="command -v lsusb",
                recovery="Install usbutils via pacman after user approval.",
                status="BLOCKED",
            )
            return USBScanResult([], [], "", "BLOCKED", error=err)

        try:
            tproc = subprocess.run(["lsusb", "-t"], capture_output=True, text=True, timeout=6, check=False)
            topo = tproc.stdout.strip() if tproc.returncode == 0 else ""
        except (FileNotFoundError, subprocess.TimeoutExpired):
            topo = ""

    devices = parse_lsusb_output(raw)
    apple = [d for d in devices if d.is_apple]
    warnings: list[str] = []

    if any(d.candidate_mode == "DFU_CANDIDATE" for d in apple):
        warnings.append(
            "USB ID 05ac:1227 is shared by iPhones, iPads, and Apple Silicon Macs. "
            "Do NOT assume a connected device is Macmini9,1 until verified via DFU hardware query (irecovery -q)."
        )
    elif not apple:
        warnings.append(
            "No Apple USB devices (Vendor ID 05ac) detected. If expecting a Mac mini M1 in DFU mode, "
            "use a data-capable USB-C cable in the leftmost Thunderbolt/USB-C port (closest to Ethernet)."
        )

    return USBScanResult(
        devices=devices,
        apple_candidates=apple,
        topology=topo,
        status="VERIFIED",
        warnings=warnings,
        error=None,
    )
