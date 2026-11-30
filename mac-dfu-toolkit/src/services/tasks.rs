//! Thread-safe Live Task & Operations Queue Manager for Apple Silicon DFU Studio v2.0.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskState {
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskTemplate {
    UsbDfuScan,
    DependencyAudit,
    IpswCatalogCheck,
    HdmiCaptureProbe,
    ValidateLocalFile,
    ExportSanitizedReport,
    CustomChecklist,
}

impl TaskTemplate {
    pub fn all() -> &'static [Self] {
        &[
            Self::UsbDfuScan,
            Self::DependencyAudit,
            Self::IpswCatalogCheck,
            Self::HdmiCaptureProbe,
            Self::ValidateLocalFile,
            Self::ExportSanitizedReport,
            Self::CustomChecklist,
        ]
    }

    pub fn from_index(idx: u32) -> Self {
        Self::all()
            .get(idx as usize)
            .copied()
            .unwrap_or(Self::CustomChecklist)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::UsbDfuScan => "Apple USB & DFU Probe",
            Self::DependencyAudit => "System & DFU Stack Dependency Audit",
            Self::IpswCatalogCheck => "Fetch Macmini9,1 IPSW Catalog",
            Self::HdmiCaptureProbe => "HDMI Capture & Video Tools Probe",
            Self::ValidateLocalFile => "Validate Local IPSW / PKG / DMG",
            Self::ExportSanitizedReport => "Export Sanitized Diagnostic Report",
            Self::CustomChecklist => "Custom Checklist Task",
        }
    }

    pub fn category(&self) -> &'static str {
        match self {
            Self::UsbDfuScan => "USB/DFU",
            Self::DependencyAudit => "Diagnostics",
            Self::IpswCatalogCheck => "IPSW",
            Self::HdmiCaptureProbe => "HDMI",
            Self::ValidateLocalFile => "Validation",
            Self::ExportSanitizedReport => "Reports",
            Self::CustomChecklist => "Checklist",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::UsbDfuScan => {
                "Scans sysfs, lsusb, and irecovery -q to evaluate all 4 USB/R-W/DFU/Restore states (read-only)."
            }
            Self::DependencyAudit => {
                "Checks required Arch Linux binaries, pkg-config libraries, and Macmini9,1 libirecovery support."
            }
            Self::IpswCatalogCheck => {
                "Queries api.ipsw.me for Macmini9,1 signed firmware entries and latest macOS build."
            }
            Self::HdmiCaptureProbe => {
                "Probes V4L2 USB HDMI capture cards (/dev/video*), DRM HDMI ports, and ffmpeg/mpv availability."
            }
            Self::ValidateLocalFile => {
                "Inspects a local .ipsw, .pkg, or .dmg file (ZIP integrity, BuildManifest.plist, SHA-256)."
            }
            Self::ExportSanitizedReport => {
                "Generates sanitized Markdown and JSON diagnostic reports (0600 permissions) in the reports folder."
            }
            Self::CustomChecklist => {
                "Creates a manual tracking item in the queue (e.g., cable check or backup confirmation) with a Mark Done button."
            }
        }
    }

    pub fn requires_file_path(&self) -> bool {
        matches!(self, Self::ValidateLocalFile)
    }

    pub fn is_manual(&self) -> bool {
        matches!(self, Self::CustomChecklist)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: u64,
    pub title: String,
    pub category: String,
    pub state: TaskState,
    pub detail: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub is_manual: bool,
}

impl TaskRecord {
    pub fn duration_ms(&self) -> Option<i64> {
        self.finished_at
            .map(|end| (end - self.started_at).num_milliseconds().max(0))
    }
}

type CancelRegistry = Arc<Mutex<Vec<(u64, Arc<AtomicBool>)>>>;

#[derive(Clone, Default)]
pub struct TaskManager {
    next_id: Arc<AtomicU64>,
    tasks: Arc<Mutex<Vec<TaskRecord>>>,
    cancellers: CancelRegistry,
}

impl TaskManager {
    pub fn new() -> Self {
        Self {
            next_id: Arc::new(AtomicU64::new(1)),
            tasks: Arc::new(Mutex::new(Vec::new())),
            cancellers: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn start_task(&self, category: &str, title: &str, detail: &str) -> (u64, Arc<AtomicBool>) {
        self.insert_task(category, title, detail, false)
    }

    pub fn add_checklist_task(&self, category: &str, title: &str, detail: &str) -> u64 {
        let (id, _) = self.insert_task(category, title, detail, true);
        id
    }

    fn insert_task(
        &self,
        category: &str,
        title: &str,
        detail: &str,
        is_manual: bool,
    ) -> (u64, Arc<AtomicBool>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        let rec = TaskRecord {
            id,
            title: title.to_string(),
            category: category.to_string(),
            state: TaskState::Running,
            detail: detail.to_string(),
            started_at: Utc::now(),
            finished_at: None,
            is_manual,
        };
        if let Ok(mut list) = self.tasks.lock() {
            if list.len() >= 200 {
                list.remove(0);
            }
            list.push(rec);
        }
        if let Ok(mut c) = self.cancellers.lock() {
            c.push((id, cancel.clone()));
        }
        (id, cancel)
    }

    pub fn update_detail(&self, id: u64, detail: &str) {
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|r| r.id == id) {
                if t.state == TaskState::Running {
                    t.detail = detail.to_string();
                }
            }
        }
    }

    pub fn finish_task(&self, id: u64, state: TaskState, detail: &str) {
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|r| r.id == id) {
                // Never overwrite a task that was already cancelled by the user
                if t.state == TaskState::Cancelled && state != TaskState::Cancelled {
                    return;
                }
                t.state = state;
                t.detail = detail.to_string();
                t.finished_at = Some(Utc::now());
            }
        }
        if let Ok(mut c) = self.cancellers.lock() {
            c.retain(|(tid, _)| *tid != id);
        }
    }

    pub fn cancel_task(&self, id: u64) -> bool {
        let mut found = false;
        if let Ok(c) = self.cancellers.lock() {
            if let Some((_, flag)) = c.iter().find(|(tid, _)| *tid == id) {
                flag.store(true, Ordering::Relaxed);
                found = true;
            }
        }
        if found {
            self.finish_task(id, TaskState::Cancelled, "Cancelled by user.");
        }
        found
    }

    pub fn cancel_all_running(&self) {
        let ids: Vec<u64> = self
            .cancellers
            .lock()
            .map(|c| c.iter().map(|(id, _)| *id).collect())
            .unwrap_or_default();
        for id in ids {
            let _ = self.cancel_task(id);
        }
    }

    pub fn list(&self, state_filter: Option<TaskState>) -> Vec<TaskRecord> {
        self.tasks
            .lock()
            .map(|list| {
                list.iter()
                    .filter(|t| state_filter.map(|f| t.state == f).unwrap_or(true))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn clear_finished(&self) {
        if let Ok(mut list) = self.tasks.lock() {
            list.retain(|t| t.state == TaskState::Running);
        }
    }
}

pub fn resolve_task_title(template: TaskTemplate, custom_title: &str) -> String {
    let trimmed = custom_title.trim();
    if trimmed.is_empty() {
        template.label().to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn validate_task_request(
    template: TaskTemplate,
    custom_title: &str,
    file_path: &str,
) -> Result<String, String> {
    if template.requires_file_path() && file_path.trim().is_empty() {
        return Err("Select or enter a local .ipsw, .pkg, or .dmg file path first.".to_string());
    }
    Ok(resolve_task_title(template, custom_title))
}
