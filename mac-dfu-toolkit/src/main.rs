//! Apple Silicon DFU Studio v2.0 — Native GTK4 + Libadwaita Desktop Application for Arch Linux x86_64.

use mac_dfu_toolkit::app::run_application;
use mac_dfu_toolkit::config::AppConfig;
use mac_dfu_toolkit::services::apple_device::{
    check_live_dfu_status, inspect_connected_apple_device,
};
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

    // Read-only CLI self-test flag to inspect live connected Apple USB device without opening GUI
    if std::env::args().any(|a| a == "--probe-usb") {
        let cfg = AppConfig::load_default();
        let dev = inspect_connected_apple_device(&cfg.candidate_dfu_usb_ids);
        let live = check_live_dfu_status(&cfg.candidate_dfu_usb_ids);
        println!("Status Banner : {}", live.headline);
        println!("USB Connected : {}", live.usb_connected);
        println!("DFU Mode      : {}", live.is_dfu_mode);
        println!(
            "USB Open R/W  : {} ({})",
            live.usb_open_rw, live.usb_permission_note
        );
        println!("Device Name   : {}", dev.display_name);
        println!("Product Type  : {}", dev.product_type);
        println!("Mode          : {}", dev.connection_mode);
        println!("Hardware IDs  : {}", dev.hardware_ids);
        println!("USB Summary   : {}", dev.usb_summary);
        println!("Guidance      : {}", dev.mode_guidance);
        return gtk4::glib::ExitCode::SUCCESS;
    }

    run_application()
}
