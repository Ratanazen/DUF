"""Structured logging, status labels, error definitions, and secret redaction."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime, timezone
import logging
from pathlib import Path
import re
from typing import Literal

from . import TOOLKIT_ROOT

FeatureStatus = Literal["VERIFIED", "EXPERIMENTAL", "UNSUPPORTED", "BLOCKED"]

# Patterns for redacting sensitive values from logs and reports
_REDACTION_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"(?i)(authorization\s*[:=]\s*bearer\s+)[A-Za-z0-9._\-+/=]+"), r"\1[REDACTED]"),
    (re.compile(r"(?i)(api[_-]?key|token|secret|password|passwd)\s*([:=])\s*['\"]?[^\s'\",;]+['\"]?"), r"\1\2[REDACTED]"),
    (re.compile(r"\b(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b"), "[REDACTED_GITHUB_TOKEN]"),
    (re.compile(r"\bsk-[A-Za-z0-9]{16,}\b"), "[REDACTED_API_KEY]"),
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----"), "[REDACTED_PRIVATE_KEY]"),
    (re.compile(r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b"), "[REDACTED_EMAIL]"),
]


def redact_secrets(text: str) -> str:
    """Redact credentials, private tokens, private keys, and email addresses."""
    sanitized = text
    for pattern, replacement in _REDACTION_PATTERNS:
        sanitized = pattern.sub(replacement, sanitized)
    return sanitized


@dataclass(frozen=True)
class ToolkitError:
    code: str
    cause: str
    diagnostic_cmd: str
    recovery: str
    status: FeatureStatus = "BLOCKED"

    def format_text(self) -> str:
        return (
            f"[{self.status}] ERROR {self.code}\n"
            f"  Cause:              {redact_secrets(self.cause)}\n"
            f"  Diagnostic Command: {self.diagnostic_cmd}\n"
            f"  Safe Recovery:      {self.recovery}"
        )


class RedactingFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        rendered = super().format(record)
        return redact_secrets(rendered)


def setup_logger(name: str = "arch_macos_toolkit", log_dir: Path | None = None) -> tuple[logging.Logger, Path]:
    target_dir = log_dir or (TOOLKIT_ROOT / "logs")
    target_dir.mkdir(parents=True, exist_ok=True)

    ts = datetime.now(timezone.utc).strftime("%Y%m%d_%H%M%S")
    log_file = target_dir / f"toolkit_{ts}.log"

    logger = logging.getLogger(name)
    logger.setLevel(logging.INFO)
    logger.propagate = False

    if not logger.handlers:
        fh = logging.FileHandler(log_file, encoding="utf-8")
        fh.setFormatter(RedactingFormatter("[%(asctime)s] [%(levelname)s] %(message)s", "%Y-%m-%d %H:%M:%S"))
        logger.addHandler(fh)
    else:
        for h in logger.handlers:
            if isinstance(h, logging.FileHandler):
                log_file = Path(h.baseFilename)
                break

    return logger, log_file
