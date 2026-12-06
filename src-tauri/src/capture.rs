//! Screen capture → JPEG with quality presets.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QualityLevel {
    Low,
    Medium,
    High,
}

impl QualityLevel {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Low,
            2 => Self::High,
            _ => Self::Medium,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }

    pub fn max_width(self) -> u32 {
        match self {
            Self::Low => 960,
            Self::Medium => 1600,
            Self::High => 1920,
        }
    }

    pub fn jpeg_quality(self) -> u8 {
        match self {
            Self::Low => 50,
            Self::Medium => 75,
            Self::High => 90,
        }
    }

    pub fn interval_ms(self) -> u64 {
        match self {
            // Faster updates for control feel; bandwidth protected by JPEG quality.
            Self::Low => 120,
            Self::Medium => 70,
            Self::High => 40,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Düşük",
            Self::Medium => "Orta",
            Self::High => "Yüksek",
        }
    }
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub native_width: u32,
    pub native_height: u32,
    pub jpeg: Vec<u8>,
    /// Resolved monitor index actually captured (0xFF request → primary).
    pub monitor: u8,
    /// Persistent device id of the captured monitor (followed across frames).
    pub monitor_id: String,
    /// Captured monitor's origin in virtual-screen coordinates, so the viewer
    /// and input injection can map between frame pixels and OS coordinates.
    pub origin_x: i32,
    pub origin_y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: u8,
    /// Persistent OS device name (e.g. `\\.\DISPLAY2`). Stable across
    /// re-enumerations while the layout is unchanged; the viewer matches by
    /// this id so an index never silently points at another physical screen.
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[cfg(not(target_os = "android"))]
#[path = "capture_desktop.rs"]
mod desktop;

#[cfg(not(target_os = "android"))]
pub use desktop::{capture_jpeg_monitor, list_monitors, monitor_origin};
