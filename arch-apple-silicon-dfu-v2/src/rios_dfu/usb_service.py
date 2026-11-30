"""Phase 3: Native Linux USB Detection Service (independent of Restore engine).

Uses the compiled native Rust `rios-usb-probe` binary (sysfs + interface descriptors + `/dev/bus/usb`
permissions) when present, with native Python sysfs and `lsusb` fallbacks, plus `libusb-1.0` runtime
verification and connect/disconnect/reconnect transition tracking.
"""

from __future__ import annotations

import ctypes
import ctypes.util
import errno
import json
import os
import re
import stat
import subprocess
from pathlib import Path
from typing import Optional

from .models import (
    DfuMonitorEvent,
    UsbDevice,
    UsbInterfaceDescriptor,
    UsbMode,
    UsbPermissionInfo,
    utc_now_iso,
)

APPLE_VENDOR_ID = "05ac"

_LSUSB_RE = re.compile(
    r"^Bus\s+(?P<bus>\d+)\s+Device\s+(?P<dev>\d+):\s+ID\s+(?P<vid>[0-9a-fA-F]{4}):(?P<pid>[0-9a-fA-F]{4})\s*(?P<desc>.*)$"
)


def mask_identifier(raw: str) -> str:
    trimmed = raw.strip()
    if len(trimmed) <= 8:
        return trimmed
    return f"{trimmed[:4]}...{trimmed[-4:]}"


def probe_libusb_runtime() -> tuple[bool, str]:
    """Verify native `libusb-1.0.so` can be loaded at runtime (no pyusb dependency required)."""
    lib_name = ctypes.util.find_library("usb-1.0")
    candidates = [c for c in (lib_name, "libusb-1.0.so.0", "libusb-1.0.so") if c]
    for cand in candidates:
        try:
            ctypes.CDLL(cand)
            return True, cand
        except OSError:
            continue
    return False, "libusb-1.0 shared library not loadable"


def classify_apple_usb_mode(vendor_id: str, product_id: str) -> UsbMode:
    if vendor_id.lower() != APPLE_VENDOR_ID:
        return UsbMode.STANDARD_USB
    pid = product_id.lower()
    if pid == "1227":
        return UsbMode.DFU_CANDIDATE
    if pid == "1281":
        return UsbMode.RECOVERY
    if pid == "1901":
        return UsbMode.BOOTED_MAC_USB
    if pid in ("12a8", "12ab"):
        return UsbMode.NORMAL_IOS
    return UsbMode.APPLE_OTHER


def inspect_usb_node_permission(node_path: Path) -> UsbPermissionInfo:
    node_str = str(node_path)
    if not node_path.exists():
        return UsbPermissionInfo(
            node_path=node_str,
            exists=False,
            readable_writable=False,
            permission_denied=False,
            message=f"USB device node not present: {node_str}",
            remediation="Reconnect USB cable and refresh device scan.",
        )

    mode_octal: Optional[str] = None
    owner_uid: Optional[int] = None
    group_gid: Optional[int] = None
    try:
        st = node_path.stat()
        mode_octal = f"{stat.S_IMODE(st.st_mode):04o}"
        owner_uid = st.st_uid
        group_gid = st.st_gid
    except OSError:
        pass

    meta = (
        f"mode={mode_octal} uid={owner_uid} gid={group_gid}"
        if mode_octal is not None
        else "metadata unavailable"
    )

    try:
        fd = os.open(node_str, os.O_RDWR)
        os.close(fd)
        return UsbPermissionInfo(
            node_path=node_str,
            exists=True,
            readable_writable=True,
            permission_denied=False,
            mode_octal=mode_octal,
            owner_uid=owner_uid,
            group_gid=group_gid,
            message=f"USB Open: YES (R/W access OK on {node_str}, {meta})",
            remediation="Least-privilege R/W USB access verified.",
        )
    except OSError as exc:
        if exc.errno == errno.EACCES:
            return UsbPermissionInfo(
                node_path=node_str,
                exists=True,
                readable_writable=False,
                permission_denied=True,
                mode_octal=mode_octal,
                owner_uid=owner_uid,
                group_gid=group_gid,
                message=f"USB Open: PERMISSION DENIED for R/W on {node_str} ({meta})",
                remediation=(
                    "Install least-privilege udev rule 70-rios-dfu-apple-usb.rules "
                    "(TAG+=\"uaccess\" before 73-seat-late.rules; no 0666, preserves usbmuxd), "
                    "reload udev, reconnect USB, and refresh."
                ),
            )
        return UsbPermissionInfo(
            node_path=node_str,
            exists=True,
            readable_writable=False,
            permission_denied=False,
            mode_octal=mode_octal,
            owner_uid=owner_uid,
            group_gid=group_gid,
            message=f"USB Open: NO on {node_str} ({meta}: {exc.strerror or exc})",
            remediation="Verify cable connection and inspect `journalctl -k` USB logs.",
        )


def _scan_sysfs_interfaces(dev_dir: Path) -> list[UsbInterfaceDescriptor]:
    interfaces: list[UsbInterfaceDescriptor] = []
    try:
        children = sorted(dev_dir.iterdir())
    except OSError:
        return interfaces
    for child in children:
        if not child.is_dir():
            continue
        cls_file = child / "bInterfaceClass"
        if not cls_file.is_file():
            continue
        try:
            cls = cls_file.read_text(encoding="utf-8", errors="replace").strip().lower()
        except OSError:
            continue
        if not cls:
            continue

        def _r(name: str, default: str = "") -> str:
            f = child / name
            if not f.is_file():
                return default
            try:
                return f.read_text(encoding="utf-8", errors="replace").strip() or default
            except OSError:
                return default

        interfaces.append(
            UsbInterfaceDescriptor(
                interface_dir=child.name,
                interface_class=cls,
                interface_subclass=_r("bInterfaceSubClass", "00").lower(),
                interface_protocol=_r("bInterfaceProtocol", "00").lower(),
                interface_name=_r("interface", ""),
            )
        )
    return interfaces


def parse_lsusb_output(raw: str, dev_usb_root: Path = Path("/dev/bus/usb")) -> list[UsbDevice]:
    devices: list[UsbDevice] = []
    for line in raw.splitlines():
        m = _LSUSB_RE.match(line.strip())
        if not m:
            continue
        vid = m.group("vid").lower()
        pid = m.group("pid").lower()
        bus = m.group("bus").zfill(3)
        dev_num = m.group("dev").zfill(3)
        desc = m.group("desc").strip()
        mode = classify_apple_usb_mode(vid, pid)
        perm = (
            inspect_usb_node_permission(dev_usb_root / bus / dev_num)
            if vid == APPLE_VENDOR_ID
            else UsbPermissionInfo(node_path=str(dev_usb_root / bus / dev_num))
        )
        devices.append(
            UsbDevice(
                vendor_id=vid,
                product_id=pid,
                bus=bus,
                device_num=dev_num,
                manufacturer="Apple Inc." if vid == APPLE_VENDOR_ID else "",
                product=desc,
                mode=mode,
                source="lsusb",
                permission=perm,
            )
        )
    return devices


def scan_sysfs_usb(
    sysfs_root: Path = Path("/sys/bus/usb/devices"),
    dev_usb_root: Path = Path("/dev/bus/usb"),
) -> list[UsbDevice]:
    if not sysfs_root.is_dir():
        return []
    devices: list[UsbDevice] = []
    for entry in sorted(sysfs_root.iterdir()):
        vid_file = entry / "idVendor"
        if not vid_file.is_file():
            continue
        try:
            vid = vid_file.read_text(encoding="utf-8", errors="replace").strip().lower()
        except OSError:
            continue
        if len(vid) != 4:
            continue

        def _read(name: str) -> Optional[str]:
            p = entry / name
            if not p.is_file():
                return None
            try:
                val = p.read_text(encoding="utf-8", errors="replace").strip()
                return val or None
            except OSError:
                return None

        pid = (_read("idProduct") or "0000").lower()
        try:
            bus_int = int(_read("busnum") or "0")
        except ValueError:
            bus_int = 0
        try:
            dev_int = int(_read("devnum") or "0")
        except ValueError:
            dev_int = 0

        bus = f"{bus_int:03d}"
        dev_num = f"{dev_int:03d}"
        manufacturer = _read("manufacturer") or ""
        product = _read("product") or ""
        serial = _read("serial")
        bcd_device = _read("bcdDevice")
        speed = _read("speed")
        mode = classify_apple_usb_mode(vid, pid)
        interfaces = _scan_sysfs_interfaces(entry)

        if vid == APPLE_VENDOR_ID and bus_int > 0 and dev_int > 0:
            perm = inspect_usb_node_permission(dev_usb_root / bus / dev_num)
        elif bus_int > 0 and dev_int > 0:
            perm = UsbPermissionInfo(node_path=str(dev_usb_root / bus / dev_num))
        else:
            perm = UsbPermissionInfo(message="USB bus/device numbers unavailable")

        devices.append(
            UsbDevice(
                vendor_id=vid,
                product_id=pid,
                bus=bus,
                device_num=dev_num,
                manufacturer=manufacturer,
                product=product,
                serial_masked=mask_identifier(serial) if serial else None,
                bcd_device=bcd_device,
                speed_mbps=f"{speed} Mbps" if speed else None,
                sysfs_path=str(entry),
                mode=mode,
                source="sysfs",
                permission=perm,
                interfaces=interfaces,
            )
        )
    return devices


def parse_rust_probe_json(raw_json: str) -> list[UsbDevice]:
    data = json.loads(raw_json)
    if not isinstance(data, list):
        return []
    devices: list[UsbDevice] = []
    for item in data:
        if not isinstance(item, dict):
            continue
        vid = str(item.get("vendor_id", "")).lower()
        pid = str(item.get("product_id", "0000")).lower()
        if len(vid) != 4:
            continue
        bus = str(item.get("bus", "000")).zfill(3)
        dev_num = str(item.get("device_num", "000")).zfill(3)
        mode = classify_apple_usb_mode(vid, pid)
        node_path = item.get("node_path")
        rw = bool(item.get("readable_writable", False))
        denied = bool(item.get("permission_denied", False))
        exists = bool(item.get("node_exists", False))
        mode_octal = item.get("mode_octal")
        owner_uid = item.get("owner_uid")
        group_gid = item.get("group_gid")
        meta = (
            f"mode={mode_octal} uid={owner_uid} gid={group_gid}"
            if mode_octal is not None
            else "metadata unavailable"
        )
        if rw:
            msg = f"USB Open: YES (R/W access OK on {node_path}, {meta})"
            rem = "Least-privilege R/W USB access verified."
        elif denied:
            msg = f"USB Open: PERMISSION DENIED for R/W on {node_path} ({meta})"
            rem = (
                "Install least-privilege udev rule 70-rios-dfu-apple-usb.rules "
                "(TAG+=\"uaccess\" before 73-seat-late.rules; preserves usbmuxd)."
            )
        elif not exists:
            msg = f"USB device node not present: {node_path}"
            rem = "Reconnect USB cable and refresh."
        else:
            msg = f"USB Open: NO on {node_path} ({meta})"
            rem = "Verify USB permissions and cable."

        raw_ifaces = item.get("interfaces") or []
        interfaces: list[UsbInterfaceDescriptor] = []
        if isinstance(raw_ifaces, list):
            for inf in raw_ifaces:
                if isinstance(inf, dict) and inf.get("interface_class"):
                    interfaces.append(
                        UsbInterfaceDescriptor(
                            interface_dir=str(inf.get("interface_dir", "")),
                            interface_class=str(inf.get("interface_class", "")).lower(),
                            interface_subclass=str(inf.get("interface_subclass", "00")).lower(),
                            interface_protocol=str(inf.get("interface_protocol", "00")).lower(),
                            interface_name=str(inf.get("interface_name", "")),
                        )
                    )

        devices.append(
            UsbDevice(
                vendor_id=vid,
                product_id=pid,
                bus=bus,
                device_num=dev_num,
                manufacturer=str(item.get("manufacturer", "")),
                product=str(item.get("product", "")),
                serial_masked=item.get("serial_masked"),
                bcd_device=item.get("bcd_device"),
                speed_mbps=f"{item['speed_mbps']} Mbps" if item.get("speed_mbps") else None,
                sysfs_path=item.get("sysfs_path"),
                mode=mode,
                source="rust-usb-probe",
                permission=UsbPermissionInfo(
                    node_path=node_path,
                    exists=exists,
                    readable_writable=rw,
                    permission_denied=denied,
                    mode_octal=mode_octal,
                    owner_uid=owner_uid,
                    group_gid=group_gid,
                    message=msg,
                    remediation=rem,
                ),
                interfaces=interfaces,
            )
        )
    return devices


def _mode_sort_priority(mode: UsbMode) -> int:
    return {
        UsbMode.DFU_VERIFIED: 0,
        UsbMode.DFU_CANDIDATE: 1,
        UsbMode.RECOVERY: 2,
        UsbMode.BOOTED_MAC_USB: 3,
        UsbMode.NORMAL_IOS: 4,
        UsbMode.APPLE_OTHER: 5,
        UsbMode.STANDARD_USB: 6,
        UsbMode.DISCONNECTED: 7,
    }.get(mode, 9)


def compute_usb_diff(
    previous: list[UsbDevice],
    current: list[UsbDevice],
    previously_seen_vid_pids: Optional[set[str]] = None,
) -> list[DfuMonitorEvent]:
    """Detect real USB connect, reconnect, disconnect, and mode-change transitions."""
    prev_map = {d.stable_key: d for d in previous}
    curr_map = {d.stable_key: d for d in current}
    now = utc_now_iso()
    events: list[DfuMonitorEvent] = []

    for key, dev in curr_map.items():
        if key not in prev_map:
            is_reconnect = bool(previously_seen_vid_pids and dev.vid_pid in previously_seen_vid_pids)
            ev_type = "reconnected" if is_reconnect else "connected"
            verb = "Reconnected" if is_reconnect else "Connected"
            events.append(
                DfuMonitorEvent(
                    timestamp=now,
                    event_type=ev_type,
                    device_key=key,
                    summary=f"{verb} {dev.display_name} ({dev.vid_pid}) [{dev.mode.value}]",
                )
            )
        elif prev_map[key].mode != dev.mode:
            events.append(
                DfuMonitorEvent(
                    timestamp=now,
                    event_type="mode_changed",
                    device_key=key,
                    summary=(
                        f"Mode changed for {dev.display_name} ({dev.vid_pid}): "
                        f"{prev_map[key].mode.value} -> {dev.mode.value}"
                    ),
                )
            )

    for key, dev in prev_map.items():
        if key not in curr_map:
            events.append(
                DfuMonitorEvent(
                    timestamp=now,
                    event_type="disconnected",
                    device_key=key,
                    summary=f"Disconnected {dev.display_name} ({dev.vid_pid})",
                )
            )
    return events


class UsbConnectionTracker:
    """Tracks USB connect, disconnect, reconnect, and mode transitions across scans."""

    def __init__(self) -> None:
        self._last: list[UsbDevice] = []
        self._disconnected_vid_pids: set[str] = set()

    def update(self, current: list[UsbDevice]) -> list[DfuMonitorEvent]:
        events = compute_usb_diff(self._last, current, self._disconnected_vid_pids)
        for ev in events:
            if ev.event_type == "disconnected":
                vid_pid = ev.device_key.split("@", 1)[0]
                self._disconnected_vid_pids.add(vid_pid)
            elif ev.event_type in ("connected", "reconnected"):
                vid_pid = ev.device_key.split("@", 1)[0]
                self._disconnected_vid_pids.discard(vid_pid)
        self._last = list(current)
        return events


class UsbDetectionService:
    """Native Linux USB scanner supporting Rust helper, sysfs, and lsusb fallback."""

    def __init__(
        self,
        sysfs_root: Path = Path("/sys/bus/usb/devices"),
        dev_usb_root: Path = Path("/dev/bus/usb"),
        rust_probe_bin: Optional[Path] = None,
    ) -> None:
        self.sysfs_root = sysfs_root
        self.dev_usb_root = dev_usb_root
        self.rust_probe_bin = rust_probe_bin or self._locate_rust_probe()

    @staticmethod
    def _locate_rust_probe() -> Optional[Path]:
        repo_bin = Path(__file__).resolve().parents[2] / "bin" / "rios-usb-probe"
        local_bin = Path.home() / ".local" / "bin" / "rios-usb-probe"
        for candidate in (repo_bin, local_bin):
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return candidate
        return None

    def scan_all(self, timeout_secs: int = 5) -> list[UsbDevice]:
        devices: list[UsbDevice] = []
        if self.rust_probe_bin and self.rust_probe_bin.is_file():
            try:
                proc = subprocess.run(
                    [
                        str(self.rust_probe_bin),
                        "--sysfs",
                        str(self.sysfs_root),
                        "--dev-usb",
                        str(self.dev_usb_root),
                    ],
                    capture_output=True,
                    text=True,
                    timeout=timeout_secs,
                    check=False,
                )
                if proc.returncode == 0 and proc.stdout.strip().startswith("["):
                    devices = parse_rust_probe_json(proc.stdout)
            except (OSError, subprocess.SubprocessError, ValueError):
                devices = []

        if not devices:
            devices = scan_sysfs_usb(self.sysfs_root, self.dev_usb_root)

        if not devices and self.sysfs_root == Path("/sys/bus/usb/devices"):
            try:
                proc = subprocess.run(
                    ["lsusb"],
                    capture_output=True,
                    text=True,
                    timeout=timeout_secs,
                    check=False,
                )
                if proc.returncode == 0:
                    devices = parse_lsusb_output(proc.stdout, self.dev_usb_root)
            except (OSError, subprocess.SubprocessError):
                pass

        devices.sort(key=lambda d: (_mode_sort_priority(d.mode), d.bus, d.device_num))
        return devices

    def scan_apple_devices(self, timeout_secs: int = 5) -> list[UsbDevice]:
        return [d for d in self.scan_all(timeout_secs=timeout_secs) if d.is_apple]
