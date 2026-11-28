//! Read-only system, USB, DFU, and storage diagnostic collectors for Arch Linux.
//! Never modifies disks, partitions, or connected devices.

use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct HostSystemInfo {
    pub distro: String,
    pub is_arch: bool,
    pub kernel: String,
    pub arch: String,
    pub hostname: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub mem_total_gib: f64,
    pub mem_avail_gib: f64,
    pub uptime: String,
    pub disk_summary: String,
}

#[derive(Debug, Clone)]
pub struct StackToolStatus {
    pub name: String,
    pub installed: bool,
    pub version: String,
}

#[derive(Debug, Clone)]
pub struct UsbDevice {
    pub raw: String,
    pub is_apple: bool,
    pub mode: String,
}

#[derive(Debug, Clone, Default)]
pub struct DfuStatus {
    pub dfu_usb_present: bool,
    pub recovery_usb_present: bool,
    pub product: Option<String>,
    pub cpid: Option<String>,
    pub bdid: Option<String>,
    pub mode: Option<String>,
    pub libirecovery_has_macmini9_1: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct FullSystemSnapshot {
    pub host: HostSystemInfo,
    pub stack: Vec<StackToolStatus>,
    pub usb_devices: Vec<UsbDevice>,
    pub usb_topology: String,
    pub block_devices: String,
    pub dfu: DfuStatus,
}

fn run_readonly(cmd: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(cmd).args(args).output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        Some(if stdout.is_empty() { stderr } else { stdout })
    } else if !stderr.is_empty() {
        Some(stderr)
    } else {
        None
    }
}

pub fn parse_os_release(content: &str) -> (String, bool) {
    let mut pretty = String::from("Unknown Linux");
    let mut is_arch = false;
    for line in content.lines() {
        if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
            pretty = val.trim().trim_matches('"').to_string();
        } else if let Some(val) = line.strip_prefix("ID=") {
            is_arch = val.trim().trim_matches('"') == "arch";
        }
    }
    (pretty, is_arch)
}

pub fn parse_cpuinfo(content: &str) -> (String, usize) {
    let mut model = String::from("Unknown CPU");
    let mut cores = 0usize;
    for line in content.lines() {
        if line.starts_with("processor") {
            cores += 1;
        } else if model == "Unknown CPU" && line.to_lowercase().starts_with("model name") {
            if let Some((_, val)) = line.split_once(':') {
                model = val.trim().to_string();
            }
        }
    }
    (model, cores.max(1))
}

pub fn parse_meminfo(content: &str) -> (f64, f64) {
    let mut total_kb = 0.0;
    let mut avail_kb = 0.0;
    for line in content.lines() {
        if line.starts_with("MemTotal:") {
            if let Some(num) = line.split_whitespace().nth(1) {
                total_kb = num.parse().unwrap_or(0.0);
            }
        } else if line.starts_with("MemAvailable:") {
            if let Some(num) = line.split_whitespace().nth(1) {
                avail_kb = num.parse().unwrap_or(0.0);
            }
        }
    }
    (total_kb / (1024.0 * 1024.0), avail_kb / (1024.0 * 1024.0))
}

pub fn parse_lsusb(output: &str) -> Vec<UsbDevice> {
    output
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let lower = line.to_lowercase();
            let is_apple = lower.contains("id 05ac:");
            let mode = if lower.contains("id 05ac:1227") {
                "DFU Mode (05ac:1227)".to_string()
            } else if lower.contains("id 05ac:1281") {
                "Recovery Mode (05ac:1281)".to_string()
            } else if is_apple {
                "Apple USB".to_string()
            } else {
                "Standard".to_string()
            };
            UsbDevice {
                raw: line.to_string(),
                is_apple,
                mode,
            }
        })
        .collect()
}

pub fn parse_irecovery_query(output: &str) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let mut product = None;
    let mut cpid = None;
    let mut bdid = None;
    let mut mode = None;
    for line in output.lines() {
        if let Some((k, v)) = line.split_once(": ") {
            match k.trim() {
                "PRODUCT" => product = Some(v.trim().to_string()),
                "CPID" => cpid = Some(v.trim().to_string()),
                "BDID" => bdid = Some(v.trim().to_string()),
                "MODE" => mode = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }
    (product, cpid, bdid, mode)
}

fn check_libirecovery_macmini() -> bool {
    let candidates = [
        "/usr/local/lib/libirecovery-1.0.so",
        "/usr/lib/libirecovery-1.0.so",
    ];
    for p in candidates {
        if Path::new(p).is_file() {
            if let Ok(bytes) = fs::read(p) {
                if bytes.windows(10).any(|w| w == b"Macmini9,1") {
                    return true;
                }
            }
        }
    }
    false
}

fn probe_stack() -> Vec<StackToolStatus> {
    let specs = [
        ("idevicerestore", "--version"),
        ("irecovery", "-V"),
        ("plistutil", "--version"),
        ("python3", "--version"),
        ("git", "--version"),
        ("bsdtar", "--version"),
    ];
    specs
        .iter()
        .map(|(name, flag)| match run_readonly(name, &[flag]) {
            Some(out) => {
                let first = out.lines().next().unwrap_or("installed").to_string();
                StackToolStatus {
                    name: (*name).to_string(),
                    installed: true,
                    version: first,
                }
            }
            None => StackToolStatus {
                name: (*name).to_string(),
                installed: false,
                version: "MISSING".to_string(),
            },
        })
        .collect()
}

pub fn collect_full_snapshot() -> FullSystemSnapshot {
    let os_text = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let (distro, is_arch) = parse_os_release(&os_text);

    let cpu_text = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let (cpu_model, cpu_cores) = parse_cpuinfo(&cpu_text);

    let mem_text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (mem_total_gib, mem_avail_gib) = parse_meminfo(&mem_text);

    let kernel = run_readonly("uname", &["-r"]).unwrap_or_else(|| "Unknown".into());
    let arch = run_readonly("uname", &["-m"]).unwrap_or_else(|| "Unknown".into());
    let hostname = fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "archlinux".into());
    let uptime = run_readonly("uptime", &["-p"]).unwrap_or_else(|| "Unknown".into());
    let disk_summary = run_readonly("df", &["-h", "/", "/home"]).unwrap_or_else(|| "Unavailable".into());

    let lsusb_raw = run_readonly("lsusb", &[]).unwrap_or_default();
    let usb_devices = parse_lsusb(&lsusb_raw);
    let usb_topology = run_readonly("lsusb", &["-t"]).unwrap_or_else(|| "Unavailable".into());
    let block_devices = run_readonly(
        "lsblk",
        &["-o", "NAME,SIZE,TRAN,RM,MODEL,FSTYPE,LABEL,MOUNTPOINTS"],
    )
    .unwrap_or_else(|| "Unavailable".into());

    let dfu_present = usb_devices.iter().any(|d| d.mode.contains("05ac:1227"));
    let rec_present = usb_devices.iter().any(|d| d.mode.contains("05ac:1281"));
    let has_macmini = check_libirecovery_macmini();

    let mut dfu = DfuStatus {
        dfu_usb_present: dfu_present,
        recovery_usb_present: rec_present,
        libirecovery_has_macmini9_1: has_macmini,
        message: if dfu_present {
            "Apple DFU USB (05ac:1227) detected.".into()
        } else if rec_present {
            "Apple Recovery USB (05ac:1281) detected (not DFU).".into()
        } else {
            "No Apple DFU device (05ac:1227) connected.".into()
        },
        ..Default::default()
    };

    if dfu_present {
        if let Some(q_out) = run_readonly("irecovery", &["-q"]) {
            let (product, cpid, bdid, mode) = parse_irecovery_query(&q_out);
            dfu.product = product;
            dfu.cpid = cpid;
            dfu.bdid = bdid;
            dfu.mode = mode;
        }
    }

    FullSystemSnapshot {
        host: HostSystemInfo {
            distro,
            is_arch,
            kernel,
            arch,
            hostname,
            cpu_model,
            cpu_cores,
            mem_total_gib,
            mem_avail_gib,
            uptime,
            disk_summary,
        },
        stack: probe_stack(),
        usb_devices,
        usb_topology,
        block_devices,
        dfu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_os_release() {
        let (name, is_arch) = parse_os_release("PRETTY_NAME=\"Arch Linux\"\nID=arch\n");
        assert_eq!(name, "Arch Linux");
        assert!(is_arch);
    }

    #[test]
    fn test_parse_meminfo() {
        let (total, avail) = parse_meminfo("MemTotal:       16777216 kB\nMemAvailable:    8388608 kB\n");
        assert!((total - 16.0).abs() < 0.01);
        assert!((avail - 8.0).abs() < 0.01);
    }

    #[test]
    fn test_parse_lsusb_apple_dfu() {
        let devs = parse_lsusb(
            "Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub\n\
             Bus 002 Device 004: ID 05ac:1227 Apple, Inc. Mobile Device (DFU Mode)\n",
        );
        assert_eq!(devs.len(), 2);
        assert!(!devs[0].is_apple);
        assert!(devs[1].is_apple);
        assert!(devs[1].mode.contains("05ac:1227"));
    }

    #[test]
    fn test_parse_irecovery_query() {
        let (prod, cpid, bdid, mode) =
            parse_irecovery_query("CPID: 0x8103\nBDID: 0x22\nPRODUCT: Macmini9,1\nMODE: DFU\n");
        assert_eq!(prod.as_deref(), Some("Macmini9,1"));
        assert_eq!(cpid.as_deref(), Some("0x8103"));
        assert_eq!(bdid.as_deref(), Some("0x22"));
        assert_eq!(mode.as_deref(), Some("DFU"));
    }
}
