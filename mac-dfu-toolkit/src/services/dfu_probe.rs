//! Safe read-only DFU & kernel USB diagnostic probes (`journalctl -k`, `irecovery -q`, `idevicerestore --help`).

use crate::commands::safe_process::run_safe_command;
use crate::errors::AppError;
use crate::models::diagnostic::CheckState;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeOutcome {
    pub command: String,
    pub state: CheckState,
    pub exit_code: Option<i32>,
    pub output: String,
    pub hint: String,
}

pub fn probe_kernel_usb_logs() -> ProbeOutcome {
    match run_safe_command("journalctl", &["-k", "-n", "40", "--no-pager"], 5) {
        Ok(out) => {
            let usb_lines: Vec<&str> = out
                .stdout
                .lines()
                .filter(|l| {
                    let low = l.to_lowercase();
                    low.contains("usb") || low.contains("apple") || low.contains("05ac")
                })
                .collect();
            let text = if usb_lines.is_empty() {
                "No recent USB kernel messages in last 40 kernel log lines.".into()
            } else {
                usb_lines.join("\n")
            };
            ProbeOutcome {
                command: "journalctl -k -n 40 --no-pager".into(),
                state: CheckState::Pass,
                exit_code: out.exit_code,
                output: text,
                hint: "Read-only kernel USB event log.".into(),
            }
        }
        Err(AppError::CommandFailed { code, stderr, .. }) => {
            let perm = stderr.to_lowercase().contains("permission")
                || stderr.to_lowercase().contains("no journal files");
            ProbeOutcome {
                command: "journalctl -k -n 40 --no-pager".into(),
                state: if perm {
                    CheckState::Blocked
                } else {
                    CheckState::Fail
                },
                exit_code: code,
                output: stderr,
                hint: if perm {
                    "Add user to systemd-journal group to inspect kernel USB logs without root."
                        .into()
                } else {
                    "journalctl returned an error.".into()
                },
            }
        }
        Err(e) => ProbeOutcome {
            command: "journalctl -k -n 40 --no-pager".into(),
            state: CheckState::Fail,
            exit_code: None,
            output: e.to_string(),
            hint: "Ensure systemd/journalctl is available.".into(),
        },
    }
}

pub fn probe_irecovery_query() -> ProbeOutcome {
    match run_safe_command("irecovery", &["-q"], 6) {
        Ok(out) => ProbeOutcome {
            command: "irecovery -q".into(),
            state: CheckState::Pass,
            exit_code: out.exit_code,
            output: out.stdout,
            hint: "Verified live DFU/Recovery hardware identity.".into(),
        },
        Err(AppError::CommandFailed { code, stderr, .. }) => {
            let low = stderr.to_lowercase();
            let is_perm = low.contains("permission") || low.contains("access denied");
            ProbeOutcome {
                command: "irecovery -q".into(),
                state: if is_perm {
                    CheckState::Blocked
                } else {
                    CheckState::Warning
                },
                exit_code: code,
                output: if stderr.is_empty() {
                    "No DFU/Recovery device responded to irecovery -q.".into()
                } else {
                    stderr
                },
                hint: if is_perm {
                    "USB permission denied. Configure a udev rule for Apple DFU or verify group access.".into()
                } else {
                    "Connect Mac mini M1 in DFU mode via the leftmost USB-C port and retry.".into()
                },
            }
        }
        Err(e) => ProbeOutcome {
            command: "irecovery -q".into(),
            state: CheckState::Blocked,
            exit_code: None,
            output: e.to_string(),
            hint: "Install or build libirecovery/irecovery first.".into(),
        },
    }
}

pub fn probe_idevicerestore_help() -> ProbeOutcome {
    match run_safe_command("idevicerestore", &["--help"], 4) {
        Ok(out) => {
            let preview: String = out.stdout.lines().take(18).collect::<Vec<_>>().join("\n");
            ProbeOutcome {
                command: "idevicerestore --help".into(),
                state: CheckState::Pass,
                exit_code: out.exit_code,
                output: preview,
                hint: "Executable verified. Note: Apple Silicon macOS restore on Linux remains EXPERIMENTAL.".into(),
            }
        }
        Err(e) => ProbeOutcome {
            command: "idevicerestore --help".into(),
            state: CheckState::Fail,
            exit_code: None,
            output: e.to_string(),
            hint: "idevicerestore is not installed in PATH.".into(),
        },
    }
}

pub fn libirecovery_contains_model(model: &str) -> bool {
    let needle = model.as_bytes();
    for path in [
        "/usr/local/lib/libirecovery-1.0.so",
        "/usr/lib/libirecovery-1.0.so",
    ] {
        if Path::new(path).is_file() {
            if let Ok(bytes) = fs::read(path) {
                if bytes.windows(needle.len()).any(|w| w == needle) {
                    return true;
                }
            }
        }
    }
    false
}
