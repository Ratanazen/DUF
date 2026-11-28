//! Read-only removable USB drive detection, InstallAssistant.pkg inspection,
//! and official Mac-host `createinstallmedia` command generation.
//! NEVER formats, partitions, or writes to raw block devices.

use crate::commands::safe_process::run_safe_command;
use crate::errors::AppError;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemovableUsbDrive {
    pub name: String,
    pub size: String,
    pub model: String,
    pub fstype: String,
    pub label: String,
    pub mountpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkgInspectionSummary {
    pub filename: String,
    pub size_bytes: u64,
    pub is_install_assistant: bool,
    pub entry_count: usize,
    pub preview_entries: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct LsblkRoot {
    blockdevices: Option<Vec<LsblkNode>>,
}

#[derive(Debug, Deserialize)]
struct LsblkNode {
    name: Option<String>,
    size: Option<String>,
    tran: Option<String>,
    rm: Option<bool>,
    model: Option<String>,
    fstype: Option<String>,
    label: Option<String>,
    mountpoints: Option<Vec<Option<String>>>,
    children: Option<Vec<LsblkNode>>,
}

/// Parse `lsblk -J -o NAME,SIZE,TRAN,RM,MODEL,FSTYPE,LABEL,MOUNTPOINTS` and return ONLY removable USB drives.
/// Internal NVMe/SATA system disks are strictly excluded.
pub fn parse_removable_usb_drives(lsblk_json: &str) -> Result<Vec<RemovableUsbDrive>, AppError> {
    let root: LsblkRoot =
        serde_json::from_str(lsblk_json).map_err(|e| AppError::MalformedJson(e.to_string()))?;
    let mut drives = Vec::new();

    for dev in root.blockdevices.unwrap_or_default() {
        let is_usb = dev
            .tran
            .as_deref()
            .map(|t| t.eq_ignore_ascii_case("usb"))
            .unwrap_or(false);
        let is_rm = dev.rm.unwrap_or(false);
        if !(is_usb && is_rm) {
            continue;
        }
        let dev_name = dev.name.unwrap_or_else(|| "unknown".into());
        let dev_model = dev
            .model
            .unwrap_or_else(|| "USB Storage".into())
            .trim()
            .to_string();
        let dev_size = dev.size.unwrap_or_else(|| "?".into());

        if let Some(children) = dev.children {
            if !children.is_empty() {
                for ch in children {
                    let mp = ch
                        .mountpoints
                        .unwrap_or_default()
                        .into_iter()
                        .flatten()
                        .next()
                        .unwrap_or_else(|| "Not mounted".into());
                    drives.push(RemovableUsbDrive {
                        name: format!("/dev/{}", ch.name.unwrap_or_else(|| dev_name.clone())),
                        size: ch.size.unwrap_or_else(|| dev_size.clone()),
                        model: dev_model.clone(),
                        fstype: ch.fstype.unwrap_or_else(|| "-".into()),
                        label: ch.label.unwrap_or_else(|| "-".into()),
                        mountpoint: mp,
                    });
                }
                continue;
            }
        }

        let mp = dev
            .mountpoints
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .next()
            .unwrap_or_else(|| "Not mounted".into());
        drives.push(RemovableUsbDrive {
            name: format!("/dev/{dev_name}"),
            size: dev_size,
            model: dev_model,
            fstype: dev.fstype.unwrap_or_else(|| "-".into()),
            label: dev.label.unwrap_or_else(|| "-".into()),
            mountpoint: mp,
        });
    }

    Ok(drives)
}

pub fn list_removable_usb_drives() -> Result<Vec<RemovableUsbDrive>, AppError> {
    let out = run_safe_command(
        "lsblk",
        &[
            "-J",
            "-o",
            "NAME,SIZE,TRAN,RM,MODEL,FSTYPE,LABEL,MOUNTPOINTS",
        ],
        5,
    )?;
    parse_removable_usb_drives(&out.stdout)
}

/// Inspect a macOS `.pkg` file read-only via `bsdtar -tf` (never executes package scripts).
pub fn inspect_macos_pkg_readonly(path: &Path) -> Result<PkgInspectionSummary, AppError> {
    if !path.is_file() {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason: "PKG file does not exist.".into(),
        });
    }
    let size_bytes = std::fs::metadata(path)?.len();
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown.pkg")
        .to_string();
    let path_str = path.to_string_lossy();
    let out = run_safe_command("bsdtar", &["-tf", &path_str], 12)?;
    let entries: Vec<String> = out.stdout.lines().map(ToString::to_string).collect();
    let is_install_assistant = entries
        .iter()
        .any(|e| e.contains("InstallAssistant") || e.contains("SharedSupport.dmg"));

    Ok(PkgInspectionSummary {
        filename,
        size_bytes,
        is_install_assistant,
        entry_count: entries.len(),
        preview_entries: entries.into_iter().take(20).collect(),
    })
}

/// Generate the official Apple Mac-host commands to verify `InstallAssistant.pkg`
/// and build a legitimate bootable macOS USB installer via `createinstallmedia`.
pub fn generate_official_usb_commands(installer_app_name: &str, volume_name: &str) -> String {
    let clean_vol: String = volume_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .collect();
    let vol = if clean_vol.trim().is_empty() {
        "MyVolume"
    } else {
        clean_vol.trim()
    };
    let escaped_app = installer_app_name.replace(' ', "\\ ");
    let escaped_vol = vol.replace(' ', "\\ ");

    format!(
        "# Run on a compatible Mac host (e.g. MacBook Pro 2019 Intel)\n\
         # Note: Apple Silicon Macs (M1/M2/M3/M4) boot via iBoot + APFS-blessed createinstallmedia,\n\
         # NOT via an x86 PC/OpenCore EFI partition.\n\n\
         # 1. Verify Apple cryptographic signature of InstallAssistant.pkg:\n\
         pkgutil --check-signature InstallAssistant.pkg\n\n\
         # 2. Extract official installer app into /Applications:\n\
         sudo installer -pkg InstallAssistant.pkg -target /\n\n\
         # 3. Format a 32GB+ USB drive in Disk Utility as Mac OS Extended (Journaled) + GUID Partition Map,\n\
         #    named '{vol}', then run Apple's official createinstallmedia:\n\
         sudo /Applications/{escaped_app}/Contents/Resources/createinstallmedia \\\n\
           --volume /Volumes/{escaped_vol}"
    )
}
