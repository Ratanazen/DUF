//! Integration tests for Mac Display (HDMI Capture Viewer) V4L2 discovery, DRM HDMI-OUT detection,
//! and streaming MJPEG frame extraction.

use mac_dfu_toolkit::services::hdmi_capture::{
    extract_complete_jpegs, is_likely_hdmi_capture_card, list_drm_hdmi_ports_in,
    list_video_capture_devices_in,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use tempfile::TempDir;

#[test]
fn test_v4l2_discovery_filters_metadata_and_prioritizes_hdmi_capture_card() {
    assert!(is_likely_hdmi_capture_card("USB3.0 HD Video Capture"));
    assert!(is_likely_hdmi_capture_card("Cam Link 4K: Cam Link 4K"));
    assert!(is_likely_hdmi_capture_card("MacroSilicon MS2109 HDMI"));
    assert!(!is_likely_hdmi_capture_card(
        "USB2.0 HD UVC WebCam: USB2.0 HD"
    ));
    assert!(!is_likely_hdmi_capture_card("Integrated Camera"));

    let tmp = TempDir::new().unwrap();
    let v4l_dir = tmp.path().join("v4l");
    let dev_dir = tmp.path().join("dev");
    fs::create_dir(&v4l_dir).unwrap();
    fs::create_dir(&dev_dir).unwrap();

    // Built-in webcam video0 (index=0) + metadata sibling video1 (index=1)
    let v0 = v4l_dir.join("video0");
    fs::create_dir(&v0).unwrap();
    fs::write(v0.join("name"), "USB2.0 HD UVC WebCam: USB2.0 HD\n").unwrap();
    fs::write(v0.join("index"), "0\n").unwrap();
    let d0 = dev_dir.join("video0");
    fs::write(&d0, b"").unwrap();
    fs::set_permissions(&d0, fs::Permissions::from_mode(0o600)).unwrap();

    let v1 = v4l_dir.join("video1");
    fs::create_dir(&v1).unwrap();
    fs::write(v1.join("name"), "USB2.0 HD UVC WebCam: USB2.0 HD\n").unwrap();
    fs::write(v1.join("index"), "1\n").unwrap();
    fs::write(dev_dir.join("video1"), b"").unwrap();

    // USB HDMI Capture Card on video2 (index=0) with read-only node (0444)
    let v2 = v4l_dir.join("video2");
    fs::create_dir(&v2).unwrap();
    fs::write(v2.join("name"), "MS2130 USB3.0 HDMI Capture\n").unwrap();
    fs::write(v2.join("index"), "0\n").unwrap();
    let d2 = dev_dir.join("video2");
    fs::write(&d2, b"").unwrap();
    fs::set_permissions(&d2, fs::Permissions::from_mode(0o444)).unwrap();

    let devices = list_video_capture_devices_in(&v4l_dir, &dev_dir);
    // video1 (index=1 metadata) must be excluded; 2 real capture streams remain
    assert_eq!(devices.len(), 2);
    // HDMI capture card prioritized FIRST ahead of built-in webcam
    assert!(devices[0].is_hdmi_capture_card);
    assert!(devices[0].dev_path.ends_with("video2"));
    assert!(!devices[0].accessible);
    assert!(devices[0].permission_note.contains("Permission denied"));

    assert!(!devices[1].is_hdmi_capture_card);
    assert!(devices[1].dev_path.ends_with("video0"));
    assert!(devices[1].accessible);
}

#[test]
fn test_drm_hdmi_port_detection() {
    let tmp = TempDir::new().unwrap();
    let edp = tmp.path().join("card1-eDP-1");
    fs::create_dir(&edp).unwrap();
    fs::write(edp.join("status"), "connected\n").unwrap();

    let hdmi = tmp.path().join("card1-HDMI-A-1");
    fs::create_dir(&hdmi).unwrap();
    fs::write(hdmi.join("status"), "disconnected\n").unwrap();

    let ports = list_drm_hdmi_ports_in(tmp.path());
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0].name, "card1-HDMI-A-1");
    assert_eq!(ports[0].status, "disconnected");
}

#[test]
fn test_streaming_mjpeg_frame_extraction_handles_splits_and_garbage() {
    let mut buf = Vec::new();
    // Leading noise + Frame 1 + partial Frame 2
    buf.extend_from_slice(&[0x00, 0x11, 0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9]);
    buf.extend_from_slice(&[0xFF, 0xD8, 0x12, 0x34]);

    let f1 = extract_complete_jpegs(&mut buf);
    assert_eq!(f1.len(), 1);
    assert_eq!(f1[0], vec![0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9]);
    // Partial Frame 2 retained cleanly in buffer
    assert_eq!(buf, vec![0xFF, 0xD8, 0x12, 0x34]);

    // Finish Frame 2
    buf.extend_from_slice(&[0x56, 0xFF, 0xD9]);
    let f2 = extract_complete_jpegs(&mut buf);
    assert_eq!(f2.len(), 1);
    assert_eq!(f2[0], vec![0xFF, 0xD8, 0x12, 0x34, 0x56, 0xFF, 0xD9]);
    assert!(buf.is_empty());
}
