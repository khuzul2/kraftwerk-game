//! Persistent user audio, video, and gameplay accessibility preferences (`settings.ron`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::zone::Difficulty;

/// Atmospheric Berlin sodium-rain vector particle density.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RainDensity {
    Low,
    #[default]
    Medium,
    High,
}

/// Persistent user configuration serialized to `settings.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct GameSettings {
    pub master_vol: f32,
    pub synth_vol: f32,
    pub music_vol: f32,
    pub sfx_vol: f32,
    pub low_latency_audio: bool,
    pub rhythm_offset_ms: f32,
    pub free_pitch_override: bool,
    pub fullscreen: bool,
    pub vsync: bool,
    pub bloom_intensity: f32,
    pub screen_shake: f32,
    pub rain_density: RainDensity,
    pub show_perf_hud: bool,
    pub difficulty: Difficulty,
    pub rhythm_assist: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            master_vol: 0.85,
            synth_vol: 0.90,
            music_vol: 0.80,
            sfx_vol: 0.85,
            low_latency_audio: true,
            rhythm_offset_ms: 0.0,
            free_pitch_override: false,
            fullscreen: false,
            vsync: true,
            bloom_intensity: 1.0,
            screen_shake: 1.0,
            rain_density: RainDensity::Medium,
            show_perf_hud: false,
            difficulty: Difficulty::Standard,
            rhythm_assist: false,
        }
    }
}

impl GameSettings {
    /// Returns `%APPDATA%\KRAFTWERK\settings.ron` on Windows or `$HOME/.config/kraftwerk/settings.ron` elsewhere.
    pub fn config_path() -> PathBuf {
        if cfg!(target_os = "windows") {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("KRAFTWERK").join("settings.ron");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("kraftwerk")
                .join("settings.ron");
        }
        PathBuf::from(".config").join("kraftwerk").join("settings.ron")
    }

    /// Loads `GameSettings` from an explicit path, falling back to `Default` if missing or invalid.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        ron::from_str::<Self>(&text).unwrap_or_default()
    }

    /// Saves `GameSettings` to an explicit path, creating parent directories if needed.
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create settings directory: {e}"))?;
            }
        }
        let ron_str = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialize settings RON: {e}"))?;
        std::fs::write(path, ron_str).map_err(|e| format!("Failed to write settings file: {e}"))
    }

    /// Loads `GameSettings` from `Self::config_path()`, or returns `Default`.
    pub fn load_or_default() -> Self {
        Self::load_from_path(&Self::config_path())
    }

    /// Saves `GameSettings` to `Self::config_path()`.
    pub fn save(&self) -> Result<(), String> {
        self.save_to_path(&Self::config_path())
    }
}
