//! Safe subprocess runner with explicit argument arrays (no shell interpolation),
//! hard execution timeouts, and bounded output sizes.

use crate::errors::AppError;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_MAX_OUTPUT_BYTES: usize = 256 * 1024; // 256 KiB

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

fn read_bounded<R: Read>(mut reader: R, limit: usize) -> (String, bool) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    while let Ok(n) = reader.read(&mut chunk) {
        if n == 0 {
            break;
        }
        let remaining = limit.saturating_sub(buf.len());
        if remaining == 0 {
            truncated = true;
            break;
        }
        if n > remaining {
            buf.extend_from_slice(&chunk[..remaining]);
            truncated = true;
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    (String::from_utf8_lossy(&buf).into_owned(), truncated)
}

/// Execute a binary directly (never via `sh -c`) with explicit timeout and bounded output.
pub fn run_safe_command(
    program: &str,
    args: &[&str],
    timeout_secs: u64,
) -> Result<CommandOutput, AppError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::CommandNotFound {
                    command: program.to_string(),
                }
            } else {
                AppError::Io(e)
            }
        })?;

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let status = loop {
        match child.try_wait()? {
            Some(st) => break st,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::CommandTimeout {
                        command: program.to_string(),
                        timeout_secs,
                    });
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    };

    let (stdout, out_trunc) = child
        .stdout
        .take()
        .map(|r| read_bounded(r, DEFAULT_MAX_OUTPUT_BYTES))
        .unwrap_or_default();
    let (stderr, err_trunc) = child
        .stderr
        .take()
        .map(|r| read_bounded(r, DEFAULT_MAX_OUTPUT_BYTES))
        .unwrap_or_default();

    if !status.success() {
        return Err(AppError::CommandFailed {
            command: program.to_string(),
            code: status.code(),
            stderr: stderr.trim().to_string(),
        });
    }

    Ok(CommandOutput {
        exit_code: status.code(),
        stdout,
        stderr,
        truncated: out_trunc || err_trunc,
    })
}
