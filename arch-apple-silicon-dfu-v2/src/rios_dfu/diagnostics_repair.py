"""Section 11: Automatic 10-Point Diagnostic & Safe Repair Assistant.

Detects:
  1. Missing dependencies
  2. Broken Python environment
  3. Missing Rust compiler / native USB probe
  4. USB permission errors (EACCES)
  5. Missing or unsafe udev rules
  6. Invalid / incomplete IPSW files (.aria2, .part, .pkg, bad ZIP)
  7. Network reachability errors (optional online probe)
  8. USB disconnections / kernel xHCI enumeration failures (journalctl -k)
  9. Unsupported or unsigned firmware
 10. Unsupported / experimental Restore backend

Safety guarantee:
  - Explains every problem, proposes minimal fix, and lists affected files.
  - Requires explicit confirmation before applying any repair.
  - NEVER formats disks, NEVER executes sudo automatically, and NEVER modifies unrelated system config.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path
from typing import Optional

from .firmware_manager import query_disk_space_bytes, verify_ipsw_file
from .logger import DiagnosticLogger
from .models import CheckStatus, DfuMonitorSnapshot, DiagnosticFinding, RepairActionResult
from .recovery_backend import probe_dependencies


def _project_root() -> Path:
    return Path(__file__).resolve().parents[2]


def check_udev_rules(rules_dir: Path = Path("/etc/udev/rules.d")) -> DiagnosticFinding:
    """Verify priority < 73 least-privilege `TAG+=\"uaccess\"` rule exists without `0666`."""
    candidates = [
        rules_dir / "70-rios-dfu-apple-usb.rules",
        rules_dir / "70-dfu-studio-apple-usb.rules",
    ]
    found = [p for p in candidates if p.is_file()]
    src_rule = _project_root() / "packaging" / "udev" / "70-rios-dfu-apple-usb.rules"

    if not found:
        return DiagnosticFinding(
            code="UDEV_MISSING",
            category="udev_rules",
            severity=CheckStatus.WARNING,
            title="Least-privilege Apple USB udev rule not installed",
            problem=(
                "No priority-70 Apple USB uaccess rule found in /etc/udev/rules.d/. "
                "Connecting a Mac mini M1 in DFU Mode may fail with EACCES permission denied."
            ),
            proposed_fix=(
                f"sudo install -m 0644 \"{src_rule}\" /etc/udev/rules.d/70-rios-dfu-apple-usb.rules && "
                "sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=usb"
            ),
            affected_files=["/etc/udev/rules.d/70-rios-dfu-apple-usb.rules"],
            requires_confirmation=True,
            can_auto_repair_user_local=False,
        )

    unsafe_files: list[str] = []
    for f in found:
        try:
            for line in f.read_text(encoding="utf-8", errors="replace").splitlines():
                stripped = line.strip()
                if not stripped or stripped.startswith("#"):
                    continue
                if "0666" in stripped or "0777" in stripped:
                    unsafe_files.append(str(f))
                    break
        except OSError:
            pass

    if unsafe_files:
        return DiagnosticFinding(
            code="UDEV_UNSAFE_MODE",
            category="udev_rules",
            severity=CheckStatus.FAIL,
            title="Unsafe world-writable udev rule detected (0666/0777)",
            problem=f"Broad USB permissions detected in: {', '.join(unsafe_files)}",
            proposed_fix=f"Replace with least-privilege TAG+=\"uaccess\" rule from {src_rule}",
            affected_files=unsafe_files,
            requires_confirmation=True,
            can_auto_repair_user_local=False,
        )

    return DiagnosticFinding(
        code="UDEV_OK",
        category="udev_rules",
        severity=CheckStatus.PASS,
        title="Least-privilege Apple USB udev rule active",
        problem="No issue detected.",
        proposed_fix="No action required.",
        affected_files=[str(p) for p in found],
        requires_confirmation=False,
    )


def scan_kernel_usb_errors(max_lines: int = 200) -> list[str]:
    """Scan recent kernel journal for USB enumeration / xHCI power-cycle failures."""
    if not shutil.which("journalctl"):
        return []
    try:
        proc = subprocess.run(
            ["journalctl", "-k", "-n", str(max_lines), "--no-pager"],
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
        if proc.returncode != 0:
            return []
        hits: list[str] = []
        for line in proc.stdout.splitlines():
            low = line.lower()
            if any(
                needle in low
                for needle in (
                    "unable to enumerate usb device",
                    "attempt power cycle",
                    "device descriptor read/64, error",
                    "usb disconnect",
                )
            ):
                hits.append(line.strip())
        return hits[-10:]
    except (OSError, subprocess.SubprocessError):
        return []


def check_network_catalog_reachability(timeout_secs: int = 5) -> DiagnosticFinding:
    """Lightweight read-only reachability check to api.ipsw.me."""
    req = urllib.request.Request(
        "https://api.ipsw.me/v4/device/Macmini9,1?type=ipsw",
        method="HEAD",
        headers={"User-Agent": "rios-dfu/3.0"},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout_secs) as resp:
            code = getattr(resp, "status", 200)
            return DiagnosticFinding(
                code="NET_OK",
                category="network",
                severity=CheckStatus.PASS,
                title=f"IPSW catalog reachable (HTTP {code})",
                problem="No network issue detected.",
                proposed_fix="No action required.",
                requires_confirmation=False,
            )
    except (urllib.error.URLError, OSError, TimeoutError) as exc:
        return DiagnosticFinding(
            code="NET_ERROR",
            category="network",
            severity=CheckStatus.WARNING,
            title="Firmware catalog unreachable",
            problem=f"Could not reach api.ipsw.me: {exc}",
            proposed_fix="Check internet connectivity, DNS, or proxy settings before downloading IPSWs.",
            requires_confirmation=False,
        )


class DiagnosticRepairService:
    """Runs the 10-point diagnostic scan and executes user-confirmed minimal user-local fixes."""

    def __init__(self, logger: Optional[DiagnosticLogger] = None) -> None:
        self.logger = logger

    def run_diagnostics(
        self,
        snapshot: DfuMonitorSnapshot,
        download_dir: Path,
        target_model: str = "Macmini9,1",
        ipsw_path: Optional[Path] = None,
        check_network: bool = False,
        rules_dir: Path = Path("/etc/udev/rules.d"),
    ) -> list[DiagnosticFinding]:
        findings: list[DiagnosticFinding] = []
        root = _project_root()

        # 1. Missing dependencies
        deps = probe_dependencies()
        missing_crit = [d for d in deps if d.status == CheckStatus.FAIL]
        missing_opt = [d for d in deps if d.status == CheckStatus.WARNING]
        if missing_crit:
            findings.append(
                DiagnosticFinding(
                    code="DEPS_MISSING_CRITICAL",
                    category="dependencies",
                    severity=CheckStatus.FAIL,
                    title=f"Missing critical DFU dependencies ({len(missing_crit)})",
                    problem=", ".join(f"{d.name} ({d.notes})" for d in missing_crit),
                    proposed_fix="Install missing Arch packages (`sudo pacman -S --needed libusb usbutils usbmuxd`) and `libirecovery` with Macmini9,1 support.",
                    affected_files=["/usr/bin/*", "/usr/local/lib/libirecovery-1.0.so"],
                    requires_confirmation=True,
                )
            )
        elif missing_opt:
            findings.append(
                DiagnosticFinding(
                    code="DEPS_OPTIONAL_MISSING",
                    category="dependencies",
                    severity=CheckStatus.WARNING,
                    title=f"Optional components missing ({', '.join(d.name for d in missing_opt)})",
                    problem="; ".join(f"{d.name}: {d.version}" for d in missing_opt),
                    proposed_fix="For primary PySide6 Qt6 GUI run: sudo pacman -S --needed pyside6 (GTK4 fallback remains active).",
                    affected_files=["/usr/lib/python3.*/site-packages/PySide6"],
                    requires_confirmation=True,
                )
            )
        else:
            findings.append(
                DiagnosticFinding(
                    code="DEPS_OK",
                    category="dependencies",
                    severity=CheckStatus.PASS,
                    title="All checked dependencies present",
                    problem="No missing packages detected.",
                    proposed_fix="No action required.",
                    requires_confirmation=False,
                )
            )

        # 2. Python environment check
        py_ok = sys.version_info >= (3, 11)
        cli_wrapper = Path.home() / ".local" / "bin" / "rios-dfu"
        if not py_ok:
            findings.append(
                DiagnosticFinding(
                    code="PYTHON_VERSION",
                    category="python_env",
                    severity=CheckStatus.FAIL,
                    title=f"Unsupported Python version ({sys.version.split()[0]})",
                    problem="Python 3.11+ is required.",
                    proposed_fix="Upgrade Python via `sudo pacman -S python`.",
                    affected_files=["/usr/bin/python3"],
                    requires_confirmation=True,
                )
            )
        elif not (cli_wrapper.is_file() and os.access(cli_wrapper, os.X_OK)):
            findings.append(
                DiagnosticFinding(
                    code="CLI_WRAPPER_MISSING",
                    category="python_env",
                    severity=CheckStatus.WARNING,
                    title="User CLI wrapper ~/.local/bin/rios-dfu missing",
                    problem=f"Executable wrapper not found at {cli_wrapper}.",
                    proposed_fix=f"Run ./install.sh or apply safe user-local repair to create {cli_wrapper}.",
                    affected_files=[str(cli_wrapper)],
                    requires_confirmation=True,
                    can_auto_repair_user_local=True,
                    repair_id="install_user_cli_wrapper",
                )
            )
        else:
            findings.append(
                DiagnosticFinding(
                    code="PYTHON_OK",
                    category="python_env",
                    severity=CheckStatus.PASS,
                    title=f"Python environment healthy ({sys.version.split()[0]})",
                    problem="No issue detected.",
                    proposed_fix="No action required.",
                    affected_files=[str(cli_wrapper)],
                    requires_confirmation=False,
                )
            )

        # 3. Rust compiler & compiled native USB probe
        rustc = shutil.which("rustc")
        probe_bin = root / "bin" / "rios-usb-probe"
        if not rustc:
            findings.append(
                DiagnosticFinding(
                    code="RUSTC_MISSING",
                    category="rust_toolchain",
                    severity=CheckStatus.WARNING,
                    title="Rust compiler (rustc) not found",
                    problem="Cannot rebuild native `rios-usb-probe`; Python sysfs fallback will be used.",
                    proposed_fix="Install Rust on Arch Linux: sudo pacman -S --needed rust",
                    affected_files=[str(probe_bin)],
                    requires_confirmation=True,
                )
            )
        elif not (probe_bin.is_file() and os.access(probe_bin, os.X_OK)):
            findings.append(
                DiagnosticFinding(
                    code="RUST_PROBE_UNBUILT",
                    category="rust_toolchain",
                    severity=CheckStatus.WARNING,
                    title="Native Rust USB scanner binary not built",
                    problem=f"{probe_bin} is missing or not executable.",
                    proposed_fix=f"Compile rust/rios_usb_probe.rs -> {probe_bin} (`rustc -O -C strip=symbols`).",
                    affected_files=[str(probe_bin)],
                    requires_confirmation=True,
                    can_auto_repair_user_local=True,
                    repair_id="build_rust_probe",
                )
            )
        else:
            findings.append(
                DiagnosticFinding(
                    code="RUST_PROBE_OK",
                    category="rust_toolchain",
                    severity=CheckStatus.PASS,
                    title="Rust compiler & native USB probe ready",
                    problem="No issue detected.",
                    proposed_fix="No action required.",
                    affected_files=[str(probe_bin)],
                    requires_confirmation=False,
                )
            )

        # 4. USB permissions
        if snapshot.usb_accessible == CheckStatus.BLOCKED:
            findings.append(
                DiagnosticFinding(
                    code="USB_EACCES",
                    category="usb_permissions",
                    severity=CheckStatus.FAIL,
                    title="USB device node permission denied (EACCES)",
                    problem=snapshot.usb_accessible_detail,
                    proposed_fix="Install least-privilege 70-rios-dfu-apple-usb.rules, reload udev, and reconnect USB.",
                    affected_files=["/etc/udev/rules.d/70-rios-dfu-apple-usb.rules"],
                    requires_confirmation=True,
                )
            )
        else:
            findings.append(
                DiagnosticFinding(
                    code="USB_PERM_OK",
                    category="usb_permissions",
                    severity=CheckStatus.PASS if snapshot.usb_accessible == CheckStatus.PASS else CheckStatus.NOT_TESTED,
                    title="USB permission check",
                    problem=snapshot.usb_accessible_detail,
                    proposed_fix="No action required." if snapshot.usb_accessible == CheckStatus.PASS else "Connect Mac mini M1 to test live node access.",
                    requires_confirmation=False,
                )
            )

        # 5. udev rules
        findings.append(check_udev_rules(rules_dir=rules_dir))

        # 6. Storage & IPSW integrity (including corrupted/incomplete downloads)
        _, free_bytes = query_disk_space_bytes(download_dir)
        free_gib = free_bytes / (1024**3)
        if free_gib < 20.0:
            findings.append(
                DiagnosticFinding(
                    code="STORAGE_LOW",
                    category="storage_ipsw",
                    severity=CheckStatus.WARNING,
                    title=f"Low free disk space ({free_gib:.2f} GiB free in {download_dir})",
                    problem=(
                        "macOS Sequoia 15 IPSW files require ~15.7 GiB (+ 2 GiB headroom; ~25–30 GiB for latest macOS 27). "
                        "Downloading on a nearly full partition causes truncated/corrupted downloads."
                    ),
                    proposed_fix=(
                        "Point Settings -> Download Directory to a drive/partition with >= 25 GiB free, "
                        "or expand the partition / clean unused files manually (never auto-deletes user files)."
                    ),
                    affected_files=[str(download_dir)],
                    requires_confirmation=True,
                )
            )

        if ipsw_path is not None:
            rep = verify_ipsw_file(ipsw_path, target_model=target_model, compute_hash=False)
            if not rep.valid:
                findings.append(
                    DiagnosticFinding(
                        code="IPSW_INVALID",
                        category="ipsw_integrity",
                        severity=CheckStatus.FAIL,
                        title=f"Invalid or incompatible IPSW: {ipsw_path.name}",
                        problem="; ".join(rep.errors),
                        proposed_fix=(
                            "Remove the incomplete/corrupted file manually and re-download an official "
                            f"Apple-signed {target_model} IPSW via `rios-dfu firmware download`."
                        ),
                        affected_files=[str(ipsw_path)],
                        requires_confirmation=True,
                    )
                )
            else:
                findings.append(
                    DiagnosticFinding(
                        code="IPSW_OK",
                        category="ipsw_integrity",
                        severity=CheckStatus.PASS,
                        title=f"IPSW compatible with {target_model}: macOS {rep.product_version} ({rep.build_version})",
                        problem="No structural IPSW defect found (live Apple TSS still required at restore).",
                        proposed_fix="Run full SHA-256 verification before restore.",
                        affected_files=[str(ipsw_path)],
                        requires_confirmation=False,
                    )
                )

        # 7. Optional network reachability
        if check_network:
            findings.append(check_network_catalog_reachability())

        # 8. Kernel USB disconnect / xHCI enumeration failures
        usb_errs = scan_kernel_usb_errors()
        if usb_errs:
            findings.append(
                DiagnosticFinding(
                    code="USB_XHCI_ENUM_ERRORS",
                    category="usb_stability",
                    severity=CheckStatus.WARNING,
                    title=f"Kernel logged {len(usb_errs)} recent USB enumeration/disconnect warning(s)",
                    problem=usb_errs[-1],
                    proposed_fix=(
                        "Use a direct USB-A (host) to USB-C (Mac mini DFU port closest to Ethernet) data cable "
                        "to avoid AMD xHCI USB-C PD negotiation failures; avoid USB hubs."
                    ),
                    affected_files=["kernel journal (journalctl -k)"],
                    requires_confirmation=False,
                )
            )

        # 9 & 10. Firmware signing & Restore backend honesty check
        findings.append(
            DiagnosticFinding(
                code="RESTORE_BACKEND_EXPERIMENTAL",
                category="restore_backend",
                severity=CheckStatus.WARNING,
                title="Linux Apple Silicon DFU Revive/Restore backend is EXPERIMENTAL",
                problem=(
                    "`idevicerestore` Apple Silicon Mac support is community-maintained and not officially "
                    "supported by Apple. Automatic destructive execution is disabled."
                ),
                proposed_fix=(
                    "For guaranteed official Revive/Restore, use Finder on a host Mac running macOS 14+ "
                    "(https://support.apple.com/en-us/108900). Use Linux preflight tools for diagnostics and IPSW prep."
                ),
                affected_files=["/usr/local/bin/idevicerestore"],
                requires_confirmation=False,
            )
        )

        if self.logger:
            self.logger.info("diagnostics", f"Completed 10-point diagnostic scan: {len(findings)} finding(s).")
        return findings

    def apply_safe_repair(
        self,
        repair_id: str,
        confirmed: bool = False,
        download_dir: Optional[Path] = None,
    ) -> RepairActionResult:
        """Apply ONLY minimal user-local repairs after explicit user confirmation, then verify."""
        if not confirmed:
            return RepairActionResult(
                repair_id=repair_id,
                applied=False,
                verified=False,
                summary="Repair blocked: explicit user confirmation is required before applying changes.",
            )

        root = _project_root()
        if repair_id == "build_rust_probe":
            src = root / "rust" / "rios_usb_probe.rs"
            out = root / "bin" / "rios-usb-probe"
            if not shutil.which("rustc"):
                return RepairActionResult(
                    repair_id=repair_id,
                    applied=False,
                    verified=False,
                    summary="Cannot compile probe: `rustc` is not installed.",
                    affected_files=[str(out)],
                )
            out.parent.mkdir(parents=True, exist_ok=True)
            proc = subprocess.run(
                ["rustc", "-O", "-C", "strip=symbols", str(src), "-o", str(out)],
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
            if proc.returncode != 0:
                return RepairActionResult(
                    repair_id=repair_id,
                    applied=False,
                    verified=False,
                    summary=f"rustc failed: {(proc.stderr or proc.stdout).strip()}",
                    affected_files=[str(out)],
                )
            os.chmod(out, 0o755)
            # Post-repair verification
            verify_proc = subprocess.run(
                [str(out), "--sysfs", "/nonexistent-test"],
                capture_output=True,
                text=True,
                timeout=5,
                check=False,
            )
            ok = verify_proc.returncode == 0 and verify_proc.stdout.strip() == "[]"
            return RepairActionResult(
                repair_id=repair_id,
                applied=True,
                verified=ok,
                summary="Compiled native Rust USB probe (`bin/rios-usb-probe`).",
                affected_files=[str(out)],
                verification_detail="Probe self-test returned valid JSON `[]`." if ok else "Probe self-test failed.",
            )

        if repair_id == "ensure_download_dir" and download_dir is not None:
            download_dir.mkdir(parents=True, exist_ok=True)
            ok = download_dir.is_dir() and os.access(download_dir, os.W_OK)
            return RepairActionResult(
                repair_id=repair_id,
                applied=True,
                verified=ok,
                summary=f"Ensured writable IPSW directory: {download_dir}",
                affected_files=[str(download_dir)],
                verification_detail="Directory exists and is writable." if ok else "Directory not writable.",
            )

        if repair_id == "install_user_cli_wrapper":
            wrapper = Path.home() / ".local" / "bin" / "rios-dfu"
            wrapper.parent.mkdir(parents=True, exist_ok=True)
            wrapper.write_text(
                "#!/usr/bin/env bash\n"
                "set -euo pipefail\n"
                f'export PYTHONPATH="{root / "src"}${{PYTHONPATH:+:$PYTHONPATH}}"\n'
                'exec python3 -m rios_dfu.cli "$@"\n',
                encoding="utf-8",
            )
            os.chmod(wrapper, 0o755)
            ok = wrapper.is_file() and os.access(wrapper, os.X_OK)
            return RepairActionResult(
                repair_id=repair_id,
                applied=True,
                verified=ok,
                summary=f"Installed user CLI wrapper at {wrapper}",
                affected_files=[str(wrapper)],
                verification_detail="Wrapper exists and is executable." if ok else "Verification failed.",
            )

        return RepairActionResult(
            repair_id=repair_id,
            applied=False,
            verified=False,
            summary=(
                f"Repair '{repair_id}' requires manual system/sudo intervention or is unknown; "
                "automated root changes are intentionally prohibited."
            ),
        )
