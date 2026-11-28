"""Arch macOS Upgrade & Recovery Toolkit v2.0."""

from pathlib import Path
import tomllib
from typing import Any

__version__ = "2.0.0"
TOOLKIT_ROOT = Path(__file__).resolve().parents[2]
CONFIG_PATH = TOOLKIT_ROOT / "config" / "settings.toml"


def validate_settings(settings: dict[str, Any]) -> list[str]:
    """Validate required sections, URLs, and safety invariants in settings.toml."""
    errors: list[str] = []
    required_sections = ("toolkit", "safety", "target", "apple_sources", "usb", "dependencies")
    for sec in required_sections:
        if sec not in settings or not isinstance(settings[sec], dict):
            errors.append(f"Missing required config section: [{sec}]")

    if errors:
        return errors

    safety = settings["safety"]
    if safety.get("allow_automatic_disk_selection", False) is not False:
        errors.append("safety.allow_automatic_disk_selection MUST be false.")
    if not str(safety.get("confirmation_phrase", "")).strip():
        errors.append("safety.confirmation_phrase must be non-empty.")

    sources = settings["apple_sources"]
    for key in ("security_releases_url", "sequoia_compat_url"):
        url = str(sources.get(key, ""))
        if not url.startswith("https://support.apple.com/"):
            errors.append(f"apple_sources.{key} must be an official https://support.apple.com/ URL.")

    if not str(settings["target"].get("model_identifier", "")).strip():
        errors.append("target.model_identifier must be specified.")

    return errors


def load_settings(config_path: Path | None = None, validate: bool = True) -> dict[str, Any]:
    path = config_path or CONFIG_PATH
    with path.open("rb") as fh:
        data = tomllib.load(fh)
    if validate:
        errs = validate_settings(data)
        if errs:
            raise ValueError("Invalid settings.toml: " + "; ".join(errs))
    return data
