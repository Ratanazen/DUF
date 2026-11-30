//! Live Task Manager view showing running, completed, failed, and cancelled operations,
//! with an interactive "Add Task" launcher for read-only diagnostics and custom checklist items.

use crate::models::diagnostic::CheckState;
use crate::models::ipsw::CatalogSigningStatus;
use crate::services::apple_device::scan_apple_devices_snapshot;
use crate::services::dependencies::check_all_dependencies;
use crate::services::dfu_probe::libirecovery_contains_model;
use crate::services::hdmi_capture::{
    check_video_tools_available, list_drm_hdmi_ports, list_video_capture_devices,
};
use crate::services::ipsw_api::fetch_ipsw_catalog;
use crate::services::reports::export_diagnostic_reports;
use crate::services::tasks::{validate_task_request, TaskManager, TaskState, TaskTemplate};
use crate::services::validation::validate_local_file;
use crate::ui::{build_diagnostic_snapshot, UiContext};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Entry, FileDialog, Label, ListBox, ListBoxRow,
    Orientation, ScrolledWindow, SelectionMode, StringList,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn render_task_list(
    tasks: &TaskManager,
    filter_dd: &DropDown,
    list_box: &ListBox,
    summary_lbl: &Label,
) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }

    let state_filter = match filter_dd.selected() {
        1 => Some(TaskState::Running),
        2 => Some(TaskState::Completed),
        3 => Some(TaskState::Failed),
        4 => Some(TaskState::Cancelled),
        _ => None,
    };

    let items = tasks.list(state_filter);
    let running_count = items
        .iter()
        .filter(|t| t.state == TaskState::Running)
        .count();
    summary_lbl.set_text(&format!(
        "Showing {} task(s) ({} currently running). Click '+ Add Task' to run a diagnostic probe or track a custom checklist item.",
        items.len(),
        running_count
    ));

    if items.is_empty() {
        let empty = Label::new(Some(
            "No tasks recorded yet. Click '+ Add Task' above, run 'Start' on Overview, or fetch the IPSW catalog to see live tasks here.",
        ));
        empty.set_margin_top(14);
        empty.set_margin_bottom(14);
        empty.set_wrap(true);
        empty.add_css_class("dim-label");
        list_box.append(&empty);
        return;
    }

    for t in items.into_iter().rev() {
        let row_box = GtkBox::new(Orientation::Horizontal, 10);
        row_box.set_margin_top(8);
        row_box.set_margin_bottom(8);
        row_box.set_margin_start(12);
        row_box.set_margin_end(12);

        let text_col = GtkBox::new(Orientation::Vertical, 3);
        text_col.set_hexpand(true);

        let dur = t
            .duration_ms()
            .map(|ms| format!(" ({ms} ms)"))
            .unwrap_or_else(|| {
                if t.is_manual {
                    " (checklist open)".into()
                } else {
                    " (in progress)".into()
                }
            });
        let head = Label::new(Some(&format!(
            "#{} [{}] [{}] {}{}",
            t.id,
            t.state.label(),
            t.category,
            t.title,
            dur
        )));
        head.set_xalign(0.0);
        head.set_wrap(true);
        head.add_css_class("heading");

        let sub = Label::new(Some(&format!(
            "{} — Started {}",
            t.detail,
            t.started_at.format("%H:%M:%S UTC")
        )));
        sub.set_xalign(0.0);
        sub.set_wrap(true);
        sub.add_css_class("dim-label");

        text_col.append(&head);
        text_col.append(&sub);
        row_box.append(&text_col);

        if t.state == TaskState::Running {
            let actions_box = GtkBox::new(Orientation::Horizontal, 6);
            actions_box.set_valign(Align::Center);

            if t.is_manual {
                let done_btn = Button::with_label("Mark Done");
                done_btn.add_css_class("suggested-action");
                let tid = t.id;
                let tasks_ref = tasks.clone();
                let filter_ref = filter_dd.clone();
                let list_ref = list_box.clone();
                let summary_ref = summary_lbl.clone();
                done_btn.connect_clicked(move |_| {
                    tasks_ref.finish_task(tid, TaskState::Completed, "Marked completed by user.");
                    render_task_list(&tasks_ref, &filter_ref, &list_ref, &summary_ref);
                });
                actions_box.append(&done_btn);
            }

            let cancel_one = Button::with_label("Cancel");
            cancel_one.add_css_class("destructive-action");
            let tid = t.id;
            let tasks_ref = tasks.clone();
            let filter_ref = filter_dd.clone();
            let list_ref = list_box.clone();
            let summary_ref = summary_lbl.clone();
            cancel_one.connect_clicked(move |_| {
                tasks_ref.cancel_task(tid);
                render_task_list(&tasks_ref, &filter_ref, &list_ref, &summary_ref);
            });
            actions_box.append(&cancel_one);
            row_box.append(&actions_box);
        }

        let row = ListBoxRow::new();
        row.set_child(Some(&row_box));
        list_box.append(&row);
    }
}

fn launch_task(
    ctx: &UiContext,
    template: TaskTemplate,
    title: String,
    notes: String,
    file_path: String,
    refresh: Rc<dyn Fn()>,
) {
    let category = template.category();
    let trimmed_notes = notes.trim().to_string();

    if template.is_manual() {
        let detail = if trimmed_notes.is_empty() {
            "Manual checklist task open. Click 'Mark Done' when completed.".to_string()
        } else {
            trimmed_notes
        };
        let id = ctx.tasks.add_checklist_task(category, &title, &detail);
        ctx.logger
            .info("tasks", &format!("Added checklist task #{id}: {title}"));
        refresh();
        return;
    }

    let initial_detail = if trimmed_notes.is_empty() {
        format!("Running {}...", template.label())
    } else {
        format!("Running {} — {}", template.label(), trimmed_notes)
    };
    let (task_id, cancel) = ctx.tasks.start_task(category, &title, &initial_detail);
    ctx.logger.info(
        "tasks",
        &format!("Started task #{task_id} ({category}): {title}"),
    );
    refresh();

    let (tx, rx) = std::sync::mpsc::channel::<(
        TaskState,
        String,
        Option<crate::models::diagnostic::DiagnosticSnapshot>,
        Option<String>,
    )>();

    match template {
        TaskTemplate::UsbDfuScan => {
            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
            let cancel_bg = cancel.clone();
            std::thread::spawn(move || {
                let (status, devices) = scan_apple_devices_snapshot(&candidates);
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                let summary = format!(
                    "{} device(s) · USB: {} · R/W: {} · DFU: {} · {}",
                    devices.len(),
                    status.states.usb_detected.state.label(),
                    status.states.usb_accessible.state.label(),
                    status.states.dfu_verified.state.label(),
                    status.usb_permission_note
                );
                let _ = tx.send((TaskState::Completed, summary, None, None));
            });
        }
        TaskTemplate::DependencyAudit => {
            let cancel_bg = cancel.clone();
            std::thread::spawn(move || {
                let deps = check_all_dependencies();
                let has_macmini = libirecovery_contains_model("Macmini9,1");
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                let ok_count = deps.iter().filter(|d| d.state == CheckState::Pass).count();
                let missing: Vec<&str> = deps
                    .iter()
                    .filter(|d| d.state != CheckState::Pass)
                    .map(|d| d.name.as_str())
                    .collect();
                let missing_note = if missing.is_empty() {
                    "all tools & libraries present".to_string()
                } else {
                    format!("missing: {}", missing.join(", "))
                };
                let summary = format!(
                    "{ok_count}/{} dependency checks passed ({missing_note}); libirecovery Macmini9,1={}.",
                    deps.len(),
                    if has_macmini { "VERIFIED" } else { "UNVERIFIED" }
                );
                let _ = tx.send((TaskState::Completed, summary, None, None));
            });
        }
        TaskTemplate::IpswCatalogCheck => {
            let timeout = ctx.config.borrow().network_timeout_secs.max(10);
            let rt = ctx.runtime.clone();
            let cancel_bg = cancel.clone();
            rt.spawn(async move {
                let res = fetch_ipsw_catalog("Macmini9,1", timeout).await;
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                match res {
                    Ok(cat) => {
                        let signed = cat
                            .entries
                            .iter()
                            .filter(|e| e.signing_status == CatalogSigningStatus::SignedCatalogReported)
                            .count();
                        let latest = cat
                            .entries
                            .first()
                            .map(|e| format!("macOS {} ({})", e.version, e.build_id))
                            .unwrap_or_else(|| "none".into());
                        let summary = format!(
                            "Fetched {} Macmini9,1 firmware entries ({signed} catalog-reported signed); latest: {latest}.",
                            cat.entries.len()
                        );
                        let _ = tx.send((TaskState::Completed, summary.clone(), None, Some(summary)));
                    }
                    Err(e) => {
                        let _ = tx.send((
                            TaskState::Failed,
                            format!("Catalog fetch failed: {e}"),
                            None,
                            None,
                        ));
                    }
                }
            });
        }
        TaskTemplate::HdmiCaptureProbe => {
            let cancel_bg = cancel.clone();
            std::thread::spawn(move || {
                let devices = list_video_capture_devices();
                let drm_ports = list_drm_hdmi_ports();
                let tools = check_video_tools_available();
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                let capture_cards = devices.iter().filter(|d| d.is_hdmi_capture_card).count();
                let summary = format!(
                    "{capture_cards} HDMI capture card(s), {} V4L2 node(s), {} DRM HDMI-OUT port(s); ffmpeg={}, mpv={}, v4l2-ctl={}.",
                    devices.len(),
                    drm_ports.len(),
                    if tools.ffmpeg { "OK" } else { "MISSING" },
                    if tools.mpv { "OK" } else { "MISSING" },
                    if tools.v4l2_ctl { "OK" } else { "MISSING" }
                );
                let _ = tx.send((TaskState::Completed, summary, None, None));
            });
        }
        TaskTemplate::ValidateLocalFile => {
            let path = PathBuf::from(file_path.trim());
            let cancel_bg = cancel.clone();
            std::thread::spawn(move || {
                let res = validate_local_file(&path, None, None);
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                match res {
                    Ok(rep) => {
                        let size_mib = rep.size_bytes as f64 / (1024.0 * 1024.0);
                        let sha_short: String = rep.sha256.chars().take(16).collect();
                        let summary = format!(
                            "{} ({}, {:.1} MiB) · ZIP={} · BuildManifest={} · SHA-256={}...",
                            rep.filename,
                            rep.file_kind,
                            size_mib,
                            if rep.archive_integrity_ok {
                                "PASS"
                            } else {
                                "N/A"
                            },
                            if rep.has_build_manifest {
                                "FOUND"
                            } else {
                                "NO"
                            },
                            sha_short
                        );
                        let _ = tx.send((TaskState::Completed, summary, None, None));
                    }
                    Err(e) => {
                        let _ = tx.send((
                            TaskState::Failed,
                            format!("Validation failed: {e}"),
                            None,
                            None,
                        ));
                    }
                }
            });
        }
        TaskTemplate::ExportSanitizedReport => {
            let cfg = ctx.config.borrow().clone();
            let logger_bg = ctx.logger.clone();
            let cancel_bg = cancel.clone();
            std::thread::spawn(move || {
                let fresh = build_diagnostic_snapshot(&cfg, &logger_bg);
                if cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                match export_diagnostic_reports(&fresh, &cfg.report_dir) {
                    Ok((md, json)) => {
                        let summary = format!(
                            "Exported sanitized reports: {} and {}",
                            md.display(),
                            json.display()
                        );
                        let _ = tx.send((TaskState::Completed, summary, Some(fresh), None));
                    }
                    Err(e) => {
                        let _ = tx.send((
                            TaskState::Failed,
                            format!("Report export failed: {e}"),
                            None,
                            None,
                        ));
                    }
                }
            });
        }
        TaskTemplate::CustomChecklist => unreachable!("handled above"),
    }

    let tasks_ref = ctx.tasks.clone();
    let logger_ref = ctx.logger.clone();
    let snapshot_ref = ctx.snapshot.clone();
    glib::timeout_add_local(Duration::from_millis(120), move || {
        if cancel.load(Ordering::Relaxed) {
            refresh();
            return glib::ControlFlow::Break;
        }
        match rx.try_recv() {
            Ok((state, detail, maybe_snap, maybe_ipsw_summary)) => {
                if let Some(snap) = maybe_snap {
                    *snapshot_ref.borrow_mut() = snap;
                }
                if let Some(ipsw_summary) = maybe_ipsw_summary {
                    let mut snap = snapshot_ref.borrow_mut();
                    snap.ipsw_catalog_state = CheckState::Pass;
                    snap.ipsw_catalog_summary = ipsw_summary;
                }
                tasks_ref.finish_task(task_id, state, &detail);
                match state {
                    TaskState::Failed => {
                        logger_ref.error("tasks", &format!("Task #{task_id} failed: {detail}"))
                    }
                    _ => logger_ref.info(
                        "tasks",
                        &format!("Task #{task_id} {}: {detail}", state.label()),
                    ),
                }
                refresh();
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                tasks_ref.finish_task(
                    task_id,
                    TaskState::Failed,
                    "Background task ended unexpectedly.",
                );
                refresh();
                glib::ControlFlow::Break
            }
        }
    });
}

fn present_add_task_dialog(parent: &impl IsA<gtk4::Widget>, ctx: UiContext, refresh: Rc<dyn Fn()>) {
    let form = GtkBox::new(Orientation::Vertical, 10);
    form.set_width_request(420);

    let type_lbl = Label::new(Some("Task Type"));
    type_lbl.set_xalign(0.0);
    type_lbl.add_css_class("heading");

    let template_labels: Vec<&str> = TaskTemplate::all().iter().map(|t| t.label()).collect();
    let type_dd = DropDown::new(
        Some(StringList::new(&template_labels)),
        gtk4::Expression::NONE,
    );

    let desc_lbl = Label::new(Some(TaskTemplate::from_index(0).description()));
    desc_lbl.set_xalign(0.0);
    desc_lbl.set_wrap(true);
    desc_lbl.add_css_class("dim-label");

    let title_lbl = Label::new(Some("Task Title (optional)"));
    title_lbl.set_xalign(0.0);
    title_lbl.add_css_class("heading");

    let title_entry = Entry::new();
    title_entry.set_placeholder_text(Some(TaskTemplate::from_index(0).label()));

    let notes_lbl = Label::new(Some("Details / Notes (optional)"));
    notes_lbl.set_xalign(0.0);
    notes_lbl.add_css_class("heading");

    let notes_entry = Entry::new();
    notes_entry.set_placeholder_text(Some("Optional note or checklist detail..."));

    let file_box = GtkBox::new(Orientation::Vertical, 6);
    file_box.set_visible(false);
    let file_lbl = Label::new(Some("Local File (.ipsw / .pkg / .dmg)"));
    file_lbl.set_xalign(0.0);
    file_lbl.add_css_class("heading");

    let file_row = GtkBox::new(Orientation::Horizontal, 6);
    let file_entry = Entry::new();
    file_entry.set_hexpand(true);
    file_entry.set_placeholder_text(Some("/path/to/UniversalMac_Restore.ipsw"));
    let browse_btn = Button::with_label("Browse...");
    file_row.append(&file_entry);
    file_row.append(&browse_btn);

    let file_hint = Label::new(Some(
        "Required for file validation. Inspects read-only without modifying the file.",
    ));
    file_hint.set_xalign(0.0);
    file_hint.set_wrap(true);
    file_hint.add_css_class("dim-label");

    file_box.append(&file_lbl);
    file_box.append(&file_row);
    file_box.append(&file_hint);

    form.append(&type_lbl);
    form.append(&type_dd);
    form.append(&desc_lbl);
    form.append(&title_lbl);
    form.append(&title_entry);
    form.append(&notes_lbl);
    form.append(&notes_entry);
    form.append(&file_box);

    let dlg = adw::AlertDialog::builder()
        .heading("Add Task")
        .body("Queue and run a read-only diagnostic task, or add a manual checklist item to the Task Manager.")
        .extra_child(&form)
        .build();
    dlg.add_response("cancel", "Cancel");
    dlg.add_response("start", "Add Task");
    dlg.set_response_appearance("start", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("start"));
    dlg.set_close_response("cancel");

    let sync_form_state = {
        let type_dd = type_dd.clone();
        let desc_lbl = desc_lbl.clone();
        let title_entry = title_entry.clone();
        let file_box = file_box.clone();
        let file_entry = file_entry.clone();
        let dlg = dlg.clone();
        move || {
            let tpl = TaskTemplate::from_index(type_dd.selected());
            desc_lbl.set_text(tpl.description());
            title_entry.set_placeholder_text(Some(tpl.label()));
            let needs_file = tpl.requires_file_path();
            file_box.set_visible(needs_file);
            let can_submit = !needs_file || !file_entry.text().trim().is_empty();
            dlg.set_response_enabled("start", can_submit);
        }
    };
    sync_form_state();

    {
        let sync = sync_form_state.clone();
        type_dd.connect_selected_notify(move |_| sync());
    }
    {
        let sync = sync_form_state.clone();
        file_entry.connect_changed(move |_| sync());
    }
    {
        let file_entry = file_entry.clone();
        browse_btn.connect_clicked(move |btn| {
            let picker = FileDialog::builder()
                .title("Select Local .ipsw, .pkg, or .dmg File")
                .build();
            let win = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            let file_entry = file_entry.clone();
            picker.open(win.as_ref(), gtk4::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        file_entry.set_text(&path.display().to_string());
                    }
                }
            });
        });
    }

    {
        let type_dd = type_dd.clone();
        let title_entry = title_entry.clone();
        let notes_entry = notes_entry.clone();
        let file_entry = file_entry.clone();
        dlg.connect_response(None, move |_, resp| {
            if resp != "start" {
                return;
            }
            let template = TaskTemplate::from_index(type_dd.selected());
            let custom_title = title_entry.text().to_string();
            let notes = notes_entry.text().to_string();
            let file_path = file_entry.text().to_string();
            match validate_task_request(template, &custom_title, &file_path) {
                Ok(resolved_title) => {
                    launch_task(
                        &ctx,
                        template,
                        resolved_title,
                        notes,
                        file_path,
                        refresh.clone(),
                    );
                }
                Err(msg) => {
                    ctx.logger.warn("tasks", &msg);
                }
            }
        });
    }

    dlg.present(Some(parent));
}

pub fn build_tasks_view(ctx: UiContext) -> (ScrolledWindow, Rc<dyn Fn()>) {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Task Manager (Live Operations Queue)"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let add_btn = Button::with_label("+ Add Task");
    add_btn.add_css_class("suggested-action");

    let filter_dd = DropDown::new(
        Some(StringList::new(&[
            "All Tasks",
            "RUNNING",
            "COMPLETED",
            "FAILED",
            "CANCELLED",
        ])),
        gtk4::Expression::NONE,
    );
    let refresh_btn = Button::with_label("Refresh");
    let cancel_all_btn = Button::with_label("Cancel Running");
    cancel_all_btn.add_css_class("destructive-action");
    let clear_btn = Button::with_label("Clear Finished");

    top.append(&title);
    top.append(&add_btn);
    top.append(&filter_dd);
    top.append(&refresh_btn);
    top.append(&cancel_all_btn);
    top.append(&clear_btn);
    container.append(&top);

    let summary_lbl = Label::new(Some(
        "Tracks live diagnostic inspections, IPSW catalog fetches, downloads, file validations, and custom checklist tasks.",
    ));
    summary_lbl.set_xalign(0.0);
    summary_lbl.set_wrap(true);
    summary_lbl.add_css_class("dim-label");
    container.append(&summary_lbl);

    let list_box = ListBox::new();
    list_box.set_selection_mode(SelectionMode::None);
    list_box.add_css_class("boxed-list");
    container.append(&list_box);

    let render_tasks: Rc<dyn Fn()> = {
        let tasks = ctx.tasks.clone();
        let filter_dd = filter_dd.clone();
        let list_box = list_box.clone();
        let summary_lbl = summary_lbl.clone();
        Rc::new(move || {
            render_task_list(&tasks, &filter_dd, &list_box, &summary_lbl);
        })
    };

    render_tasks();

    {
        let ctx_add = ctx.clone();
        let render_tasks = render_tasks.clone();
        add_btn.connect_clicked(move |btn| {
            present_add_task_dialog(btn, ctx_add.clone(), render_tasks.clone());
        });
    }
    {
        let render_tasks = render_tasks.clone();
        filter_dd.connect_selected_notify(move |_| render_tasks());
    }
    {
        let render_tasks = render_tasks.clone();
        refresh_btn.connect_clicked(move |_| render_tasks());
    }
    {
        let tasks = ctx.tasks.clone();
        let render_tasks = render_tasks.clone();
        cancel_all_btn.connect_clicked(move |_| {
            tasks.cancel_all_running();
            render_tasks();
        });
    }
    {
        let tasks = ctx.tasks.clone();
        let render_tasks = render_tasks.clone();
        clear_btn.connect_clicked(move |_| {
            tasks.clear_finished();
            render_tasks();
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    (scroll, render_tasks)
}
