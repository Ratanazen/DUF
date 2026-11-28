//! Apple Configurator-style Multi-Device Workspace for Arch Linux.
//! Provides a visual device canvas (Mac mini, MacBook, iPhone, iPad), top action toolbar
//! (Refresh, Select IPSW, Revive Preflight, Restore Safety Gate, Get Info), and live Device Inspector.
//! Strictly safe: never silently flashes or erases devices, and never bypasses Activation Lock.

use crate::services::apple_device::{
    check_live_dfu_status, list_connected_apple_devices, ConnectedAppleDevice,
};
use crate::services::dfu_probe::libirecovery_contains_model;
use crate::services::tasks::TaskState;
use crate::services::validation::{inspect_ipsw_manifest_fast, FastIpswSummary};
use crate::ui::dashboard::resolve_asset_path;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, FileDialog, FileFilter, FlowBox, Image, Label, Orientation,
    ScrolledWindow, SelectionMode, ToggleButton,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

fn make_device_tile(dev: &ConnectedAppleDevice) -> GtkBox {
    let tile = GtkBox::new(Orientation::Vertical, 8);
    tile.add_css_class("configurator-tile");
    tile.set_size_request(210, 195);
    tile.set_halign(Align::Center);
    tile.set_valign(Align::Center);

    let mode_badge = Label::new(Some(if dev.hardware_ids.contains("05ac:1227") {
        "DFU MODE"
    } else if dev.hardware_ids.contains("05ac:1281") {
        "RECOVERY"
    } else if dev.hardware_ids.contains("05ac:1901") {
        "MAC USB (1901)"
    } else {
        "APPLE USB"
    }));
    mode_badge.add_css_class("configurator-badge");
    mode_badge.set_halign(Align::Center);

    let img = Image::new();
    if let Some(svg) = resolve_asset_path(dev.family.icon_filename()) {
        img.set_from_file(Some(&svg));
    } else {
        img.set_icon_name(Some("computer-symbolic"));
    }
    img.set_pixel_size(96);

    let name_lbl = Label::new(Some(&dev.display_name));
    name_lbl.add_css_class("heading");
    name_lbl.set_halign(Align::Center);

    let type_lbl = Label::new(Some(&dev.product_type));
    type_lbl.add_css_class("dim-label");
    type_lbl.set_halign(Align::Center);
    type_lbl.set_wrap(true);
    type_lbl.set_max_width_chars(24);

    tile.append(&mode_badge);
    tile.append(&img);
    tile.append(&name_lbl);
    tile.append(&type_lbl);
    tile
}

pub fn build_configurator_view(ctx: UiContext, watch_active: Rc<Cell<bool>>) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(16);
    container.set_margin_bottom(16);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // Classic Apple Configurator Action Toolbar
    let toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Apple Configurator Workspace"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let live_watch_btn = ToggleButton::with_label("Live DFU Watch (2s)");
    let refresh_btn = Button::with_label("Refresh Devices");
    let ipsw_btn = Button::with_label("Select IPSW...");
    let info_btn = Button::with_label("Get Info");
    let revive_btn = Button::with_label("Revive Device");
    revive_btn.add_css_class("suggested-action");
    let restore_btn = Button::with_label("Restore...");
    restore_btn.add_css_class("destructive-action");

    toolbar.append(&title);
    toolbar.append(&live_watch_btn);
    toolbar.append(&refresh_btn);
    toolbar.append(&ipsw_btn);
    toolbar.append(&info_btn);
    toolbar.append(&revive_btn);
    toolbar.append(&restore_btn);
    container.append(&toolbar);

    // Easy Live DFU Mode & USB Open Status Banner
    let dfu_banner = GtkBox::new(Orientation::Vertical, 4);
    dfu_banner.add_css_class("dfu-banner-off");
    let dfu_headline_lbl = Label::new(Some("Checking Mac USB & DFU Mode..."));
    dfu_headline_lbl.add_css_class("heading");
    dfu_headline_lbl.set_xalign(0.0);
    dfu_headline_lbl.set_wrap(true);
    let dfu_detail_lbl = Label::new(Some("Checking /dev/bus/usb open status..."));
    dfu_detail_lbl.set_xalign(0.0);
    dfu_detail_lbl.set_wrap(true);
    dfu_detail_lbl.set_selectable(true);
    dfu_banner.append(&dfu_headline_lbl);
    dfu_banner.append(&dfu_detail_lbl);
    container.append(&dfu_banner);

    // Selected IPSW Ribbon
    let ipsw_ribbon = Label::new(Some(
        "Selected IPSW: None (Click 'Select IPSW...' to load & verify a macOS Universal IPSW in <1s)",
    ));
    ipsw_ribbon.set_xalign(0.0);
    ipsw_ribbon.set_wrap(true);
    ipsw_ribbon.add_css_class("dim-label");
    container.append(&ipsw_ribbon);

    // Central Multi-Device Visual Canvas (Apple Configurator Grid)
    let canvas_group = adw::PreferencesGroup::builder()
        .title("Connected Apple Devices (All Macs, iPhones &amp; iPads)")
        .description(
            "Click any device tile to inspect its USB descriptors, mode, and recovery readiness",
        )
        .build();

    let flow_box = FlowBox::new();
    flow_box.set_selection_mode(SelectionMode::Single);
    flow_box.set_max_children_per_line(4);
    flow_box.set_row_spacing(12);
    flow_box.set_column_spacing(12);
    flow_box.set_margin_top(8);
    flow_box.set_margin_bottom(8);
    canvas_group.add(&flow_box);
    container.append(&canvas_group);

    // Right / Bottom Live Device Inspector ("All About Selected Device")
    let inspector_group = adw::PreferencesGroup::builder()
        .title("Device Inspector — All About Connected Device")
        .description("Real-time sysfs, irecovery -q, and IPSW compatibility readout (Read-Only)")
        .build();

    let inspector_lbl = Label::new(Some("Scanning connected Apple USB devices..."));
    inspector_lbl.set_xalign(0.0);
    inspector_lbl.set_wrap(true);
    inspector_lbl.set_selectable(true);
    inspector_lbl.add_css_class("monospace");
    inspector_group.add(&inspector_lbl);
    container.append(&inspector_group);

    let devices_state: Rc<RefCell<Vec<ConnectedAppleDevice>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_idx: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
    let selected_ipsw: Rc<RefCell<Option<(PathBuf, FastIpswSummary)>>> =
        Rc::new(RefCell::new(None));

    let render_inspector = {
        let devices_state = devices_state.clone();
        let selected_idx = selected_idx.clone();
        let selected_ipsw = selected_ipsw.clone();
        let inspector_lbl = inspector_lbl.clone();
        move || {
            let devs = devices_state.borrow();
            let idx = *selected_idx.borrow();
            let Some(dev) = idx.and_then(|i| devs.get(i)) else {
                inspector_lbl.set_text(
                    "No Apple USB device currently selected.\n\
                     Plug in a Mac mini M1, MacBook, iPhone, or iPad via USB-C and click 'Refresh Devices'.",
                );
                return;
            };
            let ipsw_txt = match selected_ipsw.borrow().as_ref() {
                Some((p, s)) => format!(
                    "{} — macOS {} (Build {}, {:.2} GiB) | Macmini9,1: {}",
                    p.display(),
                    s.product_version,
                    s.build_version,
                    s.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
                    if s.supports_macmini9_1 {
                        "COMPATIBLE"
                    } else {
                        "NOT LISTED"
                    }
                ),
                None => "None selected".into(),
            };
            let has_libirec = libirecovery_contains_model("Macmini9,1");
            inspector_lbl.set_text(&format!(
                "Device Name      : {}\n\
                 Family           : {}\n\
                 Product Type     : {}\n\
                 Connection Mode  : {}\n\
                 OS Version       : {}\n\
                 Hardware IDs     : {}\n\
                 USB Bus / Speed  : {}\n\
                 Detection Source : {}\n\
                 libirecovery M1  : {}\n\
                 Selected IPSW    : {}\n\
                 Guidance         : {}\n\
                 Activation Lock  : Bypass NOT SUPPORTED (https://al-support.apple.com/)",
                dev.display_name,
                dev.family.label(),
                dev.product_type,
                dev.connection_mode,
                dev.os_version,
                dev.hardware_ids,
                dev.usb_summary,
                dev.source,
                if has_libirec {
                    "VERIFIED (Macmini9,1)"
                } else {
                    "Not detected"
                },
                ipsw_txt,
                dev.mode_guidance
            ));
        }
    };

    let scan_devices = {
        let ctx = ctx.clone();
        let flow_box = flow_box.clone();
        let devices_state = devices_state.clone();
        let selected_idx = selected_idx.clone();
        let render_inspector = render_inspector.clone();
        let dfu_banner = dfu_banner.clone();
        let dfu_headline_lbl = dfu_headline_lbl.clone();
        let dfu_detail_lbl = dfu_detail_lbl.clone();
        move || {
            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();

            // Update Easy DFU & USB Open Banner
            let live = check_live_dfu_status(&candidates);
            dfu_banner.remove_css_class("dfu-banner-ok");
            dfu_banner.remove_css_class("dfu-banner-warn");
            dfu_banner.remove_css_class("dfu-banner-off");
            dfu_banner.add_css_class(&live.badge_css);
            dfu_headline_lbl.set_text(&live.headline);
            dfu_detail_lbl.set_text(&live.detail);

            while let Some(ch) = flow_box.first_child() {
                flow_box.remove(&ch);
            }
            let found = list_connected_apple_devices(&candidates);
            if found.is_empty() {
                let empty = Label::new(Some(
                    "No Apple devices connected over USB (05ac:*). Connect a Mac mini, MacBook, iPhone, or iPad and click 'Refresh Devices'.",
                ));
                empty.set_margin_top(24);
                empty.set_margin_bottom(24);
                empty.set_wrap(true);
                empty.add_css_class("dim-label");
                flow_box.insert(&empty, -1);
                *devices_state.borrow_mut() = Vec::new();
                *selected_idx.borrow_mut() = None;
            } else {
                for dev in &found {
                    let tile = make_device_tile(dev);
                    flow_box.insert(&tile, -1);
                }
                *devices_state.borrow_mut() = found;
                *selected_idx.borrow_mut() = Some(0);
                if let Some(first) = flow_box.child_at_index(0) {
                    flow_box.select_child(&first);
                }
            }
            render_inspector();
        }
    };

    scan_devices();

    {
        let selected_idx = selected_idx.clone();
        let render_inspector = render_inspector.clone();
        flow_box.connect_selected_children_changed(move |fb| {
            let idx = fb.selected_children().first().map(|c| c.index() as usize);
            *selected_idx.borrow_mut() = idx;
            render_inspector();
        });
    }

    {
        let scan_devices = scan_devices.clone();
        let logger = ctx.logger.clone();
        refresh_btn.connect_clicked(move |_| {
            logger.info("configurator", "Refreshing connected Apple devices...");
            scan_devices();
        });
    }

    // Easy Live DFU Watch (auto-polls every 2 seconds so user sees 05ac:1901 -> 05ac:1227 live!)
    {
        let watch_active = watch_active.clone();
        let scan_devices = scan_devices.clone();
        let logger = ctx.logger.clone();
        live_watch_btn.connect_toggled(move |btn| {
            if btn.is_active() {
                watch_active.set(true);
                logger.info("configurator", "Started Live DFU Watch (2s interval).");
                let flag = watch_active.clone();
                let scan = scan_devices.clone();
                glib::timeout_add_seconds_local(2, move || {
                    if !flag.get() {
                        return glib::ControlFlow::Break;
                    }
                    scan();
                    glib::ControlFlow::Continue
                });
            } else {
                watch_active.set(false);
                logger.info("configurator", "Stopped Live DFU Watch.");
            }
        });
    }

    // Select IPSW with instant manifest inspection
    {
        let ctx = ctx.clone();
        let selected_ipsw = selected_ipsw.clone();
        let ipsw_ribbon = ipsw_ribbon.clone();
        let render_inspector = render_inspector.clone();
        ipsw_btn.connect_clicked(move |btn| {
            let filter = FileFilter::new();
            filter.set_name(Some("Apple IPSW Firmware (*.ipsw)"));
            filter.add_pattern("*.ipsw");
            filter.add_pattern("*.IPSW");
            let filters = gtk4::gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Select macOS IPSW Firmware")
                .filters(&filters)
                .build();
            let root = btn.root().and_downcast::<gtk4::Window>();
            let ctx = ctx.clone();
            let selected_ipsw = selected_ipsw.clone();
            let ipsw_ribbon = ipsw_ribbon.clone();
            let render_inspector = render_inspector.clone();

            dialog.open(root.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let (tid, _) = ctx.tasks.start_task(
                            "Configurator",
                            "Fast IPSW Inspection",
                            &format!("Reading BuildManifest.plist from {}", path.display()),
                        );
                        let path_bg = path.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(inspect_ipsw_manifest_fast(&path_bg));
                        });
                        let ctx = ctx.clone();
                        let selected_ipsw = selected_ipsw.clone();
                        let ipsw_ribbon = ipsw_ribbon.clone();
                        let render_inspector = render_inspector.clone();
                        glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
                            match rx.try_recv() {
                                Ok(Ok(summary)) => {
                                    let msg = format!(
                                        "[PASS] Selected IPSW: {} — macOS {} (Build {}, {:.2} GiB) | Macmini9,1: {}",
                                        summary.filename,
                                        summary.product_version,
                                        summary.build_version,
                                        summary.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
                                        if summary.supports_macmini9_1 { "VERIFIED" } else { "NO" }
                                    );
                                    ipsw_ribbon.set_text(&msg);
                                    ctx.tasks.finish_task(tid, TaskState::Completed, &msg);
                                    *selected_ipsw.borrow_mut() = Some((path.clone(), summary));
                                    render_inspector();
                                    glib::ControlFlow::Break
                                }
                                Ok(Err(e)) => {
                                    let msg = format!("[FAIL] {e}");
                                    ipsw_ribbon.set_text(&msg);
                                    ctx.tasks.finish_task(tid, TaskState::Failed, &msg);
                                    glib::ControlFlow::Break
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => {
                                    glib::ControlFlow::Continue
                                }
                                Err(_) => glib::ControlFlow::Break,
                            }
                        });
                    }
                }
            });
        });
    }

    // Get Info Dialog
    {
        let devices_state = devices_state.clone();
        let selected_idx = selected_idx.clone();
        info_btn.connect_clicked(move |btn| {
            let devs = devices_state.borrow();
            let body = match selected_idx.borrow().and_then(|i| devs.get(i)) {
                Some(d) => format!(
                    "Name: {}\nProduct: {}\nMode: {}\nHardware: {}\nUSB: {}\nSource: {}\n\nGuidance:\n{}",
                    d.display_name, d.product_type, d.connection_mode, d.hardware_ids, d.usb_summary, d.source, d.mode_guidance
                ),
                None => "No Apple USB device selected. Connect a device and click 'Refresh Devices'.".into(),
            };
            let dlg = adw::AlertDialog::builder()
                .heading("Apple Device Info (Read-Only)")
                .body(body)
                .build();
            dlg.add_response("close", "Close");
            dlg.present(Some(btn));
        });
    }

    // Revive Device Action (Safe Preflight Dialog — Preserves Data)
    {
        let devices_state = devices_state.clone();
        let selected_idx = selected_idx.clone();
        let selected_ipsw = selected_ipsw.clone();
        revive_btn.connect_clicked(move |btn| {
            let devs = devices_state.borrow();
            let dev = selected_idx.borrow().and_then(|i| devs.get(i));
            let body = match dev {
                None => "No Apple device detected. Connect your Mac mini M1 via USB-C and click 'Refresh Devices'.".into(),
                Some(d) if !d.hardware_ids.contains("05ac:1227") => format!(
                    "Current Mode: {}\n\nYour Mac is NOT in DFU Mode (05ac:1227).\n\n\
                     How to enter DFU Mode on Mac mini M1 (Macmini9,1):\n\
                     1. Unplug the power cord for 10 seconds.\n\
                     2. Connect USB-C data cable to the LEFTMOST Thunderbolt port (closest to Ethernet).\n\
                     3. Hold Power while plugging power back in; hold ~3s until amber light appears.\n\n\
                     Recommended Official Workflow:\n\
                     Use Finder (macOS 14+) or Apple Configurator 2 on a second Mac and choose 'Revive Mac' first (preserves data).\n\
                     Reference: https://support.apple.com/en-us/108900",
                    d.connection_mode
                ),
                Some(d) => {
                    let ipsw_name = selected_ipsw
                        .borrow()
                        .as_ref()
                        .map(|(p, _)| p.display().to_string())
                        .unwrap_or_else(|| "<select-ipsw.ipsw>".into());
                    format!(
                        "Device in DFU Mode: {} ({})\nSelected IPSW: {}\n\n\
                         Linux DFU Revive is EXPERIMENTAL. For Apple-supported Revive (preserves user data), use Finder on macOS 14+.\n\n\
                         Manual Linux CLI preview (non-erase update/revive):\n\
                         idevicerestore -d \"{}\"",
                        d.display_name, d.product_type, ipsw_name, ipsw_name
                    )
                }
            };
            let dlg = adw::AlertDialog::builder()
                .heading("Revive Device — Preflight & Guidance")
                .body(body)
                .build();
            dlg.add_response("close", "Close");
            dlg.present(Some(btn));
        });
    }

    // Restore... Action (Strict Data-Loss & Activation Lock Safety Gate)
    {
        let devices_state = devices_state.clone();
        let selected_idx = selected_idx.clone();
        let selected_ipsw = selected_ipsw.clone();
        restore_btn.connect_clicked(move |btn| {
            let devs = devices_state.borrow();
            let dev_label = selected_idx
                .borrow()
                .and_then(|i| devs.get(i))
                .map(|d| format!("{} ({} — {})", d.display_name, d.product_type, d.connection_mode))
                .unwrap_or_else(|| "No device connected".into());
            let ipsw_label = selected_ipsw
                .borrow()
                .as_ref()
                .map(|(p, s)| format!("{} (macOS {} / {})", p.display(), s.product_version, s.build_version))
                .unwrap_or_else(|| "None selected".into());

            let dlg = adw::AlertDialog::builder()
                .heading("Restore Device — Safety Gate (Data Erasure Warning)")
                .body(format!(
                    "Target: {dev_label}\nIPSW: {ipsw_label}\n\n\
                     WARNING: DFU Restore PERMANENTLY ERASES ALL DATA on the internal SSD.\n\
                     • Always attempt 'Revive Mac' first.\n\
                     • DFU Restore does NOT remove server-side Find My Activation Lock (https://al-support.apple.com/).\n\
                     • Automatic destructive flashing from this Linux GUI is DISABLED by safety policy.\n\n\
                     Use Finder (macOS Sonoma 14+) or Apple Configurator 2 on a compatible host Mac: https://support.apple.com/en-us/108900"
                ))
                .build();
            dlg.add_response("close", "Understood");
            dlg.present(Some(btn));
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
