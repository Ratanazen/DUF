//! Typed device and USB data models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TargetModel {
    #[default]
    MacMiniM1,
    AppleSiliconMacBook,
    IntelMacBook,
}

impl TargetModel {
    pub const ALL: [TargetModel; 3] = [
        TargetModel::MacMiniM1,
        TargetModel::AppleSiliconMacBook,
        TargetModel::IntelMacBook,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            TargetModel::MacMiniM1 => "Mac mini M1 (2020) — Macmini9,1",
            TargetModel::AppleSiliconMacBook => "Apple Silicon MacBook (M1/M2/M3/M4)",
            TargetModel::IntelMacBook => "Intel MacBook (T2 / Legacy Diagnostics)",
        }
    }

    pub fn ipsw_identifier(&self) -> Option<&'static str> {
        match self {
            TargetModel::MacMiniM1 => Some("Macmini9,1"),
            TargetModel::AppleSiliconMacBook => Some("MacBookPro18,3"),
            TargetModel::IntelMacBook => None,
        }
    }

    pub fn dfu_port_hint(&self) -> &'static str {
        match self {
            TargetModel::MacMiniM1 => {
                "Leftmost Thunderbolt/USB-C port (closest to the Ethernet port on the rear)."
            }
            TargetModel::AppleSiliconMacBook => {
                "Left-side USB-C port closest to the display hinge / MagSafe 3 port."
            }
            TargetModel::IntelMacBook => {
                "Left-side front-most Thunderbolt 3 port (closest to the trackpad/front edge)."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsbConnectionState {
    CandidateDfu,
    AppleOther,
    Standard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDeviceInfo {
    pub bus: String,
    pub device: String,
    pub vendor_id: String,
    pub product_id: String,
    pub description: String,
    pub state: UsbConnectionState,
    pub detected_at: DateTime<Utc>,
    pub diagnostic_hint: String,
}

impl UsbDeviceInfo {
    pub fn vid_pid(&self) -> String {
        format!("{}:{}", self.vendor_id, self.product_id)
    }
}
