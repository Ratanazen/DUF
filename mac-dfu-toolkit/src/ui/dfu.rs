//! USB / DFU Monitor view with manual refresh and cancellable background polling.

use crate::models::device::UsbConnectionState;
use crate::models::diagnostic::CheckState;
use crate::services::apple_device::scan_apple_devices_snapshot;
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

pub fn build_dfu_view(
    ctx: UiContext,
    polling_active: Rc<Cell<bool>>,
) -> (ScrolledWindow, ToggleButton) {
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

    // Live DFU Mode & USB Permission Readiness Banner
    let dfu_banner = GtkBox::new(Orientation::Vertical, 4);
    dfu_banner.add_css_class("dfu-banner-off");
    let dfu_headline_lbl = Label::new(Some("Checking live Apple USB & DFU Mode status..."));
    dfu_headline_lbl.add_css_class("heading");
    dfu_headline_lbl.set_xalign(0.0);
    dfu_headline_lbl.set_wrap(true);
    let dfu_detail_lbl = Label::new(Some("Waiting for USB scan..."));
    dfu_detail_lbl.set_xalign(0.0);
    dfu_detail_lbl.set_wrap(true);
    dfu_detail_lbl.set_selectable(true);
    dfu_banner.append(&dfu_headline_lbl);
    dfu_banner.append(&dfu_detail_lbl);
    container.append(&dfu_banner);

    // Explicit 4-State Diagnostic Summary (USB Detected | USB Accessible | DFU Verified | Restore Supported)
    let states_group = adw::PreferencesGroup::builder()
        .title("USB &amp; DFU State Breakdown")
        .description("Separates USB detection, R/W node permissions, protocol DFU verification, and Linux restore support")
        .build();
    let s_det_row = adw::ActionRow::builder().title("1. USB Detected").build();
    let s_acc_row = adw::ActionRow::builder()
        .title("2. USB Accessible (R/W)")
        .build();
    let s_dfu_row = adw::ActionRow::builder()
        .title("3. DFU Verified (irecovery -q)")
        .build();
    let s_rst_row = adw::ActionRow::builder()
        .title("4. Restore Supported (Linux)")
        .build();
    states_group.add(&s_det_row);
    states_group.add(&s_acc_row);
    states_group.add(&s_dfu_row);
    states_group.add(&s_rst_row);
    container.append(&states_group);

    // Guided Desktop DFU Stopwatch (Khmer + English) — helps hit the exact 10s Power-hold window
    let guide_group = adw::PreferencesGroup::builder()
        .title("Guided Mac mini M1 DFU Entry Stopwatch (ឧបករណ៍រាប់វិនាទីចូល DFU)")
        .description("Unplug all other USB devices, use DFU port next to Ethernet, unplug power, then press Start Timer while holding Power + plugging power back in")
        .build();
    let timer_box = GtkBox::new(Orientation::Vertical, 8);
    let timer_btns = GtkBox::new(Orientation::Horizontal, 8);
    let start_timer_btn = Button::with_label("Start 10s DFU Hold Timer");
    start_timer_btn.add_css_class("suggested-action");
    let stop_timer_btn = Button::with_label("Reset Timer");
    stop_timer_btn.set_sensitive(false);
    timer_btns.append(&start_timer_btn);
    timer_btns.append(&stop_timer_btn);

    let timer_lbl = Label::new(Some(
        "Ready: 1) ដកឧបករណ៍ USB ផ្សេងៗទាំងអស់ + ដកខ្សែភ្លើង Mac mini ១០ វិនាទី\n\
         2) សង្កត់ប៊ូតុង Power ជាប់ + ដោតខ្សែភ្លើងចូលវិញ រួចចុច 'Start 10s DFU Hold Timer' (រក្សាសង្កត់រហូតដល់ចេញ DFU Verified)",
    ));
    timer_lbl.set_xalign(0.0);
    timer_lbl.set_wrap(true);
    timer_lbl.add_css_class("monospace");
    timer_box.append(&timer_btns);
    timer_box.append(&timer_lbl);
    guide_group.add(&timer_box);
    container.append(&guide_group);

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
        let dfu_banner = dfu_banner.clone();
        let dfu_headline_lbl = dfu_headline_lbl.clone();
        let dfu_detail_lbl = dfu_detail_lbl.clone();
        let s_det_row = s_det_row.clone();
        let s_acc_row = s_acc_row.clone();
        let s_dfu_row = s_dfu_row.clone();
        let s_rst_row = s_rst_row.clone();
        move || {
            let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
            let (live, _) = scan_apple_devices_snapshot(&candidates);
            dfu_banner.remove_css_class("dfu-banner-ok");
            dfu_banner.remove_css_class("dfu-banner-warn");
            dfu_banner.remove_css_class("dfu-banner-off");
            dfu_banner.add_css_class(&live.badge_css);
            dfu_headline_lbl.set_text(&live.headline);
            dfu_detail_lbl.set_text(&live.detail);

            s_det_row.set_subtitle(&glib::markup_escape_text(&format!(
                "[{}] {}",
                live.states.usb_detected.state.label(),
                live.states.usb_detected.summary
            )));
            s_acc_row.set_subtitle(&glib::markup_escape_text(&format!(
                "[{}] {}",
                live.states.usb_accessible.state.label(),
                live.states.usb_accessible.summary
            )));
            s_dfu_row.set_subtitle(&glib::markup_escape_text(&format!(
                "[{}] {}",
                live.states.dfu_verified.state.label(),
                live.states.dfu_verified.summary
            )));
            s_rst_row.set_subtitle(&glib::markup_escape_text(&format!(
                "[{}] {}",
                live.states.restore_supported.state.label(),
                live.states.restore_supported.summary
            )));

            match enumerate_usb_devices(&candidates) {
                Ok(devs) => {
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
                    snap.dfu_state = live.states.dfu_verified.state;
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

    // Guided 10s DFU Hold Stopwatch (live-checks USB every second & auto-stops once DFU detected)
    let timer_gen = Rc::new(Cell::new(0u64));
    {
        let ctx = ctx.clone();
        let timer_gen = timer_gen.clone();
        let timer_lbl = timer_lbl.clone();
        let stop_timer_btn = stop_timer_btn.clone();
        let do_refresh = do_refresh.clone();
        start_timer_btn.connect_clicked(move |start_btn| {
            let my_gen = timer_gen.get().wrapping_add(1);
            timer_gen.set(my_gen);
            start_btn.set_sensitive(false);
            stop_timer_btn.set_sensitive(true);
            let elapsed = Rc::new(Cell::new(0u32));
            timer_lbl.set_text(
                "⏱ 0s / 10s — HOLD Power button while plugging Mac mini power cord in... (សង្កត់ Power ជាប់!)",
            );

            let ctx = ctx.clone();
            let timer_gen = timer_gen.clone();
            let timer_lbl = timer_lbl.clone();
            let start_btn = start_btn.clone();
            let stop_timer_btn = stop_timer_btn.clone();
            let do_refresh = do_refresh.clone();
            glib::timeout_add_seconds_local(1, move || {
                if timer_gen.get() != my_gen {
                    return glib::ControlFlow::Break;
                }
                let sec = elapsed.get() + 1;
                elapsed.set(sec);
                do_refresh();

                let candidates = ctx.config.borrow().candidate_dfu_usb_ids.clone();
                let (live, _) = scan_apple_devices_snapshot(&candidates);
                if live.is_dfu_verified || live.is_dfu_mode {
                    timer_lbl.set_text(&format!(
                        "[PASS] DFU DETECTED at {sec}s! Release Power button now! (រកឃើញ DFU នៅវិនាទីទី {sec} — ប្រលែងប៊ូតុង Power!)"
                    ));
                    start_btn.set_sensitive(true);
                    stop_timer_btn.set_sensitive(false);
                    return glib::ControlFlow::Break;
                }

                if sec >= 12 {
                    timer_lbl.set_text(
                        "⏱ 12s elapsed — DFU not yet seen. Release Power, check leftmost USB-C port next to Ethernet (not Thunderbolt 3 cable), unplug all other USB devices, and retry.",
                    );
                    start_btn.set_sensitive(true);
                    stop_timer_btn.set_sensitive(false);
                    return glib::ControlFlow::Break;
                }

                timer_lbl.set_text(&format!(
                    "⏱ {sec}s / 10s — Keep holding Power button until DFU appears (សង្កត់ប៊ូតុង Power ជាប់... {sec}s)"
                ));
                glib::ControlFlow::Continue
            });
        });
    }
    {
        let timer_gen = timer_gen.clone();
        let timer_lbl = timer_lbl.clone();
        let start_timer_btn = start_timer_btn.clone();
        stop_timer_btn.connect_clicked(move |btn| {
            timer_gen.set(timer_gen.get().wrapping_add(1));
            start_timer_btn.set_sensitive(true);
            btn.set_sensitive(false);
            timer_lbl.set_text("Timer reset. Ready to start 10s DFU Hold Timer.");
        });
    }

    let poll_generation = Rc::new(Cell::new(0u64));
    {
        let ctx = ctx.clone();
        let polling_active = polling_active.clone();
        let poll_generation = poll_generation.clone();
        let do_refresh = do_refresh.clone();
        poll_toggle.connect_toggled(move |btn| {
            let next_gen = poll_generation.get().wrapping_add(1);
            poll_generation.set(next_gen);

            if btn.is_active() {
                polling_active.set(true);
                let interval = ctx.config.borrow().refresh_interval_secs.max(2);
                ctx.logger.info(
                    "usb",
                    &format!("Started cancellable USB polling every {interval}s."),
                );
                let polling_flag = polling_active.clone();
                let gen_ref = poll_generation.clone();
                let do_refresh = do_refresh.clone();
                glib::timeout_add_seconds_local(interval as u32, move || {
                    if !polling_flag.get() || gen_ref.get() != next_gen {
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
    (scroll, poll_toggle)
}
