"""Module A (System Diagnostics) and Module C (Current macOS Identification)."""

from __future__ import annotations

from dataclasses import asdict, dataclass
import os
from pathlib import Path
import platform
import shutil
import subprocess
from typing import Any
import urllib.request

from . import TOOLKIT_ROOT
from .logger import FeatureStatus


@dataclass(frozen=True)
class ToolStatus:
    name: str
    installed: bool
    path: str | None
    version: str


@dataclass(frozen=True)
class SystemDiagnostics:
    distro_name: str
    distro_id: str
    is_arch_linux: bool
    kernel: str
    architecture: str
    python_version: str
    tools: list[ToolStatus]
    internet_reachable: bool
    internet_status_detail: str
    disk_path: str
    disk_total_gb: float
    disk_free_gb: float
    is_root: bool
    usb_controllers: list[str]
    status: FeatureStatus


@dataclass(frozen=True)
class TargetMacIdentity:
    host_os: str
    method: str
    confidence: str
    model_identifier: str | None
    macos_version: str | None
    macos_build: str | None
    notes: list[str]
    status: FeatureStatus


def parse_os_release(content: str) -> dict[str, str]:
    data: dict[str, str] = {}
    for line in content.splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        data[k.strip()] = v.strip().strip('"')
    return data


def detect_arch_linux(os_release_path: Path = Path("/etc/os-release")) -> tuple[bool, str, str]:
    if not os_release_path.is_file():
        return False, platform.system(), platform.system().lower()
    parsed = parse_os_release(os_release_path.read_text(encoding="utf-8", errors="replace"))
    distro_id = parsed.get("ID", "unknown").lower()
    pretty = parsed.get("PRETTY_NAME", parsed.get("NAME", "Unknown Linux"))
    return distro_id == "arch", pretty, distro_id


def _run_quick(cmd: list[str], timeout: int = 5) -> tuple[int, str]:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
        out = (proc.stdout or proc.stderr).strip()
        return proc.returncode, out
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return 127, ""


def probe_tool(name: str, version_arg: str = "--version") -> ToolStatus:
    path = shutil.which(name)
    if not path:
        return ToolStatus(name=name, installed=False, path=None, version="MISSING")
    rc, out = _run_quick([path, version_arg], timeout=4)
    first_line = out.splitlines()[0] if out else ("installed" if rc == 0 else "unknown")
    return ToolStatus(name=name, installed=True, path=path, version=first_line)


def check_internet_connectivity(url: str = "https://support.apple.com/en-us/100100", timeout: int = 6) -> tuple[bool, str]:
    req = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "ArchMacOSToolkit/2.0"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return True, f"HTTPS reachable ({resp.status}) at {url}"
    except Exception as exc:
        return False, f"Unreachable ({exc})"


def list_usb_controllers() -> list[str]:
    rc, out = _run_quick(["lsusb"], timeout=5)
    if rc != 0 or not out:
        return []
    return [line for line in out.splitlines() if "root hub" in line.lower()]


def collect_system_diagnostics(
    check_network: bool = True,
    target_path: Path | None = None,
) -> SystemDiagnostics:
    is_arch, pretty_name, distro_id = detect_arch_linux()
    tool_specs = [
        ("python3", "--version"),
        ("bash", "--version"),
        ("git", "--version"),
        ("gcc", "--version"),
        ("clang", "--version"),
        ("cmake", "--version"),
        ("meson", "--version"),
        ("ninja", "--version"),
        ("pkg-config", "--version"),
        ("lsusb", "--version"),
        ("lsblk", "--version"),
        ("bsdtar", "--version"),
    ]
    tools = [probe_tool(name, arg) for name, arg in tool_specs]

    if check_network:
        net_ok, net_detail = check_internet_connectivity()
    else:
        net_ok, net_detail = False, "Skipped (offline mode)"

    disk_target = target_path or TOOLKIT_ROOT
    usage = shutil.disk_usage(disk_target)

    return SystemDiagnostics(
        distro_name=pretty_name,
        distro_id=distro_id,
        is_arch_linux=is_arch,
        kernel=platform.release(),
        architecture=platform.machine(),
        python_version=platform.python_version(),
        tools=tools,
        internet_reachable=net_ok,
        internet_status_detail=net_detail,
        disk_path=str(disk_target),
        disk_total_gb=round(usage.total / (1024**3), 2),
        disk_free_gb=round(usage.free / (1024**3), 2),
        is_root=(os.geteuid() == 0) if hasattr(os, "geteuid") else False,
        usb_controllers=list_usb_controllers(),
        status="VERIFIED" if is_arch else "EXPERIMENTAL",
    )


def identify_current_macos(
    manual_model: str | None = None,
    manual_version: str | None = None,
    host_system_override: str | None = None,
) -> TargetMacIdentity:
    """Identify current macOS version safely (Module C).

    On macOS: queries `sw_vers` and `system_profiler SPHardwareDataType SPSoftwareDataType`.
    On Arch Linux: never pretends USB enumeration reveals the Mac's installed macOS version;
    records manual user-provided values with explicit confidence tags.
    """
    host_sys = host_system_override or platform.system()

    if host_sys == "Darwin":
        rc_v, out_v = _run_quick(["sw_vers"], timeout=5)
        rc_p, out_p = _run_quick(["system_profiler", "SPHardwareDataType", "SPSoftwareDataType"], timeout=8)
        ver = None
        build = None
        model = None
        if rc_v == 0:
            for line in out_v.splitlines():
                if line.startswith("ProductVersion:"):
                    ver = line.split(":", 1)[1].strip()
                elif line.startswith("BuildVersion:"):
                    build = line.split(":", 1)[1].strip()
        if rc_p == 0:
            for line in out_p.splitlines():
                if "Model Identifier:" in line:
                    model = line.split(":", 1)[1].strip()
        return TargetMacIdentity(
            host_os="macOS (Darwin)",
            method="sw_vers + system_profiler",
            confidence="HIGH (Direct macOS Host Query)",
            model_identifier=model or manual_model,
            macos_version=ver or manual_version,
            macos_build=build,
            notes=["Directly queried on the target macOS host."],
            status="VERIFIED",
        )

    notes = [
        f"Running on {host_sys} (not macOS). Running `sw_vers` or `system_profiler` here is unavailable and only describes a Mac when executed on macOS.",
        "USB enumeration on Arch Linux CANNOT determine the installed macOS version on a connected Mac.",
        "On the Mac mini M1, run `sw_vers` and `system_profiler SPHardwareDataType SPSoftwareDataType` (or open Apple menu -> About This Mac).",
    ]
    if manual_model or manual_version:
        return TargetMacIdentity(
            host_os=host_sys,
            method="Manual User Entry (Cross-Host)",
            confidence="USER-REPORTED (Unverified over USB)",
            model_identifier=manual_model or "Macmini9,1",
            macos_version=manual_version,
            macos_build=None,
            notes=notes,
            status="VERIFIED",
        )

    return TargetMacIdentity(
        host_os=host_sys,
        method="Unavailable from Linux Host",
        confidence="UNKNOWN (Provide --target-model and --current-macos)",
        model_identifier="Macmini9,1",
        macos_version=None,
        macos_build=None,
        notes=notes,
        status="BLOCKED",
    )


def diagnostics_to_dict(diag: SystemDiagnostics) -> dict[str, Any]:
    return asdict(diag)
