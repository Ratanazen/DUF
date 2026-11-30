//! Zero-dependency native Rust USB sysfs, interface-descriptor & `/dev/bus/usb` permission scanner.
//! Compiled with `rustc -O -C strip=symbols rust/rios_usb_probe.rs -o bin/rios-usb-probe` (<400 KiB).
//! Read-only inspection only; never modifies devices or fabricates missing fields.

use std::env;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn mask_serial(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 8 {
        raw.to_string()
    } else {
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}...{tail}")
    }
}

fn scan_interfaces(dev_dir: &Path) -> String {
    let mut ifaces: Vec<String> = Vec::new();
    if let Ok(children) = fs::read_dir(dev_dir) {
        for child in children.flatten() {
            let cp = child.path();
            if !cp.is_dir() {
                continue;
            }
            let Some(cls) = read_trimmed(&cp.join("bInterfaceClass")) else {
                continue;
            };
            let sub = read_trimmed(&cp.join("bInterfaceSubClass")).unwrap_or_else(|| "00".to_string());
            let proto = read_trimmed(&cp.join("bInterfaceProtocol")).unwrap_or_else(|| "00".to_string());
            let iname = read_trimmed(&cp.join("interface")).unwrap_or_default();
            let dir_name = cp
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            ifaces.push(format!(
                "{{\"interface_dir\":{},\"interface_class\":{},\"interface_subclass\":{},\"interface_protocol\":{},\"interface_name\":{}}}",
                json_escape(&dir_name),
                json_escape(&cls.to_lowercase()),
                json_escape(&sub.to_lowercase()),
                json_escape(&proto.to_lowercase()),
                json_escape(&iname),
            ));
        }
    }
    format!("[{}]", ifaces.join(","))
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut sysfs_root = "/sys/bus/usb/devices".to_string();
    let mut dev_root = "/dev/bus/usb".to_string();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--sysfs" && i + 1 < args.len() {
            sysfs_root = args[i + 1].clone();
            i += 2;
        } else if args[i] == "--dev-usb" && i + 1 < args.len() {
            dev_root = args[i + 1].clone();
            i += 2;
        } else {
            i += 1;
        }
    }

    let entries = match fs::read_dir(&sysfs_root) {
        Ok(e) => e,
        Err(_) => {
            println!("[]");
            return;
        }
    };

    let mut items: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(vid) = read_trimmed(&p.join("idVendor")).map(|v| v.to_lowercase()) else {
            continue;
        };
        let pid = read_trimmed(&p.join("idProduct"))
            .map(|v| v.to_lowercase())
            .unwrap_or_else(|| "0000".to_string());
        let bus_num = read_trimmed(&p.join("busnum"))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let dev_num = read_trimmed(&p.join("devnum"))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let bus = format!("{bus_num:03}");
        let dev = format!("{dev_num:03}");

        let manufacturer = read_trimmed(&p.join("manufacturer")).unwrap_or_default();
        let product = read_trimmed(&p.join("product")).unwrap_or_default();
        let serial_masked = read_trimmed(&p.join("serial")).map(|s| mask_serial(&s));
        let bcd_device = read_trimmed(&p.join("bcdDevice"));
        let speed = read_trimmed(&p.join("speed"));
        let interfaces_json = scan_interfaces(&p);

        let node_path = if bus_num > 0 && dev_num > 0 {
            Some(format!("{dev_root}/{bus}/{dev}"))
        } else {
            None
        };

        let (exists, rw, perm_denied, mode_octal, uid, gid) = match &node_path {
            Some(np) if Path::new(np).exists() => {
                let (m, u, g) = fs::metadata(np)
                    .map(|meta| {
                        (
                            Some(format!("{:04o}", meta.mode() & 0o7777)),
                            Some(meta.uid()),
                            Some(meta.gid()),
                        )
                    })
                    .unwrap_or((None, None, None));
                match OpenOptions::new().read(true).write(true).open(np) {
                    Ok(_) => (true, true, false, m, u, g),
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                        (true, false, true, m, u, g)
                    }
                    Err(_) => (true, false, false, m, u, g),
                }
            }
            _ => (false, false, false, None, None, None),
        };

        let serial_json = serial_masked
            .as_deref()
            .map(json_escape)
            .unwrap_or_else(|| "null".to_string());
        let bcd_json = bcd_device
            .as_deref()
            .map(json_escape)
            .unwrap_or_else(|| "null".to_string());
        let speed_json = speed
            .as_deref()
            .map(json_escape)
            .unwrap_or_else(|| "null".to_string());
        let node_json = node_path
            .as_deref()
            .map(json_escape)
            .unwrap_or_else(|| "null".to_string());
        let mode_json = mode_octal
            .as_deref()
            .map(json_escape)
            .unwrap_or_else(|| "null".to_string());
        let uid_json = uid
            .map(|u| u.to_string())
            .unwrap_or_else(|| "null".to_string());
        let gid_json = gid
            .map(|g| g.to_string())
            .unwrap_or_else(|| "null".to_string());

        let obj = format!(
            "{{\"vendor_id\":{},\"product_id\":{},\"bus\":{},\"device_num\":{},\"manufacturer\":{},\"product\":{},\"serial_masked\":{},\"bcd_device\":{},\"speed_mbps\":{},\"sysfs_path\":{},\"node_path\":{},\"node_exists\":{},\"readable_writable\":{},\"permission_denied\":{},\"mode_octal\":{},\"owner_uid\":{},\"group_gid\":{},\"interfaces\":{}}}",
            json_escape(&vid),
            json_escape(&pid),
            json_escape(&bus),
            json_escape(&dev),
            json_escape(&manufacturer),
            json_escape(&product),
            serial_json,
            bcd_json,
            speed_json,
            json_escape(&p.display().to_string()),
            node_json,
            exists,
            rw,
            perm_denied,
            mode_json,
            uid_json,
            gid_json,
            interfaces_json,
        );
        items.push(obj);
    }

    println!("[{}]", items.join(","));
}
