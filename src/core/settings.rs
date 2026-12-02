use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const SETTINGS_VERSION: u32 = 1;
const DEFAULT_CUSTOM_TEMPLATE: &str = "https://example.com/search?q=%s";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Kagi,
    Brave,
    Custom(String),
}

impl SearchEngine {
    pub fn template_url(&self) -> String {
        match self {
            Self::Google => "https://www.google.com/search?q=%s".to_string(),
            Self::DuckDuckGo => "https://duckduckgo.com/?q=%s".to_string(),
            Self::Kagi => "https://kagi.com/search?q=%s".to_string(),
            Self::Brave => "https://search.brave.com/search?q=%s".to_string(),
            Self::Custom(template) => template.clone(),
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Kagi => "Kagi",
            Self::Brave => "Brave",
            Self::Custom(_) => "Custom",
        }
    }

    pub fn all_presets() -> [Self; 4] {
        [Self::Google, Self::DuckDuckGo, Self::Kagi, Self::Brave]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub version: u32,
    pub search_engine: SearchEngine,
    pub custom_search_template: String,
    pub zoom_levels: HashMap<String, f64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            search_engine: SearchEngine::Google,
            custom_search_template: DEFAULT_CUSTOM_TEMPLATE.to_string(),
            zoom_levels: HashMap::new(),
        }
    }
}

impl Settings {
    pub fn zoom_for_host(&self, host: &str) -> f64 {
        self.zoom_levels
            .get(host)
            .copied()
            .filter(|level| level.is_finite())
            .unwrap_or(1.0)
            .clamp(0.5, 3.0)
    }

    pub fn set_zoom_for_host(&mut self, host: &str, level: f64) {
        let level = if level.is_finite() {
            level.clamp(0.5, 3.0)
        } else {
            1.0
        };
        if (level - 1.0).abs() < f64::EPSILON {
            self.zoom_levels.remove(host);
        } else {
            self.zoom_levels.insert(host.to_string(), level);
        }
    }
}

pub fn settings_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pane")
        .join("settings.json")
}

pub fn load_settings(path: &Path) -> Settings {
    let Ok(bytes) = fs::read(path) else {
        return Settings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_vec_pretty(settings)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, payload)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_google() {
        assert_eq!(Settings::default().search_engine, SearchEngine::Google);
    }

    #[test]
    fn settings_round_trip_atomically() {
        let dir = std::env::temp_dir().join(format!("pane-settings-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        let mut settings = Settings {
            search_engine: SearchEngine::Kagi,
            ..Settings::default()
        };
        settings.set_zoom_for_host("example.com", 1.2);

        save_settings(&path, &settings).expect("settings should save");
        assert_eq!(load_settings(&path), settings);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn zoom_is_clamped_and_reset_removes_host_entry() {
        let mut settings = Settings::default();
        settings.set_zoom_for_host("example.com", 8.0);
        assert_eq!(settings.zoom_for_host("example.com"), 3.0);

        settings.set_zoom_for_host("example.com", 1.0);
        assert_eq!(settings.zoom_for_host("example.com"), 1.0);
        assert!(!settings.zoom_levels.contains_key("example.com"));
    }
}
