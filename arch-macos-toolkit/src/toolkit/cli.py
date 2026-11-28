"""Section 6: Terminal User Interface & Non-Interactive CLI for Arch macOS Toolkit v2.0."""

from __future__ import annotations

import argparse
from pathlib import Path
import sys

from . import TOOLKIT_ROOT, __version__, load_settings
from .compatibility import assess_upgrade_readiness
from .dependencies import inspect_dependencies
from .dfu_diagnostics import diagnose_dfu
from .installer_inspector import inspect_installer_file
from .ipsw_manager import (
    audit_local_ipsws,
    download_ipsw,
    generate_ipsw_report,
    search_ipsw_catalog,
    select_ipsw_version,
)
from .logger import setup_logger
from .macos_versions import research_latest_macos
from .recovery_planner import get_activation_lock_diagnostics, get_recovery_workflows
from .reporting import generate_full_report
from .safety import ACTIVATION_LOCK_WARNING
from .system_info import collect_system_diagnostics, identify_current_macos
from .usb_detector import scan_usb_devices


def _header(title: str) -> None:
    print(f"\n{'=' * 64}")
    print(f" {title}")
    print(f"{'=' * 64}")


def print_menu(target_model: str, current_macos: str | None, dry_run: bool) -> None:
    print(
        f"""
================================================================
  ARCH macOS UPGRADE & RECOVERY TOOLKIT v{__version__}
================================================================
  Mode: READ-ONLY (Diagnostic) | Dry-Run: {dry_run}
  Target: {target_model} | Reported macOS: {current_macos or 'UNKNOWN'}
----------------------------------------------------------------
  [1]  System Diagnostics
  [2]  Check Latest macOS Compatibility
  [3]  Identify Current macOS
  [4]  Upgrade Readiness
  [5]  Inspect PKG / DMG / IPSW
  [6]  Validate Installer Files
  [7]  Detect USB Devices
  [8]  Diagnose DFU
  [9]  Check Dependencies
  [10] Generate Recovery Plan
  [11] Generate Full Diagnostic Report
  [12] View Logs
  [13] Dynamic IPSW Manager (Search / Audit / Download)
  [h]  Help
  [0]  Exit
================================================================
  Activation Lock Bypass: NOT SUPPORTED
================================================================
"""
    )


class ToolkitApp:
    def __init__(
        self,
        target_model: str = "Macmini9,1",
        current_macos: str | None = None,
        dry_run: bool = False,
        offline: bool = False,
        non_interactive: bool = False,
    ) -> None:
        self.settings = load_settings()
        self.target_model = target_model or self.settings["target"]["model_identifier"]
        self.current_macos = current_macos
        self.dry_run = dry_run
        self.offline = offline
        self.non_interactive = non_interactive
        self.logger, self.log_file = setup_logger()
        self._last_version_research = None
        self._last_installer_result = None

    def action_1_system_diagnostics(self) -> int:
        _header("1. SYSTEM DIAGNOSTICS (READ-ONLY)")
        diag = collect_system_diagnostics(check_network=not self.offline)
        self.logger.info("System diagnostics executed: distro=%s arch=%s", diag.distro_name, diag.architecture)
        print(f"  Status       : [{diag.status}]")
        print(f"  Distribution : {diag.distro_name} (Arch={diag.is_arch_linux})")
        print(f"  Kernel       : {diag.kernel} ({diag.architecture})")
        print(f"  Python       : {diag.python_version}")
        print(f"  Disk Free    : {diag.disk_free_gb} GiB / {diag.disk_total_gb} GiB ({diag.disk_path})")
        print(f"  Internet     : {diag.internet_reachable} — {diag.internet_status_detail}")
        print(f"  Root User    : {diag.is_root}")
        print("\n  Toolchain:")
        for t in diag.tools:
            mark = "OK" if t.installed else "MISSING"
            print(f"    - {t.name:<12} [{mark:<7}] {t.version}")
        print(f"\n  USB Root Hubs Detected: {len(diag.usb_controllers)}")
        for hub in diag.usb_controllers:
            print(f"    - {hub}")
        return 0

    def action_2_check_latest_macos(self) -> int:
        _header("2. LATEST macOS COMPATIBILITY RESEARCH (OFFICIAL APPLE SOURCES)")
        if self.offline:
            print("  [BLOCKED] Offline mode enabled; skipping live Apple source query.")
            return 2

        src = self.settings["apple_sources"]
        res = research_latest_macos(
            target_model=self.target_model,
            security_url=src["security_releases_url"],
            compat_url=src["sequoia_compat_url"],
            allow_beta=bool(src.get("allow_beta_releases", False)),
            timeout=int(src.get("request_timeout_seconds", 10)),
        )
        self._last_version_research = res
        self.logger.info("Apple version research status=%s source=%s", res.verification_status, res.source_url)

        print(f"  Status             : [{res.verification_status}]")
        print(f"  Source URL         : {res.source_url}")
        print(f"  Retrieved (UTC)    : {res.retrieved_at_utc}")
        if res.latest_major_release:
            print(f"  Latest Major       : {res.latest_major_release.name} {res.latest_major_release.version}")
        if res.latest_maintenance_release:
            print(
                f"  Latest Maintenance : {res.latest_maintenance_release.name} {res.latest_maintenance_release.version}"
            )
        print(f"  Target Model       : {res.target_model} (Compatible Listed: {res.target_listed_compatible})")
        print(f"  Note               : {res.compatibility_note}")
        for w in res.warnings:
            print(f"  Warning            : {w}")
        if res.error:
            print("\n" + res.error.format_text())
            return 1
        return 0

    def action_3_identify_current_macos(self) -> int:
        _header("3. IDENTIFY CURRENT macOS")
        if not self.current_macos and not self.non_interactive:
            entered = input("Enter target Mac's current macOS version from `sw_vers` (or press Enter to skip): ").strip()
            if entered:
                self.current_macos = entered

        ident = identify_current_macos(
            manual_model=self.target_model,
            manual_version=self.current_macos,
        )
        self.logger.info("Target macOS identification: method=%s version=%s", ident.method, ident.macos_version)
        print(f"  Status          : [{ident.status}]")
        print(f"  Host OS         : {ident.host_os}")
        print(f"  Method          : {ident.method}")
        print(f"  Confidence      : {ident.confidence}")
        print(f"  Target Model    : {ident.model_identifier}")
        print(f"  Current macOS   : {ident.macos_version or 'UNKNOWN'}")
        for n in ident.notes:
            print(f"  Note            : {n}")
        return 0

    def action_4_upgrade_readiness(self) -> int:
        _header("4. UPGRADE READINESS ASSESSMENT")
        if self._last_version_research is None and not self.offline:
            self.action_2_check_latest_macos()

        rep = assess_upgrade_readiness(
            target_model=self.target_model,
            current_macos=self.current_macos,
            version_research=self._last_version_research,
            backup_confirmed=False,
            installer_validated=bool(
                self._last_installer_result and self._last_installer_result.status == "VERIFIED"
            ),
        )
        print(f"  Status           : [{rep.status}]")
        print(f"  Target Device    : {rep.model_name} ({rep.target_model})")
        print(f"  Current macOS    : {rep.current_macos}")
        print(f"  Target macOS     : {rep.target_macos}")
        print(f"  Upgrade Needed   : {rep.upgrade_needed}")
        print(f"  Disk Space       : {rep.disk_space_note}")
        print(f"  Backup Status    : {rep.backup_status}")
        print(f"  Installer Status : {rep.installer_status}")
        print("\n  Required Steps:")
        for s in rep.required_steps:
            print(f"    {s}")
        if rep.warnings:
            print("\n  Warnings:")
            for w in rep.warnings:
                print(f"    - {w}")
        return 0

    def _inspect_or_validate(self, title: str, file_path: str | None = None, expected_sha256: str | None = None) -> int:
        _header(title)
        path_str = file_path
        if not path_str and not self.non_interactive:
            path_str = input("Enter path to .pkg, .dmg, or .ipsw file: ").strip()
        if not path_str:
            print("  [BLOCKED] No file path provided. Use --file <path>.")
            return 1

        res = inspect_installer_file(
            path_str,
            target_model=self.target_model,
            expected_sha256=expected_sha256,
        )
        self._last_installer_result = res
        self.logger.info("Inspected file=%s type=%s status=%s", res.filename, res.file_type, res.status)

        print(f"  Status           : [{res.status}]")
        print(f"  File             : {res.filename} ({res.file_type})")
        print(f"  Classification   : {res.classification}")
        print(f"  Size             : {res.size_bytes} bytes ({res.size_bytes / (1024**3):.3f} GiB)")
        print(f"  SHA-256          : {res.sha256 or 'N/A'}")
        print(f"  Archive Integrity: {res.archive_integrity_ok}")
        print(f"  Signature Status : {res.signature_status}")
        for k, v in res.metadata.items():
            if k == "entries_preview":
                print(f"  Archive Preview  : {len(v)} entries listed")
            else:
                print(f"  {k:<17}: {v}")
        for w in res.warnings:
            print(f"  Warning          : {w}")
        if res.error:
            print("\n" + res.error.format_text())
            return 1
        return 0

    def action_5_inspect_file(self, file_path: str | None = None) -> int:
        return self._inspect_or_validate("5. INSPECT PKG / DMG / IPSW (READ-ONLY)", file_path=file_path)

    def action_6_validate_file(self, file_path: str | None = None, expected_sha256: str | None = None) -> int:
        if not expected_sha256 and not self.non_interactive:
            expected_sha256 = input("Optional expected SHA-256 checksum (Enter to skip): ").strip() or None
        return self._inspect_or_validate(
            "6. VALIDATE INSTALLER FILES (INTEGRITY + SHA-256)",
            file_path=file_path,
            expected_sha256=expected_sha256,
        )

    def action_7_detect_usb(self) -> int:
        _header("7. DETECT USB DEVICES (READ-ONLY)")
        scan = scan_usb_devices()
        print(f"  Status            : [{scan.status}]")
        print(f"  Total USB Devices : {len(scan.devices)}")
        print(f"  Apple Candidates  : {len(scan.apple_candidates)}")
        for d in scan.devices:
            tag = f" [{d.candidate_mode}]" if d.is_apple else ""
            print(f"    Bus {d.bus} Dev {d.device} | {d.vid_pid} | {d.description}{tag}")
        for w in scan.warnings:
            print(f"  Note: {w}")
        if scan.error:
            print("\n" + scan.error.format_text())
            return 1
        return 0

    def action_8_diagnose_dfu(self) -> int:
        _header("8. DIAGNOSE DFU (READ-ONLY)")
        diag = diagnose_dfu(target_model=self.target_model)
        print(f"  Target Model            : {diag.target_model}")
        print(f"  USB DFU Detected        : {diag.usb_dfu_detected}")
        print(f"  USB Recovery Detected   : {diag.usb_recovery_detected}")
        print(f"  Detected Product        : {diag.detected_product or 'NONE'}")
        print(f"  Exact Target Match      : {diag.exact_target_match}")
        print(f"  libirecovery Support    : {diag.libirecovery_supports_target} ({diag.libirecovery_path or 'N/A'})")
        print(f"  Linux DFU Restore State : [{diag.restore_capability_status}]")
        print("\n  Mac mini M1 (2020) DFU Entry Steps:")
        for idx, step in enumerate(diag.dfu_entry_steps, 1):
            print(f"    {idx}. {step}")
        print("\n  Recommendations:")
        for rec in diag.recommendations:
            print(f"    - {rec}")
        if diag.error:
            print("\n" + diag.error.format_text())
        return 0

    def action_9_check_dependencies(self) -> int:
        _header("9. CHECK SCOPED DEPENDENCIES (READ-ONLY)")
        rep = inspect_dependencies()
        print(f"  Overall Status : [{rep.status}]")
        print("\n  DFU Binaries:")
        for b in rep.binaries:
            print(f"    - {b.name:<16} [{'OK' if b.installed else 'MISSING':<7}] {b.version}")
        print("\n  Libraries (pkg-config):")
        for lib in rep.libraries:
            print(f"    - {lib.name:<22} [{'OK' if lib.installed else 'MISSING':<7}] {lib.version}")
        print("\n  Arch Packages:")
        missing = [p.name for p in rep.arch_packages if not p.installed]
        print(f"    Installed: {len(rep.arch_packages) - len(missing)}/{len(rep.arch_packages)}")
        if missing:
            print(f"    Missing  : {', '.join(missing)}")
        print("\n  Dry-Run / Preparation Plan:")
        for line in rep.dry_run_plan:
            print(f"    - {line}")
        return 0

    def action_10_recovery_plan(self) -> int:
        _header("10. RECOVERY PLANNER & ACTIVATION LOCK DIAGNOSTICS")
        workflows = get_recovery_workflows(self.target_model)
        for wf in workflows:
            print(f"\n  Workflow {wf.workflow_id}: {wf.title} [{wf.linux_support_status}]")
            print(f"    Data-Loss Risk   : {wf.data_loss_risk}")
            print(f"    Recommended Host : {wf.recommended_host}")
            print(f"    Summary          : {wf.summary}")
            for s in wf.steps:
                print(f"      - {s}")

        act = get_activation_lock_diagnostics()
        print(f"\n  {ACTIVATION_LOCK_WARNING}")
        print(f"  USB Limitation: {act['usb_detection_limitation']}")
        return 0

    def action_11_generate_report(self) -> int:
        _header("11. GENERATE FULL DIAGNOSTIC REPORT")
        sys_diag = collect_system_diagnostics(check_network=not self.offline)
        ident = identify_current_macos(manual_model=self.target_model, manual_version=self.current_macos)
        vr = self._last_version_research
        if vr is None and not self.offline:
            src = self.settings["apple_sources"]
            vr = research_latest_macos(
                target_model=self.target_model,
                security_url=src["security_releases_url"],
                compat_url=src["sequoia_compat_url"],
                timeout=int(src.get("request_timeout_seconds", 10)),
            )
            self._last_version_research = vr

        readiness = assess_upgrade_readiness(
            target_model=self.target_model,
            current_macos=self.current_macos,
            version_research=vr,
            installer_validated=bool(
                self._last_installer_result and self._last_installer_result.status == "VERIFIED"
            ),
        )
        dep_rep = inspect_dependencies()
        usb_scan = scan_usb_devices()
        dfu_diag = diagnose_dfu(target_model=self.target_model, usb_scan=usb_scan)

        md_path, json_path = generate_full_report(
            sys_diag=sys_diag,
            target_identity=ident,
            version_research=vr,
            readiness=readiness,
            installer_result=self._last_installer_result,
            dep_report=dep_rep,
            usb_scan=usb_scan,
            dfu_diag=dfu_diag,
        )
        self.logger.info("Generated reports: %s and %s", md_path, json_path)
        print(f"  [VERIFIED] Markdown report : {md_path}")
        print(f"  [VERIFIED] JSON report     : {json_path}")
        return 0

    def action_12_view_logs(self) -> int:
        _header("12. VIEW LOGS (REDACTED)")
        log_dir = TOOLKIT_ROOT / "logs"
        logs = sorted(log_dir.glob("*.log"), key=lambda p: p.stat().st_mtime, reverse=True) if log_dir.is_dir() else []
        if not logs:
            print("  No log files found yet.")
            return 0
        latest = logs[0]
        print(f"  Latest log: {latest}")
        print("-" * 64)
        content = latest.read_text(encoding="utf-8", errors="replace").splitlines()
        for line in content[-40:]:
            print("  " + line)
        return 0

    def action_13_ipsw_manager(
        self,
        ipsw_version: str | None = None,
        ipsw_build: str | None = None,
        approve_download: bool = False,
    ) -> int:
        _header("13. DYNAMIC IPSW MANAGER (SEARCH / AUDIT / DOWNLOAD)")
        print(f"  Note: Normal macOS upgrades should use System Settings -> Software Update on {self.target_model}.")
        print(f"  {ACTIVATION_LOCK_WARNING}")

        catalog_res = None
        if self.offline:
            print("  [BLOCKED] Offline mode enabled; skipping live IPSW catalog query.")
        else:
            ipsw_cfg = self.settings.get("ipsw_manager", {})
            api_tpl = ipsw_cfg.get("catalog_api_template", "https://api.ipsw.me/v4/device/{model}?type=ipsw")
            catalog_res = search_ipsw_catalog(model_identifier=self.target_model, api_template=api_tpl)
            self.logger.info(
                "IPSW catalog search model=%s status=%s entries=%d",
                self.target_model,
                catalog_res.status,
                len(catalog_res.entries),
            )
            print(f"\n  Catalog Status : [{catalog_res.status}] ({catalog_res.device_name})")
            print(f"  Source URL     : {catalog_res.source_url}")
            print(f"  Retrieved UTC  : {catalog_res.retrieved_at_utc}")
            print(f"  Total Entries  : {len(catalog_res.entries)}")
            if catalog_res.error:
                print("\n" + catalog_res.error.format_text())
            elif catalog_res.entries:
                print("\n  Top Compatible IPSW Entries (Third-Party Catalog — Recheck TSS before Restore):")
                for idx, e in enumerate(catalog_res.entries[:8], 1):
                    cdn_tag = "AppleCDN" if e.is_verified_apple_cdn else "UNVERIFIED"
                    sign_tag = "Catalog:Signed" if e.catalog_signed else ("Catalog:Unsigned" if e.catalog_signed is False else "Catalog:Unknown")
                    print(
                        f"    {idx:>2}. macOS {e.version:<8} | Build {e.build_id:<8} | "
                        f"{e.size_gb:>5.2f} GiB | {e.release_date[:10]} | {sign_tag:<16} | {cdn_tag}"
                    )
                if catalog_res.latest_compatible:
                    lat = catalog_res.latest_compatible
                    print(
                        f"\n  Latest Compatible (Dynamic): macOS {lat.version} (Build {lat.build_id}, "
                        f"{lat.size_gb} GiB, {lat.download_host})"
                    )
                    print(f"  Signing Status             : {lat.signing_status_label}")

        dl_res = None
        if catalog_res and catalog_res.entries and (ipsw_version or ipsw_build or approve_download):
            selected = select_ipsw_version(catalog_res.entries, version=ipsw_version, build_id=ipsw_build)
            if selected is None:
                print("  [BLOCKED] Requested IPSW version/build was not found for this model.")
                return 1
            approved = approve_download
            if not approved and not self.non_interactive and not self.dry_run:
                reply = input(
                    f"  Download macOS {selected.version} ({selected.build_id}, {selected.size_gb} GiB) from {selected.download_host}? [y/N]: "
                ).strip().lower()
                approved = reply in ("y", "yes")
            dl_res = download_ipsw(selected, approved=approved, dry_run=self.dry_run)
            print(f"\n  Download Status : [{dl_res.status}] (ok={dl_res.ok}, dry_run={dl_res.dry_run})")
            if dl_res.error:
                print(dl_res.error.format_text())

        findings = audit_local_ipsws(
            target_model=self.target_model,
            catalog_entries=catalog_res.entries if catalog_res else None,
        )
        print(f"\n  Local IPSW Audit (downloads/): {len(findings)} file(s)")
        for f in findings:
            print(f"    - {f.filename} [{f.category}] {f.details}")

        md_p, json_p = generate_ipsw_report(catalog_res, findings, dl_res)
        print(f"\n  [VERIFIED] IPSW Report (MD)   : {md_p}")
        print(f"  [VERIFIED] IPSW Report (JSON) : {json_p}")
        return 0

    def dispatch(
        self,
        action: str,
        file_path: str | None = None,
        sha256: str | None = None,
        ipsw_version: str | None = None,
        ipsw_build: str | None = None,
        approve_download: bool = False,
    ) -> int:
        table = {
            "1": self.action_1_system_diagnostics,
            "2": self.action_2_check_latest_macos,
            "3": self.action_3_identify_current_macos,
            "4": self.action_4_upgrade_readiness,
            "5": lambda: self.action_5_inspect_file(file_path),
            "6": lambda: self.action_6_validate_file(file_path, sha256),
            "7": self.action_7_detect_usb,
            "8": self.action_8_diagnose_dfu,
            "9": self.action_9_check_dependencies,
            "10": self.action_10_recovery_plan,
            "11": self.action_11_generate_report,
            "12": self.action_12_view_logs,
            "13": lambda: self.action_13_ipsw_manager(ipsw_version, ipsw_build, approve_download),
        }
        fn = table.get(action)
        if fn is None:
            print(f"  Invalid selection: '{action}'. Choose 0-13.")
            return 1
        return fn()


def build_arg_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="arch-macos-toolkit", description="Arch macOS Upgrade & Recovery Toolkit v2.0")
    p.add_argument("--action", type=str, help="Run a single menu action (1-13) and exit")
    p.add_argument("--target-model", default="Macmini9,1", help="Target Mac model identifier (default: Macmini9,1)")
    p.add_argument("--current-macos", default=None, help="Manually reported current macOS version on target Mac")
    p.add_argument("--file", default=None, help="Path to .pkg, .dmg, or .ipsw file for actions 5 or 6")
    p.add_argument("--sha256", default=None, help="Optional expected SHA-256 checksum for action 6")
    p.add_argument("--ipsw-version", default=None, help="Select specific macOS IPSW version for action 13")
    p.add_argument("--ipsw-build", default=None, help="Select specific macOS IPSW build ID for action 13")
    p.add_argument("--approve-download", action="store_true", help="Explicitly approve IPSW download in action 13")
    p.add_argument("--dry-run", action="store_true", help="Enable dry-run mode (no host modifications)")
    p.add_argument("--offline", action="store_true", help="Skip live network checks")
    p.add_argument("--non-interactive", action="store_true", help="Disable interactive prompts")
    p.add_argument("-v", "--version", action="store_true", help="Print toolkit version and exit")
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_arg_parser().parse_args(argv)
    if args.version:
        print(f"Arch macOS Upgrade & Recovery Toolkit v{__version__}")
        return 0

    app = ToolkitApp(
        target_model=args.target_model,
        current_macos=args.current_macos,
        dry_run=args.dry_run,
        offline=args.offline,
        non_interactive=args.non_interactive,
    )

    if args.action:
        return app.dispatch(
            args.action,
            file_path=args.file,
            sha256=args.sha256,
            ipsw_version=args.ipsw_version,
            ipsw_build=args.ipsw_build,
            approve_download=args.approve_download,
        )

    if args.non_interactive:
        return app.action_1_system_diagnostics()

    while True:
        print_menu(app.target_model, app.current_macos, app.dry_run)
        try:
            choice = input("Select an option [0-12, h=help]: ").strip().lower()
        except (EOFError, KeyboardInterrupt):
            print("\nExiting safely.")
            return 0
        if choice in ("h", "help", "?"):
            build_arg_parser().print_help()
            continue
        if choice == "0":
            print(f"Exiting Arch macOS Upgrade & Recovery Toolkit. Log: {app.log_file}")
            return 0
        app.dispatch(choice, file_path=args.file, sha256=args.sha256)


if __name__ == "__main__":
    raise SystemExit(main())
