//! Universal read-only Apple USB device inspector supporting iPhone, iPad, MacBook, Mac mini, iMac, and Mac Studio.
//! Combines `irecovery -q` (DFU/Recovery), `ideviceinfo` (Normal iOS/iPadOS), live Linux sysfs USB descriptors
//! (`/sys/bus/usb/devices/*/idVendor,idProduct,manufacturer,product,serial,bcdDevice,speed`), and `lsusb`.
//! Never fabricates device info and never performs bypass operations.

use crate::commands::safe_process::run_safe_command;
use crate::models::device::UsbConnectionState;
use crate::services::usb::enumerate_usb_devices;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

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
            "DFU Mode (05ac:1227)",
            "Device is in DFU Mode. Verify exact model with `irecovery -q` or use Finder on a Mac host (choose Revive Mac first).",
        ),
        "1281" => (
            "Recovery Mode (05ac:1281)",
            "Device is in Recovery Mode (not DFU). For DFU Revive/Restore, enter DFU mode (05ac:1227).",
        ),
        "1901" => (
            "Booted / recoveryOS Mac USB Mode (05ac:1901 — NOT DFU)",
            "Mac is connected over USB in Booted/recoveryOS mode (CDC-NCM). To enter DFU Mode (05ac:1227): unplug power 10s, hold Power while reconnecting power, hold ~3s until amber light appears.",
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

        let family = classify_product_family(&product);
        let (mode_label, guidance) = describe_apple_pid(&pid);

        let product_type = if product.to_lowercase().contains("mac mini")
            && bcd_device.as_deref() == Some("0901")
        {
            "Macmini9,1 (USB bcdDevice 0901)".to_string()
        } else if let Some(ref bcd) = bcd_device {
            format!("{product} (USB ID 05ac:{pid}, bcdDevice {bcd})")
        } else {
            format!("{product} (USB ID 05ac:{pid})")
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
        });
    }

    // Prioritize DFU (1227), Recovery (1281), and Mac (1901) first
    devices.sort_by_key(|d| {
        if d.hardware_ids.contains("05ac:1227") {
            0
        } else if d.hardware_ids.contains("05ac:1281") {
            1
        } else if d.hardware_ids.contains("05ac:1901") {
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

/// List all connected Apple devices for the Apple Configurator-style multi-device canvas.
pub fn list_connected_apple_devices(candidate_dfu_ids: &[String]) -> Vec<ConnectedAppleDevice> {
    let mut list = list_all_apple_sysfs_in(Path::new("/sys/bus/usb/devices"));
    // Enrich if `irecovery -q` returns exact DFU details
    if let Ok(out) = run_safe_command("irecovery", &["-q"], 3) {
        if let Some(dfu_dev) = parse_irecovery_device(&out.stdout) {
            list.retain(|d| !d.hardware_ids.contains("05ac:1227"));
            list.insert(0, dfu_dev);
        }
    }
    if list.is_empty() {
        let single = inspect_connected_apple_device(candidate_dfu_ids);
        if single.connected {
            list.push(single);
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

    Some(ConnectedAppleDevice {
        connected: true,
        family,
        display_name: name.unwrap_or_else(|| format!("{} ({})", family.label(), ptype)),
        product_type: ptype,
        os_version: "Not readable in DFU/Recovery Mode over USB".into(),
        connection_mode: mode.unwrap_or_else(|| "DFU / Recovery".into()),
        hardware_ids: format!(
            "CPID: {} · BDID: {} · ECID: {}",
            cpid.as_deref().unwrap_or("-"),
            bdid.as_deref().unwrap_or("-"),
            ecid_short
        ),
        usb_summary: "Apple DFU / Recovery USB".into(),
        mode_guidance: "Device verified via irecovery -q. Prefer Finder Revive Mac on a host Mac."
            .into(),
        source: "irecovery -q".into(),
    })
}

/// Detect any connected Apple USB device (Mac mini, MacBook, iPhone, iPad) read-only.
pub fn inspect_connected_apple_device(candidate_dfu_ids: &[String]) -> ConnectedAppleDevice {
    // 1. Check DFU / Recovery mode first via `irecovery -q`
    if let Ok(out) = run_safe_command("irecovery", &["-q"], 4) {
        if let Some(dev) = parse_irecovery_device(&out.stdout) {
            return dev;
        }
    }

    // 2. Check Normal mode iOS/iPadOS via `ideviceinfo`
    if let Ok(out) = run_safe_command("ideviceinfo", &[], 4) {
        if let Some(dev) = parse_ideviceinfo_output(&out.stdout) {
            return dev;
        }
    }

    // 3. Read live Linux sysfs descriptors directly (detects Mac mini 05ac:1901, MacBooks, DFU 1227, Recovery 1281, etc.)
    let sysfs = Path::new("/sys/bus/usb/devices");
    if sysfs.is_dir() {
        if let Some(dev) = inspect_apple_sysfs_in(sysfs) {
            return dev;
        }
    }

    // 4. Fallback to `lsusb` Apple vendor check (05ac:*)
    if let Ok(usb_devs) = enumerate_usb_devices(candidate_dfu_ids) {
        if let Some(apple) = usb_devs
            .iter()
            .find(|d| d.state == UsbConnectionState::CandidateDfu || d.vendor_id == "05ac")
        {
            let family = classify_product_family(&apple.description);
            let (mode_label, guidance) = describe_apple_pid(&apple.product_id);
            return ConnectedAppleDevice {
                connected: true,
                family,
                display_name: apple.description.clone(),
                product_type: format!("{} (USB ID {})", apple.description, apple.vid_pid()),
                os_version: "Unavailable via lsusb".into(),
                connection_mode: mode_label.to_string(),
                hardware_ids: format!("USB ID: {}", apple.vid_pid()),
                usb_summary: format!(
                    "Bus {} Dev {} ({})",
                    apple.bus,
                    apple.device,
                    apple.vid_pid()
                ),
                mode_guidance: guidance.to_string(),
                source: "lsusb".into(),
            };
        }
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
    }
}
