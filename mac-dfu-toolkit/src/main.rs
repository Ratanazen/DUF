//! Apple Silicon DFU Studio v2.0 — Native GTK4 + Libadwaita Desktop Application for Arch Linux x86_64.

use mac_dfu_toolkit::app::run_application;
use std::fs;
use tracing_subscriber::EnvFilter;

/// Detect real effective root UID via `/proc/self/status` without unsafe code
/// (more reliable than checking `$USER` or unexported `$EUID`).
fn is_running_as_root() -> bool {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                // Format: Real Effective Saved Filesystem
                let mut fields = rest.split_whitespace();
                let real_uid = fields.next();
                let eff_uid = fields.next();
                if real_uid == Some("0") || eff_uid == Some("0") {
                    return true;
                }
            }
        }
    }
    false
}

fn main() -> gtk4::glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("mac_dfu_toolkit=info".parse().unwrap()),
        )
        .init();

    // Security policy: never run the entire GUI as root.
    if is_running_as_root() {
        eprintln!(
            "[BLOCKED] Refusing to run Apple Silicon DFU Studio GUI as root (UID 0). Launch as a standard user."
        );
        return gtk4::glib::ExitCode::FAILURE;
    }

    run_application()
}
