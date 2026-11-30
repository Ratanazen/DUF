//! Device Diagnostics view (read-only host checks + async HTTPS network check).

use crate::services::dependencies::check_all_dependencies;
use crate::services::system_info::check_https_connectivity;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, ScrolledWindow};
use libadwaita as adw;
use libadwaita::prelude::*;

pub fn build_diagnostics_view(ctx: UiContext) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("Device & Host Diagnostics"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let net_btn = Button::with_label("Test HTTPS Connectivity");
    let run_btn = Button::with_label("Run Diagnostics");
    run_btn.add_css_class("suggested-action");
    top.append(&title);
    top.append(&net_btn);
    top.append(&run_btn);
    container.append(&top);

    let status_group = adw::PreferencesGroup::builder()
        .title("Environment &amp; Network")
        .build();
    let net_row = adw::ActionRow::builder()
        .title("Apple Support HTTPS Connectivity")
        .subtitle("[NOT TESTED] Click 'Test HTTPS Connectivity' to verify.")
        .build();
    let port_row = adw::ActionRow::builder()
        .title("Selected Target DFU Port Hint")
        .subtitle(ctx.config.borrow().target_model.dfu_port_hint())
        .build();
    status_group.add(&net_row);
    status_group.add(&port_row);
    container.append(&status_group);

    let util_group = adw::PreferencesGroup::builder()
        .title("Dependency Manager (10 Required Linux / DFU Components)")
        .description("Real read-only version probe via PATH and pkg-config")
        .build();
    let util_summary = Label::new(None);
    util_summary.set_xalign(0.0);
    util_summary.set_wrap(true);
    util_summary.set_selectable(true);
    util_summary.add_css_class("monospace");
    util_group.add(&util_summary);
    container.append(&util_group);

    let render_utils = {
        let ctx = ctx.clone();
        let util_summary = util_summary.clone();
        let port_row = port_row.clone();
        move || {
            let snap = ctx.snapshot.borrow().clone();
            port_row.set_subtitle(snap.selected_target.dfu_port_hint());
            let deps = check_all_dependencies();
            let text = deps
                .iter()
                .map(|d| {
                    format!(
                        "{:<18} [{}] {} (pkg: {})",
                        d.name,
                        d.state.label(),
                        d.version,
                        d.arch_package_hint
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            util_summary.set_text(&text);
        }
    };
    render_utils();

    {
        let ctx = ctx.clone();
        let render_utils = render_utils.clone();
        run_btn.connect_clicked(move |_| {
            ctx.logger
                .info("diagnostics", "Running host diagnostics...");
            let fresh = ctx.build_fresh_snapshot();
            *ctx.snapshot.borrow_mut() = fresh;
            render_utils();
        });
    }

    {
        let ctx = ctx.clone();
        let net_row = net_row.clone();
        net_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            net_row.set_subtitle("Checking https://support.apple.com/en-us/108900 ...");
            let timeout = ctx.config.borrow().network_timeout_secs;
            let rt = ctx.runtime.clone();
            let logger = ctx.logger.clone();
            let snap_rc = ctx.snapshot.clone();
            let net_row = net_row.clone();
            let btn = btn.clone();

            let (tx, rx) = std::sync::mpsc::channel();
            rt.spawn(async move {
                let res = check_https_connectivity(timeout).await;
                let _ = tx.send(res);
            });

            glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                match rx.try_recv() {
                    Ok((state, detail)) => {
                        net_row.set_subtitle(&glib::markup_escape_text(&format!(
                            "[{}] {}",
                            state.label(),
                            detail
                        )));
                        logger.info("network", &format!("[{}] {}", state.label(), detail));
                        {
                            let mut s = snap_rc.borrow_mut();
                            s.host.network_state = state;
                            s.host.network_detail = detail;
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
