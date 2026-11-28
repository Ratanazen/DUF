//! Local Download Validation view with native FileDialog, SHA-256 verification, and Copy SHA-256.

use crate::services::validation::validate_local_file;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, Entry, FileDialog, FileFilter, Label, Orientation, ProgressBar,
    ScrolledWindow,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub fn build_validation_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let title = Label::new(Some("Download & File Validation (Read-Only)"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    container.append(&title);

    let desc = Label::new(Some(
        "Validates local .ipsw, .pkg, or .dmg files without executing or modifying them. SHA-256 is verified only against an independently provided trusted checksum.",
    ));
    desc.set_wrap(true);
    desc.set_xalign(0.0);
    desc.add_css_class("dim-label");
    container.append(&desc);

    let form_group = adw::PreferencesGroup::builder()
        .title("File Selection")
        .build();

    let path_row = GtkBox::new(Orientation::Horizontal, 8);
    let path_entry = Entry::builder()
        .placeholder_text("/path/to/UniversalMac_Restore.ipsw")
        .hexpand(true)
        .build();
    let browse_btn = Button::with_label("Browse File...");
    path_row.append(&path_entry);
    path_row.append(&browse_btn);

    let sha_entry = Entry::builder()
        .placeholder_text("Optional trusted SHA-256 hex checksum")
        .hexpand(true)
        .build();

    let action_row = GtkBox::new(Orientation::Horizontal, 8);
    let validate_btn = Button::with_label("Validate File");
    validate_btn.add_css_class("suggested-action");
    let copy_sha_btn = Button::with_label("Copy Computed SHA-256");
    copy_sha_btn.set_sensitive(false);
    action_row.append(&validate_btn);
    action_row.append(&copy_sha_btn);

    let progress = ProgressBar::new();
    progress.set_fraction(0.0);

    let form_box = GtkBox::new(Orientation::Vertical, 8);
    form_box.append(&path_row);
    form_box.append(&sha_entry);
    form_box.append(&action_row);
    form_box.append(&progress);
    form_group.add(&form_box);
    container.append(&form_group);

    let output_group = adw::PreferencesGroup::builder()
        .title("Validation Output")
        .build();
    let result_label = Label::new(Some(
        "[NOT TESTED] Browse or enter a local file path and click 'Validate File'.",
    ));
    result_label.set_xalign(0.0);
    result_label.set_wrap(true);
    result_label.set_selectable(true);
    result_label.add_css_class("monospace");
    output_group.add(&result_label);
    container.append(&output_group);

    let last_sha: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // Native FileDialog picker
    {
        let path_entry = path_entry.clone();
        browse_btn.connect_clicked(move |btn| {
            let filter = FileFilter::new();
            filter.set_name(Some("Apple Firmware & Installers (*.ipsw, *.pkg, *.dmg)"));
            filter.add_pattern("*.ipsw");
            filter.add_pattern("*.pkg");
            filter.add_pattern("*.dmg");

            let filters = gtk4::gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Select IPSW / PKG / DMG File")
                .filters(&filters)
                .build();
            let root = btn.root().and_downcast::<gtk4::Window>();
            let path_entry = path_entry.clone();
            dialog.open(root.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(p) = file.path() {
                        path_entry.set_text(&p.to_string_lossy());
                    }
                }
            });
        });
    }

    {
        let last_sha = last_sha.clone();
        let logger = ctx.logger.clone();
        copy_sha_btn.connect_clicked(move |btn| {
            if let Some(sha) = last_sha.borrow().as_ref() {
                btn.clipboard().set_text(sha);
                logger.info("validation", "Copied computed SHA-256 to clipboard.");
            }
        });
    }

    {
        let logger = ctx.logger.clone();
        let path_entry = path_entry.clone();
        let sha_entry = sha_entry.clone();
        let result_label = result_label.clone();
        let progress = progress.clone();
        let copy_sha_btn = copy_sha_btn.clone();
        let last_sha = last_sha.clone();

        validate_btn.connect_clicked(move |btn| {
            let path_str = path_entry.text().trim().to_string();
            let sha_str = sha_entry.text().trim().to_string();
            if path_str.is_empty() {
                result_label.set_text("[BLOCKED] Please enter or browse a file path.");
                return;
            }
            btn.set_sensitive(false);
            copy_sha_btn.set_sensitive(false);
            progress.set_fraction(0.2);
            result_label.set_text("Validating file (computing SHA-256 and archive integrity)...");

            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let p = PathBuf::from(&path_str);
                let sha_opt = if sha_str.is_empty() {
                    None
                } else {
                    Some(sha_str.as_str())
                };
                let res = validate_local_file(&p, None, sha_opt);
                let _ = tx.send(res);
            });

            let logger = logger.clone();
            let result_label = result_label.clone();
            let progress = progress.clone();
            let copy_sha_btn = copy_sha_btn.clone();
            let last_sha = last_sha.clone();
            let btn = btn.clone();

            glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                match rx.try_recv() {
                    Ok(Ok(rep)) => {
                        progress.set_fraction(1.0);
                        *last_sha.borrow_mut() = Some(rep.sha256.clone());
                        copy_sha_btn.set_sensitive(true);
                        let text = format!(
                            "[PASS] File Validated\n\
                             File:            {}\n\
                             Kind:            {}\n\
                             Size:            {} bytes ({:.3} GiB)\n\
                             SHA-256:         {}\n\
                             Checksum:        {}\n\
                             Archive OK:      {}\n\
                             BuildManifest:   {}\n\
                             Notes:\n  - {}",
                            rep.filename,
                            rep.file_kind,
                            rep.size_bytes,
                            rep.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
                            rep.sha256,
                            rep.checksum_note,
                            rep.archive_integrity_ok,
                            rep.has_build_manifest,
                            rep.notes.join("\n  - ")
                        );
                        result_label.set_text(&text);
                        logger.info(
                            "validation",
                            &format!("Validated {} successfully.", rep.filename),
                        );
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        progress.set_fraction(0.0);
                        let msg = format!("[FAIL] {e}");
                        result_label.set_text(&msg);
                        logger.error("validation", &msg);
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        progress.pulse();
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

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
