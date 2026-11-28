# Official Mac mini M1 DFU Recovery Guide

Official Apple Reference: https://support.apple.com/en-us/108900

1. Prepare a second Mac running **macOS Sonoma 14 or later** (Finder) or Apple Configurator 2.
2. Connect the host Mac to AC power and stable internet.
3. Connect a verified USB-C data cable to the **leftmost Thunderbolt/USB-C port** (closest to Ethernet) on Mac mini M1 (`Macmini9,1`).
4. Unplug Mac mini power for 10 seconds, hold the power button while reconnecting power, and keep holding for ~3 seconds after the amber light appears.
5. Wait for **Finder** on the host Mac to detect the Mac in DFU mode.
6. Choose **Revive Mac** first (designed to preserve user data while repairing firmware/recoveryOS).
7. Only choose **Restore Mac** if Revive fails and all important data is backed up (**Restore erases all data**).
8. Activation Lock may still require the previously associated Apple Account. Legitimate support: https://al-support.apple.com/
