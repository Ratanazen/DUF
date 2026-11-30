pub mod configurator;
pub mod dashboard;
pub mod dfu;
pub mod diagnostics;
pub mod hdmi_display;
pub mod ipsw_manager;
pub mod logs;
pub mod reports;
pub mod restore_guide;
pub mod settings;
pub mod sidebar;
pub mod styles;
pub mod tasks;
pub mod usb_builder;
pub mod validation;
pub mod window;

use crate::config::AppConfig;
use crate::models::device::{TargetModel, UsbConnectionState};
use crate::models::diagnostic::{CheckState, DiagnosticSnapshot};
use crate::services::logger::ActivityLogger;
use crate::services::system_info::collect_host_diagnostics;
use crate::services::tasks::TaskManager;
use crate::services::usb::enumerate_usb_devices;
use chrono::Utc;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone)]
pub struct UiContext {
    pub config: Rc<RefCell<AppConfig>>,
    pub logger: ActivityLogger,
    pub tasks: TaskManager,
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub snapshot: Rc<RefCell<DiagnosticSnapshot>>,
}

impl UiContext {
    pub fn build_fresh_snapshot(&self) -> DiagnosticSnapshot {
        let cfg = self.config.borrow().clone();
        let host = collect_host_diagnostics(&cfg.download_dir);
        let (usb_devices, usb_state, dfu_state) =
            match enumerate_usb_devices(&cfg.candidate_dfu_usb_ids) {
                Ok(devs) => {
                    let has_dfu = devs
                        .iter()
                        .any(|d| d.state == UsbConnectionState::CandidateDfu);
                    let dfu_st = if has_dfu {
                        CheckState::Warning
                    } else {
                        CheckState::NotTested
                    };
                    (devs, CheckState::Pass, dfu_st)
                }
                Err(e) => {
                    self.logger.error("usb", &e.to_string());
                    (Vec::new(), CheckState::Fail, CheckState::Blocked)
                }
            };

        let warnings = vec![
            "Matching a USB ID (05ac:1227 or 05ac:1281) does NOT prove exact Mac model or Linux restore support.".into(),
            "Apple's officially supported Apple Silicon DFU Revive/Restore requires a second Mac running macOS 14+ with Finder.".into(),
            "DFU Revive/Restore does NOT remove server-side Find My Activation Lock.".into(),
        ];

        let next_steps = match cfg.target_model {
            TargetModel::MacMiniM1 => vec![
                "Verify USB connection using a data-capable USB-C cable into the leftmost Thunderbolt port on Mac mini M1.".into(),
                "Open IPSW Manager to inspect Macmini9,1 firmware metadata or validate a local IPSW.".into(),
                "Follow the Restore Guide using Finder on a second Mac (choose Revive Mac before Restore Mac).".into(),
            ],
            TargetModel::AppleSiliconMacBook => vec![
                "Connect a data-capable USB-C cable to the left-side port closest to MagSafe 3 / display hinge.".into(),
                "Use Finder on a second Mac (macOS 14+) to Revive before considering Restore.".into(),
            ],
            TargetModel::IntelMacBook => vec![
                "Intel MacBooks are ideal host Macs for running Finder / Apple Configurator 2 or createinstallmedia.".into(),
            ],
        };

        DiagnosticSnapshot {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            selected_target: cfg.target_model,
            host,
            usb_devices,
            usb_state,
            dfu_state,
            ipsw_catalog_state: CheckState::NotTested,
            ipsw_catalog_summary:
                "Open IPSW Manager and click Refresh Catalog to query api.ipsw.me.".into(),
            warnings,
            next_steps,
            generated_at: Utc::now(),
        }
    }
}
