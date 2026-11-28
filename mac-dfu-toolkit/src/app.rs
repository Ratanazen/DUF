//! Libadwaita application lifecycle bootstrap.

use crate::config::AppConfig;
use crate::services::logger::ActivityLogger;
use crate::services::tasks::TaskManager;
use crate::ui::window::build_main_window;
use crate::ui::UiContext;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

pub const APP_ID: &str = "org.archlinux.MacDfuToolkit";

pub fn run_application() -> gtk4::glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        let cfg = AppConfig::load_default();
        let logger = ActivityLogger::new(
            ActivityLogger::default_log_path(),
            cfg.log_retention_max_bytes,
        );
        logger.info(
            "app",
            "Starting Mac DFU Toolkit (read-only diagnostic mode).",
        );

        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Failed to initialize Tokio runtime"),
        );

        let placeholder_ctx = UiContext {
            config: Rc::new(RefCell::new(cfg.clone())),
            logger: logger.clone(),
            tasks: TaskManager::new(),
            runtime: runtime.clone(),
            snapshot: Rc::new(RefCell::new(
                crate::models::diagnostic::DiagnosticSnapshot {
                    app_version: env!("CARGO_PKG_VERSION").to_string(),
                    selected_target: cfg.target_model,
                    host: crate::services::system_info::collect_host_diagnostics(&cfg.download_dir),
                    usb_devices: Vec::new(),
                    usb_state: crate::models::diagnostic::CheckState::NotTested,
                    dfu_state: crate::models::diagnostic::CheckState::NotTested,
                    ipsw_catalog_state: crate::models::diagnostic::CheckState::NotTested,
                    ipsw_catalog_summary: "Not fetched yet.".into(),
                    warnings: Vec::new(),
                    next_steps: Vec::new(),
                    generated_at: chrono::Utc::now(),
                },
            )),
        };

        let fresh = placeholder_ctx.build_fresh_snapshot();
        *placeholder_ctx.snapshot.borrow_mut() = fresh;

        let window = build_main_window(app, placeholder_ctx);
        window.present();
    });

    app.run()
}
