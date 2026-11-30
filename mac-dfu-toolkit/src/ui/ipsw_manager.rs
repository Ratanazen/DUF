//! Async IPSW Manager view for Macmini9,1 (api.ipsw.me) with filtering, Copy URL,
//! and user-approved resumable Download with live ProgressBar and Cancel support.

use crate::config::AppConfig;
use crate::models::diagnostic::CheckState;
use crate::models::ipsw::{CatalogSigningStatus, IpswEntry};
use crate::services::download::download_ipsw_with_cancel;
use crate::services::ipsw_api::fetch_ipsw_catalog;
use crate::services::system_info::query_disk_space_bytes;
use crate::services::tasks::TaskState;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, CheckButton, Entry, FileDialog, Label, ListBox, ListBoxRow, Orientation,
    ProgressBar, ScrolledWindow, SelectionMode,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub fn build_ipsw_manager_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("IPSW Manager"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let refresh_btn = Button::with_label("Refresh Catalog");
    refresh_btn.add_css_class("suggested-action");
    top.append(&title);
    top.append(&refresh_btn);
    container.append(&top);

    let disclaimer = Label::new(Some(
        "IPSW files are Apple Silicon DFU firmware restore images—NOT full macOS installer applications. Signing status from api.ipsw.me is third-party catalog metadata, NOT official confirmation from Apple TSS.",
    ));
    disclaimer.set_wrap(true);
    disclaimer.set_xalign(0.0);
    disclaimer.add_css_class("dim-label");
    container.append(&disclaimer);

    // Storage Space Readiness & Download Folder Picker Bar (prevents incomplete 100%-full disk failures)
    let storage_banner = GtkBox::new(Orientation::Horizontal, 10);
    storage_banner.add_css_class("dfu-banner-warn");
    let storage_lbl = Label::new(Some("Checking download directory free space..."));
    storage_lbl.set_xalign(0.0);
    storage_lbl.set_hexpand(true);
    storage_lbl.set_wrap(true);
    storage_lbl.set_selectable(true);
    let choose_dir_btn = Button::with_label("Choose Download Folder...");
    choose_dir_btn.add_css_class("hero-glass-btn");
    choose_dir_btn.set_valign(gtk4::Align::Center);
    choose_dir_btn.set_tooltip_text(Some(
        "Pick a folder or external drive with >= 26 GiB free space for macOS 27 IPSW downloads",
    ));
    storage_banner.append(&storage_lbl);
    storage_banner.append(&choose_dir_btn);
    container.append(&storage_banner);

    let update_storage_banner = {
        let ctx = ctx.clone();
        let storage_banner = storage_banner.clone();
        let storage_lbl = storage_lbl.clone();
        move || {
            let dir = ctx.config.borrow().download_dir.clone();
            let (total_b, free_b) = query_disk_space_bytes(&dir);
            let free_gib = free_b as f64 / (1024.0 * 1024.0 * 1024.0);
            let total_gib = total_b as f64 / (1024.0 * 1024.0 * 1024.0);
            storage_banner.remove_css_class("dfu-banner-ok");
            storage_banner.remove_css_class("dfu-banner-warn");
            storage_banner.remove_css_class("dfu-banner-off");
            if free_gib >= 26.0 {
                storage_banner.add_css_class("dfu-banner-ok");
                storage_lbl.set_text(&format!(
                    "[PASS] Download Folder: {} — {:.2} GiB free / {:.2} GiB total (Ready for macOS 27.2.1 23.84 GiB IPSW)",
                    dir.display(),
                    free_gib,
                    total_gib
                ));
            } else {
                storage_banner.add_css_class("dfu-banner-off");
                storage_lbl.set_text(&format!(
                    "[LOW DISK SPACE] Download Folder: {} — only {:.2} GiB free / {:.2} GiB total! macOS 27.2.1 IPSW needs ~25 GiB free. Free up space or click 'Choose Download Folder...' to save on an external drive. (ទំហំទំនេរមិនគ្រប់គ្រាន់ទេ ត្រូវការ >= 25 GiB!)",
                    dir.display(),
                    free_gib,
                    total_gib
                ));
            }
        }
    };
    update_storage_banner();

    {
        let ctx = ctx.clone();
        let update_storage_banner = update_storage_banner.clone();
        choose_dir_btn.connect_clicked(move |btn| {
            let dlg = FileDialog::builder()
                .title("Select IPSW Download Directory (>= 26 GiB Free)")
                .build();
            let root = btn.root().and_downcast::<gtk4::Window>();
            let ctx = ctx.clone();
            let update_storage_banner = update_storage_banner.clone();
            dlg.select_folder(root.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let mut cfg = ctx.config.borrow().clone();
                        cfg.download_dir = path.clone();
                        let _ = cfg.save_to(&AppConfig::default_config_path());
                        *ctx.config.borrow_mut() = cfg;
                        ctx.logger.info(
                            "ipsw",
                            &format!("Updated IPSW download directory to {}", path.display()),
                        );
                        update_storage_banner();
                    }
                }
            });
        });
    }

    // Active Download Progress & Cancel Bar
    let dl_box = GtkBox::new(Orientation::Vertical, 6);
    dl_box.add_css_class("card");
    let dl_inner = GtkBox::new(Orientation::Vertical, 6);
    dl_inner.set_margin_top(10);
    dl_inner.set_margin_bottom(10);
    dl_inner.set_margin_start(12);
    dl_inner.set_margin_end(12);

    let dl_top = GtkBox::new(Orientation::Horizontal, 8);
    let dl_status_lbl = Label::new(Some(
        "No active download. Select an IPSW below to copy URL or download.",
    ));
    dl_status_lbl.set_xalign(0.0);
    dl_status_lbl.set_hexpand(true);
    dl_status_lbl.set_wrap(true);
    let cancel_dl_btn = Button::with_label("Cancel Download");
    cancel_dl_btn.add_css_class("destructive-action");
    cancel_dl_btn.set_sensitive(false);
    dl_top.append(&dl_status_lbl);
    dl_top.append(&cancel_dl_btn);

    let dl_progress = ProgressBar::new();
    dl_progress.set_fraction(0.0);
    dl_inner.append(&dl_top);
    dl_inner.append(&dl_progress);
    dl_box.append(&dl_inner);
    container.append(&dl_box);

    let active_cancel_flag: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    {
        let active_cancel_flag = active_cancel_flag.clone();
        let dl_status_lbl = dl_status_lbl.clone();
        let logger = ctx.logger.clone();
        cancel_dl_btn.connect_clicked(move |btn| {
            if let Some(flag) = active_cancel_flag.borrow().as_ref() {
                flag.store(true, Ordering::Relaxed);
                dl_status_lbl.set_text("Cancelling download safely (preserving .part file)...");
                logger.warn("download", "User requested IPSW download cancellation.");
                btn.set_sensitive(false);
            }
        });
    }

    let quick_bar = GtkBox::new(Orientation::Horizontal, 6);
    let quick_lbl = Label::new(Some("Quick Filter:"));
    quick_lbl.add_css_class("dim-label");
    let q_all = Button::with_label("All");
    let q_27 = Button::with_label("macOS 27");
    let q_26 = Button::with_label("macOS 26");
    let q_15 = Button::with_label("macOS 15");
    quick_bar.append(&quick_lbl);
    quick_bar.append(&q_all);
    quick_bar.append(&q_27);
    quick_bar.append(&q_26);
    quick_bar.append(&q_15);
    container.append(&quick_bar);

    let filter_bar = GtkBox::new(Orientation::Horizontal, 10);
    let search_entry = Entry::builder()
        .placeholder_text("Filter by macOS version (e.g. 27.2.1) or build ID (e.g. 26B131)...")
        .hexpand(true)
        .build();
    let signed_only = CheckButton::with_label("Catalog-Signed Only");
    filter_bar.append(&search_entry);
    filter_bar.append(&signed_only);
    container.append(&filter_bar);

    for (btn, val) in [(q_all, ""), (q_27, "27."), (q_26, "26."), (q_15, "15.")] {
        let entry_ref = search_entry.clone();
        btn.connect_clicked(move |_| entry_ref.set_text(val));
    }

    let status_label = Label::new(Some(
        "[NOT TESTED] Click 'Refresh Catalog' to fetch IPSW metadata from api.ipsw.me.",
    ));
    status_label.set_xalign(0.0);
    status_label.set_wrap(true);
    container.append(&status_label);

    let list_box = ListBox::new();
    list_box.set_selection_mode(SelectionMode::None);
    list_box.add_css_class("boxed-list");
    container.append(&list_box);

    let cached_entries: Rc<RefCell<Vec<IpswEntry>>> = Rc::new(RefCell::new(Vec::new()));

    let render_list = {
        let ctx = ctx.clone();
        let cached_entries = cached_entries.clone();
        let list_box = list_box.clone();
        let search_entry = search_entry.clone();
        let signed_only = signed_only.clone();
        let dl_status_lbl = dl_status_lbl.clone();
        let dl_progress = dl_progress.clone();
        let cancel_dl_btn = cancel_dl_btn.clone();
        let active_cancel_flag = active_cancel_flag.clone();

        move || {
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
            let query = search_entry.text().to_lowercase();
            let only_signed = signed_only.is_active();
            let entries = cached_entries.borrow();
            let filtered: Vec<IpswEntry> = entries
                .iter()
                .filter(|e| {
                    if only_signed
                        && e.signing_status != CatalogSigningStatus::SignedCatalogReported
                    {
                        return false;
                    }
                    if query.is_empty() {
                        return true;
                    }
                    e.version.to_lowercase().contains(&query)
                        || e.build_id.to_lowercase().contains(&query)
                })
                .take(25)
                .cloned()
                .collect();

            if filtered.is_empty() {
                let empty_lbl = Label::new(Some("No matching IPSW entries."));
                empty_lbl.set_margin_top(12);
                empty_lbl.set_margin_bottom(12);
                list_box.append(&empty_lbl);
                return;
            }

            for entry in filtered {
                let row_box = GtkBox::new(Orientation::Horizontal, 8);
                row_box.set_margin_top(8);
                row_box.set_margin_bottom(8);
                row_box.set_margin_start(12);
                row_box.set_margin_end(12);

                let text_col = GtkBox::new(Orientation::Vertical, 3);
                text_col.set_hexpand(true);

                let head = Label::new(Some(&format!(
                    "macOS {} — Build {} ({:.2} GiB)",
                    entry.version,
                    entry.build_id,
                    entry.size_gib()
                )));
                head.set_xalign(0.0);
                head.add_css_class("heading");

                let sub = Label::new(Some(&format!(
                    "Released: {} | {} | Apple CDN: {}",
                    entry.release_date,
                    entry.signing_status.label(),
                    if entry.is_apple_cdn { "Yes" } else { "No" }
                )));
                sub.set_xalign(0.0);
                sub.set_wrap(true);
                sub.add_css_class("dim-label");

                text_col.append(&head);
                text_col.append(&sub);

                let copy_btn = Button::with_label("Copy URL");
                copy_btn.set_valign(gtk4::Align::Center);
                let url_clone = entry.download_url.clone();
                let log_clone = ctx.logger.clone();
                copy_btn.connect_clicked(move |btn| {
                    btn.clipboard().set_text(&url_clone);
                    log_clone.info("ipsw", "Copied IPSW URL to clipboard.");
                });

                let dl_btn = Button::with_label("Download");
                dl_btn.set_valign(gtk4::Align::Center);
                dl_btn.set_sensitive(entry.is_apple_cdn);
                if !entry.is_apple_cdn {
                    dl_btn
                        .set_tooltip_text(Some("Blocked: URL is not on a verified Apple CDN host"));
                }

                let entry_for_dl = entry.clone();
                let ctx_dl = ctx.clone();
                let dl_status_lbl = dl_status_lbl.clone();
                let dl_progress = dl_progress.clone();
                let cancel_dl_btn = cancel_dl_btn.clone();
                let active_cancel_flag = active_cancel_flag.clone();

                dl_btn.connect_clicked(move |btn| {
                    if active_cancel_flag.borrow().is_some() {
                        dl_status_lbl.set_text("[WARNING] A download is already running. Cancel it first.");
                        return;
                    }
                    let dest_dir = ctx_dl.config.borrow().download_dir.clone();
                    let (_total, free_bytes) = query_disk_space_bytes(&dest_dir);
                    let free_gib = free_bytes as f64 / (1024.0 * 1024.0 * 1024.0);

                    let dialog = adw::AlertDialog::builder()
                        .heading(format!("Download macOS {} ({})?", entry_for_dl.version, entry_for_dl.build_id))
                        .body(format!(
                            "Source URL:\n{}\n\nExpected Size: {:.2} GiB\nDestination: {}\nAvailable Disk Space: {:.2} GiB\n\nDownloads into a temporary .part file and validates integrity before renaming.",
                            entry_for_dl.download_url,
                            entry_for_dl.size_gib(),
                            dest_dir.display(),
                            free_gib
                        ))
                        .build();
                    dialog.add_response("cancel", "Cancel");
                    dialog.add_response("download", "Approve & Download");
                    dialog.set_response_appearance("download", adw::ResponseAppearance::Suggested);

                    let entry_run = entry_for_dl.clone();
                    let ctx_run = ctx_dl.clone();
                    let dl_status_lbl = dl_status_lbl.clone();
                    let dl_progress = dl_progress.clone();
                    let cancel_dl_btn = cancel_dl_btn.clone();
                    let active_cancel_flag = active_cancel_flag.clone();

                    dialog.connect_response(None, move |_, resp| {
                        if resp != "download" {
                            return;
                        }
                        let (task_id, cancel) = ctx_run.tasks.start_task(
                            "Download",
                            &format!("IPSW macOS {} ({})", entry_run.version, entry_run.build_id),
                            &format!("Downloading {} from Apple CDN...", entry_run.filename),
                        );
                        *active_cancel_flag.borrow_mut() = Some(cancel.clone());
                        cancel_dl_btn.set_sensitive(true);
                        dl_progress.set_fraction(0.0);
                        dl_status_lbl.set_text(&format!("Downloading {} ...", entry_run.filename));

                        let dest_dir = ctx_run.config.borrow().download_dir.clone();
                        let timeout = ctx_run.config.borrow().network_timeout_secs.max(30);
                        let rt = ctx_run.runtime.clone();
                        let entry_bg = entry_run.clone();

                        let (prog_tx, prog_rx) = std::sync::mpsc::channel::<(u64, u64)>();
                        let (done_tx, done_rx) = std::sync::mpsc::channel();

                        rt.spawn(async move {
                            let res = download_ipsw_with_cancel(
                                &entry_bg,
                                &dest_dir,
                                true,
                                timeout,
                                cancel,
                                move |written, total| {
                                    let _ = prog_tx.send((written, total));
                                },
                            )
                            .await;
                            let _ = done_tx.send(res);
                        });

                        let logger = ctx_run.logger.clone();
                        let tasks_ref = ctx_run.tasks.clone();
                        let dl_status_lbl = dl_status_lbl.clone();
                        let dl_progress = dl_progress.clone();
                        let cancel_dl_btn = cancel_dl_btn.clone();
                        let active_cancel_flag = active_cancel_flag.clone();
                        let fname = entry_run.filename.clone();

                        glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                            while let Ok((written, total)) = prog_rx.try_recv() {
                                if total > 0 {
                                    let frac = (written as f64 / total as f64).clamp(0.0, 1.0);
                                    dl_progress.set_fraction(frac);
                                    dl_status_lbl.set_text(&format!(
                                        "Downloading {} — {:.2} / {:.2} GiB ({:.0}%)",
                                        fname,
                                        written as f64 / (1024.0 * 1024.0 * 1024.0),
                                        total as f64 / (1024.0 * 1024.0 * 1024.0),
                                        frac * 100.0
                                    ));
                                } else {
                                    dl_progress.pulse();
                                }
                            }

                            match done_rx.try_recv() {
                                Ok(Ok(outcome)) => {
                                    dl_progress.set_fraction(1.0);
                                    let msg = format!(
                                        "[PASS] Downloaded & validated: {} (resumed={})",
                                        outcome.final_path.display(),
                                        outcome.resumed
                                    );
                                    dl_status_lbl.set_text(&msg);
                                    logger.info("download", &msg);
                                    tasks_ref.finish_task(task_id, TaskState::Completed, &msg);
                                    *active_cancel_flag.borrow_mut() = None;
                                    cancel_dl_btn.set_sensitive(false);
                                    glib::ControlFlow::Break
                                }
                                Ok(Err(e)) => {
                                    let msg = format!("[FAIL] {e}");
                                    dl_status_lbl.set_text(&msg);
                                    logger.error("download", &msg);
                                    let st = if matches!(e, crate::errors::AppError::Cancelled) {
                                        TaskState::Cancelled
                                    } else {
                                        TaskState::Failed
                                    };
                                    tasks_ref.finish_task(task_id, st, &msg);
                                    *active_cancel_flag.borrow_mut() = None;
                                    cancel_dl_btn.set_sensitive(false);
                                    glib::ControlFlow::Break
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => {
                                    glib::ControlFlow::Continue
                                }
                                Err(_) => {
                                    *active_cancel_flag.borrow_mut() = None;
                                    cancel_dl_btn.set_sensitive(false);
                                    glib::ControlFlow::Break
                                }
                            }
                        });
                    });

                    dialog.present(Some(btn));
                });

                row_box.append(&text_col);
                row_box.append(&copy_btn);
                row_box.append(&dl_btn);

                let row = ListBoxRow::new();
                row.set_child(Some(&row_box));
                list_box.append(&row);
            }
        }
    };

    {
        let render_list = render_list.clone();
        search_entry.connect_changed(move |_| render_list());
    }
    {
        let render_list = render_list.clone();
        signed_only.connect_toggled(move |_| render_list());
    }

    {
        let ctx = ctx.clone();
        let status_label = status_label.clone();
        let cached_entries = cached_entries.clone();
        let render_list = render_list.clone();
        refresh_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let model = ctx
                .config
                .borrow()
                .target_model
                .ipsw_identifier()
                .unwrap_or("Macmini9,1")
                .to_string();
            let timeout = ctx.config.borrow().network_timeout_secs;
            status_label.set_text(&format!("Fetching IPSW catalog for {model} ..."));

            let rt = ctx.runtime.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let model_bg = model.clone();
            rt.spawn(async move {
                let res = fetch_ipsw_catalog(&model_bg, timeout).await;
                let _ = tx.send(res);
            });

            let ctx = ctx.clone();
            let status_label = status_label.clone();
            let cached_entries = cached_entries.clone();
            let render_list = render_list.clone();
            let btn = btn.clone();

            glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                match rx.try_recv() {
                    Ok(Ok(catalog)) => {
                        let summary = format!(
                            "Loaded {} IPSW entries for {} ({})",
                            catalog.entries.len(),
                            catalog.device_name,
                            catalog.retrieved_at.format("%H:%M:%S UTC")
                        );
                        status_label.set_text(&format!("[PASS] {summary}"));
                        ctx.logger.info("ipsw", &summary);
                        {
                            let mut snap = ctx.snapshot.borrow_mut();
                            snap.ipsw_catalog_state = CheckState::Pass;
                            snap.ipsw_catalog_summary = summary;
                        }
                        *cached_entries.borrow_mut() = catalog.entries;
                        render_list();
                        btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        let msg = format!("[FAIL] {e}");
                        status_label.set_text(&msg);
                        ctx.logger.error("ipsw", &msg);
                        {
                            let mut snap = ctx.snapshot.borrow_mut();
                            snap.ipsw_catalog_state = CheckState::Fail;
                            snap.ipsw_catalog_summary = msg;
                        }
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
