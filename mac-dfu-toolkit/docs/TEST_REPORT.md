# Test Report — DFU Studio v2.2.0 (Arch Linux x86_64)

- **Host OS**: Arch Linux `x86_64`, Kernel `7.3.6-arch1-1`
- **Desktop**: GNOME / Wayland (`DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`)
- **Toolchain**: `rustc 1.99.1`, `cargo 1.99.1`, `gtk4 4.24.2`, `libadwaita-1 1.10.0`
- **DFU Libraries Verified**: `libusb-1.0 1.0.30`, `libplist-2.0 2.8.1`, `libusbmuxd-2.0 2.1.1`, `libimobiledevice-1.0 1.4.0`, `libirecovery-1.0 1.4.0-git-4b50afb`, `/usr/local/bin/irecovery`, `/usr/local/bin/idevicerestore`
- **Date**: 2026-11-30 (post-`cargo update` refresh)

## Verification Matrix (Actual Observed Results)

| Check | Status | Actual Result / Notes |
|---|---|---|
| `./scripts/check-deps.sh` | **PASS** | 8/8 CLI binaries (`rustc`, `cargo`, `pkg-config`, `lsusb`, `bsdtar`, `journalctl`, `irecovery`, `idevicerestore`) and 7/7 `pkg-config` libraries verified |
| `cargo fmt --check` | **PASS** | 0 formatting diffs |
| `cargo check` | **PASS** | Clean build (`mac-dfu-toolkit v2.2.0`) |
| `cargo clippy --all-targets --all-features -- -D warnings` | **PASS** | 0 errors, 0 warnings |
| `cargo test` | **PASS** | **31/31 integration tests passed** (`diagnostic_tests`: 5, `hdmi_capture_tests`: 3, `ipsw_api_tests`: 6, `task_and_bugfix_tests`: 4, `usb_parser_tests`: 9, `validation_tests`: 4) |
| `./scripts/install-local.sh` (`cargo build --release`) | **PASS** | Built & installed `/home/reny/.local/bin/mac-dfu-toolkit` (`8.4M`) + SVG assets + `dfu-studio.desktop` |
| `./scripts/package-linux.sh --dry-run` & `./scripts/package-linux.sh` | **PASS** | Built native Linux `x86_64` package `dist/apple-silicon-dfu-studio-2.2.0-linux-x86_64.tar.gz` + `.sha256` (including `70-dfu-studio-apple-usb.rules` + install/rollback scripts; NOT a macOS `.pkg`) |
| Live Hardware USB & udev Test (`mac-dfu-toolkit --probe-usb`) | **PASS** | Live Mac mini detected via sysfs (`05ac:1901`, `bcdDevice: 0901`, exact model unverified over raw USB); post-udev `2. USB Accessible: [PASS] USB Open: YES` (`user:reny:rw-` via `70-dfu-studio-apple-usb.rules`, `usbmuxd` active) |
| Live DFU Mode (`05ac:1227`) Hardware Test | **BLOCKED** | Connected Mac mini M1 is currently in `05ac:1901` (Booted/recoveryOS CDC-NCM), not DFU Mode (`05ac:1227`); `irecovery` DFU parsing, sysfs merging, priority sorting, and banner evaluation verified via automated mock tests |
| Live GUI Launch Smoke Test (`timeout 3 ./target/release/mac-dfu-toolkit`) | **PASS** | Clean launch and termination (`GUI_EXIT=124`), **0 `Gtk-WARNING`s**, **0 `CRITICAL`s** |
| Pixel-for-Pixel Visual Screenshot Comparison | **NOT TESTED** | No automated pixel-diff harness executed; DFU Studio is an original GTK4/Libadwaita desktop app inspired by Apple Configurator workflows (see `docs/KNOWN_LIMITATIONS.md`) |

## Bugs Caught & Fixed in v2.2.0
1. **Pango Markup `Gtk-WARNING`s (`src/ui/configurator.rs`, `src/ui/restore_guide.rs`, `src/ui/window.rs`, `src/ui/dashboard.rs`, `src/ui/diagnostics.rs`)**: Escaped `&` as `&amp;` in Adwaita titles/descriptions and applied `glib::markup_escape_text()` to dynamic `ActionRow` subtitles; confirmed 0 `Gtk-WARNING`s on live launch.
2. **Verified DFU Mode (`irecovery -q`) Detection & Sorting Bug (`src/services/apple_device.rs`, `src/ui/configurator.rs`)**: Added `is_dfu_mode()`, `is_recovery_mode()`, `is_booted_mac_usb()`, and `merge_sysfs_into_verified()` so protocol-verified `irecovery -q` DFU devices preserve sysfs `Bus/Dev`/`05ac:1227` descriptors, display the `DFU MODE` badge, sort first under `ModePriority`, and pass the Revive preflight check.
3. **Non-Blocking Async USB Scanning (`src/ui/configurator.rs`, `src/services/apple_device.rs`)**: Replaced duplicate synchronous main-thread USB/subprocess scans with single-pass `scan_apple_devices_snapshot()` on a background thread with loading spinner and selection preservation (`stable_key()`).
4. **Overlapping Polling Timer Race Condition (`src/ui/configurator.rs`, `src/ui/dfu.rs`)**: Guarded `Live DFU Watch (2s)` and `Auto-Poll USB` with generation counters so rapid toggle off/on never spawns duplicate timers; synced `Auto-Poll USB` button state when navigating away from the USB/DFU view.
5. **Sidebar / Keyboard Shortcut Desync (`src/ui/window.rs`)**: Routed `Ctrl+1..7` through `sidebar_list.select_row(...)` so sidebar highlight and active view remain synchronized.
6. **GTK4 Popover Finalization Safety (`src/ui/configurator.rs`)**: Explicitly unparented tile context-menu `Popover`s on grid rebuild and `unrealize`.
7. **Stale Hero Card on Device Disconnect (`src/ui/dashboard.rs`)**: Added the `!live_dev.connected` branch in `Start` inspection so disconnecting a Mac updates the Overview Hero Card cleanly.
8. **Live Reduced Motion Preference (`src/ui/settings.rs`, `src/ui/window.rs`)**: Saving or resetting `Reduced Motion` updates `StackTransitionType` immediately without restart.
