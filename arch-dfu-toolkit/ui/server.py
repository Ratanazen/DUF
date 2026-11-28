#!/usr/bin/env python3
"""
Arch Linux DFU Restore Toolkit v1.0 - Localhost Web UI & Read-Only Diagnostic API

Binds strictly to 127.0.0.1 (localhost only). All inspection endpoints are
read-only by default. Destructive Mode C restore is NEVER executed via the UI.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import plistlib
import shutil
import subprocess
import sys
import urllib.parse
import zipfile
from datetime import datetime
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

UI_DIR = Path(__file__).resolve().parent
STATIC_DIR = UI_DIR / "static"
TOOLKIT_ROOT = UI_DIR.parent
CATALOG_PATH = UI_DIR / "mac_catalog.json"
REPORTS_DIR = TOOLKIT_ROOT / "reports"
LOGS_DIR = TOOLKIT_ROOT / "logs"
DOWNLOADS_DIR = TOOLKIT_ROOT / "downloads"

ACTIVATION_LOCK_NOTICE = (
    "DFU Restore reinstalls firmware and macOS. "
    "It does not remove server-side Find My Activation Lock."
)

ARCH_PACKAGES = [
    "base-devel",
    "git",
    "python",
    "cmake",
    "meson",
    "ninja",
    "pkgconf",
    "libusb",
    "openssl",
    "curl",
    "libzip",
    "readline",
    "usbutils",
    "unzip",
    "libarchive",
]

PKGCONFIG_LIBS = [
    "libplist-2.0",
    "libimobiledevice-glue-1.0",
    "libtatsu-1.0",
    "libusbmuxd-2.0",
    "libimobiledevice-1.0",
    "libirecovery-1.0",
    "libusb-1.0",
]


def build_env() -> dict[str, str]:
    env = os.environ.copy()
    local_prefix = TOOLKIT_ROOT / "builds" / "prefix"
    env["PATH"] = f"{local_prefix / 'bin'}:/usr/local/bin:{env.get('PATH', '')}"
    env["PKG_CONFIG_PATH"] = (
        f"{local_prefix / 'lib' / 'pkgconfig'}:"
        f"{local_prefix / 'lib64' / 'pkgconfig'}:"
        f"/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:{env.get('PKG_CONFIG_PATH', '')}"
    )
    env["LD_LIBRARY_PATH"] = (
        f"{local_prefix / 'lib'}:{local_prefix / 'lib64'}:/usr/local/lib:"
        f"{env.get('LD_LIBRARY_PATH', '')}"
    )
    env["NO_COLOR"] = "1"
    return env


def run_cmd(cmd: list[str], timeout: int = 10) -> tuple[int, str, str]:
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
            env=build_env(),
            check=False,
        )
        return proc.returncode, proc.stdout.strip(), proc.stderr.strip()
    except FileNotFoundError:
        return 127, "", f"Command not found: {cmd[0]}"
    except subprocess.TimeoutExpired:
        return 124, "", f"Command timed out after {timeout}s"


def load_catalog() -> dict[str, Any]:
    with CATALOG_PATH.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def read_os_release() -> dict[str, str]:
    info: dict[str, str] = {}
    p = Path("/etc/os-release")
    if p.is_file():
        for line in p.read_text(encoding="utf-8", errors="replace").splitlines():
            if "=" in line and not line.startswith("#"):
                k, v = line.split("=", 1)
                info[k.strip()] = v.strip().strip('"')
    return info


def read_cpu_model() -> str:
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.is_file():
        for line in cpuinfo.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.lower().startswith("model name"):
                return line.split(":", 1)[1].strip()
    return platform.processor() or platform.machine()


def read_memory_info() -> dict[str, Any]:
    mem_total_kb = 0
    mem_avail_kb = 0
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        for line in meminfo.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("MemTotal:"):
                mem_total_kb = int(line.split()[1])
            elif line.startswith("MemAvailable:"):
                mem_avail_kb = int(line.split()[1])
    return {
        "total_gb": round(mem_total_kb / (1024 * 1024), 2) if mem_total_kb else 0,
        "available_gb": round(mem_avail_kb / (1024 * 1024), 2) if mem_avail_kb else 0,
    }


def verify_libirecovery_models(models: list[str]) -> dict[str, Any]:
    local_prefix = TOOLKIT_ROOT / "builds" / "prefix"
    search_dirs = [
        local_prefix / "lib",
        local_prefix / "lib64",
        Path("/usr/local/lib"),
        Path("/usr/lib"),
    ]
    lib_path: Path | None = None
    for d in search_dirs:
        if d.is_dir():
            matches = sorted(d.glob("libirecovery*.so*"))
            if matches:
                lib_path = matches[0]
                break

    if not lib_path:
        return {"found": False, "library_path": None, "supported_models": []}

    try:
        raw = lib_path.read_bytes()
    except OSError:
        return {"found": False, "library_path": str(lib_path), "supported_models": []}

    supported = [m for m in models if m.encode("ascii") in raw]
    return {
        "found": True,
        "library_path": str(lib_path),
        "supported_models": supported,
    }


def get_stack_versions() -> dict[str, Any]:
    env = build_env()
    bins = {}
    for name, flag in [
        ("idevicerestore", "--version"),
        ("irecovery", "-V"),
        ("plistutil", "--version"),
    ]:
        path = shutil.which(name, path=env["PATH"])
        if path:
            _, out, err = run_cmd([path, flag], timeout=5)
            ver = (out or err).splitlines()[0] if (out or err) else "installed"
            bins[name] = {"installed": True, "path": path, "version": ver}
        else:
            bins[name] = {"installed": False, "path": None, "version": "MISSING"}

    libs = {}
    for lib in PKGCONFIG_LIBS:
        rc, out, _ = run_cmd(["pkg-config", "--modversion", lib], timeout=5)
        libs[lib] = {"installed": rc == 0, "version": out if rc == 0 else "MISSING"}

    return {"binaries": bins, "libraries": libs}


def get_usb_snapshot() -> dict[str, Any]:
    rc, lsusb_out, lsusb_err = run_cmd(["lsusb"], timeout=6)
    _, tree_out, _ = run_cmd(["lsusb", "-t"], timeout=6)
    devices = []
    apple_devices = []
    dfu_present = False
    recovery_present = False

    if rc == 0 and lsusb_out:
        for line in lsusb_out.splitlines():
            devices.append(line)
            low = line.lower()
            if "id 05ac:" in low:
                apple_devices.append(line)
                if "id 05ac:1227" in low:
                    dfu_present = True
                elif "id 05ac:1281" in low:
                    recovery_present = True

    block_devices = []
    brc, bout, _ = run_cmd(
        ["lsblk", "-J", "-o", "NAME,SIZE,TRAN,RM,MODEL,FSTYPE,LABEL,MOUNTPOINTS"],
        timeout=6,
    )
    if brc == 0 and bout:
        try:
            block_devices = json.loads(bout).get("blockdevices", [])
        except json.JSONDecodeError:
            block_devices = []

    return {
        "ok": rc == 0,
        "error": lsusb_err if rc != 0 else None,
        "devices": devices,
        "apple_devices": apple_devices,
        "dfu_present": dfu_present,
        "recovery_present": recovery_present,
        "usb_tree": tree_out,
        "block_devices": block_devices,
    }


def get_dfu_snapshot() -> dict[str, Any]:
    usb = get_usb_snapshot()
    catalog = load_catalog()

    if not usb["dfu_present"]:
        return {
            "connected": False,
            "mode": "Recovery" if usb["recovery_present"] else "Disconnected",
            "hardware": None,
            "catalog_match": None,
            "message": (
                "Apple device detected in Recovery Mode (05ac:1281), not DFU Mode (05ac:1227)."
                if usb["recovery_present"]
                else "No Apple DFU Mode device (05ac:1227) detected on USB."
            ),
        }

    env = build_env()
    irec_path = shutil.which("irecovery", path=env["PATH"])
    if not irec_path:
        return {
            "connected": True,
            "mode": "DFU (Unverified)",
            "hardware": None,
            "catalog_match": None,
            "error_code": "ERR_DEP_003",
            "message": "irecovery binary missing; cannot query hardware identifiers.",
        }

    rc, out, err = run_cmd([irec_path, "-q"], timeout=8)
    combined = "\n".join(x for x in [out, err] if x)
    if rc != 0 or not out:
        perm_err = any(
            tok in combined.lower()
            for tok in ("permission", "access denied", "unable to open")
        )
        return {
            "connected": True,
            "mode": "DFU (Permission Required)" if perm_err else "DFU (Query Failed)",
            "hardware": None,
            "catalog_match": None,
            "error_code": "ERR_PERM_002" if perm_err else "ERR_DFU_003",
            "message": combined or "irecovery -q returned no output.",
        }

    parsed: dict[str, str] = {}
    for line in out.splitlines():
        if ": " in line:
            k, v = line.split(": ", 1)
            parsed[k.strip()] = v.strip()

    product = parsed.get("PRODUCT", "UNKNOWN")
    match = next(
        (m for m in catalog["mac_models"] if m["product_type"] == product),
        None,
    )

    return {
        "connected": True,
        "mode": parsed.get("MODE", "DFU"),
        "hardware": parsed,
        "catalog_match": match,
        "message": f"Verified connected DFU device: {product}",
    }


def get_overview() -> dict[str, Any]:
    os_rel = read_os_release()
    catalog = load_catalog()
    disk = shutil.disk_usage(TOOLKIT_ROOT)
    stack = get_stack_versions()
    model_ids = [m["product_type"] for m in catalog["mac_models"]]
    irec_check = verify_libirecovery_models(model_ids)
    dfu = get_dfu_snapshot()

    return {
        "toolkit": {
            "name": "Arch Linux DFU Restore Toolkit",
            "version": "1.0.0",
            "mode": "Mode A: Diagnostic (Read-Only)",
            "restore_enabled": False,
            "activation_lock_notice": ACTIVATION_LOCK_NOTICE,
            "timestamp": datetime.now().isoformat(timespec="seconds"),
        },
        "host": {
            "distro": os_rel.get("PRETTY_NAME", platform.system()),
            "is_arch": os_rel.get("ID") == "arch",
            "kernel": platform.release(),
            "kernel_full": " ".join(platform.uname()),
            "arch": platform.machine(),
            "hostname": platform.node(),
            "cpu": read_cpu_model(),
            "cpu_cores": os.cpu_count() or 1,
            "memory": read_memory_info(),
            "disk": {
                "total_gb": round(disk.total / (1024**3), 2),
                "free_gb": round(disk.free / (1024**3), 2),
                "used_pct": round((disk.used / disk.total) * 100, 1) if disk.total else 0,
            },
        },
        "stack": stack,
        "libirecovery_support": irec_check,
        "dfu": dfu,
    }


def list_local_mac_files() -> list[dict[str, Any]]:
    results = []
    search_dirs = [DOWNLOADS_DIR]
    for base in search_dirs:
        if not base.is_dir():
            continue
        for p in sorted(base.rglob("*")):
            if p.is_file() and p.suffix.lower() in {".ipsw", ".pkg", ".dmg"}:
                st = p.stat()
                results.append(
                    {
                        "name": p.name,
                        "path": str(p),
                        "ext": p.suffix.lower(),
                        "size_bytes": st.st_size,
                        "size_gb": round(st.st_size / (1024**3), 2),
                    }
                )
    return results


def inspect_mac_file(file_path_str: str) -> dict[str, Any]:
    if not file_path_str:
        return {"ok": False, "error_code": "ERR_FILE_001", "error": "No file path provided."}

    p = Path(file_path_str).expanduser().resolve()
    if not p.is_file():
        return {
            "ok": False,
            "error_code": "ERR_FILE_002",
            "error": f"File not found: {p}",
        }

    size_bytes = p.stat().st_size
    ext = p.suffix.lower()
    _, file_type_out, _ = run_cmd(["file", "-b", str(p)], timeout=6)

    result: dict[str, Any] = {
        "ok": True,
        "path": str(p),
        "name": p.name,
        "ext": ext,
        "size_bytes": size_bytes,
        "size_gb": round(size_bytes / (1024**3), 3),
        "file_magic": file_type_out,
        "read_only": True,
    }

    if ext == ".ipsw":
        result["kind"] = "IPSW (Apple Silicon / T2 DFU Firmware Archive)"
        if size_bytes == 0:
            result.update(
                {
                    "ok": False,
                    "error_code": "ERR_IPSW_003",
                    "error": "IPSW file is 0 bytes (incomplete download).",
                }
            )
            return result
        if not zipfile.is_zipfile(p):
            result.update(
                {
                    "ok": False,
                    "error_code": "ERR_IPSW_005",
                    "error": "File is not a valid ZIP/IPSW archive.",
                }
            )
            return result
        try:
            with zipfile.ZipFile(p, "r") as zf:
                names = set(zf.namelist())
                if "BuildManifest.plist" not in names:
                    result.update(
                        {
                            "ok": False,
                            "error_code": "ERR_IPSW_006",
                            "error": "BuildManifest.plist missing from IPSW archive.",
                        }
                    )
                    return result
                with zf.open("BuildManifest.plist", "r") as mf:
                    manifest = plistlib.load(mf)
        except Exception as exc:
            result.update(
                {
                    "ok": False,
                    "error_code": "ERR_IPSW_006",
                    "error": f"Failed to parse BuildManifest.plist: {exc}",
                }
            )
            return result

        identities = manifest.get("BuildIdentities", [])
        boards = sorted(
            {
                i.get("Info", {}).get("DeviceClass")
                for i in identities
                if i.get("Info", {}).get("DeviceClass")
            }
        )
        supported_types = manifest.get("SupportedProductTypes", [])
        result["ipsw_metadata"] = {
            "product_version": manifest.get("ProductVersion", "UNKNOWN"),
            "build_version": manifest.get("ProductBuildVersion", "UNKNOWN"),
            "supported_product_types": supported_types,
            "board_configs": boards,
            "supports_macmini9_1": "Macmini9,1" in supported_types,
            "size_warning": (
                "File is smaller than 5 GiB; verify it is a full macOS Universal IPSW."
                if size_bytes < 5 * 1024**3
                else None
            ),
        }
        return result

    if ext == ".pkg":
        result["kind"] = "PKG (macOS Installer Package — XAR Archive)"
        rc, out, err = run_cmd(["bsdtar", "-tf", str(p)], timeout=10)
        entries = out.splitlines()[:60] if rc == 0 else []
        is_install_assistant = any("InstallAssistant" in e or "SharedSupport.dmg" in e for e in entries)
        result["pkg_metadata"] = {
            "entries_preview": entries,
            "is_install_assistant": is_install_assistant,
            "note": (
                "InstallAssistant.pkg detected. Arch Linux cannot run Apple's createinstallmedia; "
                "run this PKG on your MacBook Pro 2019 Intel to generate Install macOS Sequoia.app "
                "and create a legitimate bootable USB installer."
                if is_install_assistant
                else "Standard macOS XAR PKG inspected read-only via bsdtar."
            ),
            "bsdtar_error": err if rc != 0 else None,
        }
        return result

    if ext == ".dmg":
        result["kind"] = "DMG (Apple Disk Image)"
        result["dmg_metadata"] = {
            "note": (
                "Read-only format inspection complete. Do not write .dmg files directly to USB "
                "with dd for Apple Silicon Macs; use a Mac host with createinstallmedia."
            )
        }
        return result

    result["kind"] = "Other File"
    return result


def get_dependencies() -> dict[str, Any]:
    pkgs = []
    for pkg in ARCH_PACKAGES:
        rc1, _, _ = run_cmd(["pacman", "-Qi", pkg], timeout=4)
        rc2 = 0 if rc1 == 0 else run_cmd(["pacman", "-Qg", pkg], timeout=4)[0]
        pkgs.append({"name": pkg, "installed": rc1 == 0 or rc2 == 0})
    return {
        "arch_packages": pkgs,
        "stack": get_stack_versions(),
    }


def list_reports_and_logs() -> dict[str, Any]:
    REPORTS_DIR.mkdir(parents=True, exist_ok=True)
    LOGS_DIR.mkdir(parents=True, exist_ok=True)
    reports = [
        {
            "name": p.name,
            "size": p.stat().st_size,
            "modified": datetime.fromtimestamp(p.stat().st_mtime).isoformat(timespec="seconds"),
        }
        for p in sorted(REPORTS_DIR.glob("*.md"), key=lambda x: x.stat().st_mtime, reverse=True)
    ]
    logs = [
        {
            "name": p.name,
            "size": p.stat().st_size,
            "modified": datetime.fromtimestamp(p.stat().st_mtime).isoformat(timespec="seconds"),
        }
        for p in sorted(LOGS_DIR.glob("*.log"), key=lambda x: x.stat().st_mtime, reverse=True)[:15]
    ]
    return {"reports": reports, "logs": logs}


def read_safe_document(kind: str, filename: str) -> tuple[bool, str]:
    base = REPORTS_DIR if kind == "report" else LOGS_DIR
    if not filename or "/" in filename or "\\" in filename or ".." in filename:
        return False, "Invalid filename."
    target = (base / filename).resolve()
    if target.parent != base.resolve() or not target.is_file():
        return False, "Document not found."
    return True, target.read_text(encoding="utf-8", errors="replace")


class ToolkitUIHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args: Any, **kwargs: Any) -> None:
        super().__init__(*args, directory=str(STATIC_DIR), **kwargs)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        return

    def send_json(self, payload: Any, status: int = HTTPStatus.OK) -> None:
        body = json.dumps(payload, indent=2).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)

        if path == "/api/overview":
            self.send_json(get_overview())
        elif path == "/api/catalog":
            self.send_json(load_catalog())
        elif path == "/api/usb":
            self.send_json(get_usb_snapshot())
        elif path == "/api/dfu":
            self.send_json(get_dfu_snapshot())
        elif path == "/api/files":
            self.send_json({"files": list_local_mac_files()})
        elif path == "/api/dependencies":
            self.send_json(get_dependencies())
        elif path == "/api/reports":
            self.send_json(list_reports_and_logs())
        elif path == "/api/document":
            kind = qs.get("kind", ["report"])[0]
            name = qs.get("name", [""])[0]
            ok, content = read_safe_document(kind, name)
            self.send_json(
                {"ok": ok, "name": name, "content": content},
                status=HTTPStatus.OK if ok else HTTPStatus.NOT_FOUND,
            )
        else:
            super().do_GET()

    def do_POST(self) -> None:  # noqa: N802
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length) if length > 0 else b"{}"
        try:
            data = json.loads(raw.decode("utf-8"))
        except json.JSONDecodeError:
            self.send_json({"ok": False, "error": "Invalid JSON body"}, HTTPStatus.BAD_REQUEST)
            return

        if path == "/api/inspect-file":
            self.send_json(inspect_mac_file(str(data.get("path", ""))))
        elif path == "/api/build-dry-run":
            rc, out, err = run_cmd(
                [str(TOOLKIT_ROOT / "scripts" / "build_stack.sh"), "--dry-run"],
                timeout=15,
            )
            self.send_json({"ok": rc == 0, "exit_code": rc, "output": out or err})
        elif path == "/api/generate-report":
            rc, out, err = run_cmd(
                [str(TOOLKIT_ROOT / "scripts" / "generate_report.sh")],
                timeout=25,
            )
            self.send_json(
                {
                    "ok": rc == 0,
                    "exit_code": rc,
                    "output": "\n".join(x for x in [out, err] if x),
                    "reports": list_reports_and_logs()["reports"],
                }
            )
        else:
            self.send_json({"ok": False, "error": "Unknown endpoint"}, HTTPStatus.NOT_FOUND)


def create_server(host: str = "127.0.0.1", port: int = 8765) -> ThreadingHTTPServer:
    return ThreadingHTTPServer((host, port), ToolkitUIHandler)


def main() -> int:
    parser = argparse.ArgumentParser(description="Arch Linux DFU Restore Toolkit Web UI")
    parser.add_argument("--host", default="127.0.0.1", help="Bind address (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8765, help="Port number (default: 8765)")
    args = parser.parse_args()

    if args.host not in ("127.0.0.1", "localhost"):
        print("ERROR: For security, the UI server only binds to 127.0.0.1.", file=sys.stderr)
        return 1

    server = create_server(args.host, args.port)
    print(f"Arch Linux DFU Restore Toolkit UI running at http://{args.host}:{args.port}")
    print("Mode: Read-Only Diagnostic UI | Activation Lock Bypass: NOT SUPPORTED")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nShutting down UI server...")
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
