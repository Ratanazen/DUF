//! Bounded, private-permission (0600) structured logger with secret sanitization.

use crate::models::diagnostic::{LogEntry, LogSeverity};
use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_IN_MEMORY_LOGS: usize = 500;

/// Redact sensitive tokens, passwords, and email addresses from log lines or reports.
pub fn sanitize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for token in input.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim();
        let lower = trimmed.to_lowercase();
        let is_secret = lower.starts_with("ghp_")
            || lower.starts_with("sk-")
            || lower.contains("password=")
            || lower.contains("token=")
            || lower.contains("secret=")
            || lower.contains("bearer")
            || (trimmed.contains('@') && trimmed.contains('.') && !trimmed.starts_with("http"));
        if is_secret {
            let trailing: String = token.chars().skip_while(|c| !c.is_whitespace()).collect();
            out.push_str("[REDACTED]");
            out.push_str(&trailing);
        } else {
            out.push_str(token);
        }
    }
    out
}

#[derive(Clone)]
pub struct ActivityLogger {
    entries: Arc<Mutex<Vec<LogEntry>>>,
    log_path: PathBuf,
    max_file_bytes: u64,
}

impl ActivityLogger {
    pub fn new(log_path: PathBuf, max_file_bytes: u64) -> Self {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        Self {
            entries: Arc::new(Mutex::new(Vec::new())),
            log_path,
            max_file_bytes: max_file_bytes.max(64 * 1024),
        }
    }

    pub fn default_log_path() -> PathBuf {
        dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mac-dfu-toolkit")
            .join("activity.log")
    }

    pub fn record(&self, severity: LogSeverity, component: &str, message: &str) {
        let clean_msg = sanitize_text(message);
        let entry = LogEntry {
            timestamp: Utc::now(),
            severity,
            component: component.to_string(),
            message: clean_msg.clone(),
        };

        match severity {
            LogSeverity::Info => tracing::info!(component, "{}", clean_msg),
            LogSeverity::Warn => tracing::warn!(component, "{}", clean_msg),
            LogSeverity::Error => tracing::error!(component, "{}", clean_msg),
        }

        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() >= MAX_IN_MEMORY_LOGS {
                guard.remove(0);
            }
            guard.push(entry.clone());
        }

        self.append_bounded_file(&entry);
    }

    pub fn info(&self, component: &str, message: &str) {
        self.record(LogSeverity::Info, component, message);
    }

    pub fn warn(&self, component: &str, message: &str) {
        self.record(LogSeverity::Warn, component, message);
    }

    pub fn error(&self, component: &str, message: &str) {
        self.record(LogSeverity::Error, component, message);
    }

    pub fn snapshot(&self, severity_filter: Option<LogSeverity>) -> Vec<LogEntry> {
        let guard = match self.entries.lock() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        guard
            .iter()
            .filter(|e| severity_filter.map(|f| e.severity == f).unwrap_or(true))
            .cloned()
            .collect()
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.clear();
        }
        let _ = fs::write(&self.log_path, "");
    }

    pub fn log_path(&self) -> &PathBuf {
        &self.log_path
    }

    fn append_bounded_file(&self, entry: &LogEntry) {
        if let Ok(meta) = fs::metadata(&self.log_path) {
            if meta.len() >= self.max_file_bytes {
                let backup = self.log_path.with_extension("log.prev");
                let _ = fs::rename(&self.log_path, backup);
            }
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let _ = writeln!(
                file,
                "[{}] [{}] [{}] {}",
                entry.timestamp.to_rfc3339(),
                entry.severity.label(),
                entry.component,
                entry.message
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&self.log_path, fs::Permissions::from_mode(0o600));
            }
        }
    }
}
