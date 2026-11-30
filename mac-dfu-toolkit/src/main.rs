//! DFU Studio v2.2 — Native GTK4 + Libadwaita Desktop Application for Arch Linux x86_64.

use mac_dfu_toolkit::app::run_application;
use mac_dfu_toolkit::config::AppConfig;
use mac_dfu_toolkit::services::apple_device::scan_apple_devices_snapshot;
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
        let (live, devices) = scan_apple_devices_snapshot(&cfg.candidate_dfu_usb_ids);
        println!("Status Banner     : {}", live.headline);
        println!(
            "1. USB Detected   : [{}] {}",
            live.states.usb_detected.state.label(),
            live.states.usb_detected.summary
        );
        println!(
            "2. USB Accessible : [{}] {}",
            live.states.usb_accessible.state.label(),
            live.states.usb_accessible.summary
        );
        println!(
            "3. DFU Verified   : [{}] {}",
            live.states.dfu_verified.state.label(),
            live.states.dfu_verified.summary
        );
        println!(
            "4. Restore Linux  : [{}] {}",
            live.states.restore_supported.state.label(),
            live.states.restore_supported.summary
        );
        if let Some(ref node) = live.usb_access.node_path {
            println!(
                "USB Node Metadata : {} (mode={}, uid={:?}, gid={:?})",
                node,
                live.usb_access.mode_octal.as_deref().unwrap_or("?"),
                live.usb_access.owner_uid,
                live.usb_access.group_gid
            );
        }
        println!("Device Count      : {}", devices.len());
        if let Some(dev) = devices.first() {
            println!("Device Name       : {}", dev.display_name);
            println!("Descriptor Info   : {}", dev.product_type);
            println!("Mode              : {}", dev.connection_mode);
            println!("Hardware IDs      : {}", dev.hardware_ids);
            println!("USB Summary       : {}", dev.usb_summary);
            println!("Guidance          : {}", dev.mode_guidance);
        }
        return gtk4::glib::ExitCode::SUCCESS;
    }

    run_application()
}
