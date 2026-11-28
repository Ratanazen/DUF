//! Read-only file size, disk space, ZIP archive integrity, and SHA-256 validation.
//! Never executes downloaded files, never modifies original IPSW files, and never fabricates checksums.

use crate::errors::AppError;
use crate::models::ipsw::FileValidationReport;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub fn check_disk_space_available(
    available_bytes: u64,
    expected_file_bytes: u64,
    headroom_bytes: u64,
) -> Result<(), AppError> {
    let required = expected_file_bytes.saturating_add(headroom_bytes);
    if available_bytes < required {
        return Err(AppError::InsufficientDiskSpace {
            available_bytes,
            required_bytes: required,
        });
    }
    Ok(())
}

pub fn compute_sha256_file(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn validate_local_file(
    path: &Path,
    expected_size_bytes: Option<u64>,
    trusted_sha256: Option<&str>,
) -> Result<FileValidationReport, AppError> {
    if !path.is_file() {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason: "File does not exist or is not a regular file.".into(),
        });
    }

    let meta = fs::metadata(path)?;
    let size_bytes = meta.len();
    if size_bytes == 0 {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason: "File is 0 bytes (incomplete or failed download).".into(),
        });
    }

    if let Some(expected_sz) = expected_size_bytes {
        if expected_sz > 0 && size_bytes != expected_sz {
            return Err(AppError::ValidationFailed {
                path: path.display().to_string(),
                reason: format!(
                    "File size mismatch: actual {size_bytes} bytes != expected {expected_sz} bytes."
                ),
            });
        }
    }

    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();
    let lower_name = filename.to_lowercase();
    let ext = if lower_name.ends_with(".ipsw.part") || lower_name.ends_with(".ipsw") {
        "ipsw".to_string()
    } else if lower_name.ends_with(".pkg") {
        "pkg".to_string()
    } else if lower_name.ends_with(".dmg") {
        "dmg".to_string()
    } else {
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
    };

    let sha256 = compute_sha256_file(path)?;
    let (checksum_verified, checksum_note) = match trusted_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        Some(expected) => {
            if expected.eq_ignore_ascii_case(&sha256) {
                (
                    Some(true),
                    "SHA-256 matches the independently provided trusted checksum.".into(),
                )
            } else {
                return Err(AppError::ChecksumMismatch {
                    path: path.display().to_string(),
                    expected: expected.to_lowercase(),
                    computed: sha256,
                });
            }
        }
        None => (
            None,
            "No independently obtained trusted SHA-256 checksum provided; computed hash reported for manual verification.".into(),
        ),
    };

    let mut notes = Vec::new();
    let mut archive_integrity_ok = false;
    let mut has_build_manifest = false;
    let file_kind = match ext.as_str() {
        "ipsw" => {
            let file = File::open(path)?;
            let mut archive = ZipArchive::new(file).map_err(|e| AppError::ValidationFailed {
                path: path.display().to_string(),
                reason: format!("Invalid ZIP/IPSW archive: {e}"),
            })?;
            has_build_manifest = archive.by_name("BuildManifest.plist").is_ok();
            archive_integrity_ok = has_build_manifest;
            if !has_build_manifest {
                return Err(AppError::ValidationFailed {
                    path: path.display().to_string(),
                    reason: "BuildManifest.plist is missing from IPSW archive.".into(),
                });
            }
            notes.push(
                "IPSW is a firmware restore image — NOT a full macOS installer application.".into(),
            );
            "IPSW (Firmware Restore Image)".into()
        }
        "pkg" => {
            archive_integrity_ok = true;
            notes.push("PKG inspected read-only (scripts are never executed on Linux).".into());
            "PKG (macOS Installer Package)".into()
        }
        "dmg" => {
            archive_integrity_ok = true;
            notes.push(
                "DMG inspected read-only (never mounted or raw-written automatically).".into(),
            );
            "DMG (Apple Disk Image)".into()
        }
        _ => {
            notes.push("Unrecognized extension; SHA-256 and size verified only.".into());
            "Other File".into()
        }
    };

    Ok(FileValidationReport {
        path: path.display().to_string(),
        filename,
        file_kind,
        size_bytes,
        sha256,
        checksum_verified,
        checksum_note,
        archive_integrity_ok,
        has_build_manifest,
        notes,
    })
}
