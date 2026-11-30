//! Sidebar navigation widget with 10 structured application views.

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Image, Label, ListBox, ListBoxRow, Orientation, SelectionMode};

pub const NAV_ITEMS: &[(&str, &str, &str)] = &[
    ("configurator", "Devices (DFU Studio)", "view-grid-symbolic"),
    ("overview", "Overview", "go-home-symbolic"),
    ("diagnostics", "Device Diagnostics", "computer-symbolic"),
    ("dfu", "USB / DFU", "drive-removable-media-symbolic"),
    (
        "hdmi_display",
        "Mac Display (HDMI)",
        "video-display-symbolic",
    ),
    ("ipsw", "IPSW Manager", "folder-download-symbolic"),
    (
        "usb_builder",
        "USB Installer & PKG",
        "media-removable-symbolic",
    ),
    ("validation", "Download Validation", "emblem-ok-symbolic"),
    ("restore_guide", "Restore Guide", "help-contents-symbolic"),
    ("tasks", "Tasks", "system-run-symbolic"),
    ("logs", "Activity Logs", "utilities-terminal-symbolic"),
    ("reports", "Reports", "document-save-symbolic"),
    ("settings", "Settings", "emblem-system-symbolic"),
    ("about", "About", "help-about-symbolic"),
];

pub fn build_sidebar<F>(on_select: F) -> ListBox
where
    F: Fn(&str) + 'static,
{
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::Single);
    list.add_css_class("navigation-sidebar");

    for (id, title, icon_name) in NAV_ITEMS {
        let row_box = GtkBox::new(Orientation::Horizontal, 10);
        row_box.set_margin_top(6);
        row_box.set_margin_bottom(6);
        row_box.set_margin_start(8);
        row_box.set_margin_end(8);

        let icon = Image::from_icon_name(icon_name);
        let label = Label::new(Some(title));
        label.set_xalign(0.0);
        row_box.append(&icon);
        row_box.append(&label);

        let row = ListBoxRow::new();
        row.set_widget_name(id);
        row.set_child(Some(&row_box));
        list.append(&row);
    }

    if let Some(first) = list.row_at_index(0) {
        list.select_row(Some(&first));
    }

    list.connect_row_selected(move |_, row| {
        if let Some(r) = row {
            let id = r.widget_name();
            on_select(id.as_str());
        }
    });

    list
}
