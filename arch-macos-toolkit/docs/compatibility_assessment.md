# Architecture & Compatibility Assessment — Arch macOS Upgrade & Recovery Toolkit v2.0

## 1. Repository & Host Inspection Summary
- **Workspace**: `/home/reny/DUF mac` (not initialized as a Git repository; existing `arch-dfu-toolkit/` v1.0 preserved intact).
- **Host Environment**: Arch Linux `x86_64`, kernel `7.2.15-arch1-1`, Python `3.14.10` (`tomllib` stdlib available; `pytest` not installed, `unittest` stdlib used).
- **Installed DFU Stack (`/usr/local`)**:
  - `idevicerestore 1.0.0-git-5815eed`
  - `irecovery 1.4.0-git-4b50afb`
  - `libirecovery-1.0.so` (verified to contain `Macmini9,1` / `j274ap` — *Mac mini (M1, 2020)*)
  - `libtatsu 1.1.1`, `plistutil 2.8.1`, `libplist 2.8.1`, `libusbmuxd 2.1.1`, `libimobiledevice 1.4.0`, `libusb 1.0.30`

## 2. Official Apple Source Research Findings
- **`https://support.apple.com/en-us/100100` (Apple Security Releases)**:
  - Reachable with standard Linux CA bundle (`HTTP 200`, strict TLS verification enabled).
  - Dynamically parsed latest published major release (`macOS Golden Gate 27.2.1`) and latest maintenance release (`macOS Tahoe 26.7.3`), plus `macOS Sequoia 15.8.3`.
- **`https://support.apple.com/en-us/120282` (macOS Sequoia Compatible Computers)**:
  - Confirms `Mac mini (2020)` (`Macmini9,1`) compatibility.
- **`https://gdmf.apple.com/v2/pmv`**:
  - Uses Apple's private certificate chain (`SSL: CERTIFICATE_VERIFY_FAILED` against default Linux CA bundle); intentionally **not** used with disabled TLS verification.

## 3. Feature Status Matrix

| Module | Status | Notes |
|---|---|---|
| A. System Diagnostics | `VERIFIED` | Read-only Arch Linux, toolchain, disk, USB controller checks |
| B. Dynamic macOS Version Research | `VERIFIED` | Live Apple Support fetch with strict TLS & beta exclusion |
| C. Current macOS Identification | `VERIFIED` | Cross-host safe: `sw_vers` on macOS, manual user entry on Linux |
| D. Upgrade Readiness | `VERIFIED` | Explicit storage uncertainty reporting; backup/power/network checks |
| E. Installer Inspection & SHA-256 | `VERIFIED` | Read-only PKG/DMG/IPSW validation; never executes PKG scripts |
| F. USB & DFU Diagnostics | `VERIFIED` | Distinguishes detection from restore capability; rejects mismatched devices |
| G. Dependency Manager | `VERIFIED` | Scoped to required libimobiledevice/libusb stack + dry-run plan |
| H & I. Recovery Planner & Activation Lock | `VERIFIED` | 7 workflows; Revive preferred over Restore; zero bypass capability |
| J. Reporting & Secret Redaction | `VERIFIED` | Timestamped Markdown & JSON reports with token/PII redaction |
| Native Linux `createinstallmedia` USB Creation | `UNSUPPORTED` | Requires compatible Mac host |
| End-to-End Linux Apple Silicon DFU Restore | `EXPERIMENTAL` | Disabled by default; prefer Finder/Apple Configurator 2 on a Mac host |
