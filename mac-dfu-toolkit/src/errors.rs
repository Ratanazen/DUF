//! Explicit typed error definitions for Mac DFU Toolkit.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Command '{command}' not found in PATH")]
    CommandNotFound { command: String },

    #[error("Command '{command}' timed out after {timeout_secs}s")]
    CommandTimeout { command: String, timeout_secs: u64 },

    #[error("Command '{command}' failed with exit code {code:?}: {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },

    #[error("HTTP request to '{url}' failed: {message}")]
    HttpRequest { url: String, message: String },

    #[error("HTTP status error {status} from '{url}'")]
    HttpStatus { url: String, status: u16 },

    #[error("Network request timed out after {timeout_secs}s")]
    NetworkTimeout { timeout_secs: u64 },

    #[error("Malformed IPSW catalog JSON: {0}")]
    MalformedJson(String),

    #[error("Missing required metadata field: {0}")]
    MissingMetadata(String),

    #[error("IPSW catalog returned empty firmware list for model '{0}'")]
    EmptyFirmwareList(String),

    #[error("Model mismatch: requested '{expected}', catalog returned '{actual}'")]
    ModelMismatch { expected: String, actual: String },

    #[error("Insufficient disk space: {available_bytes} bytes available, {required_bytes} bytes required")]
    InsufficientDiskSpace {
        available_bytes: u64,
        required_bytes: u64,
    },

    #[error("File validation failed for '{path}': {reason}")]
    ValidationFailed { path: String, reason: String },

    #[error("Checksum mismatch for '{path}': expected {expected}, computed {computed}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        computed: String,
    },

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("Operation blocked by safety policy: {0}")]
    SafetyBlocked(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
