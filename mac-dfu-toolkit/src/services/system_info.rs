//! Host environment diagnostics (read-only).

use crate::commands::safe_process::run_safe_command;
use crate::models::diagnostic::{CheckState, HostDiagnostics, UtilityCheck};
use chrono::Utc;
use std::fs;
use std::path::Path;

pub fn parse_os_release(content: &str) -> (String, bool) {
    let mut name = String::from("Unknown Linux");
    let mut is_arch = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("PRETTY_NAME=") {
            name = v.trim_matches('"').to_string();
        } else if let Some(v) = trimmed.strip_prefix("ID=") {
            is_arch = v.trim_matches('"') == "arch";
        }
    }
    (name, is_arch)
}

pub fn parse_df_bytes(df_output: &str) -> (u64, u64) {
    // Expects output from `df -B1 --output=size,avail <path>`
    let Some(data_line) = df_output.lines().nth(1) else {
        return (0, 0);
    };
    let mut cols = data_line.split_whitespace();
    let total = cols.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let avail = cols.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    (total, avail)
}

pub fn query_disk_space_bytes(path: &Path) -> (u64, u64) {
    let target = if path.exists() {
        path
    } else {
        path.parent().unwrap_or_else(|| Path::new("/"))
    };
    let target_str = target.to_string_lossy();
    match run_safe_command("df", &["-B1", "--output=size,avail", &target_str], 4) {
        Ok(out) => parse_df_bytes(&out.stdout),
        Err(_) => (0, 0),
    }
}

pub fn probe_utility(name: &str, version_flag: &str) -> UtilityCheck {
    match run_safe_command(name, &[version_flag], 4) {
        Ok(out) => {
            let ver = out
                .stdout
                .lines()
                .next()
                .or_else(|| out.stderr.lines().next())
                .unwrap_or("installed")
                .trim()
                .to_string();
            UtilityCheck {
                name: name.to_string(),
                installed: true,
                version: ver,
            }
        }
        Err(_) => UtilityCheck {
            name: name.to_string(),
            installed: false,
            version: "MISSING".to_string(),
        },
    }
}

pub fn collect_host_diagnostics(disk_check_path: &Path) -> HostDiagnostics {
    let os_raw = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let (os_name, is_arch_linux) = parse_os_release(&os_raw);

    let kernel = run_safe_command("uname", &["-r"], 3)
        .map(|o| o.stdout.trim().to_string())
        .unwrap_or_else(|_| "Unknown".into());
    let architecture = run_safe_command("uname", &["-m"], 3)
        .map(|o| o.stdout.trim().to_string())
        .unwrap_or_else(|_| std::env::consts::ARCH.to_string());

    let (disk_total_bytes, disk_free_bytes) = query_disk_space_bytes(disk_check_path);

    let utilities = vec![
        probe_utility("lsusb", "--version"),
        probe_utility("lsblk", "--version"),
        probe_utility("bsdtar", "--version"),
        probe_utility("irecovery", "-V"),
        probe_utility("idevicerestore", "--version"),
        probe_utility("pkg-config", "--version"),
    ];

    HostDiagnostics {
        os_name,
        is_arch_linux,
        kernel,
        architecture,
        disk_free_bytes,
        disk_total_bytes,
        network_state: CheckState::NotTested,
        network_detail: "Run network/catalog check to verify HTTPS connectivity.".into(),
        utilities,
        timestamp: Utc::now(),
    }
}

pub async fn check_https_connectivity(timeout_secs: u64) -> (CheckState, String) {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent("MacDFUToolkit/1.0")
        .build()
    {
        Ok(c) => c,
        Err(e) => return (CheckState::Fail, format!("TLS client init failed: {e}")),
    };

    let url = "https://support.apple.com/en-us/108900";
    match client.head(url).send().await {
        Ok(resp) if resp.status().is_success() || resp.status().is_redirection() => (
            CheckState::Pass,
            format!("HTTPS reachable (HTTP {}) at {url}", resp.status().as_u16()),
        ),
        Ok(resp) => (
            CheckState::Warning,
            format!("Unexpected HTTP {} from {url}", resp.status().as_u16()),
        ),
        Err(e) if e.is_timeout() => (
            CheckState::Fail,
            format!("Network timeout after {timeout_secs}s contacting Apple Support"),
        ),
        Err(e) => (CheckState::Fail, format!("Network unreachable: {e}")),
    }
}
