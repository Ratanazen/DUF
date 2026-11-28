//! 12-Stage Guided Recovery Workflow & Safe Linux Restore Backend Gate.
//! Defaults to diagnostics only; never executes destructive actions without explicit confirmation.

use crate::errors::AppError;
use crate::models::diagnostic::CheckState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryStage {
    pub number: u8,
    pub title: String,
    pub description: String,
    pub state: CheckState,
}

#[derive(Debug, Clone)]
pub struct RestoreConfirmationRequest {
    pub target_model: String,
    pub detected_product: Option<String>,
    pub firmware_path: String,
    pub firmware_validated: bool,
    pub libirecovery_supported: bool,
    pub user_confirmed_erase: bool,
    pub confirmation_phrase: String,
}

pub const REQUIRED_ERASE_PHRASE: &str = "ERASE AND RESTORE MAC";

pub fn build_12_stage_workflow() -> Vec<RecoveryStage> {
    vec![
        RecoveryStage {
            number: 1,
            title: "Preflight Checks".into(),
            description: "Verify Arch Linux host, disk space, network, and installed diagnostic utilities.".into(),
            state: CheckState::Pass,
        },
        RecoveryStage {
            number: 2,
            title: "Device Connection Instructions".into(),
            description: "Connect a verified USB-C data cable to the leftmost Thunderbolt port on Mac mini M1 (closest to Ethernet).".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 3,
            title: "USB Enumeration".into(),
            description: "Inspect lsusb / sysfs and kernel USB logs for candidate Apple devices.".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 4,
            title: "DFU Detection".into(),
            description: "Verify DFU mode state; do not treat a single USB ID alone as proof of Mac restore support.".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 5,
            title: "Device Information Collection".into(),
            description: "Query irecovery -q (read-only) to confirm PRODUCT=Macmini9,1 and CPID=0x8103.".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 6,
            title: "Firmware Compatibility Checks".into(),
            description: "Verify IPSW metadata matches Macmini9,1 and recheck signing status.".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 7,
            title: "IPSW Integrity Verification".into(),
            description: "Validate file size, ZIP archive, BuildManifest.plist, and SHA-256 checksum.".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 8,
            title: "Recovery-Method Selection".into(),
            description: "Prefer macOS Software Update, Recovery Reinstall, or Mac-host Finder 'Revive Mac' before 'Restore Mac'.".into(),
            state: CheckState::Warning,
        },
        RecoveryStage {
            number: 9,
            title: "User Confirmation".into(),
            description: "Full Restore permanently erases internal SSD data and requires explicit confirmation.".into(),
            state: CheckState::Blocked,
        },
        RecoveryStage {
            number: 10,
            title: "Operation Monitoring".into(),
            description: "Linux DFU Restore is EXPERIMENTAL/BLOCKED by default; use Finder on macOS 14+ (https://support.apple.com/en-us/108900).".into(),
            state: CheckState::Blocked,
        },
        RecoveryStage {
            number: 11,
            title: "Result Verification".into(),
            description: "Confirm macOS boots normally. Activation Lock still requires the original Apple Account (https://al-support.apple.com/).".into(),
            state: CheckState::NotTested,
        },
        RecoveryStage {
            number: 12,
            title: "Recovery Report Generation".into(),
            description: "Export sanitized Markdown + JSON diagnostic report from the Reports tab.".into(),
            state: CheckState::NotTested,
        },
    ]
}

/// Evaluate whether a destructive restore command could even be considered.
/// Always blocks on missing target match, unvalidated IPSW, missing confirmation, or experimental Linux status.
pub fn evaluate_linux_restore_gate(req: &RestoreConfirmationRequest) -> Result<String, AppError> {
    if req.detected_product.as_deref() != Some(req.target_model.as_str()) {
        return Err(AppError::SafetyBlocked(format!(
            "Target hardware mismatch: expected '{}', detected '{:?}'.",
            req.target_model, req.detected_product
        )));
    }
    if !req.libirecovery_supported {
        return Err(AppError::SafetyBlocked(
            "Upstream libirecovery target support is not verified.".into(),
        ));
    }
    if !req.firmware_validated || req.firmware_path.trim().is_empty() {
        return Err(AppError::SafetyBlocked(
            "IPSW firmware archive integrity has not been verified.".into(),
        ));
    }
    if !req.user_confirmed_erase || req.confirmation_phrase != REQUIRED_ERASE_PHRASE {
        return Err(AppError::SafetyBlocked(format!(
            "Explicit data-erasure confirmation required (exact phrase: '{REQUIRED_ERASE_PHRASE}')."
        )));
    }

    // Even when all gates pass, Apple Silicon macOS restore on Linux is EXPERIMENTAL;
    // return the exact preview command without executing automatically.
    Ok(format!(
        "[EXPERIMENTAL — MANUAL EXECUTION ONLY] idevicerestore -d -e \"{}\"",
        req.firmware_path
    ))
}
