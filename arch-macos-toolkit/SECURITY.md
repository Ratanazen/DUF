# Security Policy — Arch macOS Upgrade & Recovery Toolkit v2.0

## Default Operating Posture
- **Default Mode**: `READ-ONLY` (`diagnostic`).
- **Restore Mode**: Disabled by default (`restore_mode_enabled = false` in `config/settings.toml`).
- **No Automatic Disk Selection**: Raw Linux block device paths (`/dev/sda`, `/dev/sdb`, `/dev/nvme0n1`, etc.) are explicitly blocked from automatic modification by `guard_no_automatic_disk_format()`.

## Activation Lock & Device Security Boundaries
This toolkit **MUST NOT** and **DOES NOT**:
- Bypass Find My Activation Lock or Remote Management (MDM/ADE).
- Remove Apple Account authentication or modify Setup Assistant.
- Exploit Secure Enclave, BootROM, or recoveryOS.
- Claim to detect server-side Activation Lock status from a USB Vendor/Product ID.

> **macOS upgrades and DFU firmware restores do NOT guarantee removal of server-side Find My Activation Lock.**

## TLS & Provenance
- Official Apple Support URLs are fetched with strict TLS certificate verification enabled.
- SHA-256 verification is supported for all `.pkg`, `.dmg`, and `.ipsw` files.
- Package scripts inside `.pkg` files are **never** executed on Linux.

## Secret & PII Redaction
All log entries and generated reports pass through `toolkit.logger.redact_secrets()`, which redacts:
- HTTP `Authorization: Bearer ...` tokens
- `api_key`, `token`, `secret`, `password`, and `passwd` key-value pairs
- GitHub tokens (`ghp_*`, `gho_*`, etc.) and `sk-*` API keys
- PEM private key blocks
- Email addresses
