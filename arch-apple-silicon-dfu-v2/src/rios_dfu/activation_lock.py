"""Section 9: Activation Lock Status, Diagnostic Signal Analyzer & Official Ownership Policy.

STRICTLY PROHIBITED:
  - Activation Lock bypass
  - Removing Apple Account ownership
  - Extracting credentials or modifying activation records
  - Exploiting Apple activation servers or falsifying device identity
"""

from __future__ import annotations

import re

from .models import ActivationLockFinding

OFFICIAL_APPLE_DFU_URL = "https://support.apple.com/en-us/108900"
OFFICIAL_APPLE_RECOVERY_URL = "https://support.apple.com/en-us/102655"
OFFICIAL_APPLE_AL_SUPPORT_URL = "https://al-support.apple.com/"
OFFICIAL_APPLE_IFORGOT_URL = "https://iforgot.apple.com/"
OFFICIAL_APPLE_ICLOUD_FIND_URL = "https://www.icloud.com/find"

ACTIVATION_LOCK_INFO: dict[str, object] = {
    "title": "Activation Lock — Server-Side Ownership Protection & Official Recovery Only",
    "summary": (
        "Activation Lock is enforced server-side by Apple's activation servers and tied to Find My "
        "and the owner's Apple Account. Neither DFU Revive nor DFU Restore removes Activation Lock "
        "or clears Apple Account ownership."
    ),
    "apple_account_requirements": [
        "After a DFU Restore completes, macOS Setup Assistant requires an internet connection.",
        "If Find My Mac was enabled prior to restore, Apple's activation server requires the previously linked Apple Account email and password.",
        "Activation status cannot be altered locally from Linux, USB, or IPSW firmware.",
    ],
    "prohibited": [
        "Activation Lock bypass",
        "MDM bypass",
        "Apple Account ownership removal without authorization",
        "Unauthorized credential extraction",
        "Activation record modification or device identity falsification",
        "Exploitation of Apple activation or TSS servers",
    ],
    "legitimate_steps": [
        f"Sign in with the linked Apple Account (reset forgotten password at {OFFICIAL_APPLE_IFORGOT_URL}).",
        f"Ask the previous owner to remove the Mac from Find My at {OFFICIAL_APPLE_ICLOUD_FIND_URL} ('Remove This Device').",
        f"Submit original proof of purchase (receipt/invoice showing the Mac Serial Number) to Apple Support at {OFFICIAL_APPLE_AL_SUPPORT_URL}.",
    ],
}

_ACTIVATION_ERROR_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    ("Activation Lock reference", re.compile(r"activation\s*lock", re.IGNORECASE)),
    ("Find My / FMiP lock signal", re.compile(r"\b(fmip|find\s*my\s*mac|find\s*my\s*lock)\b", re.IGNORECASE)),
    ("Apple Account lock / owner lock", re.compile(r"(locked\s+to\s+owner|apple\s*(id|account)\s*locked)", re.IGNORECASE)),
    ("Activation server refusal", re.compile(r"(activation\s+failed|unable\s+to\s+activate|albert\.apple\.com)", re.IGNORECASE)),
]


def analyze_activation_lock_signals(lines: list[str]) -> ActivationLockFinding:
    """Inspect supported diagnostic/restore logs for activation-related errors (read-only)."""
    matched: list[str] = []
    for line in lines:
        low = line.lower()
        # Ignore our own educational/policy notices so we don't trigger false positives
        if any(
            skip in low
            for skip in (
                "activation lock bypass is strictly",
                "does not remove find my activation lock",
                "does not bypass or remove activation lock",
                "activation lock remains",
            )
        ):
            continue
        for label, pat in _ACTIVATION_ERROR_PATTERNS:
            if pat.search(line):
                snippet = line.strip()[:160]
                matched.append(f"{label}: {snippet}")
                break

    if matched:
        explanation = (
            "Activation-related error signals were detected in diagnostic output. "
            "DFU Restore does NOT remove Activation Lock; legitimate Apple Account verification "
            "or Apple Support proof-of-purchase unlock is required."
        )
    else:
        explanation = (
            "No activation-related error signals detected in local diagnostic logs. "
            "Note: Linux USB/DFU diagnostics cannot query Apple's private Find My Activation Lock "
            "database offline; Activation Lock state is enforced online during macOS activation."
        )

    return ActivationLockFinding(
        detected_in_logs=len(matched) > 0,
        matched_signals=matched[:20],
        explanation=explanation,
        official_steps=list(ACTIVATION_LOCK_INFO["legitimate_steps"]),  # type: ignore[arg-type]
        prohibited_actions=list(ACTIVATION_LOCK_INFO["prohibited"]),  # type: ignore[arg-type]
    )
