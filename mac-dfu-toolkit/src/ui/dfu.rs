//! USB / DFU Monitor view with manual refresh and cancellable background polling.

use crate::models::device::UsbConnectionState;
use crate::models::diagnostic::CheckState;
use crate::services::dfu_probe::{
    libirecovery_contains_model, probe_idevicerestore_help, probe_irecovery_query,
    probe_kernel_usb_logs,
};
use crate::services::usb::enumerate_usb_devices;
use crate::ui::UiContext;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, ScrolledWindow, ToggleButton};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub fn build_dfu_view(ctx: UiContext, polling_active: Rc<Cell<bool>>) -> ScrolledWindow {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let top = GtkBox::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("USB & DFU Device Monitor"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let poll_toggle = ToggleButton::with_label("Auto-Poll USB");
    let refresh_btn = Button::with_label("Refresh USB");
    refresh_btn.add_css_class("suggested-action");
    top.append(&title);
    top.append(&poll_toggle);
    top.append(&refresh_btn);
    container.append(&top);

    let notice = Label::new(Some(
        "Read-only USB inspection. Matching 05ac:1227 or 05ac:1281 identifies a candidate Apple device only—it does NOT prove exact Mac model or Linux restore compatibility. No destructive commands are ever triggered automatically.",
    ));
    notice.set_wrap(true);
    notice.set_xalign(0.0);
    notice.add_css_class("dim-label");
    container.append(&notice);

    let status_group = adw::PreferencesGroup::builder()
        .title("Connected USB Devices")
        .build();
    let usb_list_label = Label::new(None);
    usb_list_label.set_xalign(0.0);
    usb_list_label.set_wrap(true);
    usb_list_label.set_selectable(true);
    usb_list_label.add_css_class("monospace");
    status_group.add(&usb_list_label);
    container.append(&status_group);

    // Real DFU / Kernel Diagnostic Probes (journalctl -k, irecovery -q, idevicerestore --help)
    let probe_group = adw::PreferencesGroup::builder()
        .title("DFU &amp; Kernel Diagnostic Probes (Read-Only)")
        .description("Runs real system utilities with timeouts and bounded output")
        .build();

    let probe_btns = GtkBox::new(Orientation::Horizontal, 8);
    let journal_btn = Button::with_label("journalctl -k (USB)");
    let irec_btn = Button::with_label("irecovery -q");
    let idev_btn = Button::with_label("idevicerestore --help");
    probe_btns.append(&journal_btn);
    probe_btns.append(&irec_btn);
    probe_btns.append(&idev_btn);

    let probe_out_lbl = Label::new(Some(&format!(
        "libirecovery Macmini9,1 symbol table: {}",
        if libirecovery_contains_model("Macmini9,1") {
            "[PASS] Present in installed libirecovery"
        } else {
            "[WARNING] Not detected in /usr/local/lib or /usr/lib"
        }
    )));
    probe_out_lbl.set_xalign(0.0);
    probe_out_lbl.set_wrap(true);
    probe_out_lbl.set_selectable(true);
    probe_out_lbl.add_css_class("monospace");

    let probe_box = GtkBox::new(Orientation::Vertical, 8);
    probe_box.append(&probe_btns);
    probe_box.append(&probe_out_lbl);
    probe_group.add(&probe_box);
    container.append(&probe_group);

    {
        let out = probe_out_lbl.clone();
        let logger = ctx.logger.clone();
        journal_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            out.set_text("Running journalctl -k -n 40 --no-pager ...");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(probe_kernel_usb_logs());
            });
            let out = out.clone();
            let logger = logger.clone();
            let btn = btn.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
                match rx.try_recv() {
                    Ok(p) => {
                        out.set_text(&format!(
                            "[{}] {} (exit={:?})\n{}\nHint: {}",
                            p.state.label(),
                            p.command,
                            p.exit_code,
                            p.output,
                            p.hint
                        ));
                        logger.info(
                            "dfu_probe",
                            &format!("Ran {} -> {}", p.command, p.state.label()),
                        );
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
    {
        let out = probe_out_lbl.clone();
        let logger = ctx.logger.clone();
        irec_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            out.set_text("Running irecovery -q ...");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(probe_irecovery_query());
            });
            let out = out.clone();
            let logger = logger.clone();
            let btn = btn.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
                match rx.try_recv() {
                    Ok(p) => {
                        out.set_text(&format!(
                            "[{}] {} (exit={:?})\n{}\nHint: {}",
                            p.state.label(),
                            p.command,
                            p.exit_code,
                            p.output,
                            p.hint
                        ));
                        logger.info(
                            "dfu_probe",
                            &format!("Ran {} -> {}", p.command, p.state.label()),
                        );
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
    {
        let out = probe_out_lbl.clone();
        let logger = ctx.logger.clone();
        idev_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            out.set_text("Running idevicerestore --help ...");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(probe_idevicerestore_help());
            });
            let out = out.clone();
            let logger = logger.clone();
            let btn = btn.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
                match rx.try_recv() {
                    Ok(p) => {
                        out.set_text(&format!(
                            "[{}] {} (exit={:?})\n{}\nHint: {}",
                            p.state.label(),
                            p.command,
                            p.exit_code,
                            p.output,
                            p.hint
                        ));
                        logger.info(
                            "dfu_probe",
                            &format!("Ran {} -> {}", p.command, p.state.label()),
                        );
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

    let do_refresh = {
        let ctx = ctx.clone();
        let usb_list_label = usb_list_label.clone();
        move || {
            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
            match enumerate_usb_devices(&candidates) {
                Ok(devs) => {
                    let has_dfu = devs
                        .iter()
                        .any(|d| d.state == UsbConnectionState::CandidateDfu);
                    let text = if devs.is_empty() {
                        "No USB devices reported.".to_string()
                    } else {
                        devs.iter()
                            .map(|d| {
                                let badge = match d.state {
                                    UsbConnectionState::CandidateDfu => "[CANDIDATE DFU]",
                                    UsbConnectionState::AppleOther => "[APPLE USB]    ",
                                    UsbConnectionState::Standard => "[USB]          ",
                                };
                                format!(
                                    "{} Bus {} Dev {} | {} | {} ({})\n    Hint: {}",
                                    badge,
                                    d.bus,
                                    d.device,
                                    d.vid_pid(),
                                    d.description,
                                    d.detected_at.format("%H:%M:%S UTC"),
                                    d.diagnostic_hint
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    usb_list_label.set_text(&text);
                    let mut snap = ctx.snapshot.borrow_mut();
                    snap.usb_devices = devs;
                    snap.usb_state = CheckState::Pass;
                    snap.dfu_state = if has_dfu {
                        CheckState::Warning
                    } else {
                        CheckState::NotTested
                    };
                }
                Err(e) => {
                    usb_list_label.set_text(&format!("[FAIL] {e}"));
                    ctx.logger.error("usb", &e.to_string());
                    let mut snap = ctx.snapshot.borrow_mut();
                    snap.usb_state = CheckState::Fail;
                    snap.dfu_state = CheckState::Blocked;
                }
            }
        }
    };

    do_refresh();

    {
        let do_refresh = do_refresh.clone();
        refresh_btn.connect_clicked(move |_| do_refresh());
    }

    {
        let ctx = ctx.clone();
        let polling_active = polling_active.clone();
        let do_refresh = do_refresh.clone();
        poll_toggle.connect_toggled(move |btn| {
            if btn.is_active() {
                polling_active.set(true);
                let interval = ctx.config.borrow().refresh_interval_secs.max(2);
                ctx.logger.info(
                    "usb",
                    &format!("Started cancellable USB polling every {interval}s."),
                );
                let polling_flag = polling_active.clone();
                let do_refresh = do_refresh.clone();
                glib::timeout_add_seconds_local(interval as u32, move || {
                    if !polling_flag.get() {
                        return glib::ControlFlow::Break;
                    }
                    do_refresh();
                    glib::ControlFlow::Continue
                });
            } else {
                polling_active.set(false);
                ctx.logger.info("usb", "Stopped USB polling.");
            }
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    scroll
}
