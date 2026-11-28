"""Module G: Scoped Dependency Manager for Apple DFU / USB Tooling."""

from __future__ import annotations

from dataclasses import dataclass, field
import os
from pathlib import Path
import shutil
import subprocess

from . import TOOLKIT_ROOT
from .logger import FeatureStatus

UPSTREAM_ORG_URL = "https://github.com/libimobiledevice"

# Strictly scoped to required dependencies (Section 4.G) + libtatsu required by upstream idevicerestore
REQUIRED_PKGCONFIG = [
    ("libusb-1.0", "libusb"),
    ("libplist-2.0", "libplist"),
    ("libimobiledevice-glue-1.0", "libimobiledevice-glue"),
    ("libtatsu-1.0", "libtatsu"),
    ("libusbmuxd-2.0", "libusbmuxd"),
    ("libimobiledevice-1.0", "libimobiledevice"),
    ("libirecovery-1.0", "libirecovery"),
]

REQUIRED_BINARIES = [
    ("plistutil", "--version"),
    ("irecovery", "-V"),
    ("idevicerestore", "--version"),
]

REQUIRED_ARCH_PACKAGES = [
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


@dataclass(frozen=True)
class DependencyItem:
    name: str
    kind: str  # "library" | "binary" | "arch_package"
    installed: bool
    version: str
    location: str | None = None


@dataclass(frozen=True)
class DependencyReport:
    libraries: list[DependencyItem]
    binaries: list[DependencyItem]
    arch_packages: list[DependencyItem]
    all_required_present: bool
    upstream_repos: dict[str, str]
    status: FeatureStatus
    dry_run_plan: list[str] = field(default_factory=list)


def _env_with_prefix() -> dict[str, str]:
    env = os.environ.copy()
    prefix = TOOLKIT_ROOT / "builds" / "prefix"
    env["PATH"] = f"{prefix / 'bin'}:/usr/local/bin:{env.get('PATH', '')}"
    env["PKG_CONFIG_PATH"] = (
        f"{prefix / 'lib' / 'pkgconfig'}:{prefix / 'lib64' / 'pkgconfig'}:"
        f"/usr/local/lib/pkgconfig:/usr/lib/pkgconfig:{env.get('PKG_CONFIG_PATH', '')}"
    )
    return env


def _run(cmd: list[str], timeout: int = 5) -> tuple[int, str]:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, env=_env_with_prefix(), check=False)
        return proc.returncode, (proc.stdout or proc.stderr).strip()
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return 127, ""


def inspect_dependencies(include_arch_packages: bool = True) -> DependencyReport:
    """Inspect installed versions of the scoped DFU dependency stack (read-only)."""
    env = _env_with_prefix()

    libs: list[DependencyItem] = []
    for pc_name, display in REQUIRED_PKGCONFIG:
        rc, out = _run(["pkg-config", "--modversion", pc_name])
        libs.append(
            DependencyItem(
                name=display,
                kind="library",
                installed=(rc == 0 and bool(out)),
                version=out if rc == 0 else "MISSING",
                location=pc_name,
            )
        )

    bins: list[DependencyItem] = []
    for bname, flag in REQUIRED_BINARIES:
        path = shutil.which(bname, path=env["PATH"])
        if path:
            _, out = _run([path, flag])
            ver = out.splitlines()[0] if out else "installed"
            bins.append(DependencyItem(name=bname, kind="binary", installed=True, version=ver, location=path))
        else:
            bins.append(DependencyItem(name=bname, kind="binary", installed=False, version="MISSING", location=None))

    pkgs: list[DependencyItem] = []
    if include_arch_packages and shutil.which("pacman"):
        for pkg in REQUIRED_ARCH_PACKAGES:
            rc1, _ = _run(["pacman", "-Qi", pkg])
            rc2 = 0 if rc1 == 0 else _run(["pacman", "-Qg", pkg])[0]
            pkgs.append(
                DependencyItem(
                    name=pkg,
                    kind="arch_package",
                    installed=(rc1 == 0 or rc2 == 0),
                    version="installed" if (rc1 == 0 or rc2 == 0) else "MISSING",
                )
            )

    repos = {
        name: f"{UPSTREAM_ORG_URL}/{name}.git"
        for name in (
            "libplist",
            "libimobiledevice-glue",
            "libtatsu",
            "libusbmuxd",
            "libimobiledevice",
            "libirecovery",
            "idevicerestore",
        )
    }

    missing_pkgs = [p.name for p in pkgs if not p.installed]
    dry_plan: list[str] = []
    if missing_pkgs:
        dry_plan.append(f"[APPROVAL REQUIRED] sudo pacman -S --needed {' '.join(missing_pkgs)}")
    else:
        dry_plan.append("All required Arch Linux packages are already installed.")

    prefix_dir = TOOLKIT_ROOT / "builds" / "prefix"
    dry_plan.append(
        f"[NON-ROOT ISOLATED BUILD] Clone verified repos from {UPSTREAM_ORG_URL} into builds/src/ "
        f"and install into {prefix_dir} without sudo."
    )

    all_present = all(l.installed for l in libs) and all(b.installed for b in bins)
    return DependencyReport(
        libraries=libs,
        binaries=bins,
        arch_packages=pkgs,
        all_required_present=all_present,
        upstream_repos=repos,
        status="VERIFIED" if all_present else "BLOCKED",
        dry_run_plan=dry_plan,
    )
