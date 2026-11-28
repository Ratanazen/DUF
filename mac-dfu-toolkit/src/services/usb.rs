//! Read-only USB enumeration using `lsusb` with `/sys/bus/usb/devices` fallback.
//! Treats `05ac:1227` and `05ac:1281` as configurable candidate DFU/Recovery IDs,
//! NEVER as proof of exact Mac model or Linux restore compatibility.

use crate::commands::safe_process::run_safe_command;
use crate::errors::AppError;
use crate::models::device::{UsbConnectionState, UsbDeviceInfo};
use chrono::Utc;
use std::fs;
use std::path::Path;

pub fn parse_lsusb_output(raw: &str, candidate_dfu_ids: &[String]) -> Vec<UsbDeviceInfo> {
    let now = Utc::now();
    let normalized_candidates: Vec<String> = candidate_dfu_ids
        .iter()
        .map(|s| s.trim().to_lowercase())
        .collect();

    let mut result = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("Bus ") {
            continue;
        }
        // Expected format: Bus 001 Device 002: ID 05ac:1281 Apple, Inc. ...
        let Some((left, right)) = trimmed.split_once(": ID ") else {
            continue;
        };
        let mut left_parts = left.split_whitespace();
        let bus = left_parts.nth(1).unwrap_or("000").to_string();
        let device = left_parts.nth(1).unwrap_or("000").to_string();

        let mut right_parts = right.splitn(2, char::is_whitespace);
        let vid_pid = right_parts.next().unwrap_or("").to_lowercase();
        let desc = right_parts.next().unwrap_or("").trim().to_string();
        let Some((vid, pid)) = vid_pid.split_once(':') else {
            continue;
        };

        let is_candidate = normalized_candidates.iter().any(|c| c == &vid_pid);
        let (state, hint) = if is_candidate {
            (
                UsbConnectionState::CandidateDfu,
                format!(
                    "Candidate Apple DFU/Recovery USB ID ({vid_pid}). Does NOT prove exact Mac model or Linux restore support."
                ),
            )
        } else if vid == "05ac" {
            (
                UsbConnectionState::AppleOther,
                "Apple USB device detected (not matching configured DFU candidate IDs).".into(),
            )
        } else {
            (
                UsbConnectionState::Standard,
                "Standard host USB device.".into(),
            )
        };

        result.push(UsbDeviceInfo {
            bus,
            device,
            vendor_id: vid.to_string(),
            product_id: pid.to_string(),
            description: desc,
            state,
            detected_at: now,
            diagnostic_hint: hint,
        });
    }
    result
}

/// Read-only sysfs fallback if `lsusb` is missing.
pub fn scan_sysfs_usb(sysfs_root: &Path, candidate_dfu_ids: &[String]) -> Vec<UsbDeviceInfo> {
    let now = Utc::now();
    let normalized_candidates: Vec<String> = candidate_dfu_ids
        .iter()
        .map(|s| s.trim().to_lowercase())
        .collect();

    let Ok(entries) = fs::read_dir(sysfs_root) else {
        return Vec::new();
    };

    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(vid) = fs::read_to_string(p.join("idVendor")) else {
            continue;
        };
        let Ok(pid) = fs::read_to_string(p.join("idProduct")) else {
            continue;
        };
        let vid = vid.trim().to_lowercase();
        let pid = pid.trim().to_lowercase();
        let vid_pid = format!("{vid}:{pid}");
        let bus = fs::read_to_string(p.join("busnum"))
            .map(|s| format!("{:03}", s.trim().parse::<u32>().unwrap_or(0)))
            .unwrap_or_else(|_| "000".into());
        let dev = fs::read_to_string(p.join("devnum"))
            .map(|s| format!("{:03}", s.trim().parse::<u32>().unwrap_or(0)))
            .unwrap_or_else(|_| "000".into());
        let product = fs::read_to_string(p.join("product"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "USB Device (sysfs)".into());

        let is_candidate = normalized_candidates.iter().any(|c| c == &vid_pid);
        let (state, hint) = if is_candidate {
            (
                UsbConnectionState::CandidateDfu,
                format!("Candidate Apple DFU/Recovery USB ID ({vid_pid}) via sysfs."),
            )
        } else if vid == "05ac" {
            (
                UsbConnectionState::AppleOther,
                "Apple USB device via sysfs.".into(),
            )
        } else {
            (
                UsbConnectionState::Standard,
                "Standard host USB device.".into(),
            )
        };

        devices.push(UsbDeviceInfo {
            bus,
            device: dev,
            vendor_id: vid,
            product_id: pid,
            description: product,
            state,
            detected_at: now,
            diagnostic_hint: hint,
        });
    }
    devices
}

pub fn enumerate_usb_devices(candidate_dfu_ids: &[String]) -> Result<Vec<UsbDeviceInfo>, AppError> {
    match run_safe_command("lsusb", &[], 5) {
        Ok(out) => Ok(parse_lsusb_output(&out.stdout, candidate_dfu_ids)),
        Err(AppError::CommandNotFound { .. }) => {
            let sysfs = Path::new("/sys/bus/usb/devices");
            if sysfs.is_dir() {
                Ok(scan_sysfs_usb(sysfs, candidate_dfu_ids))
            } else {
                Err(AppError::CommandNotFound {
                    command: "lsusb".into(),
                })
            }
        }
        Err(e) => Err(e),
    }
}
