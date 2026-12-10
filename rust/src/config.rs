use crate::sysinfo;
use serde::{Deserialize, Serialize};

pub const INTERVALS: [u64; 4] = [1000, 1500, 2000, 3000];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub opacity: f32,
    pub hover_opacity: f32,
    pub interval: u64,
    pub show_hud: bool,
    pub passthrough: bool,
    pub always_on_top: bool,
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            opacity: 0.94,
            hover_opacity: 0.16,
            interval: 1500,
            show_hud: true,
            passthrough: false,
            always_on_top: true,
            autostart: false,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = std::fs::read_to_string(sysinfo::config_path())
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn save(&self) {
        let path = sysinfo::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    pub fn sanitize(&mut self) {
        if !INTERVALS.contains(&self.interval) {
            self.interval = 1500;
        }
        self.opacity = self.opacity.clamp(0.5, 1.0);
        self.hover_opacity = self.hover_opacity.clamp(0.04, 0.6);
    }
}
