//! Typed IPSW catalog and download validation models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogSigningStatus {
    SignedCatalogReported,
    UnsignedCatalogReported,
    Unknown,
}

impl CatalogSigningStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SignedCatalogReported => "Signed (Catalog-Reported — NOT Apple TSS)",
            Self::UnsignedCatalogReported => "Unsigned (Catalog-Reported)",
            Self::Unknown => "Unknown (Recheck Required)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpswEntry {
    pub model_identifier: String,
    pub version: String,
    pub build_id: String,
    pub release_date: String,
    pub filesize_bytes: u64,
    pub signing_status: CatalogSigningStatus,
    pub download_url: String,
    pub is_apple_cdn: bool,
    pub sha256: Option<String>,
    pub filename: String,
}

impl IpswEntry {
    pub fn size_gib(&self) -> f64 {
        self.filesize_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    }

    pub fn version_tuple(&self) -> (u32, u32, u32) {
        let mut parts = self
            .version
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok());
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpswCatalogResponse {
    pub device_name: String,
    pub model_identifier: String,
    pub source_url: String,
    pub retrieved_at: DateTime<Utc>,
    pub entries: Vec<IpswEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileValidationReport {
    pub path: String,
    pub filename: String,
    pub file_kind: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub checksum_verified: Option<bool>,
    pub checksum_note: String,
    pub archive_integrity_ok: bool,
    pub has_build_manifest: bool,
    pub notes: Vec<String>,
}
