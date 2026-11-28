//! Integration tests for USB parser behavior, candidate DFU IDs, sysfs fallback, and missing tools.

use mac_dfu_toolkit::commands::safe_process::run_safe_command;
use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::device::UsbConnectionState;
use mac_dfu_toolkit::services::apple_device::{
    classify_product_family, inspect_apple_sysfs_in, list_all_apple_sysfs_in,
    parse_ideviceinfo_output, parse_irecovery_device, AppleDeviceFamily,
};
use mac_dfu_toolkit::services::usb::{parse_lsusb_output, scan_sysfs_usb};
use mac_dfu_toolkit::services::usb_installer::{
    generate_official_usb_commands, parse_removable_usb_drives,
};
use std::fs;
use tempfile::TempDir;

#[test]
fn test_lsusb_parser_detects_candidate_dfu_and_recovery_ids() {
    let raw = "\
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 002 Device 004: ID 05ac:1281 Apple, Inc. Mobile Device (Recovery/Candidate)
Bus 002 Device 005: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)
Bus 002 Device 006: ID 05ac:12a8 Apple, Inc. iPhone
";
    let candidates = vec!["05ac:1227".to_string(), "05ac:1281".to_string()];
    let parsed = parse_lsusb_output(raw, &candidates);
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0].state, UsbConnectionState::Standard);
    assert_eq!(parsed[1].state, UsbConnectionState::CandidateDfu);
    assert_eq!(parsed[2].state, UsbConnectionState::CandidateDfu);
    assert_eq!(parsed[3].state, UsbConnectionState::AppleOther);
}

#[test]
fn test_sysfs_fallback_parser() {
    let tmp = TempDir::new().unwrap();
    let dev_dir = tmp.path().join("1-2");
    fs::create_dir(&dev_dir).unwrap();
    fs::write(dev_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(dev_dir.join("idProduct"), "1281\n").unwrap();
    fs::write(dev_dir.join("busnum"), "2\n").unwrap();
    fs::write(dev_dir.join("devnum"), "7\n").unwrap();
    fs::write(dev_dir.join("product"), "Apple Mobile Device\n").unwrap();

    let candidates = vec!["05ac:1281".to_string()];
    let devs = scan_sysfs_usb(tmp.path(), &candidates);
    assert_eq!(devs.len(), 1);
    assert_eq!(devs[0].vid_pid(), "05ac:1281");
    assert_eq!(devs[0].state, UsbConnectionState::CandidateDfu);
}

#[test]
fn test_missing_usb_utility_returns_command_not_found() {
    let err = run_safe_command("__nonexistent_lsusb_binary_xyz__", &[], 2).unwrap_err();
    assert!(matches!(err, AppError::CommandNotFound { .. }));
}

#[test]
fn test_universal_apple_device_parsers_for_iphone_macbook_macmini() {
    assert_eq!(
        classify_product_family("iPhone15,2"),
        AppleDeviceFamily::IPhoneOrIPad
    );
    assert_eq!(
        classify_product_family("MacBookPro18,3"),
        AppleDeviceFamily::MacBook
    );
    assert_eq!(
        classify_product_family("Macmini9,1"),
        AppleDeviceFamily::MacMini
    );

    let iphone_raw = "\
ProductType: iPhone15,2
ProductName: iPhone OS
ProductVersion: 18.2
BuildVersion: 22C152
UniqueDeviceID: 00008120-0011223344556677
HardwareModel: D73AP
";
    let iphone = parse_ideviceinfo_output(iphone_raw).unwrap();
    assert_eq!(iphone.family, AppleDeviceFamily::IPhoneOrIPad);
    assert_eq!(iphone.product_type, "iPhone15,2");
    assert!(iphone.os_version.contains("18.2"));

    let mac_raw = "\
CPID: 0x8103
BDID: 0x22
ECID: 0x0011223344556677
PRODUCT: Macmini9,1
NAME: Mac mini (M1, 2020)
MODE: DFU
";
    let mac = parse_irecovery_device(mac_raw).unwrap();
    assert_eq!(mac.family, AppleDeviceFamily::MacMini);
    assert_eq!(mac.product_type, "Macmini9,1");
    assert_eq!(mac.connection_mode, "DFU");
}

#[test]
fn test_removable_usb_filter_excludes_internal_nvme_and_generates_createinstallmedia() {
    let sample_lsblk = r#"{
        "blockdevices": [
            {
                "name": "nvme0n1",
                "size": "476.9G",
                "tran": "nvme",
                "rm": false,
                "model": "SAMSUNG NVMe",
                "mountpoints": [null]
            },
            {
                "name": "sdb",
                "size": "58.6G",
                "tran": "usb",
                "rm": true,
                "model": "SanDisk Ultra",
                "children": [
                    {
                        "name": "sdb1",
                        "size": "58.6G",
                        "fstype": "exfat",
                        "label": "MACUSB",
                        "mountpoints": ["/run/media/user/MACUSB"]
                    }
                ]
            }
        ]
    }"#;

    let drives = parse_removable_usb_drives(sample_lsblk).unwrap();
    assert_eq!(drives.len(), 1);
    assert_eq!(drives[0].name, "/dev/sdb1");
    assert_eq!(drives[0].label, "MACUSB");

    let cmds = generate_official_usb_commands("Install macOS Sequoia.app", "MyVolume");
    assert!(cmds.contains("pkgutil --check-signature InstallAssistant.pkg"));
    assert!(cmds.contains("createinstallmedia"));
    assert!(cmds.contains("/Volumes/MyVolume"));
}

#[test]
fn test_sysfs_detects_real_mac_mini_05ac_1901_usb_mode() {
    let tmp = TempDir::new().unwrap();
    let dev_dir = tmp.path().join("3-1");
    fs::create_dir(&dev_dir).unwrap();
    fs::write(dev_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(dev_dir.join("idProduct"), "1901\n").unwrap();
    fs::write(dev_dir.join("manufacturer"), "Apple Inc.\n").unwrap();
    fs::write(dev_dir.join("product"), "Mac mini\n").unwrap();
    fs::write(dev_dir.join("serial"), "C07GXXXXQ6NV\n").unwrap();
    fs::write(dev_dir.join("bcdDevice"), "0901\n").unwrap();
    fs::write(dev_dir.join("speed"), "480\n").unwrap();
    fs::write(dev_dir.join("busnum"), "3\n").unwrap();
    fs::write(dev_dir.join("devnum"), "7\n").unwrap();

    let dev = inspect_apple_sysfs_in(tmp.path()).unwrap();
    assert!(dev.connected);
    assert_eq!(dev.family, AppleDeviceFamily::MacMini);
    assert!(dev.display_name.contains("Mac mini"));
    assert!(dev.product_type.contains("Macmini9,1"));
    assert!(dev.connection_mode.contains("05ac:1901"));
    assert!(dev.mode_guidance.contains("DFU Mode"));

    // Multi-device canvas test: add an iPhone alongside the Mac mini
    let phone_dir = tmp.path().join("3-2");
    fs::create_dir(&phone_dir).unwrap();
    fs::write(phone_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(phone_dir.join("idProduct"), "12a8\n").unwrap();
    fs::write(phone_dir.join("manufacturer"), "Apple Inc.\n").unwrap();
    fs::write(phone_dir.join("product"), "iPhone\n").unwrap();

    let all = list_all_apple_sysfs_in(tmp.path());
    assert_eq!(all.len(), 2);
    // Mac mini 05ac:1901 prioritized ahead of generic iPhone 12a8
    assert_eq!(all[0].family, AppleDeviceFamily::MacMini);
    assert_eq!(all[1].family, AppleDeviceFamily::IPhoneOrIPad);
}
