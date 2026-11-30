//! Mac Display (HDMI Capture Viewer) — Live embedded V4L2 video display inside DFU Studio.
//!
//! Displays a Mac's live HDMI video output when connected via a USB HDMI Capture Card (UVC `/dev/video*`),
//! with embedded GTK4 Picture preview (`ffmpeg` MJPEG pipe), low-latency fullscreen `mpv` launch,
//! instant snapshot saving, and clear detection of built-in laptop HDMI-OUT ports vs capture cards.

use crate::services::hdmi_capture::{
    check_video_tools_available, extract_complete_jpegs, list_drm_hdmi_ports,
    list_video_capture_devices, VideoCaptureDevice,
};
use crate::ui::UiContext;
use chrono::Utc;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, ContentFit, DropDown, Label, Orientation, Picture,
    ScrolledWindow, StringList,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Read;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub fn build_hdmi_display_view(
    ctx: UiContext,
    stop_signal: Arc<AtomicBool>,
) -> (ScrolledWindow, Rc<dyn Fn()>) {
    let container = GtkBox::new(Orientation::Vertical, 14);
    container.set_margin_top(16);
    container.set_margin_bottom(16);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // Top Action Toolbar
    let toolbar = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Mac Display — HDMI Capture Viewer"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let refresh_btn = Button::with_label("Refresh Inputs");
    refresh_btn.set_tooltip_text(Some("Rescan /dev/video* capture cards and host HDMI ports"));

    let start_btn = Button::with_label("Start Live Preview");
    start_btn.add_css_class("suggested-action");
    start_btn.set_tooltip_text(Some(
        "Stream live video from the selected /dev/video* input directly inside DFU Studio",
    ));

    let stop_btn = Button::with_label("Stop");
    stop_btn.add_css_class("destructive-action");
    stop_btn.set_sensitive(false);
    stop_btn.set_tooltip_text(Some("Stop live HDMI preview and release /dev/video*"));

    let mpv_btn = Button::with_label("Open Fullscreen (mpv)");
    mpv_btn.set_tooltip_text(Some(
        "Open ultra-low-latency fullscreen window with mpv (stops embedded preview first)",
    ));

    let snap_btn = Button::with_label("Save Snapshot");
    snap_btn.set_sensitive(false);
    snap_btn.set_tooltip_text(Some("Save the latest video frame as a JPEG image"));

    toolbar.append(&title);
    toolbar.append(&refresh_btn);
    toolbar.append(&start_btn);
    toolbar.append(&stop_btn);
    toolbar.append(&mpv_btn);
    toolbar.append(&snap_btn);
    container.append(&toolbar);

    // Hardware Connection & Laptop HDMI-OUT Diagnostic Banner
    let banner = GtkBox::new(Orientation::Vertical, 4);
    banner.add_css_class("dfu-banner-warn");
    let banner_headline = Label::new(Some("Scanning video inputs & host HDMI ports..."));
    banner_headline.add_css_class("heading");
    banner_headline.set_xalign(0.0);
    banner_headline.set_wrap(true);
    let banner_detail = Label::new(Some(
        "Checking /sys/class/video4linux and /sys/class/drm...",
    ));
    banner_detail.set_xalign(0.0);
    banner_detail.set_wrap(true);
    banner_detail.set_selectable(true);
    banner.append(&banner_headline);
    banner.append(&banner_detail);
    container.append(&banner);

    // Input Picker & Quality Preset Row
    let controls_row = GtkBox::new(Orientation::Horizontal, 10);
    let device_dd = DropDown::new(
        Some(StringList::new(&["No V4L2 video device detected"])),
        gtk4::Expression::NONE,
    );
    device_dd.set_hexpand(true);
    device_dd.set_tooltip_text(Some(
        "Choose USB HDMI Capture Card (preferred) or camera input",
    ));

    let quality_dd = DropDown::new(
        Some(StringList::new(&[
            "960px @ 15fps (Smooth)",
            "1280px @ 15fps (720p HD)",
            "1920px @ 10fps (1080p)",
        ])),
        gtk4::Expression::NONE,
    );
    quality_dd.set_tooltip_text(Some(
        "Preview resolution and frame rate for embedded display",
    ));

    controls_row.append(&device_dd);
    controls_row.append(&quality_dd);
    container.append(&controls_row);

    // Live Embedded Video Display Viewport
    let viewport = GtkBox::new(Orientation::Vertical, 6);
    viewport.add_css_class("hdmi-viewport");
    viewport.set_vexpand(true);
    viewport.set_size_request(640, 420);

    let placeholder_lbl = Label::new(Some(
        "No live HDMI preview running.\n\n\
         To show your Mac mini's HDMI screen inside DFU Studio:\n\
         Mac mini HDMI Out  →  HDMI Cable  →  USB HDMI Capture Card  →  Arch Linux USB Port\n\
         (Click 'Refresh Inputs', select the USB HDMI Capture Card, then click 'Start Live Preview')",
    ));
    placeholder_lbl.set_justify(gtk4::Justification::Center);
    placeholder_lbl.set_halign(Align::Center);
    placeholder_lbl.set_valign(Align::Center);
    placeholder_lbl.set_vexpand(true);
    placeholder_lbl.set_wrap(true);

    let picture = Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(ContentFit::Contain);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    picture.set_visible(false);

    viewport.append(&placeholder_lbl);
    viewport.append(&picture);
    container.append(&viewport);

    // Status strip below display
    let stream_status_lbl = Label::new(Some("Preview idle."));
    stream_status_lbl.set_xalign(0.0);
    stream_status_lbl.set_wrap(true);
    stream_status_lbl.set_selectable(true);
    stream_status_lbl.add_css_class("monospace");
    container.append(&stream_status_lbl);

    // Hardware Wiring & Diagnostic Info Panel
    let info_group = adw::PreferencesGroup::builder()
        .title("HDMI Input Hardware &amp; Video Stack Status")
        .description("Distinguishes host HDMI-OUT ports from real USB HDMI capture inputs")
        .build();
    let host_hdmi_row = adw::ActionRow::builder()
        .title("Host Built-in HDMI Port (OUTPUT ONLY)")
        .subtitle("Checking /sys/class/drm...")
        .build();
    let capture_row = adw::ActionRow::builder()
        .title("Detected V4L2 Capture Devices")
        .subtitle("Checking /sys/class/video4linux...")
        .build();
    let tools_row = adw::ActionRow::builder()
        .title("Linux Video Stack (ffmpeg / mpv / v4l2-ctl)")
        .subtitle("Checking installed binaries...")
        .build();
    info_group.add(&host_hdmi_row);
    info_group.add(&capture_row);
    info_group.add(&tools_row);
    container.append(&info_group);

    let detected_devices: Rc<RefCell<Vec<VideoCaptureDevice>>> = Rc::new(RefCell::new(Vec::new()));
    let latest_jpeg: Rc<RefCell<Option<Vec<u8>>>> = Rc::new(RefCell::new(None));
    let preview_active = Rc::new(Cell::new(false));
    let stream_gen = Rc::new(Cell::new(0u64));

    let stop_preview: Rc<dyn Fn()> = {
        let stop_signal = stop_signal.clone();
        let preview_active = preview_active.clone();
        let stream_gen = stream_gen.clone();
        let start_btn = start_btn.clone();
        let stop_btn = stop_btn.clone();
        let picture = picture.clone();
        let placeholder_lbl = placeholder_lbl.clone();
        let stream_status_lbl = stream_status_lbl.clone();
        Rc::new(move || {
            if preview_active.get() {
                stop_signal.store(true, Ordering::SeqCst);
                preview_active.set(false);
                stream_gen.set(stream_gen.get().wrapping_add(1));
                start_btn.set_sensitive(true);
                stop_btn.set_sensitive(false);
                picture.set_visible(false);
                placeholder_lbl.set_visible(true);
                stream_status_lbl.set_text("Preview stopped cleanly.");
            }
        })
    };

    let refresh_inputs = {
        let detected_devices = detected_devices.clone();
        let device_dd = device_dd.clone();
        let banner = banner.clone();
        let banner_headline = banner_headline.clone();
        let banner_detail = banner_detail.clone();
        let host_hdmi_row = host_hdmi_row.clone();
        let capture_row = capture_row.clone();
        let tools_row = tools_row.clone();
        let start_btn = start_btn.clone();
        let mpv_btn = mpv_btn.clone();
        let preview_active = preview_active.clone();

        move || {
            let devs = list_video_capture_devices();
            let drm_ports = list_drm_hdmi_ports();
            let tools = check_video_tools_available();

            let drm_text = if drm_ports.is_empty() {
                "None detected in /sys/class/drm".to_string()
            } else {
                drm_ports
                    .iter()
                    .map(|p| format!("{} ({} — OUTPUT ONLY)", p.name, p.status))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            host_hdmi_row.set_subtitle(&glib::markup_escape_text(&drm_text));

            tools_row.set_subtitle(&glib::markup_escape_text(&format!(
                "ffmpeg: {} · mpv: {} · v4l2-ctl: {}",
                if tools.ffmpeg { "PASS" } else { "MISSING" },
                if tools.mpv { "PASS" } else { "MISSING" },
                if tools.v4l2_ctl { "PASS" } else { "MISSING" }
            )));

            let has_capture_card = devs.iter().any(|d| d.is_hdmi_capture_card);
            banner.remove_css_class("dfu-banner-ok");
            banner.remove_css_class("dfu-banner-warn");
            banner.remove_css_class("dfu-banner-off");

            if has_capture_card {
                banner.add_css_class("dfu-banner-ok");
                banner_headline.set_text(
                    "USB HDMI CAPTURE CARD READY — Click 'Start Live Preview' to view Mac Display",
                );
                banner_detail.set_text(
                    "Detected a USB HDMI capture input. You can view your Mac mini's HDMI screen directly inside DFU Studio or open fullscreen with mpv.",
                );
            } else {
                banner.add_css_class("dfu-banner-warn");
                banner_headline.set_text(
                    "NO USB HDMI CAPTURE CARD CONNECTED (មិនទាន់ភ្ជាប់ USB HDMI Capture Card ទេ)",
                );
                banner_detail.set_text(&format!(
                    "Your computer's built-in HDMI port ({drm_text}) is HARDWARE OUTPUT ONLY — plugging an HDMI cable directly from Mac mini into a laptop HDMI port cannot carry video IN. Use a USB HDMI Capture Card (Mac mini HDMI → Capture Card → Linux USB port), then click 'Refresh Inputs'."
                ));
            }

            if devs.is_empty() {
                capture_row.set_subtitle("None found in /sys/class/video4linux");
                device_dd.set_model(Some(&StringList::new(&["No V4L2 video device detected"])));
                start_btn.set_sensitive(false);
                mpv_btn.set_sensitive(false);
            } else {
                let summary = devs
                    .iter()
                    .map(VideoCaptureDevice::display_label)
                    .collect::<Vec<_>>()
                    .join(" | ");
                capture_row.set_subtitle(&glib::markup_escape_text(&summary));

                let labels: Vec<String> =
                    devs.iter().map(VideoCaptureDevice::display_label).collect();
                let str_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                device_dd.set_model(Some(&StringList::new(&str_refs)));
                device_dd.set_selected(0);

                if !preview_active.get() {
                    start_btn.set_sensitive(tools.ffmpeg);
                }
                mpv_btn.set_sensitive(tools.mpv);
            }

            *detected_devices.borrow_mut() = devs;
        }
    };

    refresh_inputs();

    {
        let refresh_inputs = refresh_inputs.clone();
        let logger = ctx.logger.clone();
        refresh_btn.connect_clicked(move |_| {
            logger.info(
                "hdmi_display",
                "Refreshing V4L2 video inputs & DRM HDMI ports.",
            );
            refresh_inputs();
        });
    }

    // Start Live Embedded Preview (`ffmpeg -f v4l2 -i /dev/videoX ... image2pipe mjpeg`)
    {
        let detected_devices = detected_devices.clone();
        let device_dd = device_dd.clone();
        let quality_dd = quality_dd.clone();
        let stop_signal = stop_signal.clone();
        let preview_active = preview_active.clone();
        let stream_gen = stream_gen.clone();
        let latest_jpeg = latest_jpeg.clone();
        let stop_btn = stop_btn.clone();
        let snap_btn = snap_btn.clone();
        let picture = picture.clone();
        let placeholder_lbl = placeholder_lbl.clone();
        let stream_status_lbl = stream_status_lbl.clone();
        let logger = ctx.logger.clone();

        start_btn.connect_clicked(move |start_btn| {
            let devs = detected_devices.borrow();
            let Some(dev) = devs.get(device_dd.selected() as usize).cloned() else {
                stream_status_lbl.set_text("[FAIL] No V4L2 video device selected.");
                return;
            };
            drop(devs);

            if !dev.accessible {
                stream_status_lbl.set_text(&format!(
                    "[BLOCKED] Cannot open {}: {}",
                    dev.dev_path, dev.permission_note
                ));
                return;
            }

            let (scale_w, fps) = match quality_dd.selected() {
                1 => ("1280", "15"),
                2 => ("1920", "10"),
                _ => ("960", "15"),
            };

            let my_gen = stream_gen.get().wrapping_add(1);
            stream_gen.set(my_gen);
            stop_signal.store(false, Ordering::SeqCst);
            preview_active.set(true);
            start_btn.set_sensitive(false);
            stop_btn.set_sensitive(true);
            placeholder_lbl.set_visible(false);
            picture.set_visible(true);
            stream_status_lbl.set_text(&format!(
                "Starting live V4L2 preview on {} ({scale_w}px @ {fps}fps)...",
                dev.dev_path
            ));
            logger.info(
                "hdmi_display",
                &format!(
                    "Starting embedded preview on {} ({})",
                    dev.dev_path, dev.name
                ),
            );

            let (frame_tx, frame_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
            let (err_tx, err_rx) = std::sync::mpsc::channel::<String>();
            let stop_bg = stop_signal.clone();
            let dev_path_bg = dev.dev_path.clone();

            std::thread::spawn(move || {
                let mut child = match Command::new("ffmpeg")
                    .args([
                        "-hide_banner",
                        "-loglevel",
                        "error",
                        "-f",
                        "v4l2",
                        "-i",
                        &dev_path_bg,
                        "-vf",
                        &format!("scale={scale_w}:-1"),
                        "-r",
                        fps,
                        "-f",
                        "image2pipe",
                        "-vcodec",
                        "mjpeg",
                        "-q:v",
                        "5",
                        "-",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = err_tx.send(format!("Failed to launch ffmpeg: {e}"));
                        return;
                    }
                };

                let Some(mut stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = err_tx.send("Failed to capture ffmpeg stdout pipe.".into());
                    return;
                };

                let mut pending: Vec<u8> = Vec::with_capacity(256 * 1024);
                let mut chunk = [0u8; 32 * 1024];

                while !stop_bg.load(Ordering::Relaxed) {
                    match stdout.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            pending.extend_from_slice(&chunk[..n]);
                            for frame in extract_complete_jpegs(&mut pending) {
                                // Drop stale frame if UI is busy so display stays low-latency
                                let _ = frame_tx.try_send(frame);
                            }
                        }
                        Err(e) => {
                            let _ = err_tx.send(format!("Video stream read error: {e}"));
                            break;
                        }
                    }
                }

                let _ = child.kill();
                let out = child.wait_with_output();
                if !stop_bg.load(Ordering::Relaxed) {
                    if let Ok(o) = out {
                        let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
                        if !stderr.is_empty() {
                            let _ = err_tx.send(format!("ffmpeg stopped: {stderr}"));
                        }
                    }
                }
            });

            let picture = picture.clone();
            let placeholder_lbl = placeholder_lbl.clone();
            let stream_status_lbl = stream_status_lbl.clone();
            let latest_jpeg = latest_jpeg.clone();
            let snap_btn = snap_btn.clone();
            let start_btn = start_btn.clone();
            let stop_btn = stop_btn.clone();
            let preview_active = preview_active.clone();
            let stream_gen = stream_gen.clone();
            let dev_label = format!("{} ({})", dev.dev_path, dev.name);
            let frame_count = Rc::new(Cell::new(0u64));

            glib::timeout_add_local(std::time::Duration::from_millis(55), move || {
                if !preview_active.get() || stream_gen.get() != my_gen {
                    return glib::ControlFlow::Break;
                }

                if let Ok(err_msg) = err_rx.try_recv() {
                    preview_active.set(false);
                    start_btn.set_sensitive(true);
                    stop_btn.set_sensitive(false);
                    picture.set_visible(false);
                    placeholder_lbl.set_visible(true);
                    stream_status_lbl.set_text(&format!("[FAIL] {err_msg}"));
                    return glib::ControlFlow::Break;
                }

                let mut newest_frame: Option<Vec<u8>> = None;
                loop {
                    match frame_rx.try_recv() {
                        Ok(f) => newest_frame = Some(f),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            preview_active.set(false);
                            start_btn.set_sensitive(true);
                            stop_btn.set_sensitive(false);
                            picture.set_visible(false);
                            placeholder_lbl.set_visible(true);
                            stream_status_lbl
                                .set_text("Video stream ended (device disconnected or closed).");
                            return glib::ControlFlow::Break;
                        }
                    }
                }

                if let Some(jpeg) = newest_frame {
                    let gbytes = glib::Bytes::from(&jpeg);
                    if let Ok(tex) = gdk::Texture::from_bytes(&gbytes) {
                        picture.set_paintable(Some(&tex));
                        let count = frame_count.get() + 1;
                        frame_count.set(count);
                        let kb = jpeg.len() / 1024;
                        stream_status_lbl.set_text(&format!(
                            "[LIVE] {dev_label} · {}x{} · Frame #{count} ({kb} KiB)",
                            tex.width(),
                            tex.height()
                        ));
                        *latest_jpeg.borrow_mut() = Some(jpeg);
                        snap_btn.set_sensitive(true);
                    }
                }
                glib::ControlFlow::Continue
            });
        });
    }

    {
        let stop_preview = stop_preview.clone();
        stop_btn.connect_clicked(move |_| stop_preview());
    }

    // Low-Latency Fullscreen Window via mpv
    {
        let detected_devices = detected_devices.clone();
        let device_dd = device_dd.clone();
        let stop_preview = stop_preview.clone();
        let stream_status_lbl = stream_status_lbl.clone();
        let logger = ctx.logger.clone();
        mpv_btn.connect_clicked(move |_| {
            let devs = detected_devices.borrow();
            let Some(dev) = devs.get(device_dd.selected() as usize).cloned() else {
                stream_status_lbl.set_text("[FAIL] No V4L2 video device selected.");
                return;
            };
            drop(devs);

            // Release /dev/videoX from embedded ffmpeg before opening mpv
            stop_preview();

            let url = format!("av://v4l2:{}", dev.dev_path);
            match Command::new("mpv")
                .args([
                    &url,
                    "--profile=low-latency",
                    "--untimed",
                    "--title=DFU Studio — Mac HDMI Display",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(_) => {
                    let msg = format!(
                        "[PASS] Opened low-latency mpv viewer for {} ({})",
                        dev.dev_path, dev.name
                    );
                    stream_status_lbl.set_text(&msg);
                    logger.info("hdmi_display", &msg);
                }
                Err(e) => {
                    let msg = format!("[FAIL] Could not launch mpv: {e}");
                    stream_status_lbl.set_text(&msg);
                    logger.error("hdmi_display", &msg);
                }
            }
        });
    }

    // Save Snapshot (.jpg) into configured report directory
    {
        let ctx = ctx.clone();
        let latest_jpeg = latest_jpeg.clone();
        let stream_status_lbl = stream_status_lbl.clone();
        snap_btn.connect_clicked(move |_| {
            let Some(bytes) = latest_jpeg.borrow().clone() else {
                stream_status_lbl.set_text("[WARNING] No video frame captured yet.");
                return;
            };
            let dir = ctx.config.borrow().report_dir.clone();
            if let Err(e) = fs::create_dir_all(&dir) {
                stream_status_lbl
                    .set_text(&format!("[FAIL] Could not create {}: {e}", dir.display()));
                return;
            }
            let out_path = dir.join(format!(
                "mac-hdmi-snapshot-{}.jpg",
                Utc::now().format("%Y%m%d-%H%M%S")
            ));
            match fs::write(&out_path, &bytes) {
                Ok(()) => {
                    let msg = format!("[PASS] Saved HDMI display snapshot: {}", out_path.display());
                    stream_status_lbl.set_text(&msg);
                    ctx.logger.info("hdmi_display", &msg);
                }
                Err(e) => {
                    let msg = format!("[FAIL] Failed to save snapshot: {e}");
                    stream_status_lbl.set_text(&msg);
                    ctx.logger.error("hdmi_display", &msg);
                }
            }
        });
    }

    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&container));
    (scroll, stop_preview)
}
