//! Sanitized Markdown and JSON diagnostic report exporter.

use crate::errors::AppError;
use crate::models::diagnostic::DiagnosticSnapshot;
use crate::services::logger::sanitize_text;
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};

pub fn render_markdown_report(snapshot: &DiagnosticSnapshot) -> String {
    let mut lines = vec![
        "# Mac DFU Toolkit — Diagnostic Report".to_string(),
        String::new(),
        format!("- **Application Version**: `{}`", snapshot.app_version),
        format!(
            "- **Generated (UTC)**: `{}`",
            snapshot.generated_at.to_rfc3339()
        ),
        format!(
            "- **Selected Target**: {}",
            snapshot.selected_target.display_name()
        ),
        String::new(),
        "## 1. Host Environment".to_string(),
        format!(
            "- **OS**: {} (`Arch={}`)",
            snapshot.host.os_name, snapshot.host.is_arch_linux
        ),
        format!(
            "- **Kernel / Architecture**: `{}` / `{}`",
            snapshot.host.kernel, snapshot.host.architecture
        ),
        format!(
            "- **Disk Free**: `{:.2} GiB` / `{:.2} GiB`",
            snapshot.host.disk_free_gib(),
            snapshot.host.disk_total_gib()
        ),
        format!(
            "- **Network**: `{}` — {}",
            snapshot.host.network_state.label(),
            snapshot.host.network_detail
        ),
        String::new(),
        "## 2. Utility Availability".to_string(),
    ];

    for u in &snapshot.host.utilities {
        lines.push(format!(
            "- `{}`: `{}` ({})",
            u.name,
            if u.installed { "PASS" } else { "MISSING" },
            u.version
        ));
    }

    lines.push(String::new());
    lines.push("## 3. USB & DFU Diagnostics".to_string());
    lines.push(format!(
        "- **USB Status**: `{}`",
        snapshot.usb_state.label()
    ));
    lines.push(format!(
        "- **DFU Candidate Status**: `{}`",
        snapshot.dfu_state.label()
    ));
    lines.push(format!(
        "- **Total USB Devices**: `{}`",
        snapshot.usb_devices.len()
    ));
    for d in &snapshot.usb_devices {
        lines.push(format!(
            "- Bus {} Dev {} | `{}` | {} ({:?})",
            d.bus,
            d.device,
            d.vid_pid(),
            d.description,
            d.state
        ));
    }

    lines.push(String::new());
    lines.push("## 4. IPSW Catalog Status".to_string());
    lines.push(format!(
        "- **Status**: `{}`",
        snapshot.ipsw_catalog_state.label()
    ));
    lines.push(format!("- **Summary**: {}", snapshot.ipsw_catalog_summary));

    if !snapshot.warnings.is_empty() {
        lines.push(String::new());
        lines.push("## 5. Warnings & Limitations".to_string());
        for w in &snapshot.warnings {
            lines.push(format!("- {w}"));
        }
    }

    lines.push(String::new());
    lines.push("## 6. Recommended Next Actions".to_string());
    for s in &snapshot.next_steps {
        lines.push(format!("- {s}"));
    }

    lines.push(String::new());
    lines.push("## 7. Activation Lock Policy".to_string());
    lines.push(
        "> DFU Revive/Restore does NOT remove server-side Find My Activation Lock. Official Apple Support: https://al-support.apple.com/"
            .to_string(),
    );

    sanitize_text(&lines.join("\n"))
}

pub fn export_diagnostic_reports(
    snapshot: &DiagnosticSnapshot,
    report_dir: &Path,
) -> Result<(PathBuf, PathBuf), AppError> {
    fs::create_dir_all(report_dir)?;
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let md_path = report_dir.join(format!("mac_dfu_report_{ts}.md"));
    let json_path = report_dir.join(format!("mac_dfu_report_{ts}.json"));

    let md = render_markdown_report(snapshot);
    fs::write(&md_path, md)?;

    let raw_json = serde_json::to_string_pretty(snapshot)
        .map_err(|e| AppError::MalformedJson(e.to_string()))?;
    fs::write(&json_path, sanitize_text(&raw_json))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&md_path, fs::Permissions::from_mode(0o600));
        let _ = fs::set_permissions(&json_path, fs::Permissions::from_mode(0o600));
    }

    Ok((md_path, json_path))
}
