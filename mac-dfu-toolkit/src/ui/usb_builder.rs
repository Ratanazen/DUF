//! USB Installer, Interactive Removable USB Picker, PKG Inspector, and Bootloader/OpenCore Reference.
//! Strictly read-only on Linux: internal NVMe/system disks are excluded, and disks are never formatted automatically.

use crate::services::usb_installer::{
    generate_official_usb_commands, inspect_macos_pkg_readonly, list_removable_usb_drives,
    RemovableUsbDrive,
};
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Entry, FileDialog, FileFilter, Label, Orientation,
    ScrolledWindow, StringList,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const MACOS_APPS: &[(&str, &str)] = &[
    ("macOS Sequoia (15.x)", "Install macOS Sequoia.app"),
    ("macOS Sonoma (14.x)", "Install macOS Sonoma.app"),
    ("macOS Ventura (13.x)", "Install macOS Ventura.app"),
    ("macOS Tahoe (26.x)", "Install macOS Tahoe.app"),
];

pub fn build_usb_builder_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let title = Label::new(Some("macOS USB Installer, USB Picker & Bootloader Guide"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    container.append(&title);

    // 1. Interactive Removable USB Drive Picker (Read-Only)
    let usb_group = adw::PreferencesGroup::builder()
        .title("1. Pick Removable USB Drive (Read-Only Inspection)")
        .description("Only removable USB drives (TRAN=usb, RM=true) are shown. Internal NVMe/system disks are strictly hidden and never modified.")
        .build();

    let usb_picker_row = GtkBox::new(Orientation::Horizontal, 8);
    let usb_dropdown = DropDown::new(
        Some(StringList::new(&["No removable USB drives scanned yet"])),
        gtk4::Expression::NONE,
    );
    usb_dropdown.set_hexpand(true);
    usb_dropdown.set_valign(Align::Center);
    let scan_usb_btn = Button::with_label("Scan USB Drives");
    scan_usb_btn.add_css_class("suggested-action");
    usb_picker_row.append(&usb_dropdown);
    usb_picker_row.append(&scan_usb_btn);

    let usb_detail_lbl = Label::new(Some(
        "Insert a 32GB+ USB flash drive and click 'Scan USB Drives' to inspect its device path, model, capacity, filesystem, label, and mountpoint.",
    ));
    usb_detail_lbl.set_xalign(0.0);
    usb_detail_lbl.set_wrap(true);
    usb_detail_lbl.set_selectable(true);
    usb_detail_lbl.add_css_class("monospace");

    let usb_box = GtkBox::new(Orientation::Vertical, 8);
    usb_box.append(&usb_picker_row);
    usb_box.append(&usb_detail_lbl);
    usb_group.add(&usb_box);
    container.append(&usb_group);

    let scanned_drives: Rc<RefCell<Vec<RemovableUsbDrive>>> = Rc::new(RefCell::new(Vec::new()));

    // 2. PKG Inspector Card
    let pkg_group = adw::PreferencesGroup::builder()
        .title("2. Inspect InstallAssistant.pkg (Read-Only)")
        .description("Checks package structure via bsdtar -tf without executing any scripts")
        .build();

    let pkg_row = GtkBox::new(Orientation::Horizontal, 8);
    let pkg_entry = Entry::builder()
        .placeholder_text("/path/to/InstallAssistant.pkg")
        .hexpand(true)
        .build();
    let browse_pkg_btn = Button::with_label("Browse PKG...");
    let inspect_pkg_btn = Button::with_label("Inspect PKG");
    pkg_row.append(&pkg_entry);
    pkg_row.append(&browse_pkg_btn);
    pkg_row.append(&inspect_pkg_btn);

    let pkg_out_lbl = Label::new(Some(
        "[NOT TESTED] Select InstallAssistant.pkg to inspect safely.",
    ));
    pkg_out_lbl.set_xalign(0.0);
    pkg_out_lbl.set_wrap(true);
    pkg_out_lbl.set_selectable(true);
    pkg_out_lbl.add_css_class("monospace");

    let pkg_box = GtkBox::new(Orientation::Vertical, 8);
    pkg_box.append(&pkg_row);
    pkg_box.append(&pkg_out_lbl);
    pkg_group.add(&pkg_box);
    container.append(&pkg_group);

    // 3. Official Mac-Host createinstallmedia Command Generator
    let cmd_group = adw::PreferencesGroup::builder()
        .title("3. Official Mac-Host Bootable USB Command Generator")
        .description("Run these commands on your support Mac (e.g. MacBook Pro 2019 Intel)")
        .build();

    let labels: Vec<&str> = MACOS_APPS.iter().map(|(l, _)| *l).collect();
    let app_dd = DropDown::new(Some(StringList::new(&labels)), gtk4::Expression::NONE);
    let vol_entry = Entry::builder()
        .text("MyVolume")
        .placeholder_text("USB Volume Name in /Volumes/")
        .hexpand(true)
        .build();
    let copy_cmd_btn = Button::with_label("Copy Commands");
    copy_cmd_btn.add_css_class("suggested-action");

    let cmd_controls = GtkBox::new(Orientation::Horizontal, 8);
    cmd_controls.append(&app_dd);
    cmd_controls.append(&vol_entry);
    cmd_controls.append(&copy_cmd_btn);

    let cmd_lbl = Label::new(None);
    cmd_lbl.set_xalign(0.0);
    cmd_lbl.set_wrap(true);
    cmd_lbl.set_selectable(true);
    cmd_lbl.add_css_class("monospace");

    let cmd_box = GtkBox::new(Orientation::Vertical, 8);
    cmd_box.append(&cmd_controls);
    cmd_box.append(&cmd_lbl);
    cmd_group.add(&cmd_box);
    container.append(&cmd_group);

    // 4. Bootloader & OpenCore Reference (Apple Silicon vs Intel vs Legacy OCLP)
    let boot_group = adw::PreferencesGroup::builder()
        .title("4. Bootloader, EFI &amp; OpenCore Compatibility Reference")
        .description("Choose the right boot method for your Mac architecture")
        .build();

    for (h, b) in [
        (
            "Apple Silicon Macs (Mac mini M1 / Macmini9,1, M2–M4) — NO OpenCore",
            "Uses Apple iBoot + Secure Boot + APFS-blessed createinstallmedia. OpenCore / x86 UEFI EFI partitions are NOT compatible with Apple Silicon Macs.",
        ),
        (
            "Supported Intel Macs (e.g. MacBook Pro 2019 Intel) — Native Apple Boot",
            "Boots directly from an official Mac-created createinstallmedia USB volume. OpenCore is NOT needed for officially supported macOS versions.",
        ),
        (
            "Legacy Unsupported Intel Macs — OpenCore Legacy Patcher (OCLP)",
            "Only for older Intel Macs whose macOS version was officially dropped by Apple. Build a model-specific EFI on macOS using official Dortania OCLP (https://dortania.github.io/OpenCore-Legacy-Patcher/). Never copy unverified third-party EFI folders.",
        ),
        (
            "Linux USB Formatting Safety Policy",
            "This application never formats or overwrites /dev/sdX automatically. Use Disk Utility + createinstallmedia on a Mac host for legitimate bootable macOS installers.",
        ),
    ] {
        let row = adw::ActionRow::builder().title(h).subtitle(b).build();
        boot_group.add(&row);
    }
    container.append(&boot_group);

    let update_cmd = {
        let app_dd = app_dd.clone();
        let vol_entry = vol_entry.clone();
        let cmd_lbl = cmd_lbl.clone();
        move || {
            let idx = app_dd.selected() as usize;
            let app_name = MACOS_APPS
                .get(idx)
                .map(|(_, a)| *a)
                .unwrap_or("Install macOS Sequoia.app");
            let vol = vol_entry.text();
            cmd_lbl.set_text(&generate_official_usb_commands(app_name, vol.as_str()));
        }
    };
    update_cmd();

    let render_selected_usb = {
        let scanned_drives = scanned_drives.clone();
        let usb_detail_lbl = usb_detail_lbl.clone();
        let vol_entry = vol_entry.clone();
        let update_cmd = update_cmd.clone();
        move |idx: usize| {
            let drives = scanned_drives.borrow();
            if let Some(d) = drives.get(idx) {
                usb_detail_lbl.set_text(&format!(
                    "=== SELECTED REMOVABLE USB DRIVE (READ-ONLY) ===\n\
                     Device Path : {}\n\
                     Model       : {}\n\
                     Size        : {} (32GB+ recommended for macOS Sequoia/Tahoe)\n\
                     Filesystem  : {}\n\
                     Label       : {}\n\
                     Mountpoint  : {}\n\
                     Safety      : Read-only inspection only — never formatted automatically.",
                    d.name, d.model, d.size, d.fstype, d.label, d.mountpoint
                ));
                if d.label != "-" && !d.label.trim().is_empty() {
                    vol_entry.set_text(&d.label);
                    update_cmd();
                }
            }
        }
    };

    {
        let render_selected_usb = render_selected_usb.clone();
        usb_dropdown.connect_selected_notify(move |dd| {
            render_selected_usb(dd.selected() as usize);
        });
    }

    // Scan removable USB drives
    {
        let scanned_drives = scanned_drives.clone();
        let usb_dropdown = usb_dropdown.clone();
        let usb_detail_lbl = usb_detail_lbl.clone();
        let render_selected_usb = render_selected_usb.clone();
        let logger = ctx.logger.clone();
        scan_usb_btn.connect_clicked(move |_| match list_removable_usb_drives() {
            Ok(drives) if drives.is_empty() => {
                *scanned_drives.borrow_mut() = Vec::new();
                usb_dropdown.set_model(Some(&StringList::new(&[
                    "No removable USB drives detected",
                ])));
                usb_detail_lbl.set_text(
                    "No removable USB flash drives currently detected. Insert a 32GB+ USB drive and click 'Scan USB Drives'.",
                );
            }
            Ok(drives) => {
                let items: Vec<String> = drives
                    .iter()
                    .map(|d| format!("{} — {} ({}, {})", d.name, d.model, d.size, d.label))
                    .collect();
                let str_refs: Vec<&str> = items.iter().map(String::as_str).collect();
                *scanned_drives.borrow_mut() = drives;
                usb_dropdown.set_model(Some(&StringList::new(&str_refs)));
                usb_dropdown.set_selected(0);
                render_selected_usb(0);
                logger.info(
                    "usb_builder",
                    &format!("Scanned {} removable USB drive(s).", str_refs.len()),
                );
            }
            Err(e) => {
                usb_detail_lbl.set_text(&format!("[FAIL] {e}"));
                logger.error("usb_builder", &e.to_string());
            }
        });
    }

    {
        let update_cmd = update_cmd.clone();
        app_dd.connect_selected_notify(move |_| update_cmd());
    }
    {
        let update_cmd = update_cmd.clone();
        vol_entry.connect_changed(move |_| update_cmd());
    }
    {
        let cmd_lbl = cmd_lbl.clone();
        let logger = ctx.logger.clone();
        copy_cmd_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&cmd_lbl.text());
            logger.info(
                "usb_builder",
                "Copied official Mac-host createinstallmedia commands.",
            );
        });
    }

    // Browse PKG FileDialog
    {
        let pkg_entry = pkg_entry.clone();
        browse_pkg_btn.connect_clicked(move |btn| {
            let filter = FileFilter::new();
            filter.set_name(Some("macOS Installer Package (*.pkg)"));
            filter.add_pattern("*.pkg");
            filter.add_pattern("*.PKG");

            let filters = gtk4::gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Select InstallAssistant.pkg")
                .filters(&filters)
                .build();
            let root = btn.root().and_downcast::<gtk4::Window>();
            let pkg_entry = pkg_entry.clone();
            dialog.open(root.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(p) = file.path() {
                        pkg_entry.set_text(&p.to_string_lossy());
                    }
                }
            });
        });
    }

    // Inspect PKG in background thread
    {
        let pkg_entry = pkg_entry.clone();
        let pkg_out_lbl = pkg_out_lbl.clone();
        let logger = ctx.logger.clone();
        inspect_pkg_btn.connect_clicked(move |btn| {
            let p_str = pkg_entry.text().trim().to_string();
            if p_str.is_empty() {
                pkg_out_lbl.set_text("[BLOCKED] Select a .pkg file first.");
                return;
            }
            btn.set_sensitive(false);
            pkg_out_lbl.set_text("Inspecting PKG archive (read-only via bsdtar -tf)...");

            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(inspect_macos_pkg_readonly(&PathBuf::from(&p_str)));
            });

            let pkg_out_lbl = pkg_out_lbl.clone();
            let logger = logger.clone();
            let btn = btn.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                match rx.try_recv() {
                    Ok(Ok(info)) => {
                        let msg = format!(
                            "[PASS] {} ({:.2} GiB)\nInstallAssistant.pkg: {}\nEntries: {}\nPreview:\n  {}",
                            info.filename,
                            info.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
                            if info.is_install_assistant {
                                "YES (SharedSupport / InstallAssistant detected)"
                            } else {
                                "No (Standard PKG)"
                            },
                            info.entry_count,
                            info.preview_entries.join("\n  ")
                        );
                        pkg_out_lbl.set_text(&msg);
                        logger.info("usb_builder", &format!("Inspected PKG: {}", info.filename));
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        pkg_out_lbl.set_text(&format!("[FAIL] {e}"));
                        logger.error("usb_builder", &e.to_string());
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => {
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                }
            });
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
