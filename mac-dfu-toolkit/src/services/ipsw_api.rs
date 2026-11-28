//! Async IPSW catalog client using `reqwest` with rustls-tls and strict schema validation.

use crate::errors::AppError;
use crate::models::ipsw::{CatalogSigningStatus, IpswCatalogResponse, IpswEntry};
use chrono::Utc;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

const VERIFIED_APPLE_CDN_HOSTS: &[&str] = &[
    "updates.cdn-apple.com",
    "updates-http.cdn-apple.com",
    "appldnld.apple.com",
];

#[derive(Debug, Deserialize)]
struct RawCatalogPayload {
    name: Option<String>,
    identifier: Option<String>,
    firmwares: Option<Vec<RawFirmwareItem>>,
}

#[derive(Debug, Deserialize)]
struct RawFirmwareItem {
    identifier: Option<String>,
    version: Option<String>,
    buildid: Option<String>,
    releasedate: Option<String>,
    uploaddate: Option<String>,
    filesize: Option<u64>,
    signed: Option<bool>,
    sha256sum: Option<String>,
    url: Option<String>,
}

pub fn is_verified_apple_cdn(url: &str) -> bool {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return false;
    }
    let after_scheme = &trimmed["https://".len()..];
    let host = after_scheme.split('/').next().unwrap_or("").to_lowercase();
    VERIFIED_APPLE_CDN_HOSTS.iter().any(|h| *h == host)
}

pub fn parse_ipsw_catalog_json(
    raw_json: &str,
    expected_model: &str,
    source_url: &str,
) -> Result<IpswCatalogResponse, AppError> {
    let parsed: RawCatalogPayload =
        serde_json::from_str(raw_json).map_err(|e| AppError::MalformedJson(e.to_string()))?;

    let returned_id = parsed
        .identifier
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::MissingMetadata("identifier".into()))?;

    if returned_id != expected_model {
        return Err(AppError::ModelMismatch {
            expected: expected_model.to_string(),
            actual: returned_id.to_string(),
        });
    }

    let raw_list = parsed
        .firmwares
        .ok_or_else(|| AppError::MissingMetadata("firmwares".into()))?;

    if raw_list.is_empty() {
        return Err(AppError::EmptyFirmwareList(expected_model.to_string()));
    }

    let mut entries = Vec::new();
    for item in raw_list {
        if let Some(ref item_id) = item.identifier {
            if item_id.trim() != expected_model {
                continue;
            }
        }

        let version = item
            .version
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::MissingMetadata("firmwares[].version".into()))?
            .to_string();
        let build_id = item
            .buildid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::MissingMetadata("firmwares[].buildid".into()))?
            .to_string();
        let download_url = item
            .url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::MissingMetadata("firmwares[].url".into()))?
            .to_string();

        let signing_status = match item.signed {
            Some(true) => CatalogSigningStatus::SignedCatalogReported,
            Some(false) => CatalogSigningStatus::UnsignedCatalogReported,
            None => CatalogSigningStatus::Unknown,
        };

        let release_date = item
            .releasedate
            .or(item.uploaddate)
            .unwrap_or_else(|| "Unknown".into());

        let filename = download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| {
                Path::new(s)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(s)
            })
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("UniversalMac_{version}_{build_id}_Restore.ipsw"));

        let is_apple_cdn = is_verified_apple_cdn(&download_url);

        entries.push(IpswEntry {
            model_identifier: expected_model.to_string(),
            version,
            build_id,
            release_date,
            filesize_bytes: item.filesize.unwrap_or(0),
            signing_status,
            download_url,
            is_apple_cdn,
            sha256: item.sha256sum.filter(|s| !s.trim().is_empty()),
            filename,
        });
    }

    if entries.is_empty() {
        return Err(AppError::EmptyFirmwareList(expected_model.to_string()));
    }

    entries.sort_by(|a, b| {
        b.version_tuple()
            .cmp(&a.version_tuple())
            .then_with(|| b.build_id.cmp(&a.build_id))
    });

    Ok(IpswCatalogResponse {
        device_name: parsed.name.unwrap_or_else(|| expected_model.to_string()),
        model_identifier: expected_model.to_string(),
        source_url: source_url.to_string(),
        retrieved_at: Utc::now(),
        entries,
    })
}

pub async fn fetch_ipsw_catalog(
    model_identifier: &str,
    timeout_secs: u64,
) -> Result<IpswCatalogResponse, AppError> {
    let url = format!("https://api.ipsw.me/v4/device/{model_identifier}?type=ipsw");
    fetch_ipsw_catalog_from_url(&url, model_identifier, timeout_secs).await
}

pub async fn fetch_ipsw_catalog_from_url(
    url: &str,
    expected_model: &str,
    timeout_secs: u64,
) -> Result<IpswCatalogResponse, AppError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs.max(1)))
        .user_agent("MacDFUToolkit/1.0")
        .build()
        .map_err(|e| AppError::HttpRequest {
            url: url.to_string(),
            message: e.to_string(),
        })?;

    let resp = client.get(url).send().await.map_err(|e| {
        if e.is_timeout() {
            AppError::NetworkTimeout { timeout_secs }
        } else {
            AppError::HttpRequest {
                url: url.to_string(),
                message: e.to_string(),
            }
        }
    })?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(AppError::HttpStatus {
            url: url.to_string(),
            status,
        });
    }

    let body = resp.text().await.map_err(|e| AppError::HttpRequest {
        url: url.to_string(),
        message: e.to_string(),
    })?;

    parse_ipsw_catalog_json(&body, expected_model, url)
}
