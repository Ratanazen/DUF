//! Integration tests for host diagnostics, configuration validation, sanitization, and reports.

use chrono::Utc;
use mac_dfu_toolkit::commands::safe_process::run_safe_command;
use mac_dfu_toolkit::config::{AppConfig, ThemePreference};
use mac_dfu_toolkit::errors::AppError;
use mac_dfu_toolkit::models::device::TargetModel;
use mac_dfu_toolkit::models::diagnostic::{CheckState, DiagnosticSnapshot, HostDiagnostics};
use mac_dfu_toolkit::services::dependencies::check_all_dependencies;
use mac_dfu_toolkit::services::logger::sanitize_text;
use mac_dfu_toolkit::services::reports::{export_diagnostic_reports, render_markdown_report};
use mac_dfu_toolkit::services::restore::{
    build_12_stage_workflow, evaluate_linux_restore_gate, RestoreConfirmationRequest,
    REQUIRED_ERASE_PHRASE,
};
use mac_dfu_toolkit::services::system_info::{parse_df_bytes, parse_os_release};
use tempfile::TempDir;

#[test]
fn test_os_release_and_df_parsing() {
    let (name, is_arch) = parse_os_release("PRETTY_NAME=\"Arch Linux\"\nID=arch\n");
    assert_eq!(name, "Arch Linux");
    assert!(is_arch);

    let (total, avail) = parse_df_bytes("1B-blocks Avail\n500000000000 120000000000\n");
    assert_eq!(total, 500_000_000_000);
    assert_eq!(avail, 120_000_000_000);
}

#[test]
fn test_config_save_load_and_validation() {
    let tmp = TempDir::new().unwrap();
    let cfg_path = tmp.path().join("config.toml");

    let cfg = AppConfig {
        theme: ThemePreference::Dark,
        refresh_interval_secs: 10,
        ..Default::default()
    };
    cfg.save_to(&cfg_path).unwrap();

    let loaded = AppConfig::load_from(&cfg_path).unwrap();
    assert_eq!(loaded.theme, ThemePreference::Dark);
    assert_eq!(loaded.refresh_interval_secs, 10);

    let invalid = AppConfig {
        refresh_interval_secs: 0,
        ..Default::default()
    };
    assert!(invalid.validate().is_err());
}

#[test]
fn test_report_export_and_secret_sanitization() {
    let tmp = TempDir::new().unwrap();
    let snap = DiagnosticSnapshot {
        app_version: "1.0.0".into(),
        selected_target: TargetModel::MacMiniM1,
        host: HostDiagnostics {
            os_name: "Arch Linux".into(),
            is_arch_linux: true,
            kernel: "7.2.15-arch1-1".into(),
            architecture: "x86_64".into(),
            disk_free_bytes: 50_000_000_000,
            disk_total_bytes: 500_000_000_000,
            network_state: CheckState::Pass,
            network_detail: "OK user@example.com token=ghp_12345678901234567890".into(),
            utilities: Vec::new(),
            timestamp: Utc::now(),
        },
        usb_devices: Vec::new(),
        usb_state: CheckState::Pass,
        dfu_state: CheckState::NotTested,
        ipsw_catalog_state: CheckState::NotTested,
        ipsw_catalog_summary: "Not fetched".into(),
        warnings: vec!["Warning test".into()],
        next_steps: vec!["Step 1".into()],
        generated_at: Utc::now(),
    };

    let md = render_markdown_report(&snap);
    assert!(!md.contains("user@example.com"));
    assert!(!md.contains("ghp_12345678901234567890"));
    assert!(md.contains("[REDACTED]"));

    let (md_path, json_path) = export_diagnostic_reports(&snap, tmp.path()).unwrap();
    assert!(md_path.is_file());
    assert!(json_path.is_file());

    let clean = sanitize_text("password=secret123 sk-abcdef1234567890");
    assert!(!clean.contains("secret123"));
    assert!(!clean.contains("sk-abcdef1234567890"));
}

#[test]
fn test_dependency_probe_and_subprocess_timeout() {
    let deps = check_all_dependencies();
    assert!(deps.len() >= 10);
    assert!(deps.iter().any(|d| d.name == "rustc"));
    assert!(deps.iter().any(|d| d.name == "GTK4"));
    assert!(deps.iter().any(|d| d.name == "Libadwaita"));

    let timeout_err = run_safe_command("sleep", &["3"], 1).unwrap_err();
    assert!(matches!(timeout_err, AppError::CommandTimeout { .. }));
}

#[test]
fn test_12_stage_workflow_and_restore_safety_gate() {
    let stages = build_12_stage_workflow();
    assert_eq!(stages.len(), 12);

    // Mismatched model is blocked
    let bad = RestoreConfirmationRequest {
        target_model: "Macmini9,1".into(),
        detected_product: Some("iPhone14,5".into()),
        firmware_path: "/tmp/test.ipsw".into(),
        firmware_validated: true,
        libirecovery_supported: true,
        user_confirmed_erase: true,
        confirmation_phrase: REQUIRED_ERASE_PHRASE.into(),
    };
    assert!(matches!(
        evaluate_linux_restore_gate(&bad),
        Err(AppError::SafetyBlocked(_))
    ));

    // All gates satisfied returns preview only (never executes automatically)
    let ok_req = RestoreConfirmationRequest {
        target_model: "Macmini9,1".into(),
        detected_product: Some("Macmini9,1".into()),
        firmware_path: "/tmp/test.ipsw".into(),
        firmware_validated: true,
        libirecovery_supported: true,
        user_confirmed_erase: true,
        confirmation_phrase: REQUIRED_ERASE_PHRASE.into(),
    };
    let preview = evaluate_linux_restore_gate(&ok_req).unwrap();
    assert!(preview.contains("EXPERIMENTAL"));
}
