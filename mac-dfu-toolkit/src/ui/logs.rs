//! Structured Activity Logs viewer with severity filters, Copy, and Clear-with-confirmation.

use crate::models::diagnostic::LogSeverity;
use crate::ui::UiContext;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, DropDown, Label, Orientation, ScrolledWindow, StringList};
use libadwaita as adw;
use libadwaita::prelude::*;

pub fn build_logs_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("Activity Logs"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let filter_dd = DropDown::new(
        Some(StringList::new(&["All Levels", "INFO", "WARN", "ERROR"])),
        gtk4::Expression::NONE,
    );
    let refresh_btn = Button::with_label("Refresh");
    let copy_btn = Button::with_label("Copy Logs");
    let clear_btn = Button::with_label("Clear Logs");
    clear_btn.add_css_class("destructive-action");

    top.append(&title);
    top.append(&filter_dd);
    top.append(&refresh_btn);
    top.append(&copy_btn);
    top.append(&clear_btn);
    container.append(&top);

    let path_lbl = Label::new(Some(&format!(
        "Log file (0600 permissions, bounded size): {}",
        ctx.logger.log_path().display()
    )));
    path_lbl.set_xalign(0.0);
    path_lbl.add_css_class("dim-label");
    container.append(&path_lbl);

    let logs_label = Label::new(None);
    logs_label.set_xalign(0.0);
    logs_label.set_yalign(0.0);
    logs_label.set_wrap(true);
    logs_label.set_selectable(true);
    logs_label.add_css_class("monospace");
    container.append(&logs_label);

    let render_logs = {
        let logger = ctx.logger.clone();
        let filter_dd = filter_dd.clone();
        let logs_label = logs_label.clone();
        move || {
            let sev = match filter_dd.selected() {
                1 => Some(LogSeverity::Info),
                2 => Some(LogSeverity::Warn),
                3 => Some(LogSeverity::Error),
                _ => None,
            };
            let entries = logger.snapshot(sev);
            if entries.is_empty() {
                logs_label.set_text("No log entries matching the selected filter.");
            } else {
                let text = entries
                    .iter()
                    .rev()
                    .map(|e| {
                        format!(
                            "[{}] [{}] [{}] {}",
                            e.timestamp.format("%H:%M:%S UTC"),
                            e.severity.label(),
                            e.component,
                            e.message
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                logs_label.set_text(&text);
            }
        }
    };

    render_logs();

    {
        let render_logs = render_logs.clone();
        filter_dd.connect_selected_notify(move |_| render_logs());
    }
    {
        let render_logs = render_logs.clone();
        refresh_btn.connect_clicked(move |_| render_logs());
    }
    {
        let logs_label = logs_label.clone();
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&logs_label.text());
        });
    }
    {
        let logger = ctx.logger.clone();
        let render_logs = render_logs.clone();
        clear_btn.connect_clicked(move |btn| {
            let dialog = adw::AlertDialog::builder()
                .heading("Clear Activity Logs?")
                .body(
                    "This clears both in-memory activity entries and the local activity.log file.",
                )
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("clear", "Clear Logs");
            dialog.set_response_appearance("clear", adw::ResponseAppearance::Destructive);

            let logger = logger.clone();
            let render_logs = render_logs.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp == "clear" {
                    logger.clear();
                    render_logs();
                }
            });
            dialog.present(Some(btn));
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
