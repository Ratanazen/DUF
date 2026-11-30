//! Overview Dashboard view with front-facing Mac device icon hero card,
//! live device specs, native IPSW file picker, validation progress bar, and host telemetry.

use crate::models::device::TargetModel;
use crate::services::apple_device::{inspect_connected_apple_device, AppleDeviceFamily};
use crate::services::dependencies::check_all_dependencies;
use crate::services::dfu_probe::libirecovery_contains_model;
use crate::services::tasks::TaskState;
use crate::services::validation::inspect_ipsw_manifest_fast;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Entry, FileDialog, FileFilter, Image, Label,
    Orientation, ProgressBar, ScrolledWindow, StringList,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::PathBuf;

pub fn resolve_asset_path(rel_path: &str) -> Option<PathBuf> {
    let fname = PathBuf::from(rel_path)
        .file_name()
        .map(|f| f.to_os_string())?;
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            candidates.push(bin_dir.join("../assets").join(&fname));
            candidates.push(bin_dir.join("../share/mac-dfu-toolkit").join(&fname));
            candidates.push(bin_dir.join(rel_path));
        }
    }
    if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
        if !xdg_data.trim().is_empty() {
            candidates.push(PathBuf::from(xdg_data).join("mac-dfu-toolkit").join(&fname));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(
            PathBuf::from(home)
                .join(".local/share/mac-dfu-toolkit")
                .join(&fname),
        );
    }
    candidates.push(PathBuf::from("/usr/share/mac-dfu-toolkit").join(&fname));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel_path));
    candidates.into_iter().find(|p| p.is_file())
}

fn set_device_hero_icon(img: &Image, family: AppleDeviceFamily) {
    if let Some(svg_path) = resolve_asset_path(family.icon_filename()) {
        img.set_from_file(Some(&svg_path));
    } else {
        img.set_icon_name(Some("computer-symbolic"));
    }
    img.set_pixel_size(148);
}

fn load_device_hero_icon() -> Image {
    let img = Image::new();
    set_device_hero_icon(&img, AppleDeviceFamily::MacMini);
    img.set_valign(Align::Center);
    img
}

pub fn build_dashboard(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 16);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // Header Row
    let header_row = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("Overview — Mac Update & Recovery Readiness"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let refresh_btn = Button::with_label("Refresh Overview");
    header_row.append(&title);
    header_row.append(&refresh_btn);
    container.append(&header_row);

    // Front-Facing Indigo-Teal Glassmorphic Hero Showcase Card
    let hero_card = GtkBox::new(Orientation::Vertical, 0);
    hero_card.add_css_class("hero-showcase");
    hero_card.set_margin_top(4);
    hero_card.set_margin_bottom(4);

    let hero_inner = GtkBox::new(Orientation::Horizontal, 28);
    hero_inner.set_margin_top(24);
    hero_inner.set_margin_bottom(18);
    hero_inner.set_margin_start(28);
    hero_inner.set_margin_end(28);

    let device_icon = load_device_hero_icon();
    device_icon.set_pixel_size(164);

    let spec_col = GtkBox::new(Orientation::Vertical, 9);
    spec_col.set_hexpand(true);
    spec_col.set_valign(Align::Center);

    let hero_model_lbl = Label::new(Some("Scanning Apple USB Devices..."));
    hero_model_lbl.add_css_class("hero-title");
    hero_model_lbl.set_xalign(0.0);

    let hero_chip_lbl = Label::new(Some("Product Type: —"));
    hero_chip_lbl.add_css_class("hero-spec-row");
    hero_chip_lbl.set_xalign(0.0);
    hero_chip_lbl.set_selectable(true);

    let hero_os_lbl = Label::new(Some("OS / Mode: —"));
    hero_os_lbl.add_css_class("hero-spec-row");
    hero_os_lbl.set_xalign(0.0);
    hero_os_lbl.set_selectable(true);

    let hero_usb_lbl = Label::new(Some("Hardware IDs: —"));
    hero_usb_lbl.add_css_class("hero-spec-muted");
    hero_usb_lbl.set_xalign(0.0);
    hero_usb_lbl.set_selectable(true);

    let hero_ipsw_lbl = Label::new(Some("Selected IPSW: None selected"));
    hero_ipsw_lbl.add_css_class("hero-spec-muted");
    hero_ipsw_lbl.set_xalign(0.0);
    hero_ipsw_lbl.set_wrap(true);

    spec_col.append(&hero_model_lbl);
    spec_col.append(&hero_chip_lbl);
    spec_col.append(&hero_os_lbl);
    spec_col.append(&hero_usb_lbl);
    spec_col.append(&hero_ipsw_lbl);

    hero_inner.append(&device_icon);
    hero_inner.append(&spec_col);
    hero_card.append(&hero_inner);

    // IPSW Input File Picker Row inside Hero Card
    let ipsw_row = GtkBox::new(Orientation::Horizontal, 10);
    ipsw_row.set_margin_start(28);
    ipsw_row.set_margin_end(28);
    ipsw_row.set_margin_bottom(14);

    let ipsw_entry = Entry::builder()
        .placeholder_text(
            "Select or enter local .ipsw firmware file for Mac update / restore readiness...",
        )
        .hexpand(true)
        .build();
    ipsw_entry.add_css_class("hero-ipsw-entry");
    let browse_btn = Button::with_label("Browse IPSW...");
    browse_btn.add_css_class("hero-glass-btn");
    ipsw_row.append(&ipsw_entry);
    ipsw_row.append(&browse_btn);
    hero_card.append(&ipsw_row);

    // Centered Frosted Glass "Start" Action Button (matching reference layout)
    let start_row = GtkBox::new(Orientation::Horizontal, 0);
    start_row.set_halign(Align::Center);
    start_row.set_margin_bottom(20);
    let start_check_btn = Button::with_label("Start");
    start_check_btn.add_css_class("hero-start-btn");
    start_row.append(&start_check_btn);
    hero_card.append(&start_row);

    // Full-Width Accent Progress Bar + Bottom Status Strip
    let progress_bar = ProgressBar::new();
    progress_bar.add_css_class("hero-progress");
    progress_bar.set_fraction(0.0);
    hero_card.append(&progress_bar);

    let status_strip = GtkBox::new(Orientation::Horizontal, 0);
    status_strip.add_css_class("hero-status-strip");
    let progress_status = Label::new(Some(
        "Press \"Start\" to inspect connected Mac / iPhone USB device, USB errors, host system, and IPSW readiness",
    ));
    progress_status.add_css_class("hero-status-text");
    progress_status.set_hexpand(true);
    progress_status.set_halign(Align::Center);
    progress_status.set_wrap(true);
    status_strip.append(&progress_status);
    hero_card.append(&status_strip);
    container.append(&hero_card);

    // Structured Live "About All" Inspection Card below Hero
    let report_card = GtkBox::new(Orientation::Vertical, 6);
    report_card.add_css_class("card");
    report_card.add_css_class("live-report-card");
    let live_summary_lbl = Label::new(Some(
        "Press 'Start' above to view full live inspection (Mac Mode, USB Errors, Host System, IPSW Validation).",
    ));
    live_summary_lbl.set_xalign(0.0);
    live_summary_lbl.set_wrap(true);
    live_summary_lbl.set_selectable(true);
    live_summary_lbl.add_css_class("monospace");
    report_card.append(&live_summary_lbl);
    container.append(&report_card);

    // Host & Target Summary Group
    let host_group = adw::PreferencesGroup::builder()
        .title("Host &amp; Target Summary")
        .description("Read-only Arch Linux host telemetry and selected Apple target")
        .build();

    let os_row = adw::ActionRow::builder()
        .title("Host OS &amp; Kernel")
        .build();
    let arch_row = adw::ActionRow::builder().title("Host Architecture").build();
    let disk_row = adw::ActionRow::builder().title("Disk Free Space").build();
    let usb_row = adw::ActionRow::builder()
        .title("USB Detection Status")
        .build();
    let dfu_row = adw::ActionRow::builder()
        .title("DFU Candidate Status")
        .build();
    let ipsw_row_status = adw::ActionRow::builder()
        .title("IPSW Catalog Status")
        .build();
    let ts_row = adw::ActionRow::builder()
        .title("Last Diagnostic Timestamp")
        .build();

    let target_names: Vec<&str> = TargetModel::ALL
        .iter()
        .map(TargetModel::display_name)
        .collect();
    let dropdown = DropDown::new(Some(StringList::new(&target_names)), gtk4::Expression::NONE);
    let current_idx = TargetModel::ALL
        .iter()
        .position(|m| *m == ctx.config.borrow().target_model)
        .unwrap_or(0) as u32;
    dropdown.set_selected(current_idx);
    dropdown.set_valign(Align::Center);

    let target_row = adw::ActionRow::builder()
        .title("Target Mac Model")
        .subtitle("User-selected target (USB ID alone never proves exact model)")
        .build();
    target_row.add_suffix(&dropdown);

    host_group.add(&target_row);
    host_group.add(&os_row);
    host_group.add(&arch_row);
    host_group.add(&disk_row);
    host_group.add(&usb_row);
    host_group.add(&dfu_row);
    host_group.add(&ipsw_row_status);
    host_group.add(&ts_row);
    container.append(&host_group);

    let next_group = adw::PreferencesGroup::builder()
        .title("Recommended Next Steps")
        .description("Non-destructive Apple-supported guidance")
        .build();
    let next_label = Label::new(None);
    next_label.set_wrap(true);
    next_label.set_xalign(0.0);
    next_label.set_margin_top(6);
    next_label.set_margin_bottom(6);
    next_group.add(&next_label);
    container.append(&next_group);

    let populate = {
        let ctx = ctx.clone();
        let device_icon = device_icon.clone();
        let hero_model_lbl = hero_model_lbl.clone();
        let hero_chip_lbl = hero_chip_lbl.clone();
        let hero_os_lbl = hero_os_lbl.clone();
        let hero_usb_lbl = hero_usb_lbl.clone();
        let os_row = os_row.clone();
        let arch_row = arch_row.clone();
        let disk_row = disk_row.clone();
        let usb_row = usb_row.clone();
        let dfu_row = dfu_row.clone();
        let ipsw_row_status = ipsw_row_status.clone();
        let ts_row = ts_row.clone();
        let next_label = next_label.clone();
        move || {
            let snap = ctx.snapshot.borrow().clone();
            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
            let live_dev = inspect_connected_apple_device(&candidates);

            if live_dev.connected {
                set_device_hero_icon(&device_icon, live_dev.family);
                hero_model_lbl.set_text(&live_dev.display_name);
                hero_chip_lbl.set_text(&format!("Product Type: {}", live_dev.product_type));
                hero_os_lbl.set_text(&format!(
                    "OS Version: {} · Mode: {} (via {})",
                    live_dev.os_version, live_dev.connection_mode, live_dev.source
                ));
                hero_usb_lbl.set_text(&format!(
                    "{} · {}",
                    live_dev.hardware_ids, live_dev.usb_summary
                ));
            } else {
                let fallback_fam = match snap.selected_target {
                    TargetModel::MacMiniM1 => AppleDeviceFamily::MacMini,
                    TargetModel::AppleSiliconMacBook | TargetModel::IntelMacBook => {
                        AppleDeviceFamily::MacBook
                    }
                };
                set_device_hero_icon(&device_icon, fallback_fam);
                hero_model_lbl.set_text("No Apple USB Device Connected");
                hero_chip_lbl.set_text(&format!(
                    "Selected Target Profile: {}",
                    snap.selected_target.display_name()
                ));
                hero_os_lbl.set_text(
                    "Connect any iPhone, iPad, MacBook, or Mac mini via USB and click 'Refresh Overview'.",
                );
                hero_usb_lbl.set_text(&format!(
                    "Host USB: [{}] ({} devices) · DFU Port: {}",
                    snap.usb_state.label(),
                    snap.usb_devices.len(),
                    snap.selected_target.dfu_port_hint()
                ));
            }

            os_row.set_subtitle(&glib::markup_escape_text(&format!(
                "{} — Kernel {}",
                snap.host.os_name, snap.host.kernel
            )));
            arch_row.set_subtitle(&glib::markup_escape_text(&snap.host.architecture));
            disk_row.set_subtitle(&format!(
                "{:.2} GiB free / {:.2} GiB total",
                snap.host.disk_free_gib(),
                snap.host.disk_total_gib()
            ));
            usb_row.set_subtitle(&format!(
                "[{}] {} USB device(s) enumerated",
                snap.usb_state.label(),
                snap.usb_devices.len()
            ));
            dfu_row.set_subtitle(&format!(
                "[{}] Candidate DFU check (05ac:1227 / 05ac:1281)",
                snap.dfu_state.label()
            ));
            ipsw_row_status.set_subtitle(&glib::markup_escape_text(&format!(
                "[{}] {}",
                snap.ipsw_catalog_state.label(),
                snap.ipsw_catalog_summary
            )));
            ts_row.set_subtitle(&snap.generated_at.to_rfc3339());
            let steps_text = snap
                .next_steps
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{}. {}", i + 1, s))
                .collect::<Vec<_>>()
                .join("\n");
            next_label.set_text(&steps_text);
        }
    };

    populate();

    // Native GTK4 FileDialog for selecting .ipsw file
    {
        let ipsw_entry = ipsw_entry.clone();
        let hero_ipsw_lbl = hero_ipsw_lbl.clone();
        let logger = ctx.logger.clone();
        browse_btn.connect_clicked(move |btn| {
            let filter = FileFilter::new();
            filter.set_name(Some("Apple IPSW Firmware (*.ipsw)"));
            filter.add_pattern("*.ipsw");
            filter.add_pattern("*.IPSW");

            let filters = gtk4::gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Select macOS IPSW Firmware File")
                .filters(&filters)
                .build();

            let root_win = btn.root().and_downcast::<gtk4::Window>();
            let ipsw_entry = ipsw_entry.clone();
            let hero_ipsw_lbl = hero_ipsw_lbl.clone();
            let logger = logger.clone();
            dialog.open(
                root_win.as_ref(),
                gtk4::gio::Cancellable::NONE,
                move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let path_str = path.to_string_lossy().to_string();
                            ipsw_entry.set_text(&path_str);
                            hero_ipsw_lbl.set_text(&format!("Selected IPSW: {}", path.display()));
                            logger.info(
                                "dashboard",
                                &format!("Selected IPSW file: {}", path.display()),
                            );
                        }
                    }
                },
            );
        });
    }

    // "Start" button: full live inspection (Mac/Apple USB + USB Errors + Host System + IPSW Validation)
    {
        let ctx_start = ctx.clone();
        let device_icon = device_icon.clone();
        let hero_model_lbl = hero_model_lbl.clone();
        let hero_chip_lbl = hero_chip_lbl.clone();
        let hero_os_lbl = hero_os_lbl.clone();
        let hero_usb_lbl = hero_usb_lbl.clone();
        let ipsw_entry = ipsw_entry.clone();
        let hero_ipsw_lbl = hero_ipsw_lbl.clone();
        let progress_bar = progress_bar.clone();
        let progress_status = progress_status.clone();
        let live_summary_lbl = live_summary_lbl.clone();

        start_check_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let path_str = ipsw_entry.text().trim().to_string();
            let candidates = ctx_start.config.borrow().candidate_dfu_usb_ids.clone();
            let selected_target = ctx_start.config.borrow().target_model;
            let snap_host = ctx_start.snapshot.borrow().host.clone();

            progress_bar.set_fraction(0.2);
            progress_status.set_text("Running full inspection: USB device, Mac mode, system stack, and IPSW...");
            let (task_id, _cancel) = ctx_start.tasks.start_task(
                "Diagnostics",
                "Full Live Inspection (Start)",
                "Scanning Apple USB device, dependencies, and selected IPSW...",
            );

            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let live_dev = inspect_connected_apple_device(&candidates);
                let deps = check_all_dependencies();
                let deps_ok = deps.iter().filter(|d| d.state == crate::models::diagnostic::CheckState::Pass).count();
                let deps_total = deps.len();
                let has_macmini_table = libirecovery_contains_model("Macmini9,1");

                let ipsw_res = if path_str.is_empty() {
                    None
                } else {
                    Some(inspect_ipsw_manifest_fast(&PathBuf::from(&path_str)))
                };
                let _ = tx.send((live_dev, deps_ok, deps_total, has_macmini_table, ipsw_res));
            });

            let btn = btn.clone();
            let device_icon = device_icon.clone();
            let hero_model_lbl = hero_model_lbl.clone();
            let hero_chip_lbl = hero_chip_lbl.clone();
            let hero_os_lbl = hero_os_lbl.clone();
            let hero_usb_lbl = hero_usb_lbl.clone();
            let hero_ipsw_lbl = hero_ipsw_lbl.clone();
            let progress_bar = progress_bar.clone();
            let progress_status = progress_status.clone();
            let live_summary_lbl = live_summary_lbl.clone();
            let logger = ctx_start.logger.clone();
            let tasks_ref = ctx_start.tasks.clone();

            glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                match rx.try_recv() {
                    Ok((live_dev, deps_ok, deps_total, has_macmini_table, ipsw_res)) => {
                        progress_bar.set_fraction(1.0);

                        if live_dev.connected {
                            set_device_hero_icon(&device_icon, live_dev.family);
                            hero_model_lbl.set_text(&live_dev.display_name);
                            hero_chip_lbl.set_text(&format!("Product Type: {}", live_dev.product_type));
                            hero_os_lbl.set_text(&format!(
                                "OS Version: {} · Mode: {} (via {})",
                                live_dev.os_version, live_dev.connection_mode, live_dev.source
                            ));
                            hero_usb_lbl.set_text(&format!(
                                "{} · {}",
                                live_dev.hardware_ids, live_dev.usb_summary
                            ));
                        } else {
                            let fallback_fam = match selected_target {
                                TargetModel::MacMiniM1 => AppleDeviceFamily::MacMini,
                                TargetModel::AppleSiliconMacBook | TargetModel::IntelMacBook => {
                                    AppleDeviceFamily::MacBook
                                }
                            };
                            set_device_hero_icon(&device_icon, fallback_fam);
                            hero_model_lbl.set_text("No Apple USB Device Connected");
                            hero_chip_lbl.set_text(&format!(
                                "Selected Target Profile: {}",
                                selected_target.display_name()
                            ));
                            hero_os_lbl.set_text(
                                "Connect any iPhone, iPad, MacBook, or Mac mini via USB and click 'Start'.",
                            );
                            hero_usb_lbl.set_text(&format!(
                                "DFU Port Hint: {}",
                                selected_target.dfu_port_hint()
                            ));
                        }

                        let usb_error_line = if live_dev.connected {
                            format!(
                                "[PASS] Connected — {} ({}) | {}",
                                live_dev.display_name,
                                live_dev.connection_mode,
                                live_dev.mode_guidance
                            )
                        } else {
                            format!(
                                "[USB ERROR] No Apple USB device (05ac:*) detected. Connect a data-capable USB-C cable to: {}",
                                selected_target.dfu_port_hint()
                            )
                        };

                        let (ipsw_line, ipsw_ok) = match ipsw_res {
                            None => (
                                "[NOT SELECTED] មិនទាន់ជ្រើសរើសឯកសារ .ipsw ទេ — សូមចុច 'Browse IPSW...'".to_string(),
                                false,
                            ),
                            Some(Ok(rep)) => {
                                let size_gib = rep.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                                let compat_kh = if rep.supports_macmini9_1 {
                                    "ត្រូវគ្នា (Macmini9,1 VERIFIED)"
                                } else {
                                    "មិនត្រូវគ្នាជាមួយ Macmini9,1 ទេ!"
                                };
                                hero_ipsw_lbl.set_text(&format!(
                                    "IPSW: macOS {} (Build {}) · {:.2} GiB · {}",
                                    rep.product_version, rep.build_version, size_gib, compat_kh
                                ));
                                (
                                    format!(
                                        "[PASS] {} | macOS {} (Build {}) | {:.2} GiB | {} (គាំទ្រ {} ម៉ូដែល) — សម្រាប់ SHA-256 ពេញលេញ សូមប្រើផ្ទាំង Download Validation",
                                        rep.filename,
                                        rep.product_version,
                                        rep.build_version,
                                        size_gib,
                                        compat_kh,
                                        rep.supported_models_count
                                    ),
                                    rep.supports_macmini9_1,
                                )
                            }
                            Some(Err(e)) => (format!("[IPSW ERROR] ឯកសារ IPSW មិនត្រឹមត្រូវ៖ {e}"), false),
                        };

                        let verdict = if !live_dev.connected {
                            "BLOCKED — មិនទាន់រកឃើញ Mac តាម USB ទេ។ សូមដោតខ្សែ USB-C ទៅរន្ធខាងឆ្វេងបំផុត។"
                        } else if live_dev.connection_mode.contains("05ac:1901") {
                            "MAC CONNECTED (05ac:1901 — មិនទាន់ចូល DFU ទេ) — សូមបញ្ចូល Mac mini M1 ទៅ DFU Mode (05ac:1227) ឬប្រើ Finder Revive លើ Mac ទីពីរ។"
                        } else if !ipsw_ok {
                            "WAITING FOR IPSW — សូមជ្រើសរើសឯកសារ .ipsw ដែលត្រូវគ្នាជាមួយ Macmini9,1។"
                        } else {
                            "READY FOR OFFICIAL RECOVERY — ប្រើ Finder លើ Mac ទីពីរ (ជ្រើស Revive Mac មុន Restore Mac)។"
                        };

                        let full_report = format!(
                            "=== សង្ខេបព័ត៌មានទាំងអស់ (ABOUT ALL — LIVE INSPECTION) ===\n\
                             ឧបករណ៍ Mac / Apple : {} ({})\n\
                             ស្ថានភាព Mode       : {}\n\
                             Hardware IDs       : {}\n\
                             ស្ថានភាព USB / កំហុស : {}\n\
                             ប្រព័ន្ធ Host Linux   : {} ({} / {}) | ទំហំទំនេរ៖ {:.2} GiB\n\
                             ឧបករណ៍ដំឡើងរួច       : {}/{} ready | libirecovery Macmini9,1: {}\n\
                             ឯកសារ IPSW Update : {}\n\
                             លទ្ធផលសង្ខេប        : {}\n\
                             គោលការណ៍សុវត្ថិភាព   : មិនគាំទ្រ Activation Lock Bypass ទេ (https://al-support.apple.com/)",
                            live_dev.display_name,
                            live_dev.product_type,
                            live_dev.connection_mode,
                            live_dev.hardware_ids,
                            usb_error_line,
                            snap_host.os_name,
                            snap_host.kernel,
                            snap_host.architecture,
                            snap_host.disk_free_gib(),
                            deps_ok,
                            deps_total,
                            if has_macmini_table { "VERIFIED" } else { "NOT FOUND" },
                            ipsw_line,
                            verdict
                        );

                        live_summary_lbl.set_text(&full_report);
                        progress_status.set_text(verdict);
                        tasks_ref.finish_task(task_id, TaskState::Completed, verdict);
                        logger.info("dashboard", &format!("Start full check completed: {verdict}"));
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        progress_bar.pulse();
                        glib::ControlFlow::Continue
                    }
                    Err(_) => {
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                }
            });
        });
    }

    {
        let ctx = ctx.clone();
        let populate = populate.clone();
        dropdown.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            if let Some(&model) = TargetModel::ALL.get(idx) {
                ctx.config.borrow_mut().target_model = model;
                ctx.logger.info(
                    "dashboard",
                    &format!("Target model changed to {}", model.display_name()),
                );
                let fresh = ctx.build_fresh_snapshot();
                *ctx.snapshot.borrow_mut() = fresh;
                populate();
            }
        });
    }

    {
        let ctx = ctx.clone();
        refresh_btn.connect_clicked(move |_| {
            ctx.logger
                .info("dashboard", "Refreshing overview diagnostics...");
            let fresh = ctx.build_fresh_snapshot();
            *ctx.snapshot.borrow_mut() = fresh;
            populate();
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
