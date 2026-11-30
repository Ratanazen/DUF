//! Universal read-only Apple USB device inspector supporting iPhone, iPad, MacBook, Mac mini, iMac, and Mac Studio.
//! Combines `irecovery -q` (DFU/Recovery), `ideviceinfo` (Normal iOS/iPadOS), live Linux sysfs USB descriptors
//! (`/sys/bus/usb/devices/*/idVendor,idProduct,manufacturer,product,serial,bcdDevice,speed`), and `lsusb`.
//! Never fabricates device info and never performs bypass operations.

use crate::commands::safe_process::run_safe_command;
use crate::models::device::UsbConnectionState;
use crate::models::diagnostic::CheckState;
use crate::services::usb::enumerate_usb_devices;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceSortOrder {
    ModePriority,
    NameAsc,
    UsbIdAsc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbNodeAccessInfo {
    pub node_path: Option<String>,
    pub exists: bool,
    pub open_rw: bool,
    pub permission_denied: bool,
    pub mode_octal: Option<String>,
    pub owner_uid: Option<u32>,
    pub group_gid: Option<u32>,
    pub diagnostic_message: String,
    pub remediation_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticStateItem {
    pub state: CheckState,
    pub summary: String,
}

/// Four strictly separate diagnostic states (never conflated):
/// 1) USB detected, 2) USB accessible (R/W), 3) DFU verified (protocol-confirmed), 4) Restore supported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDiagnosticStates {
    pub usb_detected: DiagnosticStateItem,
    pub usb_accessible: DiagnosticStateItem,
    pub dfu_verified: DiagnosticStateItem,
    pub restore_supported: DiagnosticStateItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveDfuWatchStatus {
    pub usb_connected: bool,
    pub is_dfu_mode: bool,
    pub is_dfu_verified: bool,
    pub is_recovery_mode: bool,
    pub is_booted_mac_usb: bool,
    pub usb_node_path: Option<String>,
    pub usb_open_rw: bool,
    pub permission_denied: bool,
    pub usb_permission_note: String,
    pub usb_access: UsbNodeAccessInfo,
    pub states: DeviceDiagnosticStates,
    pub badge_css: String,
    pub headline: String,
    pub detail: String,
}

/// Inspect exact USB device node permissions, mode, UID/GID, and R/W openability.
pub fn inspect_usb_node_access_at(node: &Path) -> UsbNodeAccessInfo {
    let node_str = node.display().to_string();
    if !node.exists() {
        return UsbNodeAccessInfo {
            node_path: Some(node_str),
            exists: false,
            open_rw: false,
            permission_denied: false,
            mode_octal: None,
            owner_uid: None,
            group_gid: None,
            diagnostic_message: "USB device node not present".into(),
            remediation_hint: "Reconnect the USB cable and click Refresh.".into(),
        };
    }

    #[cfg(unix)]
    let (mode_octal, owner_uid, group_gid) = fs::metadata(node)
        .map(|m| {
            (
                Some(format!("{:04o}", m.mode() & 0o7777)),
                Some(m.uid()),
                Some(m.gid()),
            )
        })
        .unwrap_or((None, None, None));
    #[cfg(not(unix))]
    let (mode_octal, owner_uid, group_gid) = (None, None, None);

    let meta_summary = match (&mode_octal, owner_uid, group_gid) {
        (Some(m), Some(u), Some(g)) => format!("mode={m} uid={u} gid={g}"),
        _ => "metadata unavailable".into(),
    };

    match OpenOptions::new().read(true).write(true).open(node) {
        Ok(_) => UsbNodeAccessInfo {
            node_path: Some(node_str.clone()),
            exists: true,
            open_rw: true,
            permission_denied: false,
            mode_octal,
            owner_uid,
            group_gid,
            diagnostic_message: format!(
                "USB Open: YES (Read/Write access OK on {node_str}, {meta_summary})"
            ),
            remediation_hint: "Least-privilege R/W USB access verified.".into(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => UsbNodeAccessInfo {
            node_path: Some(node_str.clone()),
            exists: true,
            open_rw: false,
            permission_denied: true,
            mode_octal,
            owner_uid,
            group_gid,
            diagnostic_message: format!(
                "USB Open: PERMISSION DENIED for R/W on {node_str} ({meta_summary})"
            ),
            remediation_hint: "Install least-privilege udev rule 70-dfu-studio-apple-usb.rules (TAG+=\"uaccess\" before 73-seat-late.rules; preserves usbmuxd, no MODE=\"0666\"): sudo ./scripts/install-udev-rule.sh — then reconnect USB & click Refresh.".into(),
        },
        Err(e) => UsbNodeAccessInfo {
            node_path: Some(node_str.clone()),
            exists: true,
            open_rw: false,
            permission_denied: false,
            mode_octal,
            owner_uid,
            group_gid,
            diagnostic_message: format!("USB Open: NO on {node_str} ({meta_summary}: {e})"),
            remediation_hint: "Verify USB cable connection and kernel usbcore logs.".into(),
        },
    }
}

/// Check read/write access on a specific USB device node path (testable with mock files).
/// Returns `(open_rw, permission_denied, human_note)`.
pub fn check_usb_node_rw_at(node: &Path) -> (bool, bool, String) {
    let info = inspect_usb_node_access_at(node);
    (
        info.open_rw,
        info.permission_denied,
        info.diagnostic_message,
    )
}

fn check_usb_node_rw(bus: &str, dev: &str) -> UsbNodeAccessInfo {
    let Ok(b) = bus.parse::<u32>() else {
        return UsbNodeAccessInfo {
            node_path: None,
            exists: false,
            open_rw: false,
            permission_denied: false,
            mode_octal: None,
            owner_uid: None,
            group_gid: None,
            diagnostic_message: "USB device node path unknown".into(),
            remediation_hint: "Reconnect device and refresh USB enumeration.".into(),
        };
    };
    let Ok(d) = dev.parse::<u32>() else {
        return UsbNodeAccessInfo {
            node_path: None,
            exists: false,
            open_rw: false,
            permission_denied: false,
            mode_octal: None,
            owner_uid: None,
            group_gid: None,
            diagnostic_message: "USB device node path unknown".into(),
            remediation_hint: "Reconnect device and refresh USB enumeration.".into(),
        };
    };
    let node_str = format!("/dev/bus/usb/{b:03}/{d:03}");
    inspect_usb_node_access_at(Path::new(&node_str))
}

fn parse_bus_dev_from_summary(usb_summary: &str) -> Option<(&str, &str)> {
    let tokens: Vec<&str> = usb_summary.split_whitespace().collect();
    let bus_pos = tokens.iter().position(|&t| t == "Bus")?;
    let dev_pos = tokens.iter().position(|&t| t == "Dev")?;
    let bus = tokens.get(bus_pos + 1).copied()?;
    let dev = tokens.get(dev_pos + 1).copied()?;
    Some((bus, dev))
}

/// Build the 4 strictly independent diagnostic states for a device snapshot.
pub fn build_device_diagnostic_states(
    dev: Option<&ConnectedAppleDevice>,
    access: &UsbNodeAccessInfo,
) -> DeviceDiagnosticStates {
    let restore_supported = DiagnosticStateItem {
        state: CheckState::Blocked,
        summary: "BLOCKED — Linux Apple Silicon (Macmini9,1) restoration is unverified/unsupported; use Apple Finder (macOS 14+) or Apple Configurator 2 on a Mac host (https://support.apple.com/en-us/108900). Activation Lock bypass is NOT supported.".into(),
    };

    let Some(dev) = dev.filter(|d| d.connected) else {
        return DeviceDiagnosticStates {
            usb_detected: DiagnosticStateItem {
                state: CheckState::NotTested,
                summary: "NO — No Apple USB device (05ac:*) detected.".into(),
            },
            usb_accessible: DiagnosticStateItem {
                state: CheckState::NotTested,
                summary: "N/A — No Apple USB device node to open.".into(),
            },
            dfu_verified: DiagnosticStateItem {
                state: CheckState::NotTested,
                summary: "NO — No device connected.".into(),
            },
            restore_supported,
        };
    };

    let usb_detected = DiagnosticStateItem {
        state: CheckState::Pass,
        summary: format!(
            "YES — {} ({} · {})",
            dev.display_name, dev.hardware_ids, dev.usb_summary
        ),
    };

    let usb_accessible = if access.open_rw {
        DiagnosticStateItem {
            state: CheckState::Pass,
            summary: access.diagnostic_message.clone(),
        }
    } else if access.permission_denied {
        DiagnosticStateItem {
            state: CheckState::Blocked,
            summary: format!(
                "{} — {}",
                access.diagnostic_message, access.remediation_hint
            ),
        }
    } else {
        DiagnosticStateItem {
            state: CheckState::Warning,
            summary: access.diagnostic_message.clone(),
        }
    };

    let dfu_verified = if dev.is_dfu_verified() {
        DiagnosticStateItem {
            state: CheckState::Pass,
            summary: format!(
                "VERIFIED — Confirmed DFU protocol response via {} (PRODUCT={})",
                dev.source, dev.product_type
            ),
        }
    } else if dev.is_dfu_candidate_usb() {
        DiagnosticStateItem {
            state: CheckState::Warning,
            summary: "CANDIDATE ONLY — USB ID 05ac:1227 detected, but DFU identity is NOT yet verified by irecovery -q (check USB permission or run irecovery -q).".into(),
        }
    } else if dev.is_recovery_mode() {
        DiagnosticStateItem {
            state: CheckState::Warning,
            summary: "NO — Recovery Mode (05ac:1281), NOT DFU Mode.".into(),
        }
    } else if dev.is_booted_mac_usb() {
        DiagnosticStateItem {
            state: CheckState::Warning,
            summary: "NO — Booted / recoveryOS Mac USB Mode (05ac:1901 CDC-NCM), NOT DFU Mode. Neither exact Mac model nor DFU state is proven by 05ac:1901 / bcdDevice alone.".into(),
        }
    } else {
        DiagnosticStateItem {
            state: CheckState::Warning,
            summary: format!("NO — Current USB state: {} (not DFU).", dev.connection_mode),
        }
    };

    DeviceDiagnosticStates {
        usb_detected,
        usb_accessible,
        dfu_verified,
        restore_supported,
    }
}

/// Evaluate the live DFU status banner from an already-detected primary Apple device
/// (avoids duplicate subprocess probes and stays 100% consistent with the device list).
pub fn evaluate_live_dfu_status(dev: Option<&ConnectedAppleDevice>) -> LiveDfuWatchStatus {
    let Some(dev) = dev.filter(|d| d.connected) else {
        let access = UsbNodeAccessInfo {
            node_path: None,
            exists: false,
            open_rw: false,
            permission_denied: false,
            mode_octal: None,
            owner_uid: None,
            group_gid: None,
            diagnostic_message: "USB Open: NO (No Apple USB device connected)".into(),
            remediation_hint: "Connect a data-capable USB-C cable to the leftmost Thunderbolt port on Mac mini M1.".into(),
        };
        let states = build_device_diagnostic_states(None, &access);
        return LiveDfuWatchStatus {
            usb_connected: false,
            is_dfu_mode: false,
            is_dfu_verified: false,
            is_recovery_mode: false,
            is_booted_mac_usb: false,
            usb_node_path: None,
            usb_open_rw: false,
            permission_denied: false,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access,
            states,
            badge_css: "dfu-banner-off".into(),
            headline: "NO MAC USB CONNECTED  |  DFU VERIFIED: NO  (មិនទាន់ភ្ជាប់ Mac តាម USB ទេ)".into(),
            detail: "Plug a data-capable USB-C cable into the leftmost Thunderbolt port (closest to Ethernet) on Mac mini M1.".into(),
        };
    };

    let access = if let Some(ref node) = dev.usb_node_path {
        let mut live = inspect_usb_node_access_at(Path::new(node));
        // If `irecovery -q` already succeeded on a mock/non-present test path, preserve verified open_rw
        if !live.exists && dev.usb_open_rw {
            live.open_rw = true;
            live.diagnostic_message = dev.usb_permission_note.clone();
        }
        live
    } else if let Some((bus, devnum)) = parse_bus_dev_from_summary(&dev.usb_summary) {
        check_usb_node_rw(bus, devnum)
    } else {
        UsbNodeAccessInfo {
            node_path: None,
            exists: false,
            open_rw: dev.usb_open_rw,
            permission_denied: dev.permission_denied,
            mode_octal: None,
            owner_uid: None,
            group_gid: None,
            diagnostic_message: dev.usb_permission_note.clone(),
            remediation_hint: "Verify USB device node and udev uaccess rules.".into(),
        }
    };

    let states = build_device_diagnostic_states(Some(dev), &access);
    let dfu_verified = dev.is_dfu_verified();
    let is_dfu_candidate = dev.is_dfu_mode();
    let is_rec = dev.is_recovery_mode();
    let is_1901 = dev.is_booted_mac_usb();

    if dfu_verified {
        LiveDfuWatchStatus {
            usb_connected: true,
            is_dfu_mode: true,
            is_dfu_verified: true,
            is_recovery_mode: false,
            is_booted_mac_usb: false,
            usb_node_path: access.node_path.clone(),
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access.clone(),
            states,
            badge_css: "dfu-banner-ok".into(),
            headline: format!(
                "DFU VERIFIED: YES (irecovery -q)  |  USB CONNECTED: YES  —  {} (ចូល DFU Mode រួចហើយ!)",
                dev.display_name
            ),
            detail: format!(
                "{} · {} · {}",
                dev.product_type, dev.usb_summary, access.diagnostic_message
            ),
        }
    } else if is_dfu_candidate {
        LiveDfuWatchStatus {
            usb_connected: true,
            is_dfu_mode: true,
            is_dfu_verified: false,
            is_recovery_mode: false,
            is_booted_mac_usb: false,
            usb_node_path: access.node_path.clone(),
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access.clone(),
            states,
            badge_css: "dfu-banner-warn".into(),
            headline: format!(
                "DFU CANDIDATE (05ac:1227 — NOT YET VERIFIED)  |  USB CONNECTED: YES  —  {}",
                dev.display_name
            ),
            detail: format!(
                "{} · {} · {}",
                dev.usb_summary, access.diagnostic_message, access.remediation_hint
            ),
        }
    } else if is_rec {
        LiveDfuWatchStatus {
            usb_connected: true,
            is_dfu_mode: false,
            is_dfu_verified: false,
            is_recovery_mode: true,
            is_booted_mac_usb: false,
            usb_node_path: access.node_path.clone(),
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access.clone(),
            states,
            badge_css: "dfu-banner-warn".into(),
            headline: format!(
                "DFU VERIFIED: NO (Recovery 05ac:1281)  |  USB CONNECTED: YES  —  {}",
                dev.display_name
            ),
            detail: format!(
                "In Recovery Mode, NOT DFU. {} · {}",
                dev.usb_summary, access.diagnostic_message
            ),
        }
    } else if is_1901 {
        LiveDfuWatchStatus {
            usb_connected: true,
            is_dfu_mode: false,
            is_dfu_verified: false,
            is_recovery_mode: false,
            is_booted_mac_usb: true,
            usb_node_path: access.node_path.clone(),
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access.clone(),
            states,
            badge_css: "dfu-banner-warn".into(),
            headline: format!(
                "DFU VERIFIED: NO (Booted Mac 05ac:1901)  |  USB CONNECTED: YES  —  {} (ភ្ជាប់ USB ហើយ តែមិនទាន់ចូល DFU ទេ)",
                dev.display_name
            ),
            detail: format!(
                "{} · {} · {} | {}",
                dev.usb_summary,
                access.diagnostic_message,
                if access.permission_denied {
                    access.remediation_hint.as_str()
                } else {
                    "To enter DFU: unplug power 10s -> hold Power while plugging in -> hold ~3s until amber light."
                },
                "Restore on Linux: BLOCKED (use Apple Finder on macOS 14+)"
            ),
        }
    } else {
        LiveDfuWatchStatus {
            usb_connected: true,
            is_dfu_mode: false,
            is_dfu_verified: false,
            is_recovery_mode: false,
            is_booted_mac_usb: false,
            usb_node_path: access.node_path.clone(),
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message.clone(),
            usb_access: access.clone(),
            states,
            badge_css: "dfu-banner-warn".into(),
            headline: format!(
                "DFU VERIFIED: NO  |  USB CONNECTED: YES  —  {}",
                dev.display_name
            ),
            detail: format!(
                "{} · {} · {}",
                dev.connection_mode, dev.usb_summary, access.diagnostic_message
            ),
        }
    }
}

/// Easy live check answering: (1) Is Mac USB connected? (2) Is USB open R/W? (3) Is it in DFU Mode or NOT?
pub fn check_live_dfu_status(candidate_dfu_ids: &[String]) -> LiveDfuWatchStatus {
    let devices = list_connected_apple_devices(candidate_dfu_ids);
    evaluate_live_dfu_status(devices.first())
}

/// Single-pass scan returning BOTH the live DFU banner status and full connected device list.
pub fn scan_apple_devices_snapshot(
    candidate_dfu_ids: &[String],
) -> (LiveDfuWatchStatus, Vec<ConnectedAppleDevice>) {
    let devices = list_connected_apple_devices(candidate_dfu_ids);
    let status = evaluate_live_dfu_status(devices.first());
    (status, devices)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppleDeviceFamily {
    MacMini,
    MacBook,
    IPhoneOrIPad,
    OtherApple,
    Disconnected,
}

impl AppleDeviceFamily {
    pub fn icon_filename(&self) -> &'static str {
        match self {
            Self::MacMini => "assets/mac-mini-hero.svg",
            Self::MacBook => "assets/macbook-hero.svg",
            Self::IPhoneOrIPad => "assets/iphone-hero.svg",
            Self::OtherApple | Self::Disconnected => "assets/mac-mini-hero.svg",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::MacMini => "Mac mini / Desktop Mac",
            Self::MacBook => "MacBook (Apple Silicon / Intel)",
            Self::IPhoneOrIPad => "iPhone / iPad",
            Self::OtherApple => "Apple USB Device",
            Self::Disconnected => "No Apple USB Device Connected",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedAppleDevice {
    pub connected: bool,
    pub family: AppleDeviceFamily,
    pub display_name: String,
    pub product_type: String,
    pub os_version: String,
    pub connection_mode: String,
    pub hardware_ids: String,
    pub usb_summary: String,
    pub mode_guidance: String,
    pub source: String,
    pub detected_at: DateTime<Utc>,
    pub model_inferred: bool,
    pub usb_node_path: Option<String>,
    pub usb_open_rw: bool,
    pub permission_denied: bool,
    pub usb_permission_note: String,
}

impl ConnectedAppleDevice {
    /// True ONLY when DFU mode was protocol-verified via `irecovery -q` (never from USB ID or `bcdDevice` alone).
    pub fn is_dfu_verified(&self) -> bool {
        let mode_lower = self.connection_mode.to_lowercase();
        self.source == "irecovery -q"
            && (mode_lower == "dfu"
                || mode_lower.starts_with("dfu ")
                || mode_lower.starts_with("dfu("))
    }

    /// True when raw USB descriptors show candidate DFU PID `05ac:1227` without `irecovery -q` verification.
    pub fn is_dfu_candidate_usb(&self) -> bool {
        !self.is_dfu_verified() && self.hardware_ids.contains("05ac:1227")
    }

    /// True when the device is either verified DFU (`irecovery -q`) or candidate DFU USB (`05ac:1227`).
    pub fn is_dfu_mode(&self) -> bool {
        self.is_dfu_verified() || self.is_dfu_candidate_usb()
    }

    /// True when the device is in Recovery Mode (`05ac:1281` or `irecovery -q` Recovery mode).
    pub fn is_recovery_mode(&self) -> bool {
        let mode_lower = self.connection_mode.to_lowercase();
        !self.is_dfu_mode()
            && (self.hardware_ids.contains("05ac:1281") || mode_lower.starts_with("recovery"))
    }

    /// True when the device is a booted / recoveryOS Mac connected over USB CDC-NCM (`05ac:1901`).
    pub fn is_booted_mac_usb(&self) -> bool {
        self.hardware_ids.contains("05ac:1901")
    }

    /// Stable key used to preserve UI selection across live background refreshes.
    pub fn stable_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.display_name, self.hardware_ids, self.usb_summary
        )
    }
}

/// Filter and sort detected Apple devices cleanly for the Devices Grid/List workspace.
pub fn filter_and_sort_devices(
    devices: &[ConnectedAppleDevice],
    query: &str,
    sort_order: DeviceSortOrder,
) -> Vec<ConnectedAppleDevice> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<ConnectedAppleDevice> = devices
        .iter()
        .filter(|d| {
            if q.is_empty() {
                return true;
            }
            d.display_name.to_lowercase().contains(&q)
                || d.product_type.to_lowercase().contains(&q)
                || d.connection_mode.to_lowercase().contains(&q)
                || d.hardware_ids.to_lowercase().contains(&q)
                || d.usb_summary.to_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    match sort_order {
        DeviceSortOrder::ModePriority => {
            out.sort_by_key(|d| {
                if d.is_dfu_mode() {
                    0
                } else if d.is_recovery_mode() {
                    1
                } else if d.is_booted_mac_usb() {
                    2
                } else {
                    3
                }
            });
        }
        DeviceSortOrder::NameAsc => {
            out.sort_by(|a, b| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            });
        }
        DeviceSortOrder::UsbIdAsc => {
            out.sort_by(|a, b| a.hardware_ids.cmp(&b.hardware_ids));
        }
    }
    out
}

pub fn classify_product_family(product_text: &str) -> AppleDeviceFamily {
    let p = product_text.to_lowercase();
    if p.contains("iphone") || p.contains("ipad") || p.contains("ipod") {
        AppleDeviceFamily::IPhoneOrIPad
    } else if p.contains("macbook")
        || p.starts_with("mac14,2")
        || p.starts_with("mac15,")
        || p.starts_with("mac16,1")
    {
        AppleDeviceFamily::MacBook
    } else if p.contains("mac mini")
        || p.starts_with("macmini")
        || p.starts_with("mac13,")
        || p.starts_with("mac14,3")
        || p.starts_with("mac14,12")
        || p.starts_with("mac16,10")
        || p.contains("imac")
        || p.contains("mac studio")
        || p.contains("mac")
    {
        AppleDeviceFamily::MacMini
    } else {
        AppleDeviceFamily::OtherApple
    }
}

fn mask_identifier(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= 8 {
        trimmed.to_string()
    } else {
        format!("{}...{}", &trimmed[..4], &trimmed[trimmed.len() - 4..])
    }
}

fn describe_apple_pid(pid: &str) -> (&'static str, &'static str) {
    match pid {
        "1227" => (
            "Candidate DFU USB ID (05ac:1227 — unverified)",
            "Candidate DFU USB ID detected. Verify exact model and DFU state with `irecovery -q` (requires USB uaccess permission). For official recovery, use Finder on a host Mac (macOS 14+): https://support.apple.com/en-us/108900",
        ),
        "1281" => (
            "Recovery Mode (05ac:1281 — NOT DFU)",
            "Device is in Recovery Mode (not DFU). For DFU Revive/Restore, enter DFU mode (05ac:1227).",
        ),
        "1901" => (
            "Booted / recoveryOS Mac USB Mode (05ac:1901 CDC-NCM — NOT DFU)",
            "Mac is connected over USB in Booted/recoveryOS mode (CDC-NCM), NOT DFU. Official desktop DFU steps (HT213662): unplug all other USB devices, connect a USB-C data cable (not Thunderbolt 3) to the DFU port (leftmost next to Ethernet on Mac mini M1), unplug power, hold Power while plugging power back in for up to 10s until DFU appears.",
        ),
        "1902" | "1905" => (
            "Mac Target / Share Disk USB Mode",
            "Mac is connected in Target/Share Disk mode over USB.",
        ),
        "12a8" => (
            "Normal iPhone USB Mode (05ac:12a8)",
            "iPhone detected in Normal mode. Unlock & tap 'Trust' on the iPhone for full ideviceinfo details.",
        ),
        "12ab" => (
            "Normal iPad USB Mode (05ac:12ab)",
            "iPad detected in Normal mode. Unlock & tap 'Trust' on the iPad for full ideviceinfo details.",
        ),
        _ => (
            "Apple USB Device",
            "Apple USB device detected via sysfs.",
        ),
    }
}

/// Inspect ALL connected Apple USB devices directly from Linux sysfs (`/sys/bus/usb/devices`).
/// Allows the Apple Configurator-style canvas to show multiple Apple devices simultaneously.
pub fn list_all_apple_sysfs_in(sysfs_root: &Path) -> Vec<ConnectedAppleDevice> {
    let Ok(entries) = fs::read_dir(sysfs_root) else {
        return Vec::new();
    };
    let mut devices = Vec::new();

    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(vid) = fs::read_to_string(p.join("idVendor")) else {
            continue;
        };
        if vid.trim().to_lowercase() != "05ac" {
            continue;
        }
        let pid = fs::read_to_string(p.join("idProduct"))
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_else(|_| "0000".into());
        let manufacturer = fs::read_to_string(p.join("manufacturer"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "Apple Inc.".into());
        let product = fs::read_to_string(p.join("product"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| format!("Apple USB Device (05ac:{pid})"));
        let serial = fs::read_to_string(p.join("serial"))
            .map(|s| s.trim().to_string())
            .ok()
            .filter(|s| !s.is_empty());
        let bcd_device = fs::read_to_string(p.join("bcdDevice"))
            .map(|s| s.trim().to_string())
            .ok()
            .filter(|s| !s.is_empty());
        let speed = fs::read_to_string(p.join("speed"))
            .map(|s| format!("{} Mbps", s.trim()))
            .unwrap_or_else(|_| "Unknown speed".into());
        let bus = fs::read_to_string(p.join("busnum"))
            .map(|s| format!("{:03}", s.trim().parse::<u32>().unwrap_or(0)))
            .unwrap_or_else(|_| "000".into());
        let dev = fs::read_to_string(p.join("devnum"))
            .map(|s| format!("{:03}", s.trim().parse::<u32>().unwrap_or(0)))
            .unwrap_or_else(|_| "000".into());

        let access = if bus != "000" && dev != "000" {
            check_usb_node_rw(&bus, &dev)
        } else {
            UsbNodeAccessInfo {
                node_path: None,
                exists: false,
                open_rw: false,
                permission_denied: false,
                mode_octal: None,
                owner_uid: None,
                group_gid: None,
                diagnostic_message: "USB device node path unknown".into(),
                remediation_hint: "Reconnect device and refresh USB enumeration.".into(),
            }
        };

        let family = classify_product_family(&product);
        let (mode_label, guidance) = describe_apple_pid(&pid);

        // Policy: NEVER infer exact Mac model identifier (e.g. Macmini9,1) or DFU state from bcdDevice alone.
        let product_type = if let Some(ref bcd) = bcd_device {
            format!(
                "{product} (raw USB 05ac:{pid}, bcdDevice {bcd} — exact Mac model unverified over raw USB)"
            )
        } else {
            format!("{product} (raw USB 05ac:{pid} — exact Mac model unverified over raw USB)")
        };

        let serial_display = serial
            .as_deref()
            .map(mask_identifier)
            .unwrap_or_else(|| "Unavailable".into());

        devices.push(ConnectedAppleDevice {
            connected: true,
            family,
            display_name: format!("{manufacturer} {product}"),
            product_type,
            os_version: if pid == "1901" {
                "macOS / recoveryOS active (run `sw_vers` on Mac to read exact version)".into()
            } else {
                "Not readable over raw USB descriptor".into()
            },
            connection_mode: mode_label.to_string(),
            hardware_ids: format!(
                "USB: 05ac:{pid} · Serial: {serial_display} · bcdDevice: {}",
                bcd_device.as_deref().unwrap_or("-")
            ),
            usb_summary: format!("Bus {bus} Dev {dev} ({speed})"),
            mode_guidance: guidance.to_string(),
            source: format!("sysfs ({})", p.display()),
            detected_at: Utc::now(),
            model_inferred: true,
            usb_node_path: access.node_path,
            usb_open_rw: access.open_rw,
            permission_denied: access.permission_denied,
            usb_permission_note: access.diagnostic_message,
        });
    }

    // Prioritize DFU (1227), Recovery (1281), and Mac (1901) first
    devices.sort_by_key(|d| {
        if d.is_dfu_mode() {
            0
        } else if d.is_recovery_mode() {
            1
        } else if d.is_booted_mac_usb() {
            2
        } else {
            3
        }
    });
    devices
}

/// Inspect live Apple USB descriptors directly from Linux sysfs (`/sys/bus/usb/devices`).
/// Read-only and works without root privileges.
pub fn inspect_apple_sysfs_in(sysfs_root: &Path) -> Option<ConnectedAppleDevice> {
    list_all_apple_sysfs_in(sysfs_root).into_iter().next()
}

/// Merge sysfs bus/dev/USB-node metadata into a protocol-verified `irecovery`/`ideviceinfo` device.
pub fn merge_sysfs_into_verified(
    verified: &mut ConnectedAppleDevice,
    sysfs_match: &ConnectedAppleDevice,
) {
    if !verified.hardware_ids.contains("05ac:") {
        if let Some(vid_pid_tok) = sysfs_match
            .hardware_ids
            .split_whitespace()
            .find(|t| t.starts_with("05ac:"))
        {
            verified.hardware_ids = format!("USB: {vid_pid_tok} · {}", verified.hardware_ids);
        }
    }
    if sysfs_match.usb_summary.contains("Bus ") {
        verified.usb_summary = sysfs_match.usb_summary.clone();
    }
    if verified.usb_node_path.is_none() {
        verified.usb_node_path = sysfs_match.usb_node_path.clone();
        verified.usb_open_rw = sysfs_match.usb_open_rw;
        verified.permission_denied = sysfs_match.permission_denied;
        verified.usb_permission_note = sysfs_match.usb_permission_note.clone();
    }
}

/// List all connected Apple devices for the Apple Configurator-style multi-device canvas.
pub fn list_connected_apple_devices(candidate_dfu_ids: &[String]) -> Vec<ConnectedAppleDevice> {
    let sysfs_root = Path::new("/sys/bus/usb/devices");
    let sysfs_readable = sysfs_root.is_dir();
    let mut list = if sysfs_readable {
        list_all_apple_sysfs_in(sysfs_root)
    } else {
        Vec::new()
    };

    let has_dfu_or_recovery = list.iter().any(|d| {
        d.is_dfu_mode()
            || d.is_recovery_mode()
            || candidate_dfu_ids
                .iter()
                .any(|cid| d.hardware_ids.contains(cid))
    });

    // Query `irecovery -q` only when a DFU/Recovery candidate is present (or sysfs is unavailable)
    if has_dfu_or_recovery || !sysfs_readable {
        if let Ok(out) = run_safe_command("irecovery", &["-q"], 3) {
            if let Some(mut dfu_dev) = parse_irecovery_device(&out.stdout) {
                if let Some(idx) = list
                    .iter()
                    .position(|d| d.is_dfu_mode() || d.is_recovery_mode())
                {
                    let sysfs_match = list.remove(idx);
                    merge_sysfs_into_verified(&mut dfu_dev, &sysfs_match);
                }
                list.insert(0, dfu_dev);
            }
        }
    }

    // Enrich Normal-mode iPhone/iPad if present in sysfs
    let has_ios_normal = list
        .iter()
        .any(|d| d.hardware_ids.contains("05ac:12a8") || d.hardware_ids.contains("05ac:12ab"));
    if has_ios_normal {
        if let Ok(out) = run_safe_command("ideviceinfo", &[], 3) {
            if let Some(mut ios_dev) = parse_ideviceinfo_output(&out.stdout) {
                if let Some(idx) = list.iter().position(|d| {
                    d.hardware_ids.contains("05ac:12a8") || d.hardware_ids.contains("05ac:12ab")
                }) {
                    let sysfs_match = list.remove(idx);
                    merge_sysfs_into_verified(&mut ios_dev, &sysfs_match);
                    list.insert(idx, ios_dev);
                }
            }
        }
    }

    // Fallback to `lsusb` only when sysfs returned nothing
    if list.is_empty() {
        if let Ok(usb_devs) = enumerate_usb_devices(candidate_dfu_ids) {
            for apple in usb_devs
                .into_iter()
                .filter(|d| d.state == UsbConnectionState::CandidateDfu || d.vendor_id == "05ac")
            {
                let family = classify_product_family(&apple.description);
                let (mode_label, guidance) = describe_apple_pid(&apple.product_id);
                let access = check_usb_node_rw(&apple.bus, &apple.device);
                list.push(ConnectedAppleDevice {
                    connected: true,
                    family,
                    display_name: apple.description.clone(),
                    product_type: format!(
                        "{} (raw USB {} — exact Mac model unverified via lsusb)",
                        apple.description,
                        apple.vid_pid()
                    ),
                    os_version: "Unavailable via lsusb".into(),
                    connection_mode: mode_label.to_string(),
                    hardware_ids: format!("USB: {}", apple.vid_pid()),
                    usb_summary: format!(
                        "Bus {} Dev {} ({})",
                        apple.bus,
                        apple.device,
                        apple.vid_pid()
                    ),
                    mode_guidance: guidance.to_string(),
                    source: "lsusb".into(),
                    detected_at: Utc::now(),
                    model_inferred: true,
                    usb_node_path: access.node_path,
                    usb_open_rw: access.open_rw,
                    permission_denied: access.permission_denied,
                    usb_permission_note: access.diagnostic_message,
                });
            }
        }
    }
    list
}

pub fn parse_ideviceinfo_output(raw: &str) -> Option<ConnectedAppleDevice> {
    let mut product_type = None;
    let mut product_name = None;
    let mut product_version = None;
    let mut build_version = None;
    let mut udid = None;
    let mut hw_model = None;

    for line in raw.lines() {
        if let Some((k, v)) = line.split_once(": ") {
            let val = v.trim().to_string();
            match k.trim() {
                "ProductType" => product_type = Some(val),
                "ProductName" => product_name = Some(val),
                "ProductVersion" => product_version = Some(val),
                "BuildVersion" => build_version = Some(val),
                "UniqueDeviceID" => udid = Some(val),
                "HardwareModel" => hw_model = Some(val),
                _ => {}
            }
        }
    }

    let ptype = product_type?;
    let family = classify_product_family(&ptype);
    let os_ver = match (product_name, product_version, build_version) {
        (Some(n), Some(v), Some(b)) => format!("{n} {v} ({b})"),
        (_, Some(v), Some(b)) => format!("{v} ({b})"),
        (_, Some(v), None) => v,
        _ => "Unknown OS Version".into(),
    };
    let udid_short = udid
        .as_deref()
        .map(mask_identifier)
        .unwrap_or_else(|| "Unavailable".into());

    Some(ConnectedAppleDevice {
        connected: true,
        family,
        display_name: format!("{} ({})", family.label(), ptype),
        product_type: ptype,
        os_version: os_ver,
        connection_mode: "Normal USB Mode".into(),
        hardware_ids: format!(
            "UDID: {} · Board: {}",
            udid_short,
            hw_model.as_deref().unwrap_or("-")
        ),
        usb_summary: "Apple USB Device (usbmuxd)".into(),
        mode_guidance: "Device connected and paired in Normal USB mode.".into(),
        source: "ideviceinfo".into(),
        detected_at: Utc::now(),
        model_inferred: false,
        usb_node_path: None,
        usb_open_rw: false,
        permission_denied: false,
        usb_permission_note: "Paired via usbmuxd".into(),
    })
}

pub fn parse_irecovery_device(raw: &str) -> Option<ConnectedAppleDevice> {
    let mut product = None;
    let mut name = None;
    let mut cpid = None;
    let mut bdid = None;
    let mut mode = None;
    let mut ecid = None;

    for line in raw.lines() {
        if let Some((k, v)) = line.split_once(": ") {
            let val = v.trim().to_string();
            match k.trim() {
                "PRODUCT" => product = Some(val),
                "NAME" => name = Some(val),
                "CPID" => cpid = Some(val),
                "BDID" => bdid = Some(val),
                "MODE" => mode = Some(val),
                "ECID" => ecid = Some(val),
                _ => {}
            }
        }
    }

    let ptype = product?;
    let family = classify_product_family(&ptype);
    let ecid_short = ecid
        .as_deref()
        .map(mask_identifier)
        .unwrap_or_else(|| "-".into());
    let mode_str = mode.unwrap_or_else(|| "DFU / Recovery".into());
    let vid_pid_hint = if mode_str.to_lowercase().contains("dfu") {
        "05ac:1227"
    } else if mode_str.to_lowercase().contains("recovery") {
        "05ac:1281"
    } else {
        "05ac:dfu"
    };

    Some(ConnectedAppleDevice {
        connected: true,
        family,
        display_name: name.unwrap_or_else(|| format!("{} ({})", family.label(), ptype)),
        product_type: ptype,
        os_version: "Not readable in DFU/Recovery Mode over USB".into(),
        connection_mode: mode_str,
        hardware_ids: format!(
            "USB: {} · CPID: {} · BDID: {} · ECID: {}",
            vid_pid_hint,
            cpid.as_deref().unwrap_or("-"),
            bdid.as_deref().unwrap_or("-"),
            ecid_short
        ),
        usb_summary: "Apple DFU / Recovery USB".into(),
        mode_guidance: "Device verified via irecovery -q. Prefer Finder Revive Mac on a host Mac."
            .into(),
        source: "irecovery -q".into(),
        detected_at: Utc::now(),
        model_inferred: false,
        usb_node_path: None,
        usb_open_rw: true,
        permission_denied: false,
        usb_permission_note: "USB Open: YES (irecovery -q succeeded)".into(),
    })
}

/// Detect primary connected Apple USB device (Mac mini, MacBook, iPhone, iPad) read-only.
pub fn inspect_connected_apple_device(candidate_dfu_ids: &[String]) -> ConnectedAppleDevice {
    if let Some(dev) = list_connected_apple_devices(candidate_dfu_ids)
        .into_iter()
        .next()
    {
        return dev;
    }

    ConnectedAppleDevice {
        connected: false,
        family: AppleDeviceFamily::Disconnected,
        display_name: "No Apple USB Device Connected".into(),
        product_type: "Plug in Mac mini, MacBook, iPhone, or iPad via USB".into(),
        os_version: "—".into(),
        connection_mode: "Disconnected".into(),
        hardware_ids: "Waiting for Apple USB device (Vendor 05ac)...".into(),
        usb_summary: "No Apple USB device found".into(),
        mode_guidance:
            "Connect a data-capable USB-C cable to the leftmost Thunderbolt port on Mac mini M1."
                .into(),
        source: "none".into(),
        detected_at: Utc::now(),
        model_inferred: true,
        usb_node_path: None,
        usb_open_rw: false,
        permission_denied: false,
        usb_permission_note: "USB Open: NO (No Apple USB device connected)".into(),
    }
}
