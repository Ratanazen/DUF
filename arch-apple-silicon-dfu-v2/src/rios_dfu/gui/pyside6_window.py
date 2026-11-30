"""Phase 9: Full 13-Page Apple Configurator-Inspired PySide6 Desktop UI (rios-dfu v3.0).

Pages:
  1. Dashboard
  2. USB Device Manager
  3. DFU Entry Assistant
  4. DFU Monitor
  5. Device Inspector
  6. IPSW Version Manager
  7. Firmware Verification
  8. DFU Revive
  9. DFU Restore
 10. Diagnostics
 11. Test Center
 12. Logs
 13. Settings
"""

from __future__ import annotations

import sys
import threading
from pathlib import Path
from typing import Optional

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtWidgets import (
    QApplication,
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QMainWindow,
    QMessageBox,
    QPlainTextEdit,
    QProgressBar,
    QPushButton,
    QSpinBox,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import __app_name__, __target_os__, __version__
from ..activation_lock import ACTIVATION_LOCK_INFO, OFFICIAL_APPLE_DFU_URL
from ..controller import ApplicationController
from ..firmware_manager import signing_status_label
from ..models import AppSettings, FirmwareEntry, RestoreConfirmationRecord

NAV_PAGES: list[str] = [
    "Dashboard",
    "USB Device Manager",
    "DFU Entry Assistant",
    "DFU Monitor",
    "Device Inspector",
    "IPSW Version Manager",
    "Firmware Verification",
    "DFU Revive",
    "DFU Restore",
    "Diagnostics",
    "Test Center",
    "Logs",
    "Settings",
]

DARK_QSS = """
QMainWindow, QWidget { background-color: #16181d; color: #e8ecf2; font-size: 13px; }
QListWidget#Sidebar { background-color: #1e222b; border: none; padding: 8px; }
QListWidget#Sidebar::item { padding: 9px 12px; border-radius: 8px; margin-bottom: 3px; }
QListWidget#Sidebar::item:selected { background-color: #0a84ff; color: #ffffff; font-weight: 600; }
QGroupBox { border: 1px solid #2e3442; border-radius: 10px; margin-top: 10px; padding: 12px; font-weight: 600; }
QPushButton { background-color: #2a3040; border: 1px solid #3c4458; border-radius: 7px; padding: 7px 14px; }
QPushButton:hover { background-color: #363e52; }
QPushButton#PrimaryBtn { background-color: #0a84ff; color: #ffffff; border: none; font-weight: 600; }
QPushButton#DangerBtn { background-color: #c9372c; color: #ffffff; border: none; font-weight: 600; }
QLineEdit, QComboBox, QSpinBox, QPlainTextEdit, QTableWidget { background-color: #111318; border: 1px solid #303746; border-radius: 6px; padding: 5px; }
"""

LIGHT_QSS = """
QMainWindow, QWidget { background-color: #f5f6f8; color: #1b1f27; font-size: 13px; }
QListWidget#Sidebar { background-color: #e9ecf1; border: none; padding: 8px; }
QListWidget#Sidebar::item { padding: 9px 12px; border-radius: 8px; margin-bottom: 3px; }
QListWidget#Sidebar::item:selected { background-color: #007aff; color: #ffffff; font-weight: 600; }
QGroupBox { border: 1px solid #cfd6e1; border-radius: 10px; margin-top: 10px; padding: 12px; font-weight: 600; background-color: #ffffff; }
QPushButton { background-color: #ffffff; border: 1px solid #c3cbd8; border-radius: 7px; padding: 7px 14px; }
QPushButton:hover { background-color: #edf1f7; }
QPushButton#PrimaryBtn { background-color: #007aff; color: #ffffff; border: none; font-weight: 600; }
QPushButton#DangerBtn { background-color: #d93025; color: #ffffff; border: none; font-weight: 600; }
QLineEdit, QComboBox, QSpinBox, QPlainTextEdit, QTableWidget { background-color: #ffffff; border: 1px solid #c8d0dc; border-radius: 6px; padding: 5px; }
"""


class AsyncSignals(QObject):
    catalog_loaded = Signal(list)
    catalog_failed = Signal(str)
    download_progress = Signal(int, int)
    download_done = Signal(str)
    download_failed = Signal(str)
    verify_done = Signal(object)
    tests_done = Signal(object)
    log_line = Signal(str)


class SafeRestoreDialog(QDialog):
    """Explicit 7-step Safe Restore Confirmation Dialog (never auto-executes)."""

    def __init__(self, target_summary: str, ipsw_path: str, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self.setWindowTitle("Safe Restore Confirmation — DESTRUCTIVE OPERATION")
        self.resize(540, 360)
        layout = QVBoxLayout(self)

        warn = QLabel(
            f"Target Device: {target_summary}\n"
            f"IPSW Image   : {ipsw_path}\n\n"
            "WARNING:\n"
            "• DFU Restore PERMANENTLY ERASES ALL USER DATA on the internal SSD.\n"
            "• Always attempt non-destructive 'DFU Revive' first.\n"
            "• DFU Restore does NOT bypass or remove Find My Activation Lock (https://al-support.apple.com/).\n"
            "• Automatic destructive execution on Linux is disabled; official workflow uses Finder on macOS 14+."
        )
        warn.setWordWrap(True)
        layout.addWidget(warn)

        self.chk_erase = QCheckBox("I understand DFU Restore permanently erases all data on this Mac.")
        self.chk_lock = QCheckBox("I understand DFU Restore does NOT bypass or remove Activation Lock.")
        self.phrase_edit = QLineEdit()
        self.phrase_edit.setPlaceholderText("Type exact phrase: ERASE MACMINI9,1")

        layout.addWidget(self.chk_erase)
        layout.addWidget(self.chk_lock)
        layout.addWidget(self.phrase_edit)

        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

    def build_record(self, target_summary: str, ipsw_path: str) -> RestoreConfirmationRecord:
        return RestoreConfirmationRecord(
            target_device_summary=target_summary,
            ipsw_path=ipsw_path,
            ipsw_sha256=None,
            acknowledged_data_loss=self.chk_erase.isChecked(),
            acknowledged_activation_lock=self.chk_lock.isChecked(),
            typed_confirmation=self.phrase_edit.text(),
        )


class MainWindow(QMainWindow):
    def __init__(self, controller: ApplicationController) -> None:
        super().__init__()
        self.ctrl = controller
        self.signals = AsyncSignals()
        self.cached_firmware: list[FirmwareEntry] = []
        self.selected_ipsw_path: Optional[Path] = None
        self.download_cancel: Optional[threading.Event] = None

        self.setWindowTitle(f"{__app_name__} (rios-dfu v{__version__})")
        self.resize(1220, 780)

        root = QWidget()
        root_layout = QHBoxLayout(root)
        root_layout.setContentsMargins(0, 0, 0, 0)
        root_layout.setSpacing(0)

        self.sidebar = QListWidget()
        self.sidebar.setObjectName("Sidebar")
        self.sidebar.setFixedWidth(225)
        for name in NAV_PAGES:
            self.sidebar.addItem(name)

        self.stack = QStackedWidget()
        self.stack.addWidget(self._build_dashboard_page())
        self.stack.addWidget(self._build_usb_manager_page())
        self.stack.addWidget(self._build_dfu_assistant_page())
        self.stack.addWidget(self._build_dfu_monitor_page())
        self.stack.addWidget(self._build_device_inspector_page())
        self.stack.addWidget(self._build_ipsw_manager_page())
        self.stack.addWidget(self._build_fw_verify_page())
        self.stack.addWidget(self._build_revive_page())
        self.stack.addWidget(self._build_restore_page())
        self.stack.addWidget(self._build_diagnostics_page())
        self.stack.addWidget(self._build_test_center_page())
        self.stack.addWidget(self._build_logs_page())
        self.stack.addWidget(self._build_settings_page())

        self.sidebar.currentRowChanged.connect(self.stack.setCurrentIndex)
        self.sidebar.setCurrentRow(0)

        root_layout.addWidget(self.sidebar)
        root_layout.addWidget(self.stack, 1)
        self.setCentralWidget(root)

        self.poll_timer = QTimer(self)
        self.poll_timer.timeout.connect(self.refresh_live_state)

        self.signals.catalog_loaded.connect(self._on_catalog_loaded)
        self.signals.catalog_failed.connect(lambda e: self.fw_status.setText(f"[FAIL] {e}"))
        self.signals.download_progress.connect(self._on_download_progress)
        self.signals.download_done.connect(self._on_download_done)
        self.signals.download_failed.connect(self._on_download_failed)
        self.signals.verify_done.connect(self._on_verify_done)
        self.signals.tests_done.connect(self._on_tests_done)
        self.signals.log_line.connect(self._append_log_line)

        self.ctrl.logger.subscribe(lambda entry: self.signals.log_line.emit(entry.format_line()))

        self._apply_theme(self.ctrl.settings.theme)
        self.refresh_live_state()

    def _apply_theme(self, theme: str) -> None:
        app = QApplication.instance()
        if app:
            app.setStyleSheet(LIGHT_QSS if theme == "light" else DARK_QSS)

    # ---- Page 1: Dashboard ----
    def _build_dashboard_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel(f"Dashboard — {self.ctrl.settings.target_model} ({__target_os__})")
        hdr.setStyleSheet("font-size: 19px; font-weight: 700;")
        btn_refresh = QPushButton("Refresh All")
        btn_refresh.setObjectName("PrimaryBtn")
        btn_refresh.clicked.connect(self.refresh_live_state)
        top.addWidget(hdr, 1)
        top.addWidget(btn_refresh)
        layout.addLayout(top)

        self.dash_banner = QLabel("Scanning USB & DFU status...")
        self.dash_banner.setWordWrap(True)
        self.dash_banner.setStyleSheet("padding: 12px; border-radius: 10px; background: #263248; font-weight: 600;")
        layout.addWidget(self.dash_banner)

        states_box = QGroupBox("Live 4-State Diagnostic Separation")
        sf = QFormLayout(states_box)
        self.lbl_st_usb = QLabel("—")
        self.lbl_st_acc = QLabel("—")
        self.lbl_st_dfu = QLabel("—")
        self.lbl_st_rst = QLabel("—")
        for lbl in (self.lbl_st_usb, self.lbl_st_acc, self.lbl_st_dfu, self.lbl_st_rst):
            lbl.setWordWrap(True)
        sf.addRow("1. USB Detected:", self.lbl_st_usb)
        sf.addRow("2. USB Accessible:", self.lbl_st_acc)
        sf.addRow("3. DFU Verified:", self.lbl_st_dfu)
        sf.addRow("4. Restore Linux:", self.lbl_st_rst)
        layout.addWidget(states_box)

        hist_box = QGroupBox("Host Summary & Operation History")
        hl = QVBoxLayout(hist_box)
        self.dash_host_lbl = QLabel("—")
        self.dash_host_lbl.setWordWrap(True)
        self.history_view = QPlainTextEdit()
        self.history_view.setReadOnly(True)
        hl.addWidget(self.dash_host_lbl)
        hl.addWidget(self.history_view)
        layout.addWidget(hist_box, 1)
        return page

    # ---- Page 2: USB Device Manager ----
    def _build_usb_manager_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("USB Device Manager — Native Enumeration & Interfaces")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        self.chk_show_all_usb = QCheckBox("Show all Linux USB devices")
        self.chk_show_all_usb.toggled.connect(self.refresh_live_state)
        btn_scan = QPushButton("Scan USB")
        btn_scan.setObjectName("PrimaryBtn")
        btn_scan.clicked.connect(self.refresh_live_state)
        top.addWidget(hdr, 1)
        top.addWidget(self.chk_show_all_usb)
        top.addWidget(btn_scan)
        layout.addLayout(top)

        self.usb_table = QTableWidget(0, 7)
        self.usb_table.setHorizontalHeaderLabels(
            ["Bus:Dev", "VID:PID", "Device", "Mode", "Interfaces", "USB Permission", "Source"]
        )
        self.usb_table.horizontalHeader().setStretchLastSection(True)
        layout.addWidget(self.usb_table, 1)
        return page

    # ---- Page 3: DFU Entry Assistant ----
    def _build_dfu_assistant_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("DFU Entry Assistant — Mac mini (M1, 2020 — Macmini9,1)")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        btn_check = QPushButton("Check Live USB State")
        btn_check.setObjectName("PrimaryBtn")
        btn_check.clicked.connect(self.refresh_live_state)
        top.addWidget(hdr, 1)
        top.addWidget(btn_check)
        layout.addLayout(top)

        self.assist_live_lbl = QLabel("Waiting for USB scan...")
        self.assist_live_lbl.setWordWrap(True)
        self.assist_live_lbl.setStyleSheet("padding: 10px; border-radius: 8px; background: #263248; font-weight: 600;")
        layout.addWidget(self.assist_live_lbl)

        self.assist_steps_view = QPlainTextEdit()
        self.assist_steps_view.setReadOnly(True)
        layout.addWidget(self.assist_steps_view, 1)
        return page

    # ---- Page 4: DFU Monitor ----
    def _build_dfu_monitor_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("DFU Monitor — Real-Time Connection & Transition Feed")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        self.btn_poll_toggle = QPushButton("Start Live Monitor")
        self.btn_poll_toggle.setObjectName("PrimaryBtn")
        self.btn_poll_toggle.clicked.connect(self._toggle_polling)
        btn_probe = QPushButton("Force irecovery -q")
        btn_probe.clicked.connect(lambda: self.refresh_live_state(force_irec=True))
        top.addWidget(hdr, 1)
        top.addWidget(self.btn_poll_toggle)
        top.addWidget(btn_probe)
        layout.addLayout(top)

        self.dfu_summary_lbl = QLabel("Not monitoring.")
        self.dfu_summary_lbl.setWordWrap(True)
        layout.addWidget(self.dfu_summary_lbl)

        self.event_feed = QPlainTextEdit()
        self.event_feed.setReadOnly(True)
        layout.addWidget(self.event_feed, 1)
        return page

    # ---- Page 5: Device Inspector ----
    def _build_device_inspector_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("Device Inspector — Verified Hardware Identity & Activation Lock Status")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        btn_ins = QPushButton("Inspect Device")
        btn_ins.setObjectName("PrimaryBtn")
        btn_ins.clicked.connect(self.refresh_live_state)
        top.addWidget(hdr, 1)
        top.addWidget(btn_ins)
        layout.addLayout(top)

        self.inspector_view = QPlainTextEdit()
        self.inspector_view.setReadOnly(True)
        layout.addWidget(self.inspector_view, 1)
        return page

    # ---- Page 6: IPSW Version Manager ----
    def _build_ipsw_manager_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("IPSW Version Manager — Official Apple CDN Catalog")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        self.fw_major_combo = QComboBox()
        self.fw_major_combo.addItems(["15 (Sequoia)", "27", "26", "all"])
        btn_fetch = QPushButton("Fetch Catalog")
        btn_fetch.setObjectName("PrimaryBtn")
        btn_fetch.clicked.connect(self._fetch_catalog_async)
        btn_dl = QPushButton("Download Selected")
        btn_dl.clicked.connect(self._download_selected_ipsw)
        btn_cancel = QPushButton("Cancel")
        btn_cancel.clicked.connect(self._cancel_download)
        top.addWidget(hdr, 1)
        top.addWidget(QLabel("macOS:"))
        top.addWidget(self.fw_major_combo)
        top.addWidget(btn_fetch)
        top.addWidget(btn_dl)
        top.addWidget(btn_cancel)
        layout.addLayout(top)

        self.fw_status = QLabel("Click 'Fetch Catalog' to inspect official Macmini9,1 IPSW releases.")
        self.fw_status.setWordWrap(True)
        self.fw_progress = QProgressBar()
        self.fw_progress.setRange(0, 100)
        self.fw_progress.setValue(0)

        self.fw_table = QTableWidget(0, 6)
        self.fw_table.setHorizontalHeaderLabels(
            ["macOS", "Build", "Size (GiB)", "Signing Status", "Apple CDN", "Release Date"]
        )
        self.fw_table.horizontalHeader().setStretchLastSection(True)

        layout.addWidget(self.fw_status)
        layout.addWidget(self.fw_progress)
        layout.addWidget(self.fw_table, 1)
        return page

    # ---- Page 7: Firmware Verification ----
    def _build_fw_verify_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("Firmware Verification — ZIP, BuildManifest.plist & SHA-256")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        btn_pick = QPushButton("Select Local .ipsw")
        btn_pick.setObjectName("PrimaryBtn")
        btn_pick.clicked.connect(self._pick_and_verify_ipsw)
        top.addWidget(hdr, 1)
        top.addWidget(btn_pick)
        layout.addLayout(top)

        self.verify_sha_input = QLineEdit()
        self.verify_sha_input.setPlaceholderText("Optional expected SHA-256 hex digest...")
        layout.addWidget(self.verify_sha_input)

        self.verify_output = QPlainTextEdit()
        self.verify_output.setReadOnly(True)
        layout.addWidget(self.verify_output, 1)
        return page

    # ---- Page 8: DFU Revive ----
    def _build_revive_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        hdr = QLabel("DFU Revive (Non-Destructive — Preserves User Data)")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        layout.addWidget(hdr)

        btn = QPushButton("Run Non-Destructive Revive Preflight (--check)")
        btn.setObjectName("PrimaryBtn")
        btn.clicked.connect(self._run_revive_check)
        layout.addWidget(btn)

        self.revive_output = QPlainTextEdit()
        self.revive_output.setReadOnly(True)
        layout.addWidget(self.revive_output, 1)
        return page

    # ---- Page 9: DFU Restore ----
    def _build_restore_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        hdr = QLabel("DFU Restore — Destructive Operation (7-Step Safe Confirmation Gate)")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700; color: #ff6b6b;")
        layout.addWidget(hdr)

        row = QHBoxLayout()
        btn_check = QPushButton("Run Restore Preflight (--check)")
        btn_check.setObjectName("PrimaryBtn")
        btn_check.clicked.connect(self._run_restore_check)
        btn_gate = QPushButton("Open 7-Step Confirmation Gate")
        btn_gate.setObjectName("DangerBtn")
        btn_gate.clicked.connect(self._open_restore_gate)
        row.addWidget(btn_check)
        row.addWidget(btn_gate)
        layout.addLayout(row)

        self.restore_output = QPlainTextEdit()
        self.restore_output.setReadOnly(True)
        layout.addWidget(self.restore_output, 1)
        return page

    # ---- Page 10: Diagnostics ----
    def _build_diagnostics_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("Diagnostics & Automatic Repair Assistant (10-Point Audit)")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        btn_diag = QPushButton("Run 10-Point Diagnostics")
        btn_diag.setObjectName("PrimaryBtn")
        btn_diag.clicked.connect(self._run_diagnostics)
        top.addWidget(hdr, 1)
        top.addWidget(btn_diag)
        layout.addLayout(top)

        self.diag_output = QPlainTextEdit()
        self.diag_output.setReadOnly(True)
        layout.addWidget(self.diag_output, 1)
        return page

    # ---- Page 11: Test Center ----
    def _build_test_center_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("Test Center — Unit, Integration & Hardware Compatibility")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        self.test_suite_combo = QComboBox()
        self.test_suite_combo.addItems(["all", "unit", "integration", "hardware"])
        btn_run = QPushButton("Run Selected Suite")
        btn_run.setObjectName("PrimaryBtn")
        btn_run.clicked.connect(self._run_tests_async)
        top.addWidget(hdr, 1)
        top.addWidget(self.test_suite_combo)
        top.addWidget(btn_run)
        layout.addLayout(top)

        self.test_output = QPlainTextEdit()
        self.test_output.setReadOnly(True)
        layout.addWidget(self.test_output, 1)
        return page

    # ---- Page 12: Logs ----
    def _build_logs_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        top = QHBoxLayout()
        hdr = QLabel("Diagnostic Logs (0600 Private, Secret-Redacted)")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        btn_reload = QPushButton("Reload Logs")
        btn_reload.clicked.connect(self._reload_logs)
        top.addWidget(hdr, 1)
        top.addWidget(btn_reload)
        layout.addLayout(top)

        self.logs_view = QPlainTextEdit()
        self.logs_view.setReadOnly(True)
        layout.addWidget(self.logs_view, 1)
        self._reload_logs()
        return page

    # ---- Page 13: Settings ----
    def _build_settings_page(self) -> QWidget:
        page = QWidget()
        layout = QVBoxLayout(page)
        hdr = QLabel("Settings & Policy")
        hdr.setStyleSheet("font-size: 18px; font-weight: 700;")
        layout.addWidget(hdr)

        form = QFormLayout()
        self.theme_combo = QComboBox()
        self.theme_combo.addItems(["dark", "light"])
        self.theme_combo.setCurrentText(self.ctrl.settings.theme)

        self.model_edit = QLineEdit(self.ctrl.settings.target_model)
        self.major_edit = QLineEdit(self.ctrl.settings.target_macos_major)
        self.dl_dir_edit = QLineEdit(self.ctrl.settings.download_dir)
        self.poll_spin = QSpinBox()
        self.poll_spin.setRange(1000, 15000)
        self.poll_spin.setSingleStep(500)
        self.poll_spin.setValue(self.ctrl.settings.poll_interval_ms)

        form.addRow("Theme:", self.theme_combo)
        form.addRow("Target Model:", self.model_edit)
        form.addRow("Default macOS Major:", self.major_edit)
        form.addRow("IPSW Download Dir:", self.dl_dir_edit)
        form.addRow("Monitor Poll (ms):", self.poll_spin)
        layout.addLayout(form)

        btn_save = QPushButton("Save Settings")
        btn_save.setObjectName("PrimaryBtn")
        btn_save.clicked.connect(self._save_settings)
        layout.addWidget(btn_save)

        about_box = QPlainTextEdit()
        about_box.setReadOnly(True)
        about_box.setPlainText(
            f"{__app_name__} v{__version__}\n"
            f"Target: {self.ctrl.settings.target_model} ({__target_os__})\n"
            f"Official Apple Guide: {OFFICIAL_APPLE_DFU_URL}\n\n"
            f"{ACTIVATION_LOCK_INFO['summary']}\n"
        )
        layout.addWidget(about_box, 1)
        return page

    # ---- Actions ----
    def refresh_live_state(self, force_irec: bool = False) -> None:
        host = self.ctrl.host_summary()
        snap = self.ctrl.monitor_snapshot(force_irecovery=force_irec)
        guide = self.ctrl.dfu_entry_guidance(snap)
        devs = self.ctrl.detect_usb(apple_only=not self.chk_show_all_usb.isChecked())

        self.dash_banner.setText(f"{guide.live_stage}: {guide.headline}")
        self.lbl_st_usb.setText(f"[{snap.usb_detected.value}] {snap.usb_detected_detail}")
        self.lbl_st_acc.setText(f"[{snap.usb_accessible.value}] {snap.usb_accessible_detail}")
        self.lbl_st_dfu.setText(f"[{snap.dfu_verified.value}] {snap.dfu_verified_detail}")
        self.lbl_st_rst.setText(f"[{snap.restore_supported.value}] {snap.restore_supported_detail}")
        self.dash_host_lbl.setText(
            f"OS: {host['os']} | Kernel {host['kernel']} | Python {host['python']} | "
            f"Free Storage: {host['disk_free_gib']} / {host['disk_total_gib']} GiB ({host['download_dir']})"
        )
        hist = self.ctrl.get_history()[-15:]
        self.history_view.setPlainText(
            "\n".join(f"[{h.timestamp}] {h.operation} ({h.target}) -> {h.status}: {h.detail}" for h in hist)
            or "No operations logged yet."
        )

        # USB Device Manager table
        self.usb_table.setRowCount(len(devs))
        for r, d in enumerate(devs):
            ifaces = ", ".join(i.triple for i in d.interfaces) or "-"
            vals = [f"{d.bus}:{d.device_num}", d.vid_pid, d.display_name, d.mode.value, ifaces, d.permission.message, d.source]
            for c, val in enumerate(vals):
                self.usb_table.setItem(r, c, QTableWidgetItem(val))

        # DFU Entry Assistant
        self.assist_live_lbl.setText(f"[{guide.live_stage}] {guide.headline}\nNext: {guide.next_action}")
        step_lines = [guide.software_cannot_force_dfu_notice, ""]
        for s in guide.steps:
            step_lines.append(f"Step {s.number}: {s.title} ({s.timing_hint})")
            step_lines.append(f"   {s.instruction}")
            if s.critical_warning:
                step_lines.append(f"   WARNING: {s.critical_warning}")
        if guide.troubleshooting:
            step_lines.append("\nTroubleshooting:")
            step_lines.extend(f"  - {t}" for t in guide.troubleshooting)
        self.assist_steps_view.setPlainText("\n".join(step_lines))

        # DFU Monitor
        self.dfu_summary_lbl.setText(
            f"Checked: {snap.checked_at} | DFU Verified: [{snap.dfu_verified.value}] {snap.dfu_verified_detail}"
        )
        self.event_feed.setPlainText(
            "\n".join(f"[{e.timestamp}] ({e.event_type}) {e.summary}" for e in self.ctrl.events[-40:])
            or "No USB connect/disconnect/mode transitions recorded in this session yet."
        )

        # Device Inspector + Activation Lock Status
        ident = snap.primary_identity
        al = self.ctrl.check_activation_lock_logs()
        ins_lines = ["=== Hardware Identity (Never Fabricated) ==="]
        if ident and ident.connected:
            ins_lines.extend(
                [
                    f"Device Name     : {ident.device_name or 'Unavailable'}",
                    f"Product Type    : {ident.product_type or 'Unverified over raw USB'}",
                    f"CPID            : {ident.cpid or 'Unavailable (requires DFU/Recovery irecovery -q)'}",
                    f"ECID (masked)   : {ident.ecid_masked or 'Unavailable'}",
                    f"BDID            : {ident.bdid or 'Unavailable'}",
                    f"Board Config    : {ident.board_config or 'Unavailable'}",
                    f"DFU State       : {ident.dfu_state.value}",
                    f"Permission      : {ident.permission.message}",
                ]
            )
        else:
            ins_lines.append("No Apple USB device connected.")
        ins_lines.extend(
            [
                "",
                "=== Activation Lock Status & Policy ===",
                f"Activation Errors in Logs: {al.detected_in_logs}",
                al.explanation,
                "Legitimate Ownership Recovery:",
                *[f"  * {s}" for s in al.official_steps],
            ]
        )
        self.inspector_view.setPlainText("\n".join(ins_lines))

    def _toggle_polling(self) -> None:
        if self.poll_timer.isActive():
            self.poll_timer.stop()
            self.btn_poll_toggle.setText("Start Live Monitor")
        else:
            self.poll_timer.start(self.ctrl.settings.poll_interval_ms)
            self.btn_poll_toggle.setText("Stop Live Monitor")

    def _fetch_catalog_async(self) -> None:
        major_raw = self.fw_major_combo.currentText().split(" ", 1)[0]
        self.fw_status.setText(f"Fetching official IPSW catalog (major={major_raw})...")

        def _work() -> None:
            try:
                entries = self.ctrl.fetch_firmware_catalog(major_version=major_raw)
                self.signals.catalog_loaded.emit(entries)
            except Exception as exc:
                self.signals.catalog_failed.emit(str(exc))

        threading.Thread(target=_work, daemon=True).start()

    def _on_catalog_loaded(self, entries: list[FirmwareEntry]) -> None:
        self.cached_firmware = entries
        self.fw_table.setRowCount(len(entries))
        for r, e in enumerate(entries):
            vals = [e.version, e.build_id, f"{e.size_gib:.2f}", signing_status_label(e), str(e.is_apple_cdn), e.release_date]
            for c, val in enumerate(vals):
                self.fw_table.setItem(r, c, QTableWidgetItem(val))
        self.fw_status.setText(f"Loaded {len(entries)} official Apple CDN firmware entries for {self.ctrl.settings.target_model}.")

    def _download_selected_ipsw(self) -> None:
        row = self.fw_table.currentRow()
        if row < 0 or row >= len(self.cached_firmware):
            QMessageBox.information(self, "Select Firmware", "Select a firmware row first.")
            return
        entry = self.cached_firmware[row]
        self.download_cancel = threading.Event()
        self.fw_progress.setValue(0)
        self.fw_status.setText(f"Starting resumable download: {entry.filename}...")

        def _work() -> None:
            try:
                path = self.ctrl.firmware_manager.download_ipsw(
                    entry,
                    Path(self.ctrl.settings.download_dir),
                    progress_cb=lambda done, tot: self.signals.download_progress.emit(done, tot),
                    cancel_event=self.download_cancel,
                )
                self.signals.download_done.emit(str(path))
            except Exception as exc:
                self.signals.download_failed.emit(str(exc))

        threading.Thread(target=_work, daemon=True).start()

    def _cancel_download(self) -> None:
        if self.download_cancel:
            self.download_cancel.set()

    def _on_download_progress(self, done: int, total: int) -> None:
        if total > 0:
            pct = int((done * 100) / total)
            self.fw_progress.setValue(pct)
            self.fw_status.setText(f"Downloaded {done / (1024**2):.1f} / {total / (1024**2):.1f} MiB ({pct}%)")

    def _on_download_done(self, path_str: str) -> None:
        self.selected_ipsw_path = Path(path_str)
        self.fw_progress.setValue(100)
        self.fw_status.setText(f"[PASS] Downloaded & verified: {path_str}")

    def _on_download_failed(self, err: str) -> None:
        self.fw_status.setText(f"[FAIL] {err}")

    def _pick_and_verify_ipsw(self) -> None:
        path_str, _ = QFileDialog.getOpenFileName(
            self, "Select Apple Silicon IPSW", self.ctrl.settings.download_dir, "IPSW Files (*.ipsw);;All Files (*)"
        )
        if not path_str:
            return
        self.selected_ipsw_path = Path(path_str)
        expected = self.verify_sha_input.text().strip() or None
        self.verify_output.setPlainText(f"Verifying {path_str} (real ZIP + BuildManifest + SHA-256)...")

        def _work() -> None:
            rep = self.ctrl.verify_firmware(Path(path_str), expected_sha256=expected, compute_hash=True)
            self.signals.verify_done.emit(rep)

        threading.Thread(target=_work, daemon=True).start()

    def _on_verify_done(self, rep: object) -> None:
        lines = [
            f"Result          : {'PASS' if rep.valid else 'FAIL'}",  # type: ignore[attr-defined]
            f"Path            : {rep.path}",  # type: ignore[attr-defined]
            f"Size / Allocated: {rep.size_bytes / (1024**3):.2f} GiB / {rep.actual_allocated_bytes / (1024**3):.2f} GiB",  # type: ignore[attr-defined]
            f"macOS / Build   : {rep.product_version or 'Unknown'} / {rep.build_version or 'Unknown'}",  # type: ignore[attr-defined]
            f"Target Match    : {rep.compatible_with_target} ({rep.target_model})",  # type: ignore[attr-defined]
            f"SHA-256         : {rep.sha256 or 'N/A'} (matched={rep.sha256_matched})",  # type: ignore[attr-defined]
        ]
        for err in rep.errors:  # type: ignore[attr-defined]
            lines.append(f"[ERROR] {err}")
        for warn in rep.warnings:  # type: ignore[attr-defined]
            lines.append(f"[WARN]  {warn}")
        self.verify_output.setPlainText("\n".join(lines))

    def _run_revive_check(self) -> None:
        assessment, _ = self.ctrl.check_revive(self.selected_ipsw_path)
        lines = [
            f"DFU Revive Preflight ({assessment.target_model}) — Support: {assessment.support_level.value}",
            f"Erases User Data: {assessment.erases_user_data} (Never substitutes Restore)",
            f"Activation Lock Remains: {assessment.activation_lock_remains}",
            f"Ready: {assessment.can_proceed_safely}",
            "",
            "Blockers:",
            *([f"  - {b}" for b in assessment.blockers] or ["  (none)"]),
            "",
            "Recommended Workflows:",
            *[f"  * {r}" for r in assessment.recommended_workflow],
        ]
        if assessment.cli_preview:
            lines.extend(["", f"Manual Experimental Preview: {assessment.cli_preview}"])
        self.revive_output.setPlainText("\n".join(lines))

    def _run_restore_check(self) -> None:
        assessment, _ = self.ctrl.check_restore(self.selected_ipsw_path)
        lines = [
            f"DFU Restore Preflight ({assessment.target_model}) — Support: {assessment.support_level.value}",
            f"DESTRUCTIVE (Erases All Data): {assessment.erases_user_data}",
            f"Activation Lock Remains: {assessment.activation_lock_remains}",
            f"Auto-Execution: DISABLED",
            "",
            "Blockers:",
            *([f"  - {b}" for b in assessment.blockers] or ["  (none)"]),
            "",
            "Warnings:",
            *[f"  ! {w}" for w in assessment.warnings],
        ]
        self.restore_output.setPlainText("\n".join(lines))

    def _open_restore_gate(self) -> None:
        assessment, _ = self.ctrl.check_restore(self.selected_ipsw_path)
        dlg = SafeRestoreDialog(assessment.target_model, str(self.selected_ipsw_path or "(none selected)"), self)
        if dlg.exec() == QDialog.DialogCode.Accepted:
            rec = dlg.build_record(assessment.target_model, str(self.selected_ipsw_path or ""))
            ok, msg = self.ctrl.recovery_backend.validate_restore_confirmation(assessment, rec)
            QMessageBox.information(self, "7-Step Safety Gate Result", f"{'PASS' if ok else 'BLOCKED'}\n\n{msg}")

    def _run_diagnostics(self) -> None:
        findings = self.ctrl.run_diagnostics(ipsw_path=self.selected_ipsw_path, check_network=False)
        lines = ["=== 10-Point Diagnostic & Safe Repair Report ==="]
        for f in findings:
            lines.append(f"[{f.severity.value}] {f.code}: {f.title}")
            lines.append(f"   Problem : {f.problem}")
            lines.append(f"   Proposal: {f.proposed_fix}")
            if f.affected_files:
                lines.append(f"   Files   : {', '.join(f.affected_files)}")
        self.diag_output.setPlainText("\n".join(lines))

    def _run_tests_async(self) -> None:
        suite = self.test_suite_combo.currentText()
        self.test_output.setPlainText(f"Running '{suite}' test suite...")

        def _work() -> None:
            summary = self.ctrl.run_tests(suite=suite)
            self.signals.tests_done.emit(summary)

        threading.Thread(target=_work, daemon=True).start()

    def _on_tests_done(self, summary: object) -> None:
        lines = [
            f"Suite: {summary.suite} | Simulated-Only: {summary.simulated}",  # type: ignore[attr-defined]
            f"Passed: {summary.passed} | Failed: {summary.failed} | Skipped: {summary.skipped} | {summary.duration_secs}s",  # type: ignore[attr-defined]
            "",
            *summary.details,  # type: ignore[attr-defined]
        ]
        self.test_output.setPlainText("\n".join(lines))

    def _reload_logs(self) -> None:
        items = self.ctrl.logger.read_persisted_tail(limit=120) or self.ctrl.logger.entries(limit=120)
        self.logs_view.setPlainText("\n".join(e.format_line() for e in items))

    def _append_log_line(self, line: str) -> None:
        self.logs_view.appendPlainText(line)

    def _save_settings(self) -> None:
        updated = AppSettings(
            theme=self.theme_combo.currentText(),
            target_model=self.model_edit.text().strip() or "Macmini9,1",
            target_macos_major=self.major_edit.text().strip() or "15",
            download_dir=self.dl_dir_edit.text().strip() or self.ctrl.settings.download_dir,
            poll_interval_ms=self.poll_spin.value(),
            command_timeout_secs=self.ctrl.settings.command_timeout_secs,
            network_timeout_secs=self.ctrl.settings.network_timeout_secs,
        )
        self.ctrl.save_user_settings(updated)
        self._apply_theme(updated.theme)
        QMessageBox.information(self, "Settings Saved", "Configuration saved cleanly.")


def run_pyside6_gui(controller: ApplicationController) -> int:
    app = QApplication.instance() or QApplication(sys.argv)
    win = MainWindow(controller)
    win.show()
    return int(app.exec())
