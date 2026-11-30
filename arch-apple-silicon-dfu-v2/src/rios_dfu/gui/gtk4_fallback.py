"""Phase 9: Native GTK4 + Libadwaita 13-Page GUI Fallback for Arch Linux (rios-dfu v3.0).

Shares the exact same `ApplicationController` and all 13 pages as `pyside6_window.py` so the
desktop app launches cleanly on Arch Linux even before `sudo pacman -S pyside6` is installed.
"""

from __future__ import annotations

import threading
from pathlib import Path
from typing import Optional

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, GLib, Gtk  # type: ignore  # noqa: E402

from .. import __app_name__, __target_os__, __version__
from ..activation_lock import ACTIVATION_LOCK_INFO, OFFICIAL_APPLE_DFU_URL
from ..controller import ApplicationController
from ..firmware_manager import signing_status_label
from ..models import AppSettings

NAV_ITEMS = [
    ("dashboard", "Dashboard", "go-home-symbolic"),
    ("usb", "USB Device Manager", "computer-symbolic"),
    ("assistant", "DFU Entry Assistant", "dialog-question-symbolic"),
    ("monitor", "DFU Monitor", "drive-removable-media-symbolic"),
    ("inspector", "Device Inspector", "system-search-symbolic"),
    ("ipsw", "IPSW Version Manager", "folder-download-symbolic"),
    ("verify", "Firmware Verification", "emblem-ok-symbolic"),
    ("revive", "DFU Revive", "view-refresh-symbolic"),
    ("restore", "DFU Restore", "dialog-warning-symbolic"),
    ("diagnostics", "Diagnostics", "applications-engineering-symbolic"),
    ("tests", "Test Center", "media-playback-start-symbolic"),
    ("logs", "Logs", "utilities-terminal-symbolic"),
    ("settings", "Settings", "emblem-system-symbolic"),
]


class RiosGtkApp(Adw.Application):
    def __init__(self, ctrl: ApplicationController) -> None:
        super().__init__(application_id="io.github.rios_dfu_v3")
        self.ctrl = ctrl
        self.selected_ipsw: Optional[Path] = None
        self.poll_source_id: Optional[int] = None

    def do_activate(self) -> None:
        self._apply_theme(self.ctrl.settings.theme)
        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)

        self.dash_label = self._make_mono_label("Scanning...")
        self.usb_label = self._make_mono_label("Scanning USB devices...")
        self.assist_label = self._make_mono_label("Loading Mac mini M1 DFU Assistant...")
        self.mon_label = self._make_mono_label("Click Refresh or toggle Live Monitor...")
        self.insp_label = self._make_mono_label("Inspecting hardware identity...")
        self.ipsw_label = self._make_mono_label("Click Fetch macOS Sequoia 15 Catalog...")
        self.verify_label = self._make_mono_label("Enter an IPSW path below and click Verify.")
        self.revive_label = self._make_mono_label("Click Run Revive Preflight (--check)...")
        self.restore_label = self._make_mono_label("Click Run Restore Preflight (--check)...")
        self.diag_label = self._make_mono_label("Click Run 10-Point Diagnostics...")
        self.test_label = self._make_mono_label("Click Run Unit/Integration Tests or Hardware Checks...")
        self.logs_label = self._make_mono_label("")

        self.stack.add_named(self._wrap_page("Dashboard", self.dash_label, [("Refresh All", self._refresh_all)]), "dashboard")
        self.stack.add_named(self._wrap_page("USB Device Manager", self.usb_label, [("Scan USB", self._refresh_all)]), "usb")
        self.stack.add_named(self._wrap_page("DFU Entry Assistant", self.assist_label, [("Check Live USB State", self._refresh_all)]), "assistant")
        self.stack.add_named(self._build_monitor_page(), "monitor")
        self.stack.add_named(self._wrap_page("Device Inspector", self.insp_label, [("Inspect Device", self._refresh_all)]), "inspector")
        self.stack.add_named(
            self._wrap_page(
                "IPSW Version Manager",
                self.ipsw_label,
                [
                    ("Fetch Sequoia 15 Catalog", lambda: self._fetch_catalog("15")),
                    ("Fetch All Catalog", lambda: self._fetch_catalog("all")),
                ],
            ),
            "ipsw",
        )
        self.stack.add_named(self._build_verify_page(), "verify")
        self.stack.add_named(
            self._wrap_page("DFU Revive (Non-Destructive)", self.revive_label, [("Run Revive Preflight", self._run_revive)]),
            "revive",
        )
        self.stack.add_named(
            self._wrap_page("DFU Restore (7-Step Safe Gate)", self.restore_label, [("Run Restore Preflight", self._run_restore)]),
            "restore",
        )
        self.stack.add_named(
            self._wrap_page("Diagnostics & Repair Assistant", self.diag_label, [("Run 10-Point Diagnostics", self._run_diagnostics)]),
            "diagnostics",
        )
        self.stack.add_named(
            self._wrap_page(
                "Test Center",
                self.test_label,
                [
                    ("Run All Tests", lambda: self._run_tests("all")),
                    ("Run Hardware Checks", lambda: self._run_tests("hardware")),
                ],
            ),
            "tests",
        )
        self.stack.add_named(self._wrap_page("Diagnostic Logs", self.logs_label, [("Reload Logs", self._reload_logs)]), "logs")
        self.stack.add_named(self._build_settings_page(), "settings")

        sidebar_list = Gtk.ListBox()
        sidebar_list.add_css_class("navigation-sidebar")
        for page_id, title, icon_name in NAV_ITEMS:
            row_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            row_box.set_margin_top(5)
            row_box.set_margin_bottom(5)
            row_box.set_margin_start(8)
            row_box.set_margin_end(8)
            row_box.append(Gtk.Image.new_from_icon_name(icon_name))
            lbl = Gtk.Label(label=title)
            lbl.set_xalign(0.0)
            row_box.append(lbl)
            row = Gtk.ListBoxRow()
            row.set_name(page_id)
            row.set_child(row_box)
            sidebar_list.append(row)

        sidebar_list.connect(
            "row-selected",
            lambda _lb, row: self.stack.set_visible_child_name(row.get_name()) if row else None,
        )
        first = sidebar_list.get_row_at_index(0)
        if first:
            sidebar_list.select_row(first)

        sb_toolbar = Adw.ToolbarView()
        sb_hdr = Adw.HeaderBar()
        sb_hdr.set_title_widget(Adw.WindowTitle.new("rios-dfu v3.0", "Arch Linux"))
        sb_toolbar.add_top_bar(sb_hdr)
        sb_scroll = Gtk.ScrolledWindow()
        sb_scroll.set_child(sidebar_list)
        sb_toolbar.set_content(sb_scroll)

        ct_toolbar = Adw.ToolbarView()
        ct_hdr = Adw.HeaderBar()
        ct_hdr.set_title_widget(Adw.WindowTitle.new(__app_name__, "GTK4 Fallback (install pyside6 for Qt6 UI)"))
        ct_toolbar.add_top_bar(ct_hdr)
        ct_toolbar.set_content(self.stack)

        split = Adw.NavigationSplitView()
        split.set_sidebar(Adw.NavigationPage.new(sb_toolbar, "Navigation"))
        split.set_content(Adw.NavigationPage.new(ct_toolbar, "Workspace"))

        win = Adw.ApplicationWindow(application=self)
        win.set_title(f"{__app_name__} v{__version__}")
        win.set_default_size(1160, 740)
        win.set_content(split)
        win.connect("close-request", self._on_close)
        win.present()

        self._refresh_all()
        self._reload_logs()

    def _apply_theme(self, theme: str) -> None:
        mgr = Adw.StyleManager.get_default()
        if theme == "light":
            mgr.set_color_scheme(Adw.ColorScheme.FORCE_LIGHT)
        else:
            mgr.set_color_scheme(Adw.ColorScheme.FORCE_DARK)

    def _make_mono_label(self, text: str) -> Gtk.Label:
        lbl = Gtk.Label(label=text)
        lbl.set_xalign(0.0)
        lbl.set_yalign(0.0)
        lbl.set_wrap(True)
        lbl.set_selectable(True)
        lbl.add_css_class("monospace")
        return lbl

    def _wrap_page(self, title: str, body_label: Gtk.Label, actions: list[tuple[str, object]]) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        box.set_margin_top(16)
        box.set_margin_bottom(16)
        box.set_margin_start(16)
        box.set_margin_end(16)

        top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        h = Gtk.Label(label=title)
        h.set_xalign(0.0)
        h.set_hexpand(True)
        h.add_css_class("title-2")
        top.append(h)
        for btn_lbl, cb in actions:
            b = Gtk.Button(label=btn_lbl)
            b.add_css_class("suggested-action")
            b.connect("clicked", lambda _b, fn=cb: fn())
            top.append(b)
        box.append(top)

        scroll = Gtk.ScrolledWindow()
        scroll.set_vexpand(True)
        scroll.set_child(body_label)
        box.append(scroll)
        return box

    def _build_monitor_page(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        box.set_margin_top(16)
        box.set_margin_bottom(16)
        box.set_margin_start(16)
        box.set_margin_end(16)

        top = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        h = Gtk.Label(label="DFU Monitor — Real-Time Polling")
        h.set_xalign(0.0)
        h.set_hexpand(True)
        h.add_css_class("title-2")
        self.poll_btn = Gtk.ToggleButton(label="Live Polling")
        self.poll_btn.connect("toggled", self._on_toggle_poll)
        btn_ref = Gtk.Button(label="Refresh Now")
        btn_ref.connect("clicked", lambda _b: self._refresh_all())
        top.append(h)
        top.append(self.poll_btn)
        top.append(btn_ref)
        box.append(top)

        scroll = Gtk.ScrolledWindow()
        scroll.set_vexpand(True)
        scroll.set_child(self.mon_label)
        box.append(scroll)
        return box

    def _build_verify_page(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        box.set_margin_top(16)
        box.set_margin_bottom(16)
        box.set_margin_start(16)
        box.set_margin_end(16)

        h = Gtk.Label(label="Firmware Verification (ZIP + BuildManifest + SHA-256)")
        h.set_xalign(0.0)
        h.add_css_class("title-2")
        box.append(h)

        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.verify_entry = Gtk.Entry()
        self.verify_entry.set_hexpand(True)
        self.verify_entry.set_placeholder_text("/path/to/UniversalMac_15.6.1_24G90_Restore.ipsw")
        btn = Gtk.Button(label="Verify IPSW")
        btn.add_css_class("suggested-action")
        btn.connect("clicked", lambda _b: self._run_verify())
        row.append(self.verify_entry)
        row.append(btn)
        box.append(row)

        scroll = Gtk.ScrolledWindow()
        scroll.set_vexpand(True)
        scroll.set_child(self.verify_label)
        box.append(scroll)
        return box

    def _build_settings_page(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        box.set_margin_top(16)
        box.set_margin_bottom(16)
        box.set_margin_start(16)
        box.set_margin_end(16)

        h = Gtk.Label(label="Settings & Safety Policy")
        h.set_xalign(0.0)
        h.add_css_class("title-2")
        box.append(h)

        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        b_dark = Gtk.Button(label="Dark Theme")
        b_dark.connect("clicked", lambda _b: self._set_theme("dark"))
        b_light = Gtk.Button(label="Light Theme")
        b_light.connect("clicked", lambda _b: self._set_theme("light"))
        row.append(b_dark)
        row.append(b_light)
        box.append(row)

        self.settings_info = self._make_mono_label(
            f"{__app_name__} v{__version__}\n"
            f"Target Hardware : {self.ctrl.settings.target_model}\n"
            f"Target OS       : {__target_os__}\n"
            f"Download Dir    : {self.ctrl.settings.download_dir}\n"
            f"Official Apple  : {OFFICIAL_APPLE_DFU_URL}\n\n"
            f"Activation Lock Policy:\n{ACTIVATION_LOCK_INFO['summary']}\n"
        )
        scroll = Gtk.ScrolledWindow()
        scroll.set_vexpand(True)
        scroll.set_child(self.settings_info)
        box.append(scroll)
        return box

    def _set_theme(self, theme: str) -> None:
        self._apply_theme(theme)
        s = AppSettings(
            theme=theme,
            target_model=self.ctrl.settings.target_model,
            target_macos_major=self.ctrl.settings.target_macos_major,
            download_dir=self.ctrl.settings.download_dir,
            poll_interval_ms=self.ctrl.settings.poll_interval_ms,
            command_timeout_secs=self.ctrl.settings.command_timeout_secs,
            network_timeout_secs=self.ctrl.settings.network_timeout_secs,
        )
        self.ctrl.save_user_settings(s)

    def _on_toggle_poll(self, btn: Gtk.ToggleButton) -> None:
        if btn.get_active():
            if self.poll_source_id is None:
                self.poll_source_id = GLib.timeout_add(self.ctrl.settings.poll_interval_ms, self._poll_tick)
        else:
            if self.poll_source_id is not None:
                GLib.source_remove(self.poll_source_id)
                self.poll_source_id = None

    def _poll_tick(self) -> bool:
        self._refresh_all()
        return True

    def _refresh_all(self) -> None:
        host = self.ctrl.host_summary()
        snap = self.ctrl.monitor_snapshot(force_irecovery=False)
        guide = self.ctrl.dfu_entry_guidance(snap)
        devs = self.ctrl.detect_usb(apple_only=False)
        al = self.ctrl.check_activation_lock_logs()

        self.dash_label.set_text(
            f"Host OS       : {host['os']} | Kernel {host['kernel']} | Python {host['python']}\n"
            f"Storage       : {host['disk_free_gib']} GiB free / {host['disk_total_gib']} GiB ({host['download_dir']})\n"
            f"Target        : {host['target_model']} ({__target_os__})\n\n"
            f"1. USB Detected   : [{snap.usb_detected.value}] {snap.usb_detected_detail}\n"
            f"2. USB Accessible : [{snap.usb_accessible.value}] {snap.usb_accessible_detail}\n"
            f"3. DFU Verified   : [{snap.dfu_verified.value}] {snap.dfu_verified_detail}\n"
            f"4. Restore Linux  : [{snap.restore_supported.value}] {snap.restore_supported_detail}\n"
        )

        usb_lines = []
        for d in devs:
            ifaces = ",".join(i.triple for i in d.interfaces) or "-"
            usb_lines.append(
                f"Bus {d.bus} Dev {d.device_num} | {d.vid_pid} | {d.display_name} | "
                f"Mode={d.mode.value} | ifaces={ifaces} | {d.permission.message}"
            )
        self.usb_label.set_text("\n".join(usb_lines) or "No USB devices detected.")

        step_lines = [
            f"Live Stage: {guide.live_stage}",
            f"Headline  : {guide.headline}",
            f"Next Step : {guide.next_action}",
            f"Notice    : {guide.software_cannot_force_dfu_notice}",
            "",
        ]
        for s in guide.steps:
            step_lines.append(f"Step {s.number}: {s.title} [{s.timing_hint}]")
            step_lines.append(f"   {s.instruction}")
        self.assist_label.set_text("\n".join(step_lines))

        ev_lines = [f"[{e.timestamp}] ({e.event_type}) {e.summary}" for e in self.ctrl.events[-30:]]
        self.mon_label.set_text(
            f"Checked: {snap.checked_at}\n"
            f"DFU Verified: [{snap.dfu_verified.value}] {snap.dfu_verified_detail}\n\n"
            + ("\n".join(ev_lines) or "No USB events yet.")
        )

        ident = snap.primary_identity
        insp = ["=== Hardware Identity (Never Fabricated) ==="]
        if ident and ident.connected:
            insp.append(f"Name={ident.device_name} | PRODUCT={ident.product_type} | CPID={ident.cpid} | ECID={ident.ecid_masked}")
        else:
            insp.append("No Apple USB device connected.")
        insp.append(f"\n=== Activation Lock Status ===\nErrors in logs: {al.detected_in_logs}\n{al.explanation}")
        self.insp_label.set_text("\n".join(insp))

    def _fetch_catalog(self, major: str) -> None:
        self.ipsw_label.set_text(f"Fetching official IPSW catalog (major={major})...")

        def _work() -> None:
            try:
                entries = self.ctrl.fetch_firmware_catalog(major_version=major)[:15]
                txt = "\n".join(
                    f"macOS {e.version:<8} Build {e.build_id:<8} {e.size_gib:5.2f} GiB  "
                    f"[{signing_status_label(e)}]  AppleCDN={e.is_apple_cdn}"
                    for e in entries
                ) or "No matching entries."
            except Exception as exc:
                txt = f"[FAIL] {exc}"
            GLib.idle_add(self.ipsw_label.set_text, txt)

        threading.Thread(target=_work, daemon=True).start()

    def _run_verify(self) -> None:
        raw = self.verify_entry.get_text().strip()
        if not raw:
            self.verify_label.set_text("Enter a path to an .ipsw file first.")
            return
        self.selected_ipsw = Path(raw)
        self.verify_label.set_text(f"Verifying {raw}...")

        def _work() -> None:
            rep = self.ctrl.verify_firmware(Path(raw), compute_hash=True)
            txt = (
                f"Result: {'PASS' if rep.valid else 'FAIL'}\n"
                f"macOS/Build: {rep.product_version} / {rep.build_version}\n"
                f"Target {rep.target_model}: compatible={rep.compatible_with_target}\n"
                f"SHA-256: {rep.sha256}\n"
                + "\n".join(f"[ERROR] {e}" for e in rep.errors)
            )
            GLib.idle_add(self.verify_label.set_text, txt)

        threading.Thread(target=_work, daemon=True).start()

    def _run_revive(self) -> None:
        a, _ = self.ctrl.check_revive(self.selected_ipsw)
        self.revive_label.set_text(
            f"Revive Preflight ({a.target_model}) — {a.support_level.value}\n"
            f"Erases Data: {a.erases_user_data} | Activation Lock Remains: {a.activation_lock_remains}\n"
            "Blockers:\n" + ("\n".join(f"  - {b}" for b in a.blockers) or "  (none)")
        )

    def _run_restore(self) -> None:
        a, _ = self.ctrl.check_restore(self.selected_ipsw)
        self.restore_label.set_text(
            f"Restore Preflight ({a.target_model}) — {a.support_level.value}\n"
            f"DESTRUCTIVE: {a.erases_user_data} | Auto-Exec: DISABLED\n"
            "Blockers:\n" + ("\n".join(f"  - {b}" for b in a.blockers) or "  (none)")
        )

    def _run_diagnostics(self) -> None:
        findings = self.ctrl.run_diagnostics(ipsw_path=self.selected_ipsw)
        self.diag_label.set_text(
            "\n\n".join(f"[{f.severity.value}] {f.code}: {f.title}\n  Problem: {f.problem}\n  Proposal: {f.proposed_fix}" for f in findings)
        )

    def _run_tests(self, suite: str) -> None:
        self.test_label.set_text(f"Running '{suite}' test suite...")

        def _work() -> None:
            s = self.ctrl.run_tests(suite=suite)
            txt = (
                f"Suite: {s.suite} | Simulated-Only: {s.simulated}\n"
                f"Passed={s.passed} Failed={s.failed} Skipped={s.skipped} ({s.duration_secs}s)\n\n"
                + "\n".join(s.details[-30:])
            )
            GLib.idle_add(self.test_label.set_text, txt)

        threading.Thread(target=_work, daemon=True).start()

    def _reload_logs(self) -> None:
        items = self.ctrl.logger.read_persisted_tail(limit=100) or self.ctrl.logger.entries(limit=100)
        self.logs_label.set_text("\n".join(e.format_line() for e in items) or "No logs yet.")

    def _on_close(self, _win: Gtk.Window) -> bool:
        if self.poll_source_id is not None:
            GLib.source_remove(self.poll_source_id)
            self.poll_source_id = None
        return False


def run_gtk4_gui(controller: ApplicationController) -> int:
    app = RiosGtkApp(controller)
    return int(app.run(None))
