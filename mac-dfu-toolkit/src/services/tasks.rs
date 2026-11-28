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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: u64,
    pub title: String,
    pub category: String,
    pub state: TaskState,
    pub detail: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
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

    pub fn finish_task(&self, id: u64, state: TaskState, detail: &str) {
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|r| r.id == id) {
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
