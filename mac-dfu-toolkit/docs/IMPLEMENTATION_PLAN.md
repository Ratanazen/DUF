# Implementation Plan — Apple Silicon DFU Studio (Arch Linux)

## 1. Repository & Environment Audit
- **Workspace**: `/home/reny/DUF mac/mac-dfu-toolkit` (not initialized as a Git repository; existing v1.0 GTK4 + Libadwaita app preserved).
- **Host OS**: Arch Linux `x86_64` (`DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`).
- **Verified Installed Prerequisites**:
  - `rustc 1.99.1`, `cargo 1.99.1`, `rustfmt`, `clippy`
  - `gtk4 4.24.2`, `libadwaita-1 1.10.0`, `pkg-config`, `usbutils` (`lsusb`), `journalctl`, `makepkg`
  - `/usr/local/bin/irecovery`, `/usr/local/bin/idevicerestore`, `/usr/local/lib/libirecovery-1.0.so`
- **Environmental Blockers**:
  - No physical Mac mini M1 (`Macmini9,1`) currently connected over USB (live hardware DFU test is `BLOCKED`).
  - No Git repository initialized in parent workspace.

## 2. Incremental Implementation Tasks
1. **Dependencies Service (`src/services/dependencies.rs`)**: Probe all 10 required dependencies (`rustc`, `cargo`, `gtk4`, `libadwaita-1`, `libusb`, `libplist`, `libusbmuxd`, `libimobiledevice`, `libirecovery`, `idevicerestore`, `usbutils`) with real version reporting.
2. **DFU & Kernel Probe Service (`src/services/dfu_probe.rs`)**: Safe read-only runners for `journalctl -k`, `irecovery -q`, and `idevicerestore --help` with timeouts, exit-code capture, and permission diagnostics.
3. **12-Stage Guided Recovery & Safe Restore Backend (`src/services/restore.rs`)**: Model all 12 recovery stages, enforce read-only default, mark Linux Apple Silicon restore as `EXPERIMENTAL / BLOCKED` unless every prerequisite and explicit confirmation passes, and provide official Apple Finder workflow.
4. **GUI Integration (`src/ui/`)**: Brand window as **Apple Silicon DFU Studio**, wire dependency table, DFU command probes (`journalctl -k`, `irecovery -q`, `idevicerestore --help`), 12-stage recovery workflow, and Activation Lock safety notice.
5. **Scripts & Packaging (`scripts/`)**: Create `check-deps.sh`, `build.sh`, `test.sh`, and `package-linux.sh`.
6. **Documentation (`docs/`)**: Create `INSTALLATION.md`, `TROUBLESHOOTING.md`, and `TEST_REPORT.md` with actual verified results.
7. **Verification**: Run `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, `cargo build --release`, script checks, and a real GUI launch smoke test.
