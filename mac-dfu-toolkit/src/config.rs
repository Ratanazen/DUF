//! Persistent application configuration stored in the standard Linux XDG config directory.
//! Never stores secrets or credentials.

use crate::errors::AppError;
use crate::models::device::TargetModel;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemePreference,
    pub target_model: TargetModel,
    pub refresh_interval_secs: u64,
    pub network_timeout_secs: u64,
    pub download_dir: PathBuf,
    pub report_dir: PathBuf,
    pub log_retention_max_bytes: u64,
    pub reduced_motion: bool,
    pub candidate_dfu_usb_ids: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let base_data = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mac-dfu-toolkit");
        Self {
            theme: ThemePreference::System,
            target_model: TargetModel::MacMiniM1,
            refresh_interval_secs: 5,
            network_timeout_secs: 15,
            download_dir: base_data.join("downloads"),
            report_dir: base_data.join("reports"),
            log_retention_max_bytes: 2 * 1024 * 1024, // 2 MiB bounded log file
            reduced_motion: false,
            // Configurable candidate IDs (05ac:1227 DFU, 05ac:1281 Recovery/Candidate)
            candidate_dfu_usb_ids: vec!["05ac:1227".to_string(), "05ac:1281".to_string()],
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mac-dfu-toolkit")
            .join("config.toml")
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.refresh_interval_secs < 2 || self.refresh_interval_secs > 300 {
            return Err(AppError::Config(
                "refresh_interval_secs must be between 2 and 300 seconds".into(),
            ));
        }
        if self.network_timeout_secs < 3 || self.network_timeout_secs > 120 {
            return Err(AppError::Config(
                "network_timeout_secs must be between 3 and 120 seconds".into(),
            ));
        }
        if self.log_retention_max_bytes < 64 * 1024
            || self.log_retention_max_bytes > 50 * 1024 * 1024
        {
            return Err(AppError::Config(
                "log_retention_max_bytes must be between 64 KiB and 50 MiB".into(),
            ));
        }
        if self.download_dir.as_os_str().is_empty() || self.report_dir.as_os_str().is_empty() {
            return Err(AppError::Config(
                "download_dir and report_dir must not be empty".into(),
            ));
        }
        Ok(())
    }

    pub fn load_from(path: &Path) -> Result<Self, AppError> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&raw).map_err(|e| AppError::Config(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), AppError> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self).map_err(|e| AppError::Config(e.to_string()))?;
        fs::write(path, encoded)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn load_default() -> Self {
        let path = Self::default_config_path();
        Self::load_from(&path).unwrap_or_default()
    }
}
