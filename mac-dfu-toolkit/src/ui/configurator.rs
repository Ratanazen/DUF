//! DFU Studio — Apple Configurator-Style Multi-Device Workspace for Arch Linux.
//! Supports Grid & List views, Search/Filter, Sorting, Multi-Select, Context Menus,
//! Non-Blocking Async USB Scan + Live 2s DFU Watch, instant IPSW inspection,
//! Permission Denied visibility, and explicit Detected Facts vs. Inferred Information inspection.
//! Strictly safe: never silently flashes or erases devices, and never bypasses Activation Lock.

use crate::services::apple_device::{
    filter_and_sort_devices, scan_apple_devices_snapshot, ConnectedAppleDevice, DeviceSortOrder,
};
use crate::services::dfu_probe::libirecovery_contains_model;
use crate::services::tasks::TaskState;
use crate::services::validation::{inspect_ipsw_manifest_fast, FastIpswSummary};
use crate::ui::dashboard::resolve_asset_path;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    accessible, Align, Box as GtkBox, Button, CheckButton, DropDown, Entry, FileDialog, FileFilter,
    FlowBox, GestureClick, Image, Label, Orientation, Popover, ScrolledWindow, SelectionMode,
    Spinner, StringList, ToggleButton,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

fn present_device_info_dialog(parent: &impl IsA<gtk4::Widget>, dev: Option<&ConnectedAppleDevice>) {
    let body = match dev {
        Some(d) => format!(
            "[DETECTED FACTS]\n\
             Name            : {}\n\
             Hardware IDs    : {}\n\
             USB Bus / Speed : {}\n\
             USB Node Access : {}\n\
             Detected At     : {}\n\
             Source          : {}\n\n\
             [INFERRED & CONTEXTUAL]\n\
             Product         : {} ({})\n\
             Mode            : {}\n\
             Guidance        : {}",
            d.display_name,
            d.hardware_ids,
            d.usb_summary,
            d.usb_permission_note,
            d.detected_at.to_rfc3339(),
            d.source,
            d.product_type,
            if d.model_inferred {
                "inferred from USB descriptor"
            } else {
                "verified via protocol query"
            },
            d.connection_mode,
            d.mode_guidance
        ),
        None => "No Apple USB device selected. Connect a device and click 'Refresh'.".into(),
    };
    let dlg = adw::AlertDialog::builder()
        .heading("Device Details (Read-Only)")
        .body(body)
        .build();
    dlg.add_response("close", "Close");
    dlg.present(Some(parent));
}

fn present_revive_dialog(
    parent: &impl IsA<gtk4::Widget>,
    dev: Option<&ConnectedAppleDevice>,
    selected_ipsw: &Option<(PathBuf, FastIpswSummary)>,
) {
    let body = match dev {
        None => "No Apple device detected. Connect your Mac mini M1 via USB-C and click 'Refresh'."
            .into(),
        Some(d) if !d.is_dfu_verified() => format!(
            "Current Mode: {}\nUSB Node Access: {}\n\n\
             Your Mac is NOT in verified DFU Mode (irecovery -q).\n\n\
             Official Desktop DFU Steps for Mac mini M1 (Apple HT213662):\n\
             1. Unplug everything from all other USB ports on the Mac mini.\n\
             2. Connect a USB-C data cable (NOT a Thunderbolt 3 cable) to the DFU port (leftmost USB-C port next to Ethernet).\n\
             3. Unplug the Mac mini from power.\n\
             4. Press and hold the Power button, plug power back in while holding, and keep holding for up to 10 seconds until DFU appears (blank screen).\n\n\
             Recommended Official Workflow:\n\
             Use Finder (macOS 14+) or Apple Configurator 2 on a second Mac and choose 'Revive Mac' first (preserves data).\n\
             Reference: https://support.apple.com/en-us/108900",
            d.connection_mode, d.usb_permission_note
        ),
        Some(d) => {
            let ipsw_name = selected_ipsw
                .as_ref()
                .map(|(p, _)| p.display().to_string())
                .unwrap_or_else(|| "<select-ipsw.ipsw>".into());
            format!(
                "Device in DFU Mode: {} ({})\nUSB Node Access: {}\nSelected IPSW: {}\n\n\
                 Linux DFU Revive is EXPERIMENTAL / UNVERIFIED for Macmini9,1. For Apple-supported Revive (preserves user data), use Finder on macOS 14+.\n\n\
                 Manual Linux CLI preview (non-erase update/revive):\n\
                 idevicerestore -d \"{}\"",
                d.display_name, d.product_type, d.usb_permission_note, ipsw_name, ipsw_name
            )
        }
    };
    let dlg = adw::AlertDialog::builder()
        .heading("Revive Device — Preflight & Guidance")
        .body(body)
        .build();
    dlg.add_response("close", "Close");
    dlg.present(Some(parent));
}

fn present_restore_dialog(
    parent: &impl IsA<gtk4::Widget>,
    dev: Option<&ConnectedAppleDevice>,
    selected_ipsw: &Option<(PathBuf, FastIpswSummary)>,
) {
    let dev_label = dev
        .map(|d| {
            format!(
                "{} ({} — {})",
                d.display_name, d.product_type, d.connection_mode
            )
        })
        .unwrap_or_else(|| "No device connected".into());
    let ipsw_label = selected_ipsw
        .as_ref()
        .map(|(p, s)| {
            format!(
                "{} (macOS {} / {})",
                p.display(),
                s.product_version,
                s.build_version
            )
        })
        .unwrap_or_else(|| "None selected".into());

    let dlg = adw::AlertDialog::builder()
        .heading("Restore Device — Safety Gate (Data Erasure Warning)")
        .body(format!(
            "Target: {dev_label}\nIPSW: {ipsw_label}\n\n\
             WARNING: DFU Restore PERMANENTLY ERASES ALL DATA on the internal SSD.\n\
             • Always attempt 'Revive Mac' first.\n\
             • DFU Restore does NOT remove server-side Find My Activation Lock (https://al-support.apple.com/).\n\
             • Automatic destructive flashing from this Linux GUI is BLOCKED by safety policy.\n\n\
             Use Finder (macOS Sonoma 14+) or Apple Configurator 2 on a compatible host Mac: https://support.apple.com/en-us/108900"
        ))
        .build();
    dlg.add_response("close", "Understood");
    dlg.present(Some(parent));
}

fn make_device_tile(
    dev: &ConnectedAppleDevice,
    list_mode: bool,
    selected_ipsw: Rc<RefCell<Option<(PathBuf, FastIpswSummary)>>>,
    logger: crate::services::logger::ActivityLogger,
) -> (GtkBox, Popover) {
    let tile = GtkBox::new(
        if list_mode {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        if list_mode { 14 } else { 7 },
    );
    tile.add_css_class("configurator-tile");
    if list_mode {
        tile.set_hexpand(true);
        tile.set_size_request(560, 78);
    } else {
        tile.set_size_request(224, 226);
        tile.set_halign(Align::Center);
    }

    let badge_text = if dev.is_dfu_verified() {
        "DFU VERIFIED"
    } else if dev.is_dfu_candidate_usb() {
        "DFU CANDIDATE"
    } else if dev.is_recovery_mode() {
        "RECOVERY"
    } else if dev.is_booted_mac_usb() {
        "MAC USB (1901)"
    } else {
        "APPLE USB"
    };
    let mode_badge = Label::new(Some(badge_text));
    mode_badge.add_css_class("configurator-badge");
    mode_badge.set_halign(Align::Center);
    mode_badge.set_valign(Align::Center);

    let img = Image::new();
    if let Some(svg) = resolve_asset_path(dev.family.icon_filename()) {
        img.set_from_file(Some(&svg));
    } else {
        img.set_icon_name(Some("computer-symbolic"));
    }
    img.set_pixel_size(if list_mode { 52 } else { 88 });

    let name_lbl = Label::new(Some(&dev.display_name));
    name_lbl.add_css_class("heading");
    name_lbl.set_halign(if list_mode {
        Align::Start
    } else {
        Align::Center
    });

    let perm_suffix = if dev.permission_denied {
        " · [R/O Permission Denied]"
    } else if dev.usb_open_rw {
        " · [USB R/W OK]"
    } else {
        ""
    };
    let meta_lbl = Label::new(Some(&format!(
        "{} · {}{}",
        dev.hardware_ids,
        dev.detected_at.format("%H:%M:%S UTC"),
        perm_suffix
    )));
    meta_lbl.add_css_class("dim-label");
    meta_lbl.set_halign(if list_mode {
        Align::Start
    } else {
        Align::Center
    });
    meta_lbl.set_wrap(true);
    meta_lbl.set_max_width_chars(if list_mode { 64 } else { 26 });

    if list_mode {
        let col = GtkBox::new(Orientation::Vertical, 3);
        col.set_hexpand(true);
        col.set_valign(Align::Center);
        col.append(&name_lbl);
        col.append(&meta_lbl);
        tile.append(&img);
        tile.append(&col);
        tile.append(&mode_badge);
    } else {
        tile.append(&mode_badge);
        tile.append(&img);
        tile.append(&name_lbl);
        tile.append(&meta_lbl);
    }

    // Right-click Context Menu on every device tile
    let menu_box = GtkBox::new(Orientation::Vertical, 4);
    menu_box.set_margin_top(6);
    menu_box.set_margin_bottom(6);
    menu_box.set_margin_start(6);
    menu_box.set_margin_end(6);

    let ctx_info = Button::with_label("Get Info");
    ctx_info.add_css_class("flat");
    let ctx_revive = Button::with_label("Revive Device...");
    ctx_revive.add_css_class("flat");
    let ctx_restore = Button::with_label("Restore (Safety Gate)...");
    ctx_restore.add_css_class("flat");
    let ctx_copy = Button::with_label("Copy USB Descriptor");
    ctx_copy.add_css_class("flat");

    menu_box.append(&ctx_info);
    menu_box.append(&ctx_revive);
    menu_box.append(&ctx_restore);
    menu_box.append(&ctx_copy);

    let popover = Popover::builder().child(&menu_box).build();
    popover.set_parent(&tile);

    {
        let dev_c = dev.clone();
        let pop = popover.clone();
        ctx_info.connect_clicked(move |b| {
            pop.popdown();
            present_device_info_dialog(b, Some(&dev_c));
        });
    }
    {
        let dev_c = dev.clone();
        let ipsw_c = selected_ipsw.clone();
        let pop = popover.clone();
        ctx_revive.connect_clicked(move |b| {
            pop.popdown();
            present_revive_dialog(b, Some(&dev_c), &ipsw_c.borrow());
        });
    }
    {
        let dev_c = dev.clone();
        let ipsw_c = selected_ipsw.clone();
        let pop = popover.clone();
        ctx_restore.connect_clicked(move |b| {
            pop.popdown();
            present_restore_dialog(b, Some(&dev_c), &ipsw_c.borrow());
        });
    }
    {
        let summary = format!(
            "{} | {} | {} | {}",
            dev.display_name, dev.hardware_ids, dev.usb_summary, dev.connection_mode
        );
        let pop = popover.clone();
        ctx_copy.connect_clicked(move |b| {
            b.clipboard().set_text(&summary);
            logger.info("configurator", "Copied device USB descriptor to clipboard.");
            pop.popdown();
        });
    }

    let rclick = GestureClick::builder().button(3).build();
    let pop_ref = popover.clone();
    rclick.connect_pressed(move |_, _, _, _| {
        pop_ref.popup();
    });
    tile.add_controller(rclick);
    tile.set_tooltip_text(Some(
        "Click to inspect device details · Right-click for context actions",
    ));
    (tile, popover)
}

pub fn build_configurator_view(ctx: UiContext, watch_active: Rc<Cell<bool>>) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(16);
    container.set_margin_bottom(16);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // Top Action Toolbar (DFU Studio — Apple Configurator Style)
    let toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Devices — DFU Studio"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let scan_spinner = Spinner::new();
    scan_spinner.set_visible(false);

    let live_watch_btn = ToggleButton::with_label("Live DFU Watch (2s)");
    live_watch_btn.set_tooltip_text(Some(
        "Auto-poll USB every 2 seconds in the background to watch DFU Mode transitions live",
    ));
    live_watch_btn.update_property(&[accessible::Property::Label("Toggle Live DFU Watch")]);

    let refresh_btn = Button::with_label("Refresh");
    refresh_btn.set_tooltip_text(Some("Rescan USB devices and update DFU status immediately"));
    refresh_btn.update_property(&[accessible::Property::Label(
        "Refresh Connected Apple Devices",
    )]);

    let ipsw_btn = Button::with_label("Select IPSW...");
    ipsw_btn.set_tooltip_text(Some(
        "Choose a local .ipsw firmware archive for fast BuildManifest inspection",
    ));

    let info_btn = Button::with_label("Get Info");
    info_btn.set_tooltip_text(Some(
        "Display full detected USB descriptors and guidance for the selected device",
    ));

    let revive_btn = Button::with_label("Revive Device");
    revive_btn.add_css_class("suggested-action");
    revive_btn.set_tooltip_text(Some(
        "Non-destructive DFU Revive preflight check & Apple Finder instructions",
    ));

    let restore_btn = Button::with_label("Restore...");
    restore_btn.add_css_class("destructive-action");
    restore_btn.set_tooltip_text(Some(
        "Data-erasing DFU Restore safety gate (disabled for auto-execution on Linux)",
    ));

    toolbar.append(&title);
    toolbar.append(&scan_spinner);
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
    let dfu_headline_lbl = Label::new(Some("Scanning connected Mac USB & DFU status..."));
    dfu_headline_lbl.add_css_class("heading");
    dfu_headline_lbl.set_xalign(0.0);
    dfu_headline_lbl.set_wrap(true);
    let dfu_detail_lbl = Label::new(Some("Checking /dev/bus/usb open status in background..."));
    dfu_detail_lbl.set_xalign(0.0);
    dfu_detail_lbl.set_wrap(true);
    dfu_detail_lbl.set_selectable(true);
    dfu_banner.append(&dfu_headline_lbl);
    dfu_banner.append(&dfu_detail_lbl);
    container.append(&dfu_banner);

    // Explicit 4-State Diagnostic Matrix (USB Detected | USB Accessible | DFU Verified | Restore Supported)
    let states_group = adw::PreferencesGroup::builder()
        .title("Live Diagnostic States (Strictly Separated)")
        .description("USB detection, Linux R/W permission, protocol DFU verification, and restore policy are evaluated independently")
        .build();
    let state_usb_detected_row = adw::ActionRow::builder()
        .title("1. USB Detected")
        .subtitle("Scanning...")
        .build();
    let state_usb_access_row = adw::ActionRow::builder()
        .title("2. USB Accessible (R/W)")
        .subtitle("Scanning...")
        .build();
    let state_dfu_verified_row = adw::ActionRow::builder()
        .title("3. DFU Verified (irecovery -q)")
        .subtitle("Scanning...")
        .build();
    let state_restore_row = adw::ActionRow::builder()
        .title("4. Restore Supported (Linux)")
        .subtitle("[BLOCKED] Linux Apple Silicon restore unverified/unsupported; use Apple Finder on macOS 14+")
        .build();
    states_group.add(&state_usb_detected_row);
    states_group.add(&state_usb_access_row);
    states_group.add(&state_dfu_verified_row);
    states_group.add(&state_restore_row);
    container.append(&states_group);

    // Search, Sort, Grid/List Toggle & Multi-Select Bar
    let control_bar = GtkBox::new(Orientation::Horizontal, 8);
    let search_entry = Entry::builder()
        .placeholder_text("Search devices by name, USB ID (05ac:1901 / 1227), or mode...")
        .hexpand(true)
        .build();
    search_entry.update_property(&[accessible::Property::Label("Filter connected USB devices")]);

    let sort_dd = DropDown::new(
        Some(StringList::new(&[
            "Sort: DFU Priority",
            "Sort: Name (A–Z)",
            "Sort: USB ID",
        ])),
        gtk4::Expression::NONE,
    );
    sort_dd.set_tooltip_text(Some(
        "Sort detected devices by DFU mode priority, name, or USB ID",
    ));

    let list_view_toggle = ToggleButton::with_label("List View");
    list_view_toggle.set_tooltip_text(Some("Toggle between Grid Tiles and Horizontal List View"));

    let multi_select_chk = CheckButton::with_label("Multi-Select");
    multi_select_chk.set_tooltip_text(Some("Allow selecting multiple connected Apple devices"));

    control_bar.append(&search_entry);
    control_bar.append(&sort_dd);
    control_bar.append(&list_view_toggle);
    control_bar.append(&multi_select_chk);
    container.append(&control_bar);

    // Selected IPSW Ribbon
    let ipsw_ribbon = Label::new(Some(
        "Selected IPSW: None (Click 'Select IPSW...' to inspect a macOS Universal IPSW in <1s)",
    ));
    ipsw_ribbon.set_xalign(0.0);
    ipsw_ribbon.set_wrap(true);
    ipsw_ribbon.add_css_class("dim-label");
    container.append(&ipsw_ribbon);

    // Central Multi-Device Visual Canvas (with dedicated non-selectable Empty State label)
    let canvas_group = adw::PreferencesGroup::builder()
        .title("Connected Apple Devices (Real USB Detection Only)")
        .description("Select one or more devices to inspect detected facts vs. inferred details")
        .build();

    let empty_state_lbl = Label::new(Some(
        "Scanning USB bus for connected Apple devices (05ac:*)...",
    ));
    empty_state_lbl.set_margin_top(20);
    empty_state_lbl.set_margin_bottom(20);
    empty_state_lbl.set_wrap(true);
    empty_state_lbl.add_css_class("dim-label");

    let flow_box = FlowBox::new();
    flow_box.set_selection_mode(SelectionMode::Single);
    flow_box.set_max_children_per_line(4);
    flow_box.set_row_spacing(12);
    flow_box.set_column_spacing(12);
    flow_box.set_margin_top(8);
    flow_box.set_margin_bottom(8);
    flow_box.set_visible(false);

    let canvas_box = GtkBox::new(Orientation::Vertical, 4);
    canvas_box.append(&empty_state_lbl);
    canvas_box.append(&flow_box);
    canvas_group.add(&canvas_box);
    container.append(&canvas_group);

    // Device Details Panel (Explicitly separating Detected Facts vs. Inferred Information)
    let inspector_group = adw::PreferencesGroup::builder()
        .title("Device Details — Detected Facts vs. Inferred Information")
        .description(
            "Clearly separates raw USB/hardware facts from inferred model &amp; recovery guidance",
        )
        .build();

    let inspector_lbl = Label::new(Some("Scanning connected Apple USB devices..."));
    inspector_lbl.set_xalign(0.0);
    inspector_lbl.set_wrap(true);
    inspector_lbl.set_selectable(true);
    inspector_lbl.add_css_class("monospace");
    inspector_group.add(&inspector_lbl);
    container.append(&inspector_group);

    let raw_devices: Rc<RefCell<Vec<ConnectedAppleDevice>>> = Rc::new(RefCell::new(Vec::new()));
    let visible_devices: Rc<RefCell<Vec<ConnectedAppleDevice>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_indices: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let active_popovers: Rc<RefCell<Vec<Popover>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_ipsw: Rc<RefCell<Option<(PathBuf, FastIpswSummary)>>> =
        Rc::new(RefCell::new(None));
    let scan_in_flight = Rc::new(Cell::new(false));
    let watch_generation = Rc::new(Cell::new(0u64));
    let has_libirec_m1 = libirecovery_contains_model("Macmini9,1");

    {
        let pops = active_popovers.clone();
        flow_box.connect_unrealize(move |_| {
            for pop in pops.borrow_mut().drain(..) {
                pop.unparent();
            }
        });
    }

    let render_inspector = {
        let visible_devices = visible_devices.clone();
        let selected_indices = selected_indices.clone();
        let selected_ipsw = selected_ipsw.clone();
        let inspector_lbl = inspector_lbl.clone();
        move || {
            let devs = visible_devices.borrow();
            let sel = selected_indices.borrow();
            if sel.is_empty() || devs.is_empty() {
                inspector_lbl.set_text(
                    "No Apple USB device selected.\n\
                     Connect a Mac mini M1, MacBook, iPhone, or iPad via USB-C and click 'Refresh'.",
                );
                return;
            }
            if sel.len() > 1 {
                let names: Vec<String> = sel
                    .iter()
                    .filter_map(|&i| devs.get(i))
                    .map(|d| {
                        format!(
                            "- {} ({}) [{}] · {}",
                            d.display_name,
                            d.hardware_ids,
                            d.connection_mode,
                            d.usb_permission_note
                        )
                    })
                    .collect();
                inspector_lbl.set_text(&format!(
                    "=== MULTI-SELECTION ({} devices selected) ===\n{}",
                    names.len(),
                    names.join("\n")
                ));
                return;
            }

            let Some(dev) = sel.first().and_then(|&i| devs.get(i)) else {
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
            let node_display = dev.usb_node_path.as_deref().unwrap_or("Unavailable");
            inspector_lbl.set_text(&format!(
                "[DETECTED FACTS — Direct Hardware / Sysfs / irecovery]\n\
                 Device Name      : {}\n\
                 Hardware IDs     : {}\n\
                 USB Bus / Speed  : {}\n\
                 USB Device Node  : {} ({})\n\
                 Detected At      : {}\n\
                 Detection Source : {}\n\
                 libirecovery M1  : {}\n\n\
                 [INFERRED & CONTEXTUAL INFORMATION]\n\
                 Model Identity   : {}\n\
                 Connection Mode  : {}\n\
                 OS Version       : {}\n\
                 Selected IPSW    : {}\n\
                 Recovery Hint    : {}\n\
                 Activation Lock  : Bypass NOT SUPPORTED (https://al-support.apple.com/)",
                dev.display_name,
                dev.hardware_ids,
                dev.usb_summary,
                node_display,
                dev.usb_permission_note,
                dev.detected_at.to_rfc3339(),
                dev.source,
                if has_libirec_m1 {
                    "VERIFIED (Macmini9,1 symbol present)"
                } else {
                    "Not detected"
                },
                if dev.model_inferred {
                    if dev.product_type.to_lowercase().contains("inferred") {
                        dev.product_type.clone()
                    } else {
                        format!("{} (inferred from USB descriptor)", dev.product_type)
                    }
                } else {
                    format!("{} (verified via protocol query)", dev.product_type)
                },
                dev.connection_mode,
                dev.os_version,
                ipsw_txt,
                dev.mode_guidance
            ));
        }
    };

    let rebuild_grid = {
        let raw_devices = raw_devices.clone();
        let visible_devices = visible_devices.clone();
        let selected_indices = selected_indices.clone();
        let active_popovers = active_popovers.clone();
        let selected_ipsw = selected_ipsw.clone();
        let logger = ctx.logger.clone();
        let flow_box = flow_box.clone();
        let empty_state_lbl = empty_state_lbl.clone();
        let search_entry = search_entry.clone();
        let sort_dd = sort_dd.clone();
        let list_view_toggle = list_view_toggle.clone();
        let render_inspector = render_inspector.clone();

        move || {
            // Remember currently selected device keys so Live Watch preserves selection
            let prev_keys: Vec<String> = {
                let prev_devs = visible_devices.borrow();
                selected_indices
                    .borrow()
                    .iter()
                    .filter_map(|&i| prev_devs.get(i).map(ConnectedAppleDevice::stable_key))
                    .collect()
            };

            for pop in active_popovers.borrow_mut().drain(..) {
                pop.unparent();
            }
            while let Some(ch) = flow_box.first_child() {
                flow_box.remove(&ch);
            }
            let sort_order = match sort_dd.selected() {
                1 => DeviceSortOrder::NameAsc,
                2 => DeviceSortOrder::UsbIdAsc,
                _ => DeviceSortOrder::ModePriority,
            };
            let list_mode = list_view_toggle.is_active();
            flow_box.set_max_children_per_line(if list_mode { 1 } else { 4 });

            let query_str = search_entry.text().to_string();
            let raw = raw_devices.borrow();
            let filtered = filter_and_sort_devices(&raw, &query_str, sort_order);
            let raw_empty = raw.is_empty();
            drop(raw);

            *visible_devices.borrow_mut() = filtered.clone();

            if filtered.is_empty() {
                if raw_empty {
                    empty_state_lbl.set_text(
                        "No Apple USB devices connected (05ac:*). Plug in a Mac mini, MacBook, iPhone, or iPad via USB-C and click 'Refresh'.",
                    );
                } else {
                    empty_state_lbl.set_text(&format!(
                        "No connected Apple USB devices match filter \"{}\". Clear the search bar to see all connected devices.",
                        query_str.trim()
                    ));
                }
                empty_state_lbl.set_visible(true);
                flow_box.set_visible(false);
                selected_indices.borrow_mut().clear();
            } else {
                empty_state_lbl.set_visible(false);
                flow_box.set_visible(true);
                for dev in &filtered {
                    let (tile, pop) =
                        make_device_tile(dev, list_mode, selected_ipsw.clone(), logger.clone());
                    active_popovers.borrow_mut().push(pop);
                    flow_box.insert(&tile, -1);
                }

                // Restore previous selection if matching device(s) still exist; else select first
                let mut restored: Vec<usize> = filtered
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| prev_keys.contains(&d.stable_key()))
                    .map(|(i, _)| i)
                    .collect();
                if restored.is_empty() {
                    restored.push(0);
                }
                *selected_indices.borrow_mut() = restored.clone();
                for idx in restored {
                    if let Some(child) = flow_box.child_at_index(idx as i32) {
                        flow_box.select_child(&child);
                    }
                }
            }
            render_inspector();
        }
    };

    // Non-blocking background USB scan (never freezes GTK4 main loop)
    let last_perm_logged = Rc::new(RefCell::new(String::new()));
    let scan_devices_async = {
        let ctx = ctx.clone();
        let raw_devices = raw_devices.clone();
        let dfu_banner = dfu_banner.clone();
        let dfu_headline_lbl = dfu_headline_lbl.clone();
        let dfu_detail_lbl = dfu_detail_lbl.clone();
        let state_usb_detected_row = state_usb_detected_row.clone();
        let state_usb_access_row = state_usb_access_row.clone();
        let state_dfu_verified_row = state_dfu_verified_row.clone();
        let state_restore_row = state_restore_row.clone();
        let last_perm_logged = last_perm_logged.clone();
        let scan_spinner = scan_spinner.clone();
        let refresh_btn = refresh_btn.clone();
        let scan_in_flight = scan_in_flight.clone();
        let rebuild_grid = rebuild_grid.clone();

        move || {
            if scan_in_flight.get() {
                return;
            }
            scan_in_flight.set(true);
            scan_spinner.set_visible(true);
            scan_spinner.start();
            refresh_btn.set_sensitive(false);

            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(scan_apple_devices_snapshot(&candidates));
            });

            let raw_devices = raw_devices.clone();
            let dfu_banner = dfu_banner.clone();
            let dfu_headline_lbl = dfu_headline_lbl.clone();
            let dfu_detail_lbl = dfu_detail_lbl.clone();
            let state_usb_detected_row = state_usb_detected_row.clone();
            let state_usb_access_row = state_usb_access_row.clone();
            let state_dfu_verified_row = state_dfu_verified_row.clone();
            let state_restore_row = state_restore_row.clone();
            let last_perm_logged = last_perm_logged.clone();
            let logger = ctx.logger.clone();
            let scan_spinner = scan_spinner.clone();
            let refresh_btn = refresh_btn.clone();
            let scan_in_flight = scan_in_flight.clone();
            let rebuild_grid = rebuild_grid.clone();

            glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
                match rx.try_recv() {
                    Ok((live, devices)) => {
                        dfu_banner.remove_css_class("dfu-banner-ok");
                        dfu_banner.remove_css_class("dfu-banner-warn");
                        dfu_banner.remove_css_class("dfu-banner-off");
                        dfu_banner.add_css_class(&live.badge_css);
                        dfu_headline_lbl.set_text(&live.headline);
                        dfu_detail_lbl.set_text(&live.detail);

                        state_usb_detected_row.set_subtitle(&glib::markup_escape_text(&format!(
                            "[{}] {}",
                            live.states.usb_detected.state.label(),
                            live.states.usb_detected.summary
                        )));
                        state_usb_access_row.set_subtitle(&glib::markup_escape_text(&format!(
                            "[{}] {}",
                            live.states.usb_accessible.state.label(),
                            live.states.usb_accessible.summary
                        )));
                        state_dfu_verified_row.set_subtitle(&glib::markup_escape_text(&format!(
                            "[{}] {}",
                            live.states.dfu_verified.state.label(),
                            live.states.dfu_verified.summary
                        )));
                        state_restore_row.set_subtitle(&glib::markup_escape_text(&format!(
                            "[{}] {}",
                            live.states.restore_supported.state.label(),
                            live.states.restore_supported.summary
                        )));

                        if live.permission_denied {
                            let sig = live.usb_access.diagnostic_message.clone();
                            if *last_perm_logged.borrow() != sig {
                                logger.warn(
                                    "usb_permissions",
                                    &format!(
                                        "{} | Remediation: {}",
                                        live.usb_access.diagnostic_message,
                                        live.usb_access.remediation_hint
                                    ),
                                );
                                *last_perm_logged.borrow_mut() = sig;
                            }
                        } else if !last_perm_logged.borrow().is_empty() && live.usb_open_rw {
                            logger.info(
                                "usb_permissions",
                                &format!("Resolved: {}", live.usb_access.diagnostic_message),
                            );
                            last_perm_logged.borrow_mut().clear();
                        }

                        *raw_devices.borrow_mut() = devices;
                        rebuild_grid();

                        scan_spinner.stop();
                        scan_spinner.set_visible(false);
                        refresh_btn.set_sensitive(true);
                        scan_in_flight.set(false);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => {
                        scan_spinner.stop();
                        scan_spinner.set_visible(false);
                        refresh_btn.set_sensitive(true);
                        scan_in_flight.set(false);
                        glib::ControlFlow::Break
                    }
                }
            });
        }
    };

    // Kick off non-blocking initial scan
    scan_devices_async();

    {
        let selected_indices = selected_indices.clone();
        let render_inspector = render_inspector.clone();
        flow_box.connect_selected_children_changed(move |fb| {
            let idxs: Vec<usize> = fb
                .selected_children()
                .iter()
                .filter_map(|c| usize::try_from(c.index()).ok())
                .collect();
            *selected_indices.borrow_mut() = idxs;
            render_inspector();
        });
    }

    {
        let rebuild_grid = rebuild_grid.clone();
        search_entry.connect_changed(move |_| rebuild_grid());
    }
    {
        let rebuild_grid = rebuild_grid.clone();
        sort_dd.connect_selected_notify(move |_| rebuild_grid());
    }
    {
        let rebuild_grid = rebuild_grid.clone();
        list_view_toggle.connect_toggled(move |_| rebuild_grid());
    }
    {
        let flow_box = flow_box.clone();
        let selected_indices = selected_indices.clone();
        let render_inspector = render_inspector.clone();
        multi_select_chk.connect_toggled(move |chk| {
            if chk.is_active() {
                flow_box.set_selection_mode(SelectionMode::Multiple);
            } else {
                flow_box.set_selection_mode(SelectionMode::Single);
                let first = selected_indices.borrow().first().copied();
                if let Some(i) = first {
                    *selected_indices.borrow_mut() = vec![i];
                    if let Some(child) = flow_box.child_at_index(i as i32) {
                        flow_box.select_child(&child);
                    }
                }
                render_inspector();
            }
        });
    }

    {
        let scan_devices_async = scan_devices_async.clone();
        let logger = ctx.logger.clone();
        refresh_btn.connect_clicked(move |_| {
            logger.info("configurator", "Refreshing connected Apple devices...");
            scan_devices_async();
        });
    }

    // Generation-guarded Live DFU Watch (eliminates rapid toggle duplicate timer bug)
    {
        let watch_active = watch_active.clone();
        let watch_generation = watch_generation.clone();
        let scan_devices_async = scan_devices_async.clone();
        let logger = ctx.logger.clone();
        live_watch_btn.connect_toggled(move |btn| {
            let next_gen = watch_generation.get().wrapping_add(1);
            watch_generation.set(next_gen);

            if btn.is_active() {
                watch_active.set(true);
                logger.info("configurator", "Started Live DFU Watch (2s interval).");
                scan_devices_async();
                let flag = watch_active.clone();
                let gen_ref = watch_generation.clone();
                let scan = scan_devices_async.clone();
                glib::timeout_add_seconds_local(2, move || {
                    if !flag.get() || gen_ref.get() != next_gen {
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
                                        if summary.supports_macmini9_1 {
                                            "VERIFIED"
                                        } else {
                                            "NO"
                                        }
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

    // Toolbar Get Info Dialog
    {
        let visible_devices = visible_devices.clone();
        let selected_indices = selected_indices.clone();
        info_btn.connect_clicked(move |btn| {
            let devs = visible_devices.borrow();
            let first_sel = selected_indices.borrow().first().copied();
            present_device_info_dialog(btn, first_sel.and_then(|i| devs.get(i)));
        });
    }

    // Toolbar Revive Device Action (Safe Preflight Dialog — Preserves Data)
    {
        let visible_devices = visible_devices.clone();
        let selected_indices = selected_indices.clone();
        let selected_ipsw = selected_ipsw.clone();
        revive_btn.connect_clicked(move |btn| {
            let devs = visible_devices.borrow();
            let first_sel = selected_indices.borrow().first().copied();
            present_revive_dialog(
                btn,
                first_sel.and_then(|i| devs.get(i)),
                &selected_ipsw.borrow(),
            );
        });
    }

    // Toolbar Restore... Action (Strict Data-Loss & Activation Lock Safety Gate)
    {
        let visible_devices = visible_devices.clone();
        let selected_indices = selected_indices.clone();
        let selected_ipsw = selected_ipsw.clone();
        restore_btn.connect_clicked(move |btn| {
            let devs = visible_devices.borrow();
            let first_sel = selected_indices.borrow().first().copied();
            present_restore_dialog(
                btn,
                first_sel.and_then(|i| devs.get(i)),
                &selected_ipsw.borrow(),
            );
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
