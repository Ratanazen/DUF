//! Live Task Manager view showing running, completed, failed, and cancelled operations.

use crate::services::tasks::TaskState;
use crate::ui::UiContext;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, SelectionMode, StringList,
};

pub fn build_tasks_view(ctx: UiContext) -> ScrolledWindow {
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
    top.append(&filter_dd);
    top.append(&refresh_btn);
    top.append(&cancel_all_btn);
    top.append(&clear_btn);
    container.append(&top);

    let summary_lbl = Label::new(Some(
        "Tracks live diagnostic inspections, IPSW catalog fetches, downloads, and file validations.",
    ));
    summary_lbl.set_xalign(0.0);
    summary_lbl.add_css_class("dim-label");
    container.append(&summary_lbl);

    let list_box = ListBox::new();
    list_box.set_selection_mode(SelectionMode::None);
    list_box.add_css_class("boxed-list");
    container.append(&list_box);

    let render_tasks = {
        let tasks = ctx.tasks.clone();
        let filter_dd = filter_dd.clone();
        let list_box = list_box.clone();
        let summary_lbl = summary_lbl.clone();

        move || {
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
                "Showing {} task(s) ({} currently running).",
                items.len(),
                running_count
            ));

            if items.is_empty() {
                let empty = Label::new(Some(
                    "No tasks recorded yet. Run 'Start' on Overview or fetch the IPSW catalog to see live tasks here.",
                ));
                empty.set_margin_top(14);
                empty.set_margin_bottom(14);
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
                    .unwrap_or_else(|| " (in progress)".into());
                let head = Label::new(Some(&format!(
                    "#{} [{}] [{}] {}{}",
                    t.id,
                    t.state.label(),
                    t.category,
                    t.title,
                    dur
                )));
                head.set_xalign(0.0);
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
                    let cancel_one = Button::with_label("Cancel");
                    cancel_one.set_valign(Align::Center);
                    cancel_one.add_css_class("destructive-action");
                    let tid = t.id;
                    let tasks_ref = tasks.clone();
                    cancel_one.connect_clicked(move |btn| {
                        tasks_ref.cancel_task(tid);
                        btn.set_sensitive(false);
                    });
                    row_box.append(&cancel_one);
                }

                let row = ListBoxRow::new();
                row.set_child(Some(&row_box));
                list_box.append(&row);
            }
        }
    };

    render_tasks();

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
    scroll
}
