//! Universal read-only Apple USB device inspector supporting iPhone, iPad, MacBook, Mac mini, iMac, and Mac Studio.
//! Uses `ideviceinfo` (Normal mode iOS/iPadOS), `irecovery -q` (DFU/Recovery mode Mac/iPhone/iPad), and `lsusb`.
//! Never fabricates device info and never performs bypass operations.

use crate::commands::safe_process::run_safe_command;
use crate::models::device::UsbConnectionState;
use crate::services::usb::enumerate_usb_devices;
use serde::{Deserialize, Serialize};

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
    pub source: String,
}

pub fn classify_product_family(product_type: &str) -> AppleDeviceFamily {
    let p = product_type.to_lowercase();
    if p.starts_with("iphone") || p.starts_with("ipad") || p.starts_with("ipod") {
        AppleDeviceFamily::IPhoneOrIPad
    } else if p.starts_with("macbook")
        || p.starts_with("mac14,2")
        || p.starts_with("mac15,")
        || p.starts_with("mac16,1")
    {
        AppleDeviceFamily::MacBook
    } else if p.starts_with("macmini")
        || p.starts_with("mac13,")
        || p.starts_with("mac14,3")
        || p.starts_with("mac14,12")
        || p.starts_with("mac16,10")
        || p.starts_with("imac")
        || p.contains("mac")
    {
        AppleDeviceFamily::MacMini
    } else {
        AppleDeviceFamily::OtherApple
    }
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
        .map(|u| {
            if u.len() > 14 {
                format!("{}...{}", &u[..8], &u[u.len() - 4..])
            } else {
                u.to_string()
            }
        })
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
        .map(|e| {
            if e.len() > 12 {
                format!("{}...{}", &e[..6], &e[e.len() - 4..])
            } else {
                e.to_string()
            }
        })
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
        source: "irecovery -q".into(),
    })
}

/// Detect any connected Apple USB device (iPhone, iPad, MacBook, Mac mini, etc.) read-only.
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

    // 3. Fallback to `lsusb` Apple vendor check (05ac:*)
    if let Ok(usb_devs) = enumerate_usb_devices(candidate_dfu_ids) {
        if let Some(apple) = usb_devs
            .iter()
            .find(|d| d.state == UsbConnectionState::CandidateDfu || d.vendor_id == "05ac")
        {
            let mode = if apple.vid_pid() == "05ac:1227" {
                "DFU Mode (05ac:1227 — run irecovery -q for exact model)"
            } else if apple.vid_pid() == "05ac:1281" {
                "Recovery Mode (05ac:1281)"
            } else {
                "Apple USB Device (Unidentified Model)"
            };
            return ConnectedAppleDevice {
                connected: true,
                family: AppleDeviceFamily::OtherApple,
                display_name: apple.description.clone(),
                product_type: "Unverified (USB ID only)".into(),
                os_version: "Unavailable via lsusb".into(),
                connection_mode: mode.into(),
                hardware_ids: format!("USB ID: {}", apple.vid_pid()),
                usb_summary: format!(
                    "Bus {} Dev {} ({})",
                    apple.bus,
                    apple.device,
                    apple.vid_pid()
                ),
                source: "lsusb".into(),
            };
        }
    }

    ConnectedAppleDevice {
        connected: false,
        family: AppleDeviceFamily::Disconnected,
        display_name: "No Apple USB Device Connected".into(),
        product_type: "Plug in iPhone, iPad, MacBook, or Mac mini via USB".into(),
        os_version: "—".into(),
        connection_mode: "Disconnected".into(),
        hardware_ids: "Waiting for Apple USB device (Vendor 05ac)...".into(),
        usb_summary: "No Apple USB device found".into(),
        source: "none".into(),
    }
}
