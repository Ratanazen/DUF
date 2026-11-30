"""Tests for Phase 9: GUI Syntax/Compilation, 13-Page Structure (PySide6 & GTK4), Non-Root Gate & Controller."""

from __future__ import annotations

import ast
import py_compile
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from rios_dfu.controller import ApplicationController  # noqa: E402
from rios_dfu.gui.app import launch_gui  # noqa: E402
from rios_dfu.usb_service import UsbDetectionService  # noqa: E402

REQUIRED_13_PAGES = [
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


class TestGuiArchitecture(unittest.TestCase):
    def test_all_python_modules_compile_cleanly(self) -> None:
        py_files = sorted((ROOT / "src" / "rios_dfu").rglob("*.py"))
        self.assertGreaterEqual(len(py_files), 15)
        for path in py_files:
            py_compile.compile(str(path), doraise=True)

    def test_pyside6_gui_declares_all_13_pages_themes_and_confirmation_dialog(self) -> None:
        src = (ROOT / "src" / "rios_dfu" / "gui" / "pyside6_window.py").read_text(encoding="utf-8")
        tree = ast.parse(src)

        nav_pages: list[str] = []
        class_names: set[str] = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.ClassDef):
                class_names.add(node.name)
            if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.target.id == "NAV_PAGES":
                if isinstance(node.value, ast.List):
                    nav_pages = [
                        elt.value for elt in node.value.elts if isinstance(elt, ast.Constant) and isinstance(elt.value, str)
                    ]
        self.assertEqual(nav_pages, REQUIRED_13_PAGES)
        self.assertIn("SafeRestoreDialog", class_names)
        self.assertIn("MainWindow", class_names)
        self.assertIn("DARK_QSS", src)
        self.assertIn("LIGHT_QSS", src)

    def test_gtk4_fallback_gui_declares_all_13_pages(self) -> None:
        src = (ROOT / "src" / "rios_dfu" / "gui" / "gtk4_fallback.py").read_text(encoding="utf-8")
        for title in REQUIRED_13_PAGES:
            self.assertIn(f'"{title}"', src, f"Missing page {title!r} in gtk4_fallback.py")

    def test_gui_refuses_root_uid_0(self) -> None:
        import contextlib
        import io

        err_buf = io.StringIO()
        with mock.patch("os.geteuid", return_value=0), contextlib.redirect_stderr(err_buf):
            rc = launch_gui()
            self.assertEqual(rc, 1)
        self.assertIn("[BLOCKED]", err_buf.getvalue())

    def test_controller_isolated_integration(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            ctrl = ApplicationController(
                settings_path=p / "settings.json",
                history_path=p / "history.json",
                log_path=p / "diag.jsonl",
                usb_service=UsbDetectionService(sysfs_root=p / "sysfs", dev_usb_root=p / "dev"),
            )
            host = ctrl.host_summary()
            self.assertEqual(host["target_model"], "Macmini9,1")
            self.assertEqual(host["target_macos_major"], "15")
            snap = ctrl.monitor_snapshot()
            self.assertEqual(snap.apple_devices, [])
            guide = ctrl.dfu_entry_guidance(snap)
            self.assertEqual(guide.live_stage, "WAITING_USB")
            self.assertEqual(len(guide.steps), 6)
            al = ctrl.activation_lock_info()
            self.assertIn("prohibited", al)
            self.assertIn("legitimate_steps", al)


if __name__ == "__main__":
    unittest.main()
