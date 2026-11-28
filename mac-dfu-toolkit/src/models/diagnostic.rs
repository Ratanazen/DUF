//! Diagnostic states, host snapshot, and structured log entry models.

use crate::models::device::{TargetModel, UsbDeviceInfo};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckState {
    Pass,
    Fail,
    Warning,
    Blocked,
    NotTested,
}

impl CheckState {
    pub fn label(&self) -> &'static str {
        match self {
            CheckState::Pass => "PASS",
            CheckState::Fail => "FAIL",
            CheckState::Warning => "WARNING",
            CheckState::Blocked => "BLOCKED",
            CheckState::NotTested => "NOT TESTED",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtilityCheck {
    pub name: String,
    pub installed: bool,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostDiagnostics {
    pub os_name: String,
    pub is_arch_linux: bool,
    pub kernel: String,
    pub architecture: String,
    pub disk_free_bytes: u64,
    pub disk_total_bytes: u64,
    pub network_state: CheckState,
    pub network_detail: String,
    pub utilities: Vec<UtilityCheck>,
    pub timestamp: DateTime<Utc>,
}

impl HostDiagnostics {
    pub fn disk_free_gib(&self) -> f64 {
        self.disk_free_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    }

    pub fn disk_total_gib(&self) -> f64 {
        self.disk_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticSnapshot {
    pub app_version: String,
    pub selected_target: TargetModel,
    pub host: HostDiagnostics,
    pub usb_devices: Vec<UsbDeviceInfo>,
    pub usb_state: CheckState,
    pub dfu_state: CheckState,
    pub ipsw_catalog_state: CheckState,
    pub ipsw_catalog_summary: String,
    pub warnings: Vec<String>,
    pub next_steps: Vec<String>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogSeverity {
    Info,
    Warn,
    Error,
}

impl LogSeverity {
    pub fn label(&self) -> &'static str {
        match self {
            LogSeverity::Info => "INFO",
            LogSeverity::Warn => "WARN",
            LogSeverity::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub severity: LogSeverity,
    pub component: String,
    pub message: String,
}
