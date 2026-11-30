//! Integration tests for USB parser behavior, candidate DFU IDs, sysfs fallback, and missing tools.

use mac_dfu_toolkit::commands::safe_process::run_safe_command;
use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::device::UsbConnectionState;
use mac_dfu_toolkit::models::diagnostic::CheckState;
use mac_dfu_toolkit::services::apple_device::{
    build_device_diagnostic_states, check_usb_node_rw_at, classify_product_family,
    evaluate_live_dfu_status, filter_and_sort_devices, inspect_apple_sysfs_in,
    inspect_usb_node_access_at, list_all_apple_sysfs_in, merge_sysfs_into_verified,
    parse_ideviceinfo_output, parse_irecovery_device, AppleDeviceFamily, DeviceSortOrder,
};
use mac_dfu_toolkit::services::usb::{parse_lsusb_output, scan_sysfs_usb};
use mac_dfu_toolkit::services::usb_installer::{
    generate_official_usb_commands, parse_removable_usb_drives,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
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
    // Policy: NEVER infer exact Mac model identifier (Macmini9,1) or DFU state from bcdDevice alone
    assert!(!dev.product_type.contains("Macmini9,1"));
    assert!(dev.product_type.contains("bcdDevice 0901"));
    assert!(dev.product_type.contains("unverified"));
    assert!(!dev.is_dfu_verified());
    assert!(dev.connection_mode.contains("05ac:1901"));
    assert!(dev.mode_guidance.contains("DFU"));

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

    // Search, filter & sort verification
    let only_phone = filter_and_sort_devices(&all, "iphone", DeviceSortOrder::ModePriority);
    assert_eq!(only_phone.len(), 1);
    assert_eq!(only_phone[0].family, AppleDeviceFamily::IPhoneOrIPad);

    let sorted_name = filter_and_sort_devices(&all, "", DeviceSortOrder::NameAsc);
    assert_eq!(sorted_name.len(), 2);

    // Simulate device disconnection & invalid/partial sysfs descriptor resilience
    fs::remove_dir_all(&dev_dir).unwrap();
    fs::remove_dir_all(&phone_dir).unwrap();
    let corrupt_dir = tmp.path().join("3-9");
    fs::create_dir(&corrupt_dir).unwrap();
    fs::write(corrupt_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(corrupt_dir.join("busnum"), "not_a_number\n").unwrap();
    let after_disconnect = list_all_apple_sysfs_in(tmp.path());
    assert_eq!(after_disconnect.len(), 1);
    assert!(after_disconnect[0].usb_summary.contains("Bus 000"));
}

#[test]
fn test_usb_node_permission_denied_and_rw_checks() {
    let tmp = TempDir::new().unwrap();

    // Missing USB node
    let missing = tmp.path().join("003_999");
    let (rw, denied, note) = check_usb_node_rw_at(&missing);
    assert!(!rw);
    assert!(!denied);
    assert!(note.contains("not present"));

    // Read-only USB node (0444) -> PermissionDenied for R/W open
    let ro_node = tmp.path().join("003_011_ro");
    fs::write(&ro_node, b"").unwrap();
    fs::set_permissions(&ro_node, fs::Permissions::from_mode(0o444)).unwrap();
    let (rw_ro, denied_ro, note_ro) = check_usb_node_rw_at(&ro_node);
    assert!(!rw_ro);
    assert!(denied_ro);
    assert!(note_ro.contains("PERMISSION DENIED"));

    // Read/Write USB node (0600) -> R/W open succeeds
    let rw_node = tmp.path().join("003_011_rw");
    fs::write(&rw_node, b"").unwrap();
    fs::set_permissions(&rw_node, fs::Permissions::from_mode(0o600)).unwrap();
    let (rw_ok, denied_ok, note_ok) = check_usb_node_rw_at(&rw_node);
    assert!(rw_ok);
    assert!(!denied_ok);
    assert!(note_ok.contains("Read/Write access OK"));
}

#[test]
fn test_irecovery_dfu_merge_priority_and_live_banner() {
    // Mock sysfs DFU device (05ac:1227) + booted Mac mini (05ac:1901)
    let tmp = TempDir::new().unwrap();
    let booted_dir = tmp.path().join("3-1");
    fs::create_dir(&booted_dir).unwrap();
    fs::write(booted_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(booted_dir.join("idProduct"), "1901\n").unwrap();
    fs::write(booted_dir.join("product"), "Mac mini\n").unwrap();
    fs::write(booted_dir.join("busnum"), "3\n").unwrap();
    fs::write(booted_dir.join("devnum"), "11\n").unwrap();

    let dfu_dir = tmp.path().join("3-2");
    fs::create_dir(&dfu_dir).unwrap();
    fs::write(dfu_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(dfu_dir.join("idProduct"), "1227\n").unwrap();
    fs::write(dfu_dir.join("product"), "Apple Mobile Device (DFU Mode)\n").unwrap();
    fs::write(dfu_dir.join("busnum"), "3\n").unwrap();
    fs::write(dfu_dir.join("devnum"), "12\n").unwrap();
    fs::write(dfu_dir.join("speed"), "480\n").unwrap();

    let sysfs_devs = list_all_apple_sysfs_in(tmp.path());
    assert_eq!(sysfs_devs.len(), 2);
    let sysfs_dfu = sysfs_devs.iter().find(|d| d.is_dfu_mode()).unwrap().clone();
    let sysfs_booted = sysfs_devs
        .iter()
        .find(|d| d.is_booted_mac_usb())
        .unwrap()
        .clone();

    let mock_irec = "\
CPID: 0x8103
BDID: 0x22
ECID: 0x0011223344556677
PRODUCT: Macmini9,1
NAME: Mac mini (M1, 2020)
MODE: DFU
";
    let mut verified_dfu = parse_irecovery_device(mock_irec).unwrap();
    assert!(verified_dfu.is_dfu_mode());
    assert!(!verified_dfu.model_inferred);
    merge_sysfs_into_verified(&mut verified_dfu, &sysfs_dfu);
    assert!(verified_dfu.usb_summary.contains("Bus 003 Dev 012"));
    assert!(verified_dfu.hardware_ids.contains("05ac:1227"));

    // Verify ModePriority sorts verified irecovery DFU device BEFORE booted 05ac:1901
    let ordered = filter_and_sort_devices(
        &[sysfs_booted, verified_dfu.clone()],
        "",
        DeviceSortOrder::ModePriority,
    );
    assert_eq!(ordered.len(), 2);
    assert!(ordered[0].is_dfu_mode());
    assert_eq!(ordered[0].source, "irecovery -q");

    // Verify live DFU banner evaluates DFU and Disconnected accurately
    let live_dfu = evaluate_live_dfu_status(Some(&verified_dfu));
    assert!(live_dfu.usb_connected);
    assert!(live_dfu.is_dfu_mode);
    assert_eq!(live_dfu.badge_css, "dfu-banner-ok");

    let live_none = evaluate_live_dfu_status(None);
    assert!(!live_none.usb_connected);
    assert!(!live_none.is_dfu_mode);
    assert!(!live_none.is_dfu_verified);
    assert_eq!(live_none.badge_css, "dfu-banner-off");
    assert_eq!(live_none.states.usb_detected.state, CheckState::NotTested);
    assert_eq!(live_none.states.usb_accessible.state, CheckState::NotTested);
    assert_eq!(live_none.states.dfu_verified.state, CheckState::NotTested);
    assert_eq!(
        live_none.states.restore_supported.state,
        CheckState::Blocked
    );
}

#[test]
fn test_four_separate_diagnostic_states_and_udev_rule_policy() {
    let tmp = TempDir::new().unwrap();

    // 1. Mock raw sysfs 05ac:1901 (Booted Mac) + read-only node (0444)
    let booted_dir = tmp.path().join("1-1");
    fs::create_dir(&booted_dir).unwrap();
    fs::write(booted_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(booted_dir.join("idProduct"), "1901\n").unwrap();
    fs::write(booted_dir.join("product"), "Mac mini\n").unwrap();
    fs::write(booted_dir.join("bcdDevice"), "0901\n").unwrap();

    let booted = inspect_apple_sysfs_in(tmp.path()).unwrap();
    let ro_node = tmp.path().join("usb_node_ro");
    fs::write(&ro_node, b"").unwrap();
    fs::set_permissions(&ro_node, fs::Permissions::from_mode(0o444)).unwrap();

    let ro_access = inspect_usb_node_access_at(&ro_node);
    assert!(ro_access.permission_denied);
    assert_eq!(ro_access.mode_octal.as_deref(), Some("0444"));
    assert!(ro_access
        .remediation_hint
        .contains("70-dfu-studio-apple-usb.rules"));

    let states_ro = build_device_diagnostic_states(Some(&booted), &ro_access);
    assert_eq!(states_ro.usb_detected.state, CheckState::Pass);
    assert_eq!(states_ro.usb_accessible.state, CheckState::Blocked);
    assert_eq!(states_ro.dfu_verified.state, CheckState::Warning);
    assert_eq!(states_ro.restore_supported.state, CheckState::Blocked);

    // 2. Same booted device with writable node (0600) -> USB accessible PASS, DFU still NOT verified
    let rw_node = tmp.path().join("usb_node_rw");
    fs::write(&rw_node, b"").unwrap();
    fs::set_permissions(&rw_node, fs::Permissions::from_mode(0o600)).unwrap();
    let rw_access = inspect_usb_node_access_at(&rw_node);
    let states_rw = build_device_diagnostic_states(Some(&booted), &rw_access);
    assert_eq!(states_rw.usb_detected.state, CheckState::Pass);
    assert_eq!(states_rw.usb_accessible.state, CheckState::Pass);
    assert_eq!(states_rw.dfu_verified.state, CheckState::Warning);
    assert_eq!(states_rw.restore_supported.state, CheckState::Blocked);

    // 3. Raw unverified sysfs 05ac:1227 -> DFU candidate ONLY (Warning), NOT verified (Pass)
    fs::remove_dir_all(&booted_dir).unwrap();
    let cand_dir = tmp.path().join("1-2");
    fs::create_dir(&cand_dir).unwrap();
    fs::write(cand_dir.join("idVendor"), "05ac\n").unwrap();
    fs::write(cand_dir.join("idProduct"), "1227\n").unwrap();
    let cand = inspect_apple_sysfs_in(tmp.path()).unwrap();
    assert!(cand.is_dfu_candidate_usb());
    assert!(!cand.is_dfu_verified());
    let states_cand = build_device_diagnostic_states(Some(&cand), &rw_access);
    assert_eq!(states_cand.usb_detected.state, CheckState::Pass);
    assert_eq!(states_cand.usb_accessible.state, CheckState::Pass);
    assert_eq!(states_cand.dfu_verified.state, CheckState::Warning);
    assert!(states_cand.dfu_verified.summary.contains("CANDIDATE ONLY"));
    assert_eq!(states_cand.restore_supported.state, CheckState::Blocked);

    // 4. Verify least-privilege udev rule file policy (priority < 73, TAG+="uaccess", NO 0666/0777)
    let rule_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("packaging/udev/70-dfu-studio-apple-usb.rules");
    let rule_text = fs::read_to_string(&rule_path).unwrap();
    assert!(rule_text.contains(r#"ATTR{idVendor}=="05ac""#));
    assert!(rule_text.contains(r#"ATTR{idProduct}=="1227""#));
    assert!(rule_text.contains(r#"ATTR{idProduct}=="1281""#));
    assert!(rule_text.contains(r#"ATTR{idProduct}=="1901""#));
    assert!(rule_text.contains(r#"TAG+="uaccess""#));
    assert!(!rule_text.contains("0666"));
    assert!(!rule_text.contains("0777"));
    assert!(!rule_text.contains("MODE="));
}
