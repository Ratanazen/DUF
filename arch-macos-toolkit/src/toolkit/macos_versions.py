"""Module B: Dynamic macOS Version Research from official Apple sources."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
import re
from typing import Callable
import urllib.request

from .logger import FeatureStatus, ToolkitError

DEFAULT_APPLE_SECURITY_URL = "https://support.apple.com/en-us/100100"
DEFAULT_SEQUOIA_COMPAT_URL = "https://support.apple.com/en-us/120282"

_MACOS_RELEASE_RE = re.compile(
    r"\bmacOS\s+([A-Z][A-Za-z]+(?:\s+[A-Z][A-Za-z]+)?)\s+(\d+(?:\.\d+){0,2})\b"
)
_BETA_TOKENS = ("beta", "developer preview", "release candidate", "seed")

# Known Apple official minimum-compatibility facts for Macmini9,1 (M1, 2020)
_KNOWN_MACMINI9_1_MIN_MAJOR = 11


@dataclass(frozen=True)
class MacOSRelease:
    name: str
    version: str
    major: int
    minor: int
    patch: int
    is_beta: bool = False

    @property
    def version_tuple(self) -> tuple[int, int, int]:
        return (self.major, self.minor, self.patch)


@dataclass(frozen=True)
class VersionResearchResult:
    source_url: str
    retrieved_at_utc: str
    verification_status: FeatureStatus
    latest_major_release: MacOSRelease | None
    latest_maintenance_release: MacOSRelease | None
    all_parsed_releases: list[MacOSRelease] = field(default_factory=list)
    target_model: str = "Macmini9,1"
    target_listed_compatible: bool | None = None
    compatibility_note: str = ""
    warnings: list[str] = field(default_factory=list)
    error: ToolkitError | None = None


def parse_version_tuple(version_str: str) -> tuple[int, int, int]:
    parts = [int(p) for p in version_str.split(".") if p.isdigit()]
    while len(parts) < 3:
        parts.append(0)
    return parts[0], parts[1], parts[2]


def parse_apple_security_releases_html(
    html: str,
    allow_beta: bool = False,
) -> list[MacOSRelease]:
    """Extract official published macOS releases from Apple's security releases HTML."""
    found: dict[tuple[str, str], MacOSRelease] = {}

    for match in _MACOS_RELEASE_RE.finditer(html):
        codename = match.group(1).strip()
        version = match.group(2).strip()
        # Look at surrounding context to detect beta/preview labels
        ctx_start = max(0, match.start() - 40)
        ctx_end = min(len(html), match.end() + 40)
        ctx = html[ctx_start:ctx_end].lower()
        is_beta = any(tok in ctx for tok in _BETA_TOKENS)
        if is_beta and not allow_beta:
            continue

        major, minor, patch = parse_version_tuple(version)
        # Filter out clearly bogus matches (macOS 10.x+ or 11..40)
        if major < 10 or major > 40:
            continue

        key = (codename, version)
        if key not in found:
            found[key] = MacOSRelease(
                name=f"macOS {codename}",
                version=version,
                major=major,
                minor=minor,
                patch=patch,
                is_beta=is_beta,
            )

    return sorted(found.values(), key=lambda r: r.version_tuple, reverse=True)


def fetch_url_text(url: str, timeout: int = 10) -> str:
    req = urllib.request.Request(url, headers={"User-Agent": "ArchMacOSToolkit/2.0"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        if resp.status != 200:
            raise RuntimeError(f"HTTP {resp.status} returned by {url}")
        return resp.read().decode("utf-8", errors="replace")


def research_latest_macos(
    target_model: str = "Macmini9,1",
    security_url: str = DEFAULT_APPLE_SECURITY_URL,
    compat_url: str = DEFAULT_SEQUOIA_COMPAT_URL,
    allow_beta: bool = False,
    fetcher: Callable[[str, int], str] = fetch_url_text,
    timeout: int = 10,
) -> VersionResearchResult:
    """Dynamically fetch and parse official Apple macOS release information."""
    retrieved_at = datetime.now(timezone.utc).isoformat(timespec="seconds")
    warnings: list[str] = []

    try:
        html = fetcher(security_url, timeout)
    except Exception as exc:
        err = ToolkitError(
            code="ERR_NET_APPLE_001",
            cause=f"Failed to retrieve official Apple Security Releases page ({security_url}): {exc}",
            diagnostic_cmd=f"curl -fsSLI {security_url}",
            recovery="Check internet connectivity and TLS CA certificates. Do not assume latest version offline.",
            status="BLOCKED",
        )
        return VersionResearchResult(
            source_url=security_url,
            retrieved_at_utc=retrieved_at,
            verification_status="BLOCKED",
            latest_major_release=None,
            latest_maintenance_release=None,
            target_model=target_model,
            target_listed_compatible=None,
            compatibility_note="Could not verify online compatibility because official Apple source was unreachable.",
            warnings=["Official Apple source unavailable; no version fabricated."],
            error=err,
        )

    releases = parse_apple_security_releases_html(html, allow_beta=allow_beta)
    if not releases:
        err = ToolkitError(
            code="ERR_PARSE_APPLE_002",
            cause=f"Official page {security_url} returned no recognizable macOS release entries.",
            diagnostic_cmd=f"curl -fsSL {security_url} | grep -oE 'macOS [A-Z][a-z]+ [0-9.]+' | head",
            recovery="Apple may have changed page markup. Inspect the source URL manually.",
            status="BLOCKED",
        )
        return VersionResearchResult(
            source_url=security_url,
            retrieved_at_utc=retrieved_at,
            verification_status="BLOCKED",
            latest_major_release=None,
            latest_maintenance_release=None,
            target_model=target_model,
            target_listed_compatible=None,
            compatibility_note="Unable to parse macOS release table from Apple Security Releases.",
            warnings=["Source response contained no parseable macOS versions."],
            error=err,
        )

    latest_major = releases[0]
    maintenance_candidates = [r for r in releases if r.major < latest_major.major]
    latest_maintenance = maintenance_candidates[0] if maintenance_candidates else None

    # Check Macmini9,1 compatibility via official Sequoia compatibility page if reachable
    target_compatible: bool | None = None
    compat_note = (
        f"Published release '{latest_major.name} {latest_major.version}' does NOT automatically guarantee "
        f"that Software Update offers it to every Mac. Always confirm in System Settings -> General -> Software Update on {target_model}."
    )

    if target_model == "Macmini9,1":
        try:
            compat_html = fetcher(compat_url, timeout)
            if "Mac mini" in compat_html and "2020" in compat_html:
                target_compatible = True
                compat_note = (
                    f"Verified Mac mini (2020 / M1 / Macmini9,1) is listed on Apple's official compatibility page ({compat_url}). "
                    f"Latest published major release is {latest_major.name} {latest_major.version}"
                    + (
                        f" and latest maintenance release is {latest_maintenance.name} {latest_maintenance.version}."
                        if latest_maintenance
                        else "."
                    )
                    + " Actual offered build on the target Mac must still be confirmed via macOS Software Update."
                )
            else:
                warnings.append(f"Mac mini (2020) text was not confirmed in {compat_url}.")
        except Exception as exc:
            warnings.append(f"Secondary compatibility page ({compat_url}) could not be fetched: {exc}")

    if not allow_beta:
        warnings.append("Beta and developer-preview releases are excluded by policy.")

    return VersionResearchResult(
        source_url=security_url,
        retrieved_at_utc=retrieved_at,
        verification_status="VERIFIED",
        latest_major_release=latest_major,
        latest_maintenance_release=latest_maintenance,
        all_parsed_releases=releases[:15],
        target_model=target_model,
        target_listed_compatible=target_compatible,
        compatibility_note=compat_note,
        warnings=warnings,
        error=None,
    )
