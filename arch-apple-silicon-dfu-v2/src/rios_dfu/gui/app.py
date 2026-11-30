"""Unified non-root GUI launcher preferring PySide6 and falling back to native GTK4 (PyGObject)."""

from __future__ import annotations

import os
import sys

from ..controller import ApplicationController


def launch_gui(controller: ApplicationController | None = None) -> int:
    if os.geteuid() == 0:
        print(
            "[BLOCKED] Refusing to run GUI as root (UID 0). Launch as a standard desktop user "
            "and use least-privilege udev rules (70-rios-dfu-apple-usb.rules) for USB access.",
            file=sys.stderr,
        )
        return 1

    ctrl = controller or ApplicationController()

    # 1. Prefer PySide6 when available
    try:
        import PySide6  # noqa: F401
    except ImportError:
        PySide6 = None

    if PySide6 is not None:
        from .pyside6_window import run_pyside6_gui

        return run_pyside6_gui(ctrl)

    # 2. Native GTK4 + Libadwaita (PyGObject) fallback when PySide6 is not yet installed
    try:
        from .gtk4_fallback import run_gtk4_gui

        ctrl.logger.warn(
            "gui",
            "PySide6 not installed (install via: sudo pacman -S pyside6); launching native GTK4 fallback GUI.",
        )
        return run_gtk4_gui(ctrl)
    except Exception as exc:
        print(
            f"[FAIL] Could not launch GUI (PySide6 missing; GTK4 fallback failed: {exc}).\n"
            "Install PySide6 on Arch Linux: sudo pacman -S pyside6",
            file=sys.stderr,
        )
        return 1
