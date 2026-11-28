# Safety & Security Policy — Mac DFU Toolkit

- **Read-Only Default**: All host, USB, and file validation checks are strictly non-destructive.
- **No Root GUI**: `src/main.rs` refuses to launch the GUI as `root`.
- **No Shell Interpolation**: Subprocesses use explicit argument arrays with timeouts.
- **No Activation Lock Bypass**: Zero bypass functionality; legitimate Apple recovery guidance only (`https://al-support.apple.com/`).
- **No Automatic Flashing / Disk Formatting**: Never formats disks or executes restore commands when a USB device connects.
- **Sanitized Logs & Reports**: `sanitize_text()` redacts passwords, tokens, API keys, and email addresses; logs and config files use `0600` permissions.
