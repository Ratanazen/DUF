//! Comprehensive Dependency Manager (read-only probe of all 10 required Linux/DFU components).

use crate::commands::safe_process::run_safe_command;
use crate::models::diagnostic::CheckState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyCheckItem {
    pub name: String,
    pub kind: String,
    pub state: CheckState,
    pub version: String,
    pub arch_package_hint: String,
}

fn probe_bin(name: &str, flag: &str, pkg_hint: &str) -> DependencyCheckItem {
    match run_safe_command(name, &[flag], 4) {
        Ok(out) => {
            let ver = out
                .stdout
                .lines()
                .next()
                .or_else(|| out.stderr.lines().next())
                .unwrap_or("installed")
                .trim()
                .to_string();
            DependencyCheckItem {
                name: name.to_string(),
                kind: "binary".into(),
                state: CheckState::Pass,
                version: ver,
                arch_package_hint: pkg_hint.into(),
            }
        }
        Err(_) => DependencyCheckItem {
            name: name.to_string(),
            kind: "binary".into(),
            state: CheckState::Fail,
            version: "MISSING".into(),
            arch_package_hint: pkg_hint.into(),
        },
    }
}

fn probe_pkg_config(display: &str, pc_name: &str, pkg_hint: &str) -> DependencyCheckItem {
    match run_safe_command("pkg-config", &["--modversion", pc_name], 4) {
        Ok(out) => DependencyCheckItem {
            name: display.to_string(),
            kind: "library".into(),
            state: CheckState::Pass,
            version: out.stdout.trim().to_string(),
            arch_package_hint: pkg_hint.into(),
        },
        Err(_) => DependencyCheckItem {
            name: display.to_string(),
            kind: "library".into(),
            state: CheckState::Fail,
            version: "MISSING".into(),
            arch_package_hint: pkg_hint.into(),
        },
    }
}

/// Probe all 10 required dependencies: Rust/Cargo, GTK4, Libadwaita, libusb,
/// libplist, libusbmuxd, libimobiledevice, libirecovery, idevicerestore, usbutils.
pub fn check_all_dependencies() -> Vec<DependencyCheckItem> {
    vec![
        probe_bin("rustc", "--version", "rust"),
        probe_bin("cargo", "--version", "rust"),
        probe_pkg_config("GTK4", "gtk4", "gtk4"),
        probe_pkg_config("Libadwaita", "libadwaita-1", "libadwaita"),
        probe_pkg_config("libusb", "libusb-1.0", "libusb"),
        probe_pkg_config("libplist", "libplist-2.0", "libplist (or upstream source)"),
        probe_pkg_config(
            "libusbmuxd",
            "libusbmuxd-2.0",
            "libusbmuxd (or upstream source)",
        ),
        probe_pkg_config(
            "libimobiledevice",
            "libimobiledevice-1.0",
            "libimobiledevice (or upstream source)",
        ),
        probe_pkg_config(
            "libirecovery",
            "libirecovery-1.0",
            "libirecovery (upstream source)",
        ),
        probe_bin(
            "idevicerestore",
            "--version",
            "idevicerestore (upstream source)",
        ),
        probe_bin("lsusb", "--version", "usbutils"),
    ]
}
