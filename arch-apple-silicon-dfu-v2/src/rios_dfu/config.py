"""XDG-compliant configuration and restore history storage (never overwrites user config on install)."""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Optional

from .models import AppSettings, HistoryEntry


def default_config_path() -> Path:
    xdg_cfg = os.environ.get("XDG_CONFIG_HOME")
    base = Path(xdg_cfg) if xdg_cfg else Path.home() / ".config"
    return base / "rios-dfu" / "settings.json"


def default_history_path() -> Path:
    xdg_state = os.environ.get("XDG_STATE_HOME")
    base = Path(xdg_state) if xdg_state else Path.home() / ".local" / "state"
    return base / "rios-dfu" / "history.json"


def default_download_dir() -> Path:
    return Path.home() / "Downloads" / "rios-dfu-ipsw"


def load_settings(path: Optional[Path] = None) -> AppSettings:
    cfg_path = path or default_config_path()
    defaults = AppSettings(download_dir=str(default_download_dir()))
    if not cfg_path.is_file():
        return defaults
    try:
        raw = json.loads(cfg_path.read_text(encoding="utf-8"))
        return AppSettings(
            theme=str(raw.get("theme", defaults.theme)),
            target_model=str(raw.get("target_model", defaults.target_model)),
            target_macos_major=str(raw.get("target_macos_major", defaults.target_macos_major)),
            download_dir=str(raw.get("download_dir") or defaults.download_dir),
            poll_interval_ms=max(1000, int(raw.get("poll_interval_ms", defaults.poll_interval_ms))),
            command_timeout_secs=max(
                3, int(raw.get("command_timeout_secs", defaults.command_timeout_secs))
            ),
            network_timeout_secs=max(
                5, int(raw.get("network_timeout_secs", defaults.network_timeout_secs))
            ),
        )
    except (OSError, ValueError, TypeError):
        return defaults


def save_settings(settings: AppSettings, path: Optional[Path] = None) -> Path:
    cfg_path = path or default_config_path()
    cfg_path.parent.mkdir(parents=True, exist_ok=True)
    cfg_path.write_text(
        json.dumps(settings.to_dict(), indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    return cfg_path


def load_history(path: Optional[Path] = None) -> list[HistoryEntry]:
    hist_path = path or default_history_path()
    if not hist_path.is_file():
        return []
    try:
        raw = json.loads(hist_path.read_text(encoding="utf-8"))
        if not isinstance(raw, list):
            return []
        return [
            HistoryEntry(
                timestamp=str(item.get("timestamp", "")),
                operation=str(item.get("operation", "")),
                target=str(item.get("target", "")),
                status=str(item.get("status", "")),
                detail=str(item.get("detail", "")),
            )
            for item in raw
            if isinstance(item, dict)
        ]
    except (OSError, ValueError, TypeError):
        return []


def append_history(entry: HistoryEntry, path: Optional[Path] = None) -> None:
    hist_path = path or default_history_path()
    items = load_history(hist_path)
    items.append(entry)
    items = items[-200:]
    hist_path.parent.mkdir(parents=True, exist_ok=True)
    hist_path.write_text(
        json.dumps([i.to_dict() for i in items], indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
