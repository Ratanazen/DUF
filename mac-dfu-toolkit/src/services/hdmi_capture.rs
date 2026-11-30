//! Read-only V4L2 video input discovery, DRM HDMI-out port inspection, and streaming MJPEG
//! frame extraction for viewing a Mac's HDMI output inside DFU Studio via a USB HDMI Capture Card.
//!
//! Note: Standard laptop/PC built-in HDMI ports (`card*-HDMI-A-*`) are hardware OUTPUT-only.
//! Viewing a Mac mini's HDMI screen on a Linux host requires a USB HDMI Capture Card (UVC `/dev/video*`).

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCaptureDevice {
    pub dev_path: String,
    pub name: String,
    pub sysfs_index: u32,
    pub is_hdmi_capture_card: bool,
    pub accessible: bool,
    pub permission_note: String,
}

impl VideoCaptureDevice {
    pub fn display_label(&self) -> String {
        let kind = if self.is_hdmi_capture_card {
            "HDMI Capture Card"
        } else {
            "Camera / Webcam"
        };
        let access = if self.accessible { "OK" } else { "NO ACCESS" };
        format!("{} — {} [{} · {}]", self.dev_path, self.name, kind, access)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrmHdmiPort {
    pub name: String,
    pub status: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VideoToolsAvailability {
    pub ffmpeg: bool,
    pub mpv: bool,
    pub v4l2_ctl: bool,
}

/// Classify whether a V4L2 device name looks like a USB HDMI capture card rather than a laptop webcam.
pub fn is_likely_hdmi_capture_card(name: &str) -> bool {
    let low = name.to_lowercase();
    let webcam_hints = [
        "webcam",
        "integrated camera",
        "built-in",
        "ir camera",
        "facetime",
    ];
    if webcam_hints.iter().any(|h| low.contains(h)) {
        return false;
    }
    let capture_hints = [
        "hdmi",
        "capture",
        "cam link",
        "camlink",
        "elgato",
        "macrosilicon",
        "ms2109",
        "ms2130",
        "usb video",
        "ugreen",
        "hagibis",
        "shadowcast",
        "avermedia",
        "blackmagic",
        "magewell",
        "mirabox",
        "grabber",
        "uvc hdmi",
    ];
    capture_hints.iter().any(|h| low.contains(h))
}

fn video_node_number(node_name: &str) -> u32 {
    node_name
        .strip_prefix("video")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(u32::MAX)
}

/// Enumerate real V4L2 capture streams (filtering out metadata-only `index != 0` sibling nodes).
pub fn list_video_capture_devices_in(
    sysfs_v4l_root: &Path,
    dev_root: &Path,
) -> Vec<VideoCaptureDevice> {
    let Ok(entries) = fs::read_dir(sysfs_v4l_root) else {
        return Vec::new();
    };
    let mut devices = Vec::new();

    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.starts_with("video") {
            continue;
        }
        let p = entry.path();
        let sysfs_index = fs::read_to_string(p.join("index"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        // V4L2 exposes metadata-only sibling nodes at index >= 1 (e.g. /dev/video1 for /dev/video0).
        if sysfs_index != 0 {
            continue;
        }
        let name = fs::read_to_string(p.join("name"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("V4L2 Video Device ({fname})"));
        let dev_node = dev_root.join(&fname);
        let dev_path = dev_node.display().to_string();

        let (accessible, permission_note) = if !dev_node.exists() {
            (false, "Device node not present".into())
        } else {
            match OpenOptions::new().read(true).write(true).open(&dev_node) {
                Ok(_) => (true, "Read/Write video capture access OK".into()),
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => (
                    false,
                    "Permission denied (ensure user is in 'video' group or active logind seat)"
                        .into(),
                ),
                Err(e) => (false, format!("Cannot open video node: {e}")),
            }
        };

        let is_hdmi_capture_card = is_likely_hdmi_capture_card(&name);
        devices.push(VideoCaptureDevice {
            dev_path,
            name,
            sysfs_index,
            is_hdmi_capture_card,
            accessible,
            permission_note,
        });
    }

    // Prioritize USB HDMI Capture Cards first, then sort numerically by /dev/videoN
    devices.sort_by_key(|d| {
        let num = Path::new(&d.dev_path)
            .file_name()
            .and_then(|s| s.to_str())
            .map(video_node_number)
            .unwrap_or(u32::MAX);
        (!d.is_hdmi_capture_card, num)
    });
    devices
}

pub fn list_video_capture_devices() -> Vec<VideoCaptureDevice> {
    list_video_capture_devices_in(Path::new("/sys/class/video4linux"), Path::new("/dev"))
}

/// Inspect built-in host GPU HDMI output connectors (these are OUTPUT-only on laptops/PCs).
pub fn list_drm_hdmi_ports_in(drm_root: &Path) -> Vec<DrmHdmiPort> {
    let Ok(entries) = fs::read_dir(drm_root) else {
        return Vec::new();
    };
    let mut ports = Vec::new();
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.contains("HDMI") {
            continue;
        }
        let status = fs::read_to_string(entry.path().join("status"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".into());
        ports.push(DrmHdmiPort {
            name: fname,
            status,
        });
    }
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    ports
}

pub fn list_drm_hdmi_ports() -> Vec<DrmHdmiPort> {
    list_drm_hdmi_ports_in(Path::new("/sys/class/drm"))
}

fn command_in_path(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn check_video_tools_available() -> VideoToolsAvailability {
    VideoToolsAvailability {
        ffmpeg: command_in_path("ffmpeg"),
        mpv: command_in_path("mpv"),
        v4l2_ctl: command_in_path("v4l2-ctl"),
    }
}

/// Extract all complete JPEG frames (`0xFF 0xD8` .. `0xFF 0xD9`) from a streaming MJPEG byte buffer.
/// Retains any incomplete trailing frame bytes for the next read chunk and caps memory safely.
pub fn extract_complete_jpegs(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    const MAX_BUFFER_BYTES: usize = 8 * 1024 * 1024;
    let mut frames = Vec::new();

    loop {
        // Locate JPEG SOI marker: 0xFF 0xD8
        let Some(soi) = buf.windows(2).position(|w| w == [0xFF, 0xD8]) else {
            if buf.len() > 1 {
                // Keep final byte in case it is 0xFF before 0xD8 in next chunk
                let last = *buf.last().unwrap_or(&0);
                buf.clear();
                if last == 0xFF {
                    buf.push(0xFF);
                }
            }
            break;
        };
        if soi > 0 {
            buf.drain(..soi);
        }
        // Locate JPEG EOI marker: 0xFF 0xD9 after SOI
        let Some(eoi_rel) = buf[2..].windows(2).position(|w| w == [0xFF, 0xD9]) else {
            if buf.len() > MAX_BUFFER_BYTES {
                buf.clear();
            }
            break;
        };
        let frame_end = 2 + eoi_rel + 2;
        let frame = buf.drain(..frame_end).collect::<Vec<u8>>();
        frames.push(frame);
    }

    frames
}
