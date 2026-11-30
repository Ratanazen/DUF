//! Main Libadwaita ApplicationWindow combining the 10-view NavigationSplitView.

use crate::ui::configurator::build_configurator_view;
use crate::ui::dashboard::build_dashboard;
use crate::ui::dfu::build_dfu_view;
use crate::ui::diagnostics::build_diagnostics_view;
use crate::ui::hdmi_display::build_hdmi_display_view;
use crate::ui::ipsw_manager::build_ipsw_manager_view;
use crate::ui::logs::build_logs_view;
use crate::ui::reports::build_reports_view;
use crate::ui::restore_guide::build_restore_guide_view;
use crate::ui::settings::{apply_theme, build_settings_view};
use crate::ui::sidebar::build_sidebar;
use crate::ui::styles::install_app_css;
use crate::ui::tasks::build_tasks_view;
use crate::ui::usb_builder::build_usb_builder_view;
use crate::ui::validation::build_validation_view;
use crate::ui::UiContext;
use gtk4::prelude::*;
use gtk4::{
    gdk, Box as GtkBox, EventControllerKey, Label, ListBox, Orientation, ScrolledWindow, Stack,
    StackTransitionType,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn build_about_view() -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(24);
    container.set_margin_end(24);

    let title = Label::new(Some("Apple Silicon DFU Studio"));
    title.add_css_class("title-1");
    title.set_xalign(0.0);

    let ver = Label::new(Some(&format!(
        "Version {} — Native GTK4 + Libadwaita Desktop Application for Arch Linux x86_64",
        env!("CARGO_PKG_VERSION")
    )));
    ver.set_xalign(0.0);
    ver.add_css_class("dim-label");

    let info_group = adw::PreferencesGroup::builder()
        .title("All About App — Architecture, Modules &amp; Safety")
        .build();
    for (k, v) in [
        (
            "Application Edition",
            "Apple Silicon DFU Studio — Configurator Edition (GTK4 + Libadwaita, Rust 2021, Arch Linux x86_64).",
        ),
        (
            "Core Modules Included",
            "Apple Configurator Multi-Device Canvas · Overview Hero Inspector · Device &amp; Dependency Diagnostics · USB/DFU Monitor · Async IPSW Manager (api.ipsw.me) · USB Installer &amp; PKG Inspector · Download Validation (SHA-256 + BuildManifest) · 12-Stage Restore Guide · Live Task Manager · Activity Logs · Sanitized Reports · XDG Settings.",
        ),
        (
            "Supported Apple Devices (Read-Only)",
            "Mac mini M1 (Macmini9,1 — 05ac:1901 / 1227 / 1281), Apple Silicon &amp; Intel MacBooks, iMac, Mac Studio, iPhone, and iPad.",
        ),
        (
            "Verified vs. Experimental",
            "VERIFIED: Read-only USB/sysfs/DFU inspection, fast IPSW BuildManifest &amp; SHA-256 validation, official Apple Finder workflow. EXPERIMENTAL: Linux idevicerestore flashing (never launched automatically).",
        ),
        (
            "Activation Lock Policy",
            "Activation Lock bypass is NOT supported. Official Apple Support: https://al-support.apple.com/",
        ),
        (
            "Official Apple DFU Documentation",
            "https://support.apple.com/en-us/108900 (requires a second Mac running macOS 14+ with Finder).",
        ),
        ("License", "MIT License"),
    ] {
        let row = adw::ActionRow::builder().title(k).subtitle(v).build();
        info_group.add(&row);
    }

    container.append(&title);
    container.append(&ver);
    container.append(&info_group);

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}

pub fn build_main_window(app: &adw::Application, ctx: UiContext) -> adw::ApplicationWindow {
    install_app_css();
    apply_theme(ctx.config.borrow().theme);

    let polling_active = Rc::new(Cell::new(false));
    let configurator_watch = Rc::new(Cell::new(false));
    let hdmi_stop_signal = Arc::new(AtomicBool::new(false));

    let stack = Stack::new();
    stack.set_transition_type(if ctx.config.borrow().reduced_motion {
        StackTransitionType::None
    } else {
        StackTransitionType::Crossfade
    });

    let (dfu_view, dfu_poll_toggle) = build_dfu_view(ctx.clone(), polling_active.clone());
    let (hdmi_view, stop_hdmi_preview) =
        build_hdmi_display_view(ctx.clone(), hdmi_stop_signal.clone());
    let (tasks_view, refresh_tasks) = build_tasks_view(ctx.clone());

    stack.add_named(
        &build_configurator_view(ctx.clone(), configurator_watch.clone()),
        Some("configurator"),
    );
    stack.add_named(&build_dashboard(ctx.clone()), Some("overview"));
    stack.add_named(&build_diagnostics_view(ctx.clone()), Some("diagnostics"));
    stack.add_named(&dfu_view, Some("dfu"));
    stack.add_named(&hdmi_view, Some("hdmi_display"));
    stack.add_named(&build_ipsw_manager_view(ctx.clone()), Some("ipsw"));
    stack.add_named(&build_usb_builder_view(ctx.clone()), Some("usb_builder"));
    stack.add_named(&build_validation_view(ctx.clone()), Some("validation"));
    stack.add_named(&build_restore_guide_view(), Some("restore_guide"));
    stack.add_named(&tasks_view, Some("tasks"));
    stack.add_named(&build_logs_view(ctx.clone()), Some("logs"));
    stack.add_named(&build_reports_view(ctx.clone()), Some("reports"));
    stack.add_named(
        &build_settings_view(ctx.clone(), stack.clone()),
        Some("settings"),
    );
    stack.add_named(&build_about_view(), Some("about"));
    stack.set_visible_child_name("configurator");

    let stack_for_nav = stack.clone();
    let poll_for_nav = polling_active.clone();
    let dfu_toggle_for_nav = dfu_poll_toggle.clone();
    let stop_hdmi_for_nav = stop_hdmi_preview.clone();
    let refresh_tasks_for_nav = refresh_tasks.clone();
    let sidebar_list = build_sidebar(move |view_id| {
        if view_id != "dfu" && poll_for_nav.get() {
            poll_for_nav.set(false);
            if dfu_toggle_for_nav.is_active() {
                dfu_toggle_for_nav.set_active(false);
            }
        }
        if view_id != "hdmi_display" {
            stop_hdmi_for_nav();
        }
        if view_id == "tasks" {
            refresh_tasks_for_nav();
        }
        stack_for_nav.set_visible_child_name(view_id);
    });

    let sidebar_scroll = ScrolledWindow::new();
    sidebar_scroll.set_vexpand(true);
    sidebar_scroll.set_child(Some(&sidebar_list));

    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::new();
    sidebar_header.set_title_widget(Some(&adw::WindowTitle::new(
        "Apple Silicon DFU Studio",
        "Arch Linux",
    )));
    sidebar_toolbar.add_top_bar(&sidebar_header);
    sidebar_toolbar.set_content(Some(&sidebar_scroll));

    let content_toolbar = adw::ToolbarView::new();
    let content_header = adw::HeaderBar::new();
    content_header.set_title_widget(Some(&adw::WindowTitle::new(
        "Apple Silicon DFU Studio — Read-Only Diagnostics",
        "Activation Lock Bypass: NOT SUPPORTED",
    )));
    content_toolbar.add_top_bar(&content_header);
    content_toolbar.set_content(Some(&stack));

    let split_view = adw::NavigationSplitView::new();
    split_view.set_sidebar(Some(&adw::NavigationPage::new(
        &sidebar_toolbar,
        "Navigation",
    )));
    split_view.set_content(Some(&adw::NavigationPage::new(&content_toolbar, "Content")));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(concat!("DFU Studio v", env!("CARGO_PKG_VERSION")))
        .default_width(1140)
        .default_height(740)
        .content(&split_view)
        .build();

    // Keyboard shortcuts: Ctrl+Q quit, Ctrl+1..7 quick sidebar navigation (keeps sidebar selection synced)
    let select_sidebar_view = |list: &ListBox, target_id: &str| {
        let mut idx = 0;
        while let Some(row) = list.row_at_index(idx) {
            if row.widget_name() == target_id {
                list.select_row(Some(&row));
                return;
            }
            idx += 1;
        }
    };

    let key_ctrl = EventControllerKey::new();
    let sidebar_for_keys = sidebar_list.clone();
    let win_for_keys = window.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
        if mods.contains(gdk::ModifierType::CONTROL_MASK) {
            match key {
                gdk::Key::q | gdk::Key::Q => {
                    win_for_keys.close();
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_1 => {
                    select_sidebar_view(&sidebar_for_keys, "configurator");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_2 => {
                    select_sidebar_view(&sidebar_for_keys, "overview");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_3 => {
                    select_sidebar_view(&sidebar_for_keys, "dfu");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_4 => {
                    select_sidebar_view(&sidebar_for_keys, "ipsw");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_5 => {
                    select_sidebar_view(&sidebar_for_keys, "restore_guide");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_6 => {
                    select_sidebar_view(&sidebar_for_keys, "logs");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_7 => {
                    select_sidebar_view(&sidebar_for_keys, "settings");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_8 => {
                    select_sidebar_view(&sidebar_for_keys, "hdmi_display");
                    return gtk4::glib::Propagation::Stop;
                }
                gdk::Key::_9 => {
                    select_sidebar_view(&sidebar_for_keys, "tasks");
                    return gtk4::glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        gtk4::glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    let poll_on_close = polling_active.clone();
    let watch_on_close = configurator_watch.clone();
    let hdmi_stop_on_close = hdmi_stop_signal.clone();
    let tasks_on_close = ctx.tasks.clone();
    let logger_on_close = ctx.logger.clone();
    window.connect_close_request(move |_| {
        poll_on_close.set(false);
        watch_on_close.set(false);
        hdmi_stop_on_close.store(true, Ordering::SeqCst);
        stop_hdmi_preview();
        tasks_on_close.cancel_all_running();
        logger_on_close.info(
            "app",
            "Application closing; background polling, HDMI preview, and tasks stopped.",
        );
        gtk4::glib::Propagation::Proceed
    });

    window
}
