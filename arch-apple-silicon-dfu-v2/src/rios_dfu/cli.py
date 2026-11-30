"""CLI entrypoint for `rios-dfu` v3.0 (Arch Linux Apple Silicon DFU Toolkit).

Supported commands:
  rios-dfu status
  rios-dfu detect [--all]
  rios-dfu inspect
  rios-dfu dfu-monitor [--interval 2.0] [--cycles 1]
  rios-dfu firmware list [--model Macmini9,1] [--major 15|all] [--signed-only] [--limit 10]
  rios-dfu firmware download [--model Macmini9,1] [--version 15.6.1] [--build 24G90] [--major 15] [--dest DIR] [--dry-run]
  rios-dfu firmware verify <path.ipsw> [--sha256 <hex>] [--fast] [--idevicerestore-info]
  rios-dfu revive --check [--ipsw <path.ipsw>]
  rios-dfu restore --check [--ipsw <path.ipsw>]
  rios-dfu diagnose [--ipsw <path.ipsw>] [--network] [--apply-safe-repair <id> --yes]
  rios-dfu test [--suite unit|integration|hardware|all]
  rios-dfu logs [--tail 30]
  rios-dfu gui
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Optional

from . import __app_name__, __target_os__, __version__
from .controller import ApplicationController
from .firmware_manager import select_firmware_entry, signing_status_label
from .recovery_backend import inspect_ipsw_with_idevicerestore


def _print_output(payload: object, as_json: bool) -> None:
    if as_json:
        print(json.dumps(payload, indent=2, ensure_ascii=False))
        return
    if isinstance(payload, str):
        print(payload)
        return
    print(json.dumps(payload, indent=2, ensure_ascii=False))


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="rios-dfu",
        description=f"{__app_name__} v{__version__} — Native Arch Linux Apple Silicon DFU Toolkit",
    )
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON output")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("status", help="Show Arch host summary, dependencies, and live USB/DFU states")

    p_det = sub.add_parser("detect", help="Scan connected USB devices (Apple devices prioritized)")
    p_det.add_argument("--all", action="store_true", help="Include non-Apple USB devices")

    sub.add_parser("inspect", help="Inspect connected Apple device hardware & DFU/Recovery identity")

    p_mon = sub.add_parser("dfu-monitor", help="Live USB/DFU/Recovery monitor with Mac mini M1 entry guidance")
    p_mon.add_argument("--interval", type=float, default=2.0, help="Poll interval in seconds (default: 2.0)")
    p_mon.add_argument(
        "--cycles",
        type=int,
        default=1,
        help="Number of poll cycles (0 = run continuously until Ctrl+C; default: 1)",
    )

    p_fw = sub.add_parser("firmware", help="IPSW firmware catalog, download, and verification")
    fw_sub = p_fw.add_subparsers(dest="fw_cmd", required=True)

    p_fw_list = fw_sub.add_parser("list", help="Query IPSW catalog for Apple Silicon Mac")
    p_fw_list.add_argument("--model", default="Macmini9,1", help="Apple model identifier (default: Macmini9,1)")
    p_fw_list.add_argument(
        "--major",
        default="15",
        help="Filter macOS major version (e.g. 15 for Sequoia, 26, 27, or 'all'; default: 15)",
    )
    p_fw_list.add_argument("--signed-only", action="store_true", help="Show only catalog-signed firmware")
    p_fw_list.add_argument("--limit", type=int, default=10, help="Maximum entries to display")

    p_fw_dl = fw_sub.add_parser("download", help="Download & verify an official Apple-signed IPSW (resumable)")
    p_fw_dl.add_argument("--model", default="Macmini9,1", help="Apple model identifier (default: Macmini9,1)")
    p_fw_dl.add_argument("--version", default=None, help="Exact macOS version (e.g. 15.6.1)")
    p_fw_dl.add_argument("--build", default=None, help="Exact build ID (e.g. 24G90)")
    p_fw_dl.add_argument("--major", default="15", help="Major macOS release if version omitted (default: 15)")
    p_fw_dl.add_argument("--dest", default=None, help="Destination directory (defaults to configured download_dir)")
    p_fw_dl.add_argument("--dry-run", action="store_true", help="Verify selection, signing, Apple CDN & disk space without downloading")

    p_fw_ver = fw_sub.add_parser("verify", help="Verify local IPSW archive, BuildManifest, and SHA-256")
    p_fw_ver.add_argument("path", help="Path to local .ipsw file")
    p_fw_ver.add_argument("--sha256", default=None, help="Expected SHA-256 hex digest")
    p_fw_ver.add_argument("--fast", action="store_true", help="Skip full-file SHA-256 hashing (ZIP/BuildManifest only)")
    p_fw_ver.add_argument(
        "--idevicerestore-info",
        action="store_true",
        help="Also run read-only `idevicerestore --ipsw-info` inspection",
    )

    p_rev = sub.add_parser("revive", help="Non-destructive DFU Revive preflight check")
    p_rev.add_argument("--check", action="store_true", required=True, help="Run non-destructive preflight verification")
    p_rev.add_argument("--ipsw", default=None, help="Optional local .ipsw path to verify")

    p_rst = sub.add_parser("restore", help="Safe DFU Restore preflight check (never auto-executes)")
    p_rst.add_argument("--check", action="store_true", required=True, help="Run non-destructive preflight verification")
    p_rst.add_argument("--ipsw", default=None, help="Optional local .ipsw path to verify")

    p_diag = sub.add_parser("diagnose", help="Run 10-point host/USB/udev/IPSW/backend diagnostic & repair assistant")
    p_diag.add_argument("--ipsw", default=None, help="Optional local .ipsw file to include in diagnostic check")
    p_diag.add_argument("--network", action="store_true", help="Include online api.ipsw.me reachability probe")
    p_diag.add_argument(
        "--apply-safe-repair",
        default=None,
        help="Apply a single user-local safe repair ID (requires --yes confirmation)",
    )
    p_diag.add_argument("--yes", action="store_true", help="Explicitly confirm minimal user-local repair")

    p_test = sub.add_parser("test", help="Run automated tests (separating simulated vs live hardware checks)")
    p_test.add_argument(
        "--suite",
        choices=("unit", "integration", "hardware", "all"),
        default="all",
        help="Test suite to execute (default: all)",
    )

    p_logs = sub.add_parser("logs", help="Show recent structured diagnostic logs")
    p_logs.add_argument("--tail", type=int, default=30, help="Number of log lines to display")

    sub.add_parser("gui", help="Launch the 13-page desktop GUI (PySide6 or GTK4 fallback)")
    return parser


def main(argv: Optional[list[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    ctrl = ApplicationController()

    if args.command == "status":
        host = ctrl.host_summary()
        snap = ctrl.monitor_snapshot()
        deps = ctrl.list_dependencies()
        al_finding = ctrl.check_activation_lock_logs()
        if args.json:
            _print_output(
                {
                    "version": __version__,
                    "target_os": __target_os__,
                    "host": host,
                    "snapshot": snap.to_dict(),
                    "dependencies": [d.to_dict() for d in deps],
                    "activation_lock": al_finding.to_dict(),
                },
                True,
            )
            return 0
        print(f"=== {__app_name__} (rios-dfu v{__version__}) ===")
        print(
            f"Host OS       : {host['os']} | Kernel {host['kernel']} ({host['arch']}) | Python {host['python']}"
        )
        print(
            f"Storage       : {host['disk_free_gib']} GiB free / {host['disk_total_gib']} GiB total ({host['download_dir']})"
        )
        print(f"Target        : {host['target_model']} | Target OS: {__target_os__}")
        print("")
        print(f"1. USB Detected   : [{snap.usb_detected.value}] {snap.usb_detected_detail}")
        print(f"2. USB Accessible : [{snap.usb_accessible.value}] {snap.usb_accessible_detail}")
        print(f"3. DFU Verified   : [{snap.dfu_verified.value}] {snap.dfu_verified_detail}")
        print(f"4. Restore Linux  : [{snap.restore_supported.value}] {snap.restore_supported_detail}")
        print("\nDependencies:")
        for d in deps:
            print(
                f"  - {d.name:<18} [{d.status.value:<7}] {d.version:<24} (Macmini9,1: {d.supports_macmini9_1.value})"
            )
        return 0

    if args.command == "detect":
        devs = ctrl.detect_usb(apple_only=not args.all)
        if args.json:
            _print_output([d.to_dict() for d in devs], True)
            return 0
        if not devs:
            print("No matching USB devices detected.")
            return 0
        for d in devs:
            ifaces = ",".join(i.triple for i in d.interfaces) if d.interfaces else "-"
            print(
                f"Bus {d.bus} Dev {d.device_num} | {d.vid_pid} | {d.display_name} | "
                f"Mode={d.mode.value} | ifaces={ifaces} | bcdDevice={d.bcd_device or '-'} | {d.permission.message}"
            )
        return 0

    if args.command == "inspect":
        snap = ctrl.monitor_snapshot(force_irecovery=False)
        ident = snap.primary_identity
        if args.json:
            _print_output(snap.to_dict(), True)
            return 0
        print("=== Device Inspection (Read-Only — Never Invents Unavailable Fields) ===")
        if not ident or not ident.connected:
            print("Status: No Apple USB device connected.")
            return 0
        print(f"Device Name     : {ident.device_name or 'Unavailable'}")
        print(f"Product Type    : {ident.product_type or 'Unverified over raw USB'}")
        print(f"Chip ID (CPID)  : {ident.cpid or 'Unavailable (requires DFU/Recovery irecovery -q)'}")
        print(f"ECID (masked)   : {ident.ecid_masked or 'Unavailable'}")
        print(f"Board ID (BDID) : {ident.bdid or 'Unavailable'}")
        print(f"Board Config    : {ident.board_config or 'Unavailable'}")
        print(f"USB VID:PID     : {ident.vendor_id or '?'}:{ident.product_id or '?'}")
        print(f"DFU State       : {ident.dfu_state.value}")
        print(f"Connection      : {ident.connection_status}")
        print(f"USB Permission  : {ident.permission.message}")
        print(f"Source          : {ident.source}")
        for note in ident.notes:
            print(f"  Note: {note}")
        return 0

    if args.command == "dfu-monitor":
        cycles = max(0, int(args.cycles))
        interval = max(0.5, float(args.interval))
        snapshots_json: list[dict[str, object]] = []
        i = 0
        try:
            while cycles == 0 or i < cycles:
                snap = ctrl.monitor_snapshot(force_irecovery=False)
                guide = ctrl.dfu_entry_guidance(snap)
                if args.json:
                    snapshots_json.append({"snapshot": snap.to_dict(), "guidance": guide.to_dict()})
                else:
                    print(f"=== DFU Monitor Cycle {i + 1} ({snap.checked_at}) ===")
                    print(f"Stage         : {guide.live_stage} — {guide.headline}")
                    print(f"USB Detected  : [{snap.usb_detected.value}] {snap.usb_detected_detail}")
                    print(f"USB Accessible: [{snap.usb_accessible.value}] {snap.usb_accessible_detail}")
                    print(f"DFU Verified  : [{snap.dfu_verified.value}] {snap.dfu_verified_detail}")
                    print(f"Next Action   : {guide.next_action}")
                    if ctrl.events:
                        print(f"Latest Event  : {ctrl.events[-1].summary}")
                i += 1
                if cycles == 0 or i < cycles:
                    time.sleep(interval)
        except KeyboardInterrupt:
            pass
        if args.json:
            _print_output(snapshots_json[-1] if len(snapshots_json) == 1 else snapshots_json, True)
        return 0

    if args.command == "firmware":
        if args.fw_cmd == "list":
            try:
                entries = ctrl.fetch_firmware_catalog(
                    identifier=args.model,
                    major_version=args.major,
                    signed_only=args.signed_only,
                )[: max(1, args.limit)]
            except Exception as exc:
                print(f"[FAIL] Catalog lookup failed: {exc}", file=sys.stderr)
                return 1
            if args.json:
                _print_output([e.to_dict() for e in entries], True)
                return 0
            print(
                f"=== IPSW Catalog for {args.model} (major={args.major}, signed_only={args.signed_only}) ==="
            )
            if not entries:
                print("No matching IPSW entries found.")
                return 0
            for e in entries:
                print(
                    f"  macOS {e.version:<8} Build {e.build_id:<8} {e.size_gib:5.2f} GiB  "
                    f"[{signing_status_label(e)}]  AppleCDN={e.is_apple_cdn}  Released={e.release_date}"
                )
            return 0

        if args.fw_cmd == "download":
            try:
                entries = ctrl.fetch_firmware_catalog(identifier=args.model)
                chosen = select_firmware_entry(
                    entries,
                    version=args.version,
                    build_id=args.build,
                    major_version=args.major,
                    require_signed=True,
                )
            except Exception as exc:
                print(f"[FAIL] Firmware selection failed: {exc}", file=sys.stderr)
                return 1

            dest_dir = Path(args.dest) if args.dest else Path(ctrl.settings.download_dir)
            if args.dry_run:
                from .firmware_manager import query_disk_space_bytes

                _, free_b = query_disk_space_bytes(dest_dir)
                needed_b = chosen.size_bytes + 2 * 1024**3
                space_ok = free_b >= needed_b
                payload = {
                    "dry_run": True,
                    "selected": chosen.to_dict(),
                    "signing_label": signing_status_label(chosen),
                    "dest_dir": str(dest_dir),
                    "disk_free_gib": round(free_b / (1024**3), 2),
                    "disk_required_gib": round(needed_b / (1024**3), 2),
                    "disk_space_ready": space_ok,
                }
                if args.json:
                    _print_output(payload, True)
                else:
                    print(f"[DRY-RUN] Selected: macOS {chosen.version} (Build {chosen.build_id}, {chosen.size_gib:.2f} GiB)")
                    print(f"  Signing   : {signing_status_label(chosen)}")
                    print(f"  Apple CDN : {chosen.is_apple_cdn} ({chosen.download_url})")
                    print(
                        f"  Storage   : {'PASS' if space_ok else 'BLOCKED'} "
                        f"({free_b / (1024**3):.2f} GiB free / {needed_b / (1024**3):.2f} GiB needed in {dest_dir})"
                    )
                return 0 if space_ok else 1

            def _cli_progress(done: int, total: int) -> None:
                if total > 0 and not args.json:
                    pct = (done * 100.0) / total
                    print(f"\rDownloading {chosen.filename}: {pct:5.1f}% ({done/(1024**2):.1f}/{total/(1024**2):.1f} MiB)", end="", flush=True)

            try:
                saved = ctrl.firmware_manager.download_ipsw(chosen, dest_dir, progress_cb=_cli_progress)
                if not args.json:
                    print("")
                if args.json:
                    _print_output({"downloaded": str(saved), "firmware": chosen.to_dict()}, True)
                else:
                    print(f"[PASS] Downloaded & verified: {saved}")
                return 0
            except Exception as exc:
                print(f"\n[FAIL] Download failed: {exc}", file=sys.stderr)
                return 1

        if args.fw_cmd == "verify":
            report = ctrl.verify_firmware(
                Path(args.path),
                expected_sha256=args.sha256,
                compute_hash=not args.fast,
            )
            idev_info: Optional[dict[str, object]] = None
            if args.idevicerestore_info:
                ok_info, out_info = inspect_ipsw_with_idevicerestore(Path(args.path))
                idev_info = {"ok": ok_info, "output": out_info}
            if args.json:
                data = report.to_dict()
                if idev_info is not None:
                    data["idevicerestore_ipsw_info"] = idev_info
                _print_output(data, True)
                return 0 if report.valid else 1
            badge = "[PASS]" if report.valid else "[FAIL]"
            print(f"{badge} IPSW Verification: {report.path}")
            print(
                f"  Size          : {report.size_bytes / (1024**3):.2f} GiB "
                f"(allocated: {report.actual_allocated_bytes / (1024**3):.2f} GiB)"
            )
            print(f"  ZIP / Manifest: zip_valid={report.zip_valid}, BuildManifest={report.has_build_manifest}")
            print(
                f"  macOS / Build : {report.product_version or 'Unknown'} / {report.build_version or 'Unknown'}"
            )
            print(
                f"  Target {report.target_model}: {'COMPATIBLE' if report.compatible_with_target else 'NOT COMPATIBLE'} "
                f"({len(report.supported_models)} models listed)"
            )
            if report.sha256:
                print(f"  SHA-256       : {report.sha256} (matched={report.sha256_matched})")
            for err in report.errors:
                print(f"  [ERROR] {err}")
            for warn in report.warnings:
                print(f"  [WARN]  {warn}")
            if idev_info is not None:
                print(f"  idevicerestore --ipsw-info (ok={idev_info['ok']}):\n{idev_info['output']}")
            return 0 if report.valid else 1

    if args.command == "revive":
        assessment, _ = ctrl.check_revive(Path(args.ipsw) if args.ipsw else None)
        if args.json:
            _print_output(assessment.to_dict(), True)
            return 0
        print(f"=== DFU Revive Preflight ({assessment.target_model}) — Support: {assessment.support_level.value} ===")
        print(f"Erases User Data       : {assessment.erases_user_data} (Never substitutes Restore)")
        print(f"Activation Lock Remains: {assessment.activation_lock_remains}")
        print(f"Preflight Ready        : {assessment.can_proceed_safely}")
        if assessment.blockers:
            print("Blockers:")
            for b in assessment.blockers:
                print(f"  - [BLOCKED] {b}")
        print("Recommended Workflow:")
        for step in assessment.recommended_workflow:
            print(f"  * {step}")
        return 0

    if args.command == "restore":
        assessment, _ = ctrl.check_restore(Path(args.ipsw) if args.ipsw else None)
        if args.json:
            _print_output(assessment.to_dict(), True)
            return 0
        print(f"=== DFU Restore Preflight ({assessment.target_model}) — Support: {assessment.support_level.value} ===")
        print(f"DESTRUCTIVE (Erases SSD): {assessment.erases_user_data}")
        print(f"Activation Lock Remains : {assessment.activation_lock_remains}")
        print(f"Auto-Execution          : DISABLED (Explicit confirmation required)")
        if assessment.blockers:
            print("Blockers:")
            for b in assessment.blockers:
                print(f"  - [BLOCKED] {b}")
        for w in assessment.warnings:
            print(f"  ! {w}")
        return 0

    if args.command == "diagnose":
        if args.apply_safe_repair:
            res = ctrl.apply_safe_repair(args.apply_safe_repair, confirmed=bool(args.yes))
            if args.json:
                _print_output(res.to_dict(), True)
            else:
                badge = "[PASS]" if (res.applied and res.verified) else "[BLOCKED]"
                print(f"{badge} Repair '{res.repair_id}': {res.summary}")
                if res.verification_detail:
                    print(f"  Verification: {res.verification_detail}")
            return 0 if (res.applied and res.verified) else 1

        findings = ctrl.run_diagnostics(
            ipsw_path=Path(args.ipsw) if args.ipsw else None,
            check_network=bool(args.network),
        )
        if args.json:
            _print_output([f.to_dict() for f in findings], True)
            return 0
        print("=== 10-Point Diagnostic & Safe Repair Assistant (Non-Destructive) ===")
        for f in findings:
            print(f"[{f.severity.value:<10}] {f.code}: {f.title}")
            print(f"   Problem : {f.problem}")
            print(f"   Proposal: {f.proposed_fix}")
            if f.affected_files:
                print(f"   Files   : {', '.join(f.affected_files)}")
            if f.can_auto_repair_user_local and f.repair_id:
                print(f"   Safe Fix: rios-dfu diagnose --apply-safe-repair {f.repair_id} --yes")
        return 0

    if args.command == "test":
        summary = ctrl.run_tests(suite=args.suite)
        if args.json:
            _print_output(summary.to_dict(), True)
            return 0 if summary.failed == 0 else 1
        mode_lbl = "SIMULATED ONLY" if summary.simulated else ("LIVE HARDWARE" if args.suite == "hardware" else "SIMULATED + HARDWARE")
        print(f"=== rios-dfu Test Runner ({summary.suite} | {mode_lbl}) ===")
        print(
            f"Passed: {summary.passed} | Failed: {summary.failed} | Skipped: {summary.skipped} | "
            f"Duration: {summary.duration_secs}s"
        )
        for line in summary.details[-25:]:
            print(f"  {line}")
        return 0 if summary.failed == 0 else 1

    if args.command == "logs":
        items = ctrl.logger.read_persisted_tail(limit=args.tail) or ctrl.logger.entries(limit=args.tail)
        if args.json:
            _print_output([e.to_dict() for e in items], True)
            return 0
        if not items:
            print(f"No logs yet at {ctrl.logger.log_path}")
            return 0
        for e in items:
            print(e.format_line())
        return 0

    if args.command == "gui":
        from .gui.app import launch_gui

        return launch_gui(ctrl)

    return 2


if __name__ == "__main__":
    raise SystemExit(main())
