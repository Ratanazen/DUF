//! Safe, user-approved IPSW download service with `.part` staging, HTTP Range resume,
//! disk space verification, and cancellation support.

use crate::errors::AppError;
use crate::models::ipsw::IpswEntry;
use crate::services::system_info::query_disk_space_bytes;
use crate::services::validation::{check_disk_space_available, validate_local_file};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;

const HEADROOM_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB safety headroom

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub final_path: PathBuf,
    pub bytes_written: u64,
    pub resumed: bool,
}

/// Download an IPSW only after explicit user approval (`approved == true`).
/// Stages to `<filename>.part`, validates integrity before renaming, and never overwrites an existing file.
pub async fn download_ipsw_with_cancel<F>(
    entry: &IpswEntry,
    dest_dir: &Path,
    approved: bool,
    timeout_secs: u64,
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<DownloadOutcome, AppError>
where
    F: FnMut(u64, u64),
{
    if !approved {
        return Err(AppError::SafetyBlocked(
            "Explicit user approval is required before starting an IPSW download.".into(),
        ));
    }

    if !entry.is_apple_cdn {
        return Err(AppError::SafetyBlocked(
            "Download URL is not on a verified Apple CDN host.".into(),
        ));
    }

    if entry.filename.is_empty()
        || entry.filename.contains('/')
        || entry.filename.contains('\\')
        || entry.filename.contains("..")
    {
        return Err(AppError::SafetyBlocked(format!(
            "Unsafe download filename rejected: '{}'",
            entry.filename
        )));
    }

    fs::create_dir_all(dest_dir).await?;
    let final_path = dest_dir.join(&entry.filename);
    if final_path.exists() {
        return Err(AppError::SafetyBlocked(format!(
            "Destination file already exists and will not be overwritten: {}",
            final_path.display()
        )));
    }

    let part_path = dest_dir.join(format!("{}.part", entry.filename));
    let existing_part = fs::metadata(&part_path).await.map(|m| m.len()).unwrap_or(0);
    let remaining = entry.filesize_bytes.saturating_sub(existing_part);

    let (_total, free_bytes) = query_disk_space_bytes(dest_dir);
    if free_bytes > 0 {
        check_disk_space_available(free_bytes, remaining, HEADROOM_BYTES)?;
    }

    if cancel_flag.load(Ordering::Relaxed) {
        return Err(AppError::Cancelled);
    }

    // Use connect_timeout + read_timeout instead of a total-request timeout so multi-GiB IPSWs do not abort mid-transfer.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(timeout_secs.max(5)))
        .read_timeout(Duration::from_secs(timeout_secs.max(30)))
        .user_agent(concat!("AppleSiliconDFUStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| AppError::HttpRequest {
            url: entry.download_url.clone(),
            message: e.to_string(),
        })?;

    let mut req = client.get(&entry.download_url);
    if existing_part > 0 {
        req = req.header("Range", format!("bytes={existing_part}-"));
    }

    let resp = req.send().await.map_err(|e| {
        if e.is_timeout() {
            AppError::NetworkTimeout { timeout_secs }
        } else {
            AppError::HttpRequest {
                url: entry.download_url.clone(),
                message: e.to_string(),
            }
        }
    })?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(AppError::HttpStatus {
            url: entry.download_url.clone(),
            status,
        });
    }

    let resumed = status == 206 && existing_part > 0;
    let mut file = if resumed {
        OpenOptions::new().append(true).open(&part_path).await?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)
            .await?
    };

    let mut written = if resumed { existing_part } else { 0 };
    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = file.flush().await;
            return Err(AppError::Cancelled);
        }
        let chunk = chunk_res.map_err(|e| AppError::HttpRequest {
            url: entry.download_url.clone(),
            message: e.to_string(),
        })?;
        file.write_all(&chunk).await?;
        written = written.saturating_add(chunk.len() as u64);
        on_progress(written, entry.filesize_bytes);
    }
    file.flush().await?;
    drop(file);

    // Validate before atomic rename to final destination
    validate_local_file(
        &part_path,
        if entry.filesize_bytes > 0 {
            Some(entry.filesize_bytes)
        } else {
            None
        },
        entry.sha256.as_deref(),
    )?;

    fs::rename(&part_path, &final_path).await?;
    Ok(DownloadOutcome {
        final_path,
        bytes_written: written,
        resumed,
    })
}
