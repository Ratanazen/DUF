//! Integration tests for disk space, file size, ZIP/BuildManifest.plist, SHA-256, and cancellation.

use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::ipsw::{CatalogSigningStatus, IpswEntry};
use mac_dfu_toolkit::services::download::download_ipsw_with_cancel;
use mac_dfu_toolkit::services::validation::{
    check_disk_space_available, compute_sha256_file, validate_local_file,
};
use std::fs::File;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn write_synthetic_ipsw(path: &std::path::Path, include_manifest: bool) {
    let f = File::create(path).unwrap();
    let mut zip = ZipWriter::new(f);
    let opts = SimpleFileOptions::default();
    if include_manifest {
        zip.start_file("BuildManifest.plist", opts).unwrap();
        zip.write_all(
            b"<plist><dict><key>ProductVersion</key><string>15.8.3</string></dict></plist>",
        )
        .unwrap();
    } else {
        zip.start_file("README.txt", opts).unwrap();
        zip.write_all(b"not an ipsw").unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn test_disk_space_check() {
    assert!(check_disk_space_available(30_000_000_000, 20_000_000_000, 2_000_000_000).is_ok());
    let err = check_disk_space_available(5_000_000_000, 20_000_000_000, 2_000_000_000).unwrap_err();
    assert!(matches!(err, AppError::InsufficientDiskSpace { .. }));
}

#[test]
fn test_valid_ipsw_and_checksum_mismatch() {
    let tmp = TempDir::new().unwrap();
    let ipsw_path = tmp.path().join("UniversalMac_15.8.3_Restore.ipsw");
    write_synthetic_ipsw(&ipsw_path, true);

    let sha = compute_sha256_file(&ipsw_path).unwrap();
    let size = std::fs::metadata(&ipsw_path).unwrap().len();

    // Exact match passes
    let rep = validate_local_file(&ipsw_path, Some(size), Some(&sha)).unwrap();
    assert!(rep.archive_integrity_ok);
    assert!(rep.has_build_manifest);
    assert_eq!(rep.checksum_verified, Some(true));

    // Size mismatch fails
    let sz_err = validate_local_file(&ipsw_path, Some(size + 100), None).unwrap_err();
    assert!(matches!(sz_err, AppError::ValidationFailed { .. }));

    // Checksum mismatch fails
    let bad_sha = "0".repeat(64);
    let sha_err = validate_local_file(&ipsw_path, None, Some(&bad_sha)).unwrap_err();
    assert!(matches!(sha_err, AppError::ChecksumMismatch { .. }));
}

#[test]
fn test_missing_build_manifest_rejected() {
    let tmp = TempDir::new().unwrap();
    let bad_ipsw = tmp.path().join("no_manifest.ipsw");
    write_synthetic_ipsw(&bad_ipsw, false);
    let err = validate_local_file(&bad_ipsw, None, None).unwrap_err();
    assert!(matches!(err, AppError::ValidationFailed { .. }));
}

#[tokio::test]
async fn test_download_requires_approval_and_respects_cancellation() {
    let tmp = TempDir::new().unwrap();
    let entry = IpswEntry {
        model_identifier: "Macmini9,1".into(),
        version: "27.2.1".into(),
        build_id: "26B131".into(),
        release_date: "2026-11-09".into(),
        filesize_bytes: 1024,
        signing_status: CatalogSigningStatus::SignedCatalogReported,
        download_url: "https://updates.cdn-apple.com/test/UniversalMac.ipsw".into(),
        is_apple_cdn: true,
        sha256: None,
        filename: "UniversalMac.ipsw".into(),
    };

    // Unapproved download is blocked
    let cancel = Arc::new(AtomicBool::new(false));
    let unapproved =
        download_ipsw_with_cancel(&entry, tmp.path(), false, 5, cancel, |_, _| {}).await;
    assert!(matches!(unapproved, Err(AppError::SafetyBlocked(_))));

    // Pre-cancelled download returns Cancelled immediately
    let pre_cancelled = Arc::new(AtomicBool::new(true));
    let cancelled =
        download_ipsw_with_cancel(&entry, tmp.path(), true, 5, pre_cancelled, |_, _| {}).await;
    assert!(matches!(cancelled, Err(AppError::Cancelled)));
}
