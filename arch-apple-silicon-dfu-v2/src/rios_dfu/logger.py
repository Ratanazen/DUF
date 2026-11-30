"""Structured diagnostic logger with private 0600 file permissions and secret sanitization."""

from __future__ import annotations

import json
import os
import re
import threading
from collections import deque
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Callable, Optional

from .models import utc_now_iso

_SECRET_PATTERNS = [
    re.compile(r"(password|token|secret|apikey|api_key)=([^\s]+)", re.IGNORECASE),
    re.compile(r"\b(ghp_[A-Za-z0-9]{10,}|sk-[A-Za-z0-9]{10,})\b"),
    re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"),
]


def sanitize_log_message(message: str) -> str:
    """Redact credentials, tokens, and email addresses from diagnostic logs."""
    cleaned = message
    for pat in _SECRET_PATTERNS:
        if pat.groups >= 2:
            cleaned = pat.sub(r"\1=[REDACTED]", cleaned)
        else:
            cleaned = pat.sub("[REDACTED]", cleaned)
    return cleaned


@dataclass
class LogEntry:
    timestamp: str
    level: str
    component: str
    message: str

    def format_line(self) -> str:
        return f"[{self.timestamp}] [{self.level:<5}] [{self.component}] {self.message}"

    def to_dict(self) -> dict[str, str]:
        return asdict(self)


class DiagnosticLogger:
    """Thread-safe ring-buffer + JSONL file logger."""

    def __init__(self, log_path: Optional[Path] = None, max_entries: int = 1000) -> None:
        self._lock = threading.Lock()
        self._entries: deque[LogEntry] = deque(maxlen=max_entries)
        self._listeners: list[Callable[[LogEntry], None]] = []
        self.log_path = log_path or self.default_log_path()
        try:
            self.log_path.parent.mkdir(parents=True, exist_ok=True)
        except OSError:
            pass

    @staticmethod
    def default_log_path() -> Path:
        xdg_state = os.environ.get("XDG_STATE_HOME")
        base = Path(xdg_state) if xdg_state else Path.home() / ".local" / "state"
        return base / "rios-dfu" / "diagnostics.jsonl"

    def subscribe(self, callback: Callable[[LogEntry], None]) -> None:
        with self._lock:
            self._listeners.append(callback)

    def log(self, level: str, component: str, message: str) -> LogEntry:
        entry = LogEntry(
            timestamp=utc_now_iso(),
            level=level.upper(),
            component=component,
            message=sanitize_log_message(message),
        )
        with self._lock:
            self._entries.append(entry)
            listeners = list(self._listeners)
            self._append_file_locked(entry)
        for cb in listeners:
            try:
                cb(entry)
            except Exception:
                pass
        return entry

    def info(self, component: str, message: str) -> LogEntry:
        return self.log("INFO", component, message)

    def warn(self, component: str, message: str) -> LogEntry:
        return self.log("WARN", component, message)

    def error(self, component: str, message: str) -> LogEntry:
        return self.log("ERROR", component, message)

    def entries(self, limit: int = 200) -> list[LogEntry]:
        with self._lock:
            items = list(self._entries)
        return items[-limit:] if limit > 0 else items

    def read_persisted_tail(self, limit: int = 50) -> list[LogEntry]:
        if not self.log_path.is_file():
            return []
        result: list[LogEntry] = []
        try:
            lines = self.log_path.read_text(encoding="utf-8", errors="replace").splitlines()
            for raw in lines[-limit:]:
                try:
                    obj = json.loads(raw)
                    result.append(
                        LogEntry(
                            timestamp=str(obj.get("timestamp", "")),
                            level=str(obj.get("level", "INFO")),
                            component=str(obj.get("component", "app")),
                            message=str(obj.get("message", "")),
                        )
                    )
                except json.JSONDecodeError:
                    continue
        except OSError:
            return []
        return result

    def _append_file_locked(self, entry: LogEntry) -> None:
        try:
            fd = os.open(
                str(self.log_path),
                os.O_WRONLY | os.O_CREAT | os.O_APPEND,
                0o600,
            )
            with os.fdopen(fd, "a", encoding="utf-8") as fh:
                fh.write(json.dumps(entry.to_dict(), ensure_ascii=False) + "\n")
        except OSError:
            pass
