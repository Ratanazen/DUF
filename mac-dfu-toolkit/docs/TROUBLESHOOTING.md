# Troubleshooting — Apple Silicon DFU Studio

- **GUI refuses to launch as `root`**: Run as a normal user account; elevated privileges are never used for the GTK4 GUI process.
- **No Apple USB device detected**: Verify a data-capable USB-C cable (not charge-only) is plugged into the leftmost Thunderbolt/USB-C port (closest to Ethernet) on Mac mini M1 (`Macmini9,1`).
- **`irecovery -q` reports permission denied**: Install the least-privilege priority-70 `TAG+="uaccess"` rule with `sudo ./scripts/install-udev-rule.sh` (or `--dry-run` to preview, and `sudo ./scripts/rollback-udev-rule.sh` to revert). This grants active desktop-seat ACL access without `0666` permissions or stopping `usbmuxd`.
- **`journalctl -k` reports no journal files / permission denied**: Add your user to the `systemd-journal` group (`sudo usermod -aG systemd-journal $USER`) and re-login.
- **Activation Lock**: Neither macOS upgrades nor DFU restores remove Find My Activation Lock. Use https://www.icloud.com/find (previous owner) or https://al-support.apple.com/ (original proof of purchase).
