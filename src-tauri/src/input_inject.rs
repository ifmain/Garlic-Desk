use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum InputEvent {
    #[serde(rename = "move")]
    Move { x: i32, y: i32 },
    #[serde(rename = "down")]
    Down { btn: String },
    #[serde(rename = "up")]
    Up { btn: String },
    #[serde(rename = "wheel")]
    Wheel { dy: i32 },
    #[serde(rename = "key")]
    Key {
        key: String,
        down: bool,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
        #[serde(default)]
        meta: bool,
    },
    #[serde(rename = "text")]
    Text { s: String },
}

#[cfg(not(target_os = "android"))]
#[path = "input_desktop.rs"]
mod desktop;

#[cfg(not(target_os = "android"))]
pub use desktop::inject;
