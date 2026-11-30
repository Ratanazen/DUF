"""Section 10: Programmatic Test Center Runner strictly separating Simulated vs Live Hardware Tests."""

from __future__ import annotations

import io
import time
import unittest
from pathlib import Path

from .models import TestRunSummary

SUITE_PATTERNS: dict[str, tuple[str, bool]] = {
    "unit": ("test_unit_*.py", True),
    "integration": ("test_integration_*.py", True),
    "hardware": ("test_hardware_*.py", False),
    "all": ("test_*.py", True),
}


def run_test_suite(suite: str = "all", tests_dir: Path | None = None) -> TestRunSummary:
    """Run unittest suite programmatically and report exact pass/fail/skip counts."""
    tdir = tests_dir or (Path(__file__).resolve().parents[2] / "tests")
    key = suite.lower().strip()
    if key not in SUITE_PATTERNS:
        raise ValueError(f"Unknown test suite {suite!r}; choose from: {', '.join(SUITE_PATTERNS)}")

    # Support both legacy v2 names (`test_usb_detection.py` etc.) under 'unit' and v3 names
    loader = unittest.TestLoader()
    if key == "unit":
        ts = unittest.TestSuite()
        for pat in (
            "test_usb_detection.py",
            "test_dfu_monitor.py",
            "test_firmware_manager.py",
            "test_recovery_and_cli.py",
            "test_gui_architecture.py",
            "test_v3_features.py",
        ):
            if (tdir / pat).is_file():
                ts.addTests(loader.discover(str(tdir), pattern=pat))
        simulated = True
    elif key == "integration":
        ts = loader.discover(str(tdir), pattern="test_integration_*.py")
        simulated = True
    elif key == "hardware":
        ts = loader.discover(str(tdir), pattern="test_hardware_*.py")
        simulated = False
    else:
        ts = loader.discover(str(tdir), pattern="test_*.py")
        simulated = False  # includes both simulated and hardware checks

    stream = io.StringIO()
    runner = unittest.TextTestRunner(stream=stream, verbosity=2)
    t0 = time.monotonic()
    result = runner.run(ts)
    elapsed = round(time.monotonic() - t0, 3)

    failed = len(result.failures) + len(result.errors)
    skipped = len(result.skipped)
    passed = max(0, result.testsRun - failed - skipped)
    lines = [ln for ln in stream.getvalue().splitlines() if ln.strip()]

    return TestRunSummary(
        suite=key,
        simulated=simulated,
        passed=passed,
        failed=failed,
        skipped=skipped,
        duration_secs=elapsed,
        details=lines[-60:],
    )
