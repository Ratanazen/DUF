# Troubleshooting — Apple Silicon DFU Studio

- **GUI refuses to launch as `root`**: Run as a normal user account; elevated privileges are never used for the GTK4 GUI process.
- **No Apple USB device detected**: Verify a data-capable USB-C cable (not charge-only) is plugged into the leftmost Thunderbolt/USB-C port (closest to Ethernet) on Mac mini M1 (`Macmini9,1`).
- **`irecovery -q` reports permission denied**: Configure a udev rule for Apple DFU (`05ac:1227`) with `MODE="0660", GROUP="wheel"` and reload udev.
- **`journalctl -k` reports no journal files / permission denied**: Add your user to the `systemd-journal` group (`sudo usermod -aG systemd-journal $USER`) and re-login.
- **Activation Lock**: Neither macOS upgrades nor DFU restores remove Find My Activation Lock. Use https://www.icloud.com/find (previous owner) or https://al-support.apple.com/ (original proof of purchase).
