//! Sanitized Diagnostic Reports view (export Markdown & JSON reports).

use crate::services::reports::{export_diagnostic_reports, render_markdown_report};
use crate::ui::UiContext;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, ScrolledWindow};

pub fn build_reports_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("Diagnostic Reports"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let preview_btn = Button::with_label("Refresh Preview");
    let copy_btn = Button::with_label("Copy Markdown");
    let export_btn = Button::with_label("Export Report (.md + .json)");
    export_btn.add_css_class("suggested-action");
    top.append(&title);
    top.append(&preview_btn);
    top.append(&copy_btn);
    top.append(&export_btn);
    container.append(&top);

    let status_lbl = Label::new(Some(
        "Reports are sanitized to exclude passwords, tokens, and unnecessary identifiers.",
    ));
    status_lbl.set_xalign(0.0);
    status_lbl.set_wrap(true);
    status_lbl.add_css_class("dim-label");
    container.append(&status_lbl);

    let preview_lbl = Label::new(None);
    preview_lbl.set_xalign(0.0);
    preview_lbl.set_wrap(true);
    preview_lbl.set_selectable(true);
    preview_lbl.add_css_class("monospace");
    container.append(&preview_lbl);

    let refresh_preview = {
        let ctx = ctx.clone();
        let preview_lbl = preview_lbl.clone();
        move || {
            let snap = ctx.snapshot.borrow().clone();
            preview_lbl.set_text(&render_markdown_report(&snap));
        }
    };
    refresh_preview();

    {
        let refresh_preview = refresh_preview.clone();
        preview_btn.connect_clicked(move |_| refresh_preview());
    }

    {
        let preview_lbl = preview_lbl.clone();
        let logger = ctx.logger.clone();
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&preview_lbl.text());
            logger.info("reports", "Copied sanitized Markdown report to clipboard.");
        });
    }

    {
        let ctx = ctx.clone();
        let status_lbl = status_lbl.clone();
        let refresh_preview = refresh_preview.clone();
        export_btn.connect_clicked(move |_| {
            let fresh = ctx.build_fresh_snapshot();
            *ctx.snapshot.borrow_mut() = fresh.clone();
            let dir = ctx.config.borrow().report_dir.clone();
            match export_diagnostic_reports(&fresh, &dir) {
                Ok((md, json)) => {
                    let msg = format!(
                        "[PASS] Exported reports:\n  Markdown: {}\n  JSON:     {}",
                        md.display(),
                        json.display()
                    );
                    status_lbl.set_text(&msg);
                    ctx.logger.info("reports", &msg);
                    refresh_preview();
                }
                Err(e) => {
                    let msg = format!("[FAIL] Could not export report: {e}");
                    status_lbl.set_text(&msg);
                    ctx.logger.error("reports", &msg);
                }
            }
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
