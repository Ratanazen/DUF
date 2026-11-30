# Implementation Plan — DFU Studio v2.2.0 (Apple Configurator–Style Desktop App for Arch Linux)

## 1. Repository & Environment Audit
- **Workspace Root**: `/home/reny/DUF mac` (Git branch `main`, remote `https://github.com/Ratanazen/DUF.git`; all user modifications and sibling toolkits `arch-dfu-toolkit/`, `arch-macos-toolkit/`, `arch-macos-gui/` preserved untouched).
- **Primary Application**: `/home/reny/DUF mac/mac-dfu-toolkit` (Rust 2021 + GTK4 + Libadwaita).
- **Host Environment**: Arch Linux `x86_64`, Kernel `7.2.15-arch1-1`, GNOME / Wayland (`DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`).
- **Verified Installed Build Tools & DFU Stack**:
  - `rustc 1.99.1`, `cargo 1.99.1`, `rustfmt`, `clippy`
  - `gtk4 4.24.2`, `libadwaita-1 1.10.0`, `pkg-config`, `usbutils` (`lsusb`), `journalctl`, `makepkg`
  - `/usr/local/bin/irecovery` (`1.4.0-git`), `/usr/local/bin/idevicerestore` (`1.0.0-git`), `/usr/local/lib/libirecovery-1.0.so` (verified to include `Macmini9,1` / `j274ap` symbol table)
- **Live Hardware Status**:
  - Physically connected Mac mini M1 (`Macmini9,1`) enumerates over USB as `05ac:1901` (`Booted / recoveryOS Mac USB Mode — NOT DFU`) with `/dev/bus/usb/003/*` owned by `usbmux:root` (`0664`, read-only for standard user).
  - Live DFU (`05ac:1227`) hardware testing remains **BLOCKED** until the target Mac mini M1 is placed into DFU Mode.

## 2. Architecture & Modules (`src/`)
- `app.rs` & `main.rs`: Application bootstrap, `/proc/self/status` non-root enforcement, `--probe-usb` single-pass CLI diagnostic mode.
- `ui/` (`window.rs`, `sidebar.rs`, `configurator.rs`, `dashboard.rs`, `diagnostics.rs`, `dfu.rs`, `ipsw_manager.rs`, `usb_builder.rs`, `validation.rs`, `restore_guide.rs`, `tasks.rs`, `logs.rs`, `reports.rs`, `settings.rs`, `styles.rs`):
  - **DFU Studio** branding (original assets, no proprietary Apple assets redistributed).
  - 13-view `adw::NavigationSplitView` workspace (`Devices (DFU Studio)`, `Overview`, `Device Diagnostics`, `USB / DFU`, `IPSW Manager`, `USB Installer & PKG`, `Download Validation`, `Restore Guide`, `Tasks`, `Activity Logs`, `Reports`, `Settings`, `About`).
  - Synced keyboard shortcuts (`Ctrl+Q` quit, `Ctrl+1..7` sidebar navigation), accessible labels, tooltips, and Light / Dark / System theme support.
- `services/apple_device.rs` & `services/usb.rs`: Real USB detection via Linux sysfs, `lsusb`, `irecovery -q`, and `ideviceinfo`; single-pass `scan_apple_devices_snapshot()`, `/dev/bus/usb` R/W permission inspection, sysfs-to-`irecovery` metadata merging, and device filtering/sorting.
- `services/dfu_probe.rs` & `services/dependencies.rs`: Safe bounded-timeout probes for `journalctl -k`, `irecovery -q`, `idevicerestore --help`, `libirecovery` symbol verification, and 10 required Linux/DFU components.
- `services/ipsw_api.rs`, `services/download.rs`, `services/validation.rs`: Async `api.ipsw.me` catalog (clearly labeled as third-party metadata), Apple CDN URL verification, disk-space checks, resumable `.part` downloads with cancellation, fast `<50ms` `BuildManifest.plist` inspection, and full SHA-256 verification. Clearly distinguishes `.ipsw` restore images from `.pkg` installers.
- `services/restore.rs`: 12-stage guided recovery workflow defaulting to read-only diagnostics, blocking automatic Linux destructive restore for `Macmini9,1`, providing Apple's official Finder workflow (`https://support.apple.com/en-us/108900`), and enforcing strict Activation Lock non-bypass policy (`https://al-support.apple.com/`).
- `services/tasks.rs`, `services/logger.rs`, `services/reports.rs`, `config.rs`: Live task queue with cancellation, structured logging, sanitized Markdown/JSON report export, and XDG configuration persistence.

## 3. v2.2.0 Upgrades & Bug Fixes Implemented
1. **Apple Configurator–Style Devices Workspace (`src/ui/configurator.rs`)**:
   - Grid / List view toggle, live Search filter, Sort dropdown (`DFU Priority`, `Name A–Z`, `USB ID`), Multi-Select toggle, Last Detected timestamp, right-click Context Menus (`Get Info`, `Revive Device`, `Restore`, `Copy USB Descriptor`), and explicit `[DETECTED FACTS]` vs. `[INFERRED & CONTEXTUAL INFORMATION]` Device Details panel.
   - Non-blocking background USB scanning with spinner loading state and selection persistence across refreshes.
   - Explicit empty-state, search-no-match, and `/dev/bus/usb` permission-denied indicators.
2. **Critical Bugs Fixed & Tested**:
   - Fixed `irecovery -q` verified DFU mode badge, `ModePriority` sorting, Revive preflight check, and `/dev/bus/usb` bus/dev node merging (`is_dfu_mode()`, `merge_sysfs_into_verified()`).
   - Fixed live `Gtk-WARNING`s from unescaped `&` in Pango markup (`configurator.rs`, `restore_guide.rs`, `window.rs`) and escaped dynamic `ActionRow` subtitles (`dashboard.rs`, `diagnostics.rs`).
   - Fixed `Live DFU Watch (2s)` and `Auto-Poll USB` overlapping-timer race conditions using generation tokens, plus synced `Auto-Poll USB` toggle state when switching views.
   - Fixed `Ctrl+1..7` keyboard shortcuts desyncing the sidebar selection.
   - Fixed GTK4 `Popover` unparenting on `FlowBox` rebuild and `unrealize`.
   - Fixed Overview Hero card staying stale when a device is disconnected during `Start`.
   - Fixed `Reduced Motion` setting to update live `Stack` transitions immediately upon save/reset.

## 4. Verification & Packaging Protocol
- Run `cargo fmt --check`, `cargo check --all-targets --all-features`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test`.
- Build release binary (`./scripts/build.sh`) and Linux-native package (`./scripts/package-linux.sh` → `.tar.gz` + `.sha256`, explicitly labeled as Linux package, never `.pkg`).
- Execute live `--probe-usb` and GUI launch smoke test (`timeout 3 ./target/release/mac-dfu-toolkit`) confirming zero `Gtk-WARNING`s.
- Record all actual results in `docs/TEST_REPORT.md` and `docs/KNOWN_LIMITATIONS.md`.
- Never commit, push, or deploy without explicit user permission.
