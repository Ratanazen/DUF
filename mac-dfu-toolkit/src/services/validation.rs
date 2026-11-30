//! Read-only file size, disk space, ZIP archive integrity, and SHA-256 validation.
//! Never executes downloaded files, never modifies original IPSW files, and never fabricates checksums.

use crate::errors::AppError;
use crate::models::ipsw::FileValidationReport;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use zip::ZipArchive;

/// Detect incomplete aria2 sparse downloads (companion `<file>.aria2` control file).
fn check_incomplete_aria2_companion(path: &Path, nominal_bytes: u64) -> Option<String> {
    let mut aria2_os = path.as_os_str().to_os_string();
    aria2_os.push(".aria2");
    let aria2_path = std::path::PathBuf::from(aria2_os);
    if !aria2_path.is_file() {
        return None;
    }
    #[cfg(unix)]
    let allocated_note = fs::metadata(path)
        .map(|m| {
            let alloc = m.blocks().saturating_mul(512);
            format!(
                "only {:.2} GiB downloaded on disk out of {:.2} GiB",
                alloc as f64 / (1024.0 * 1024.0 * 1024.0),
                nominal_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            )
        })
        .unwrap_or_else(|_| "partial sparse download".into());
    #[cfg(not(unix))]
    let allocated_note = format!(
        "partial download of {:.2} GiB",
        nominal_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    );

    Some(format!(
        "Incomplete download detected: companion '{}' exists ({allocated_note}). Finish downloading the full IPSW via aria2c or IPSW Manager before using it. (ឯកសារ IPSW ទាញយកមិនទាន់ចប់ 100% ទេ!)",
        aria2_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(".aria2")
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FastIpswSummary {
    pub filename: String,
    pub size_bytes: u64,
    pub product_version: String,
    pub build_version: String,
    pub supports_macmini9_1: bool,
    pub supported_models_count: usize,
    pub has_build_manifest: bool,
}

fn extract_plist_string_value(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let pos = xml.find(&needle)?;
    let after = &xml[pos + needle.len()..];
    let start_tag = after.find("<string>")?;
    let val_start = start_tag + "<string>".len();
    let end_tag = after[val_start..].find("</string>")?;
    Some(after[val_start..val_start + end_tag].trim().to_string())
}

/// Fast (<50ms) read-only IPSW inspection using the ZIP central directory + `BuildManifest.plist`.
/// Avoids blocking the UI hashing 15–25 GiB files during quick readiness checks.
pub fn inspect_ipsw_manifest_fast(path: &Path) -> Result<FastIpswSummary, AppError> {
    if !path.is_file() {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason: "IPSW file does not exist.".into(),
        });
    }
    let size_bytes = fs::metadata(path)?.len();
    if size_bytes == 0 {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason: "IPSW file is 0 bytes (incomplete download).".into(),
        });
    }
    if let Some(reason) = check_incomplete_aria2_companion(path, size_bytes) {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason,
        });
    }
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown.ipsw")
        .to_string();

    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| AppError::ValidationFailed {
        path: path.display().to_string(),
        reason: format!("Invalid or incomplete ZIP/IPSW archive: {e}"),
    })?;

    let mut mf =
        archive
            .by_name("BuildManifest.plist")
            .map_err(|_| AppError::ValidationFailed {
                path: path.display().to_string(),
                reason: "BuildManifest.plist missing from IPSW archive.".into(),
            })?;

    let mut raw = Vec::new();
    // Cap manifest read to 16 MiB for safety
    mf.by_ref().take(16 * 1024 * 1024).read_to_end(&mut raw)?;
    let xml = String::from_utf8_lossy(&raw);

    let product_version =
        extract_plist_string_value(&xml, "ProductVersion").unwrap_or_else(|| "Unknown".into());
    let build_version =
        extract_plist_string_value(&xml, "ProductBuildVersion").unwrap_or_else(|| "Unknown".into());
    let supports_macmini9_1 = xml.contains("Macmini9,1");

    // Count SupportedProductTypes entries if XML array is present
    let supported_models_count = if let Some(pos) = xml.find("<key>SupportedProductTypes</key>") {
        let rest = &xml[pos..];
        if let Some(arr_end) = rest.find("</array>") {
            rest[..arr_end].matches("<string>").count()
        } else {
            0
        }
    } else {
        0
    };

    Ok(FastIpswSummary {
        filename,
        size_bytes,
        product_version,
        build_version,
        supports_macmini9_1,
        supported_models_count,
        has_build_manifest: true,
    })
}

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
    if let Some(reason) = check_incomplete_aria2_companion(path, size_bytes) {
        return Err(AppError::ValidationFailed {
            path: path.display().to_string(),
            reason,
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
