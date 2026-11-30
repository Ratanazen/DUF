# Installation Guide — Arch Linux (`rios-dfu` v3.0)

## 1. Prerequisites

Required on Arch Linux:
- **Python 3.11+** (`python`)
- **USB utilities & transport**: `usbutils`, `libusb`, `usbmuxd`
- **Rust compiler** (`rust`) — optional, used to compile the zero-dependency native USB scanner (`bin/rios-usb-probe`, `< 1 MiB`)
- **DFU / Recovery tools** (for `irecovery -q` protocol queries and experimental preflight checks):
  - `libirecovery` (must include `Macmini9,1` / `j274ap` device table)
  - `idevicerestore` (optional; marked **EXPERIMENTAL** for Apple Silicon Macs)

Install standard Arch Linux packages:

```bash
sudo pacman -S --needed python usbutils libusb usbmuxd rust
```

### Desktop GUI Frontend Options
- **Primary GUI (PySide6 / Qt6)**:
  ```bash
  sudo pacman -S --needed pyside6
  ```
- **Automatic Fallback GUI (GTK4 + Libadwaita)**:
  If `PySide6` is not installed, `rios-dfu gui` automatically falls back to native GTK4 + Libadwaita via `python-gobject`, `gtk4`, and `libadwaita`.

---

## 2. Non-Root User Installation

Run `install.sh` as your regular desktop user (**never** as `root`):

```bash
cd "arch-apple-silicon-dfu-v2"
./install.sh
```

What `install.sh` does:
1. Detects Arch Linux (`/etc/arch-release`), Python version, USB dependencies, and GUI backends.
2. Compiles `rust/rios_usb_probe.rs` directly with `rustc -O` into `bin/rios-usb-probe` (no Cargo `target/` disk bloat).
3. Installs lightweight executable wrappers in `~/.local/bin/rios-dfu` and `~/.local/bin/rios-usb-probe`.
4. **Preserves** any existing `~/.config/rios-dfu/settings.json` untouched.
5. Never runs `sudo` or modifies system files automatically.

Ensure `~/.local/bin` is in your `PATH`:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

---

## 3. Least-Privilege Apple USB udev Rule (Optional Manual Step)

To grant your active local desktop session read/write USB access to Apple DFU (`05ac:1227`), Recovery (`05ac:1281`), and Booted/recoveryOS (`05ac:1901`) devices **without** world-writable `0666` permissions and **without** interfering with `usbmuxd`:

```bash
sudo install -m 0644 packaging/udev/70-rios-dfu-apple-usb.rules /etc/udev/rules.d/70-rios-dfu-apple-usb.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=usb
```

Why priority **`70`** matters on Arch Linux:
- systemd's `/usr/lib/udev/rules.d/73-seat-late.rules` executes `RUN{builtin}+="uaccess"`.
- A rule numbered `< 73` (`70-...`) tags matching Apple USB nodes with `TAG+="uaccess"` before seat ACL assignment runs, dynamically granting `user:<you>:rw-` via POSIX ACLs while leaving `usbmuxd` intact.

Verify live permissions (when a device is connected):

```bash
rios-dfu detect
# or:
getfacl /dev/bus/usb/<BUS>/<DEV>
```

---

## 4. Storage Readiness for IPSW Downloads

Apple Silicon macOS `.ipsw` files are typically **15–25 GiB**. Before downloading an IPSW, confirm your target download folder has at least **30 GiB free** (`df -h`). You can point **Settings → Download Directory** to an external SSD or another partition with sufficient space.

---

## 5. Uninstallation

```bash
./uninstall.sh
```

This removes `~/.local/bin/rios-dfu`, `~/.local/bin/rios-usb-probe`, and `bin/rios-usb-probe` while preserving `~/.config/rios-dfu/` and `~/.local/state/rios-dfu/`.
