//! Regression tests for v2.0.0 bug fixes and Live Task Manager.

use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::ipsw::{CatalogSigningStatus, IpswEntry};
use mac_dfu_toolkit::services::download::download_ipsw_with_cancel;
use mac_dfu_toolkit::services::system_info::query_disk_space_bytes;
use mac_dfu_toolkit::services::tasks::{
    resolve_task_title, validate_task_request, TaskManager, TaskState, TaskTemplate,
};
use mac_dfu_toolkit::services::validation::{inspect_ipsw_manifest_fast, validate_local_file};
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[test]
fn test_bugfix_ipsw_part_file_enforces_zip_and_build_manifest_check() {
    let tmp = TempDir::new().unwrap();

    // Bug #1 regression: a corrupt `.ipsw.part` file MUST be rejected as invalid IPSW ZIP
    let bad_part = tmp.path().join("UniversalMac_15.8.3_Restore.ipsw.part");
    std::fs::write(&bad_part, b"NOT A REAL ZIP").unwrap();
    let err = validate_local_file(&bad_part, None, None).unwrap_err();
    assert!(matches!(err, AppError::ValidationFailed { .. }));

    // A valid `.ipsw.part` with BuildManifest.plist MUST pass validation before rename
    let good_part = tmp.path().join("UniversalMac_good.ipsw.part");
    {
        let f = File::create(&good_part).unwrap();
        let mut z = ZipWriter::new(f);
        z.start_file("BuildManifest.plist", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<plist><dict/></plist>").unwrap();
        z.finish().unwrap();
    }
    let rep = validate_local_file(&good_part, None, None).unwrap();
    assert!(rep.archive_integrity_ok);
    assert!(rep.has_build_manifest);
}

#[tokio::test]
async fn test_bugfix_download_rejects_path_traversal_filename() {
    let tmp = TempDir::new().unwrap();
    let entry = IpswEntry {
        model_identifier: "Macmini9,1".into(),
        version: "27.2.1".into(),
        build_id: "26B131".into(),
        release_date: "2026-11-09".into(),
        filesize_bytes: 1024,
        signing_status: CatalogSigningStatus::SignedCatalogReported,
        download_url: "https://updates.cdn-apple.com/test/evil.ipsw".into(),
        is_apple_cdn: true,
        sha256: None,
        filename: "../../etc/evil.ipsw".into(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let res = download_ipsw_with_cancel(&entry, tmp.path(), true, 5, cancel, |_, _| {}).await;
    assert!(matches!(res, Err(AppError::SafetyBlocked(_))));
}

#[test]
fn test_task_manager_lifecycle_and_cancellation() {
    let tm = TaskManager::new();
    let (id1, _c1) = tm.start_task("Diagnostics", "Full Check", "Running...");
    let (id2, c2) = tm.start_task("Download", "IPSW 27.2.1", "Downloading...");

    assert_eq!(tm.list(Some(TaskState::Running)).len(), 2);

    tm.finish_task(id1, TaskState::Completed, "All checks passed");
    assert_eq!(tm.list(Some(TaskState::Completed)).len(), 1);
    assert!(tm.list(Some(TaskState::Completed))[0]
        .duration_ms()
        .is_some());

    assert!(tm.cancel_task(id2));
    assert!(c2.load(Ordering::Relaxed));
    assert_eq!(tm.list(Some(TaskState::Cancelled)).len(), 1);
    assert_eq!(tm.list(Some(TaskState::Running)).len(), 0);

    tm.clear_finished();
    assert_eq!(tm.list(None).len(), 0);
}

#[test]
fn test_bugfix_fast_ipsw_manifest_and_nonexistent_disk_path() {
    let tmp = TempDir::new().unwrap();
    // Non-existent nested path should still walk ancestors and return real > 0 disk bytes
    let nested = tmp.path().join("no_such_a/no_such_b/downloads");
    let (total, free) = query_disk_space_bytes(&nested);
    assert!(total > 0);
    assert!(free > 0);

    // Fast IPSW manifest inspection extracts ProductVersion, ProductBuildVersion & Macmini9,1
    let ipsw = tmp.path().join("UniversalMac_15.6.1_24G90_Restore.ipsw");
    {
        let f = File::create(&ipsw).unwrap();
        let mut z = ZipWriter::new(f);
        z.start_file("BuildManifest.plist", SimpleFileOptions::default())
            .unwrap();
        z.write_all(
            b"<plist><dict>\
              <key>ProductVersion</key><string>15.6.1</string>\
              <key>ProductBuildVersion</key><string>24G90</string>\
              <key>SupportedProductTypes</key><array><string>Macmini9,1</string><string>Mac14,2</string></array>\
              </dict></plist>",
        )
        .unwrap();
        z.finish().unwrap();
    }
    let summary = inspect_ipsw_manifest_fast(&ipsw).unwrap();
    assert_eq!(summary.product_version, "15.6.1");
    assert_eq!(summary.build_version, "24G90");
    assert!(summary.supports_macmini9_1);
    assert_eq!(summary.supported_models_count, 2);

    // Companion `.aria2` control file flags incomplete sparse download explicitly
    let aria2_ctrl = tmp
        .path()
        .join("UniversalMac_15.6.1_24G90_Restore.ipsw.aria2");
    std::fs::write(&aria2_ctrl, b"partial").unwrap();
    let err = inspect_ipsw_manifest_fast(&ipsw).unwrap_err();
    assert!(err.to_string().contains("Incomplete download detected"));
}

#[test]
fn test_add_task_templates_checklist_and_cancel_race_guard() {
    let all = TaskTemplate::all();
    assert_eq!(all.len(), 7);
    for (idx, tpl) in all.iter().enumerate() {
        assert_eq!(TaskTemplate::from_index(idx as u32), *tpl);
        assert!(!tpl.label().is_empty());
        assert!(!tpl.category().is_empty());
        assert!(!tpl.description().is_empty());
    }
    assert!(TaskTemplate::ValidateLocalFile.requires_file_path());
    assert!(!TaskTemplate::UsbDfuScan.requires_file_path());
    assert!(TaskTemplate::CustomChecklist.is_manual());
    assert!(!TaskTemplate::DependencyAudit.is_manual());

    // Title resolution & validation
    assert_eq!(
        resolve_task_title(TaskTemplate::UsbDfuScan, "   "),
        "Apple USB & DFU Probe"
    );
    assert_eq!(
        resolve_task_title(TaskTemplate::CustomChecklist, "  Check USB-C cable  "),
        "Check USB-C cable"
    );
    assert!(validate_task_request(TaskTemplate::ValidateLocalFile, "", "   ").is_err());
    assert_eq!(
        validate_task_request(
            TaskTemplate::ValidateLocalFile,
            "",
            "/tmp/UniversalMac_Restore.ipsw"
        )
        .unwrap(),
        "Validate Local IPSW / PKG / DMG"
    );

    // Manual checklist lifecycle + update_detail + cancel race protection
    let tm = TaskManager::new();
    let checklist_id = tm.add_checklist_task(
        TaskTemplate::CustomChecklist.category(),
        "Verify Time Machine backup",
        "Pending confirmation",
    );
    tm.update_detail(checklist_id, "Checking external SSD backup...");
    let running = tm.list(Some(TaskState::Running));
    assert_eq!(running.len(), 1);
    assert!(running[0].is_manual);
    assert_eq!(running[0].detail, "Checking external SSD backup...");

    tm.finish_task(checklist_id, TaskState::Completed, "Backup verified.");
    let done = tm.list(Some(TaskState::Completed));
    assert_eq!(done.len(), 1);
    assert!(done[0].duration_ms().is_some());

    // Cancelled task MUST NOT be overwritten by a late finish_task() or update_detail()
    let (bg_id, flag) = tm.start_task("USB/DFU", "Late USB Scan", "Scanning...");
    assert!(tm.cancel_task(bg_id));
    assert!(flag.load(Ordering::Relaxed));
    tm.update_detail(bg_id, "Should be ignored");
    tm.finish_task(
        bg_id,
        TaskState::Completed,
        "Late completion should not win",
    );
    let cancelled = tm.list(Some(TaskState::Cancelled));
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].id, bg_id);
    assert_eq!(cancelled[0].detail, "Cancelled by user.");
}
