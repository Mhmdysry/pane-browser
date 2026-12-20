use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::download_engine::DownloadSettings;
use crate::core::local_ai::LocalAiSettings;
use crate::core::mcp_bridge::McpSettings;
use crate::core::sync::SyncSettings;
use crate::core::theme_model::ThemeSettings;
use crate::core::translate::TranslationSettings;

const SETTINGS_VERSION: u32 = 2;
const DEFAULT_CUSTOM_TEMPLATE: &str = "https://example.com/search?q=%s";
pub const CURRENT_ONBOARDING_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Kagi,
    Brave,
    Ecosia,
    Custom(String),
}

impl SearchEngine {
    pub fn template_url(&self) -> String {
        match self {
            Self::Google => "https://www.google.com/search?q=%s".to_string(),
            Self::DuckDuckGo => "https://duckduckgo.com/?q=%s".to_string(),
            Self::Kagi => "https://kagi.com/search?q=%s".to_string(),
            Self::Brave => "https://search.brave.com/search?q=%s".to_string(),
            Self::Ecosia => "https://www.ecosia.org/search?q=%s".to_string(),
            Self::Custom(template) => template.clone(),
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Kagi => "Kagi",
            Self::Brave => "Brave",
            Self::Ecosia => "Ecosia",
            Self::Custom(_) => "Custom",
        }
    }

    pub fn all_presets() -> [Self; 5] {
        [
            Self::Google,
            Self::DuckDuckGo,
            Self::Kagi,
            Self::Brave,
            Self::Ecosia,
        ]
    }

    pub fn summary(&self) -> &'static str {
        match self {
            Self::Google => "Unmatched search accuracy and instant answers for almost anything, though it heavily tracks your activity and shows more ads.",
            Self::DuckDuckGo => "Strong built-in privacy with no search history tracking, though complex or niche queries can sometimes feel less sharp than Google.",
            Self::Kagi => "Fast, ad-free, and deeply customizable results with strict privacy, though it requires a paid subscription after the free trial.",
            Self::Brave => "Privacy-first results built on its own independent index with fast summaries, though it has a smaller ecosystem and fewer local features than Google.",
            Self::Ecosia => "Funds tree-planting projects around the world with its ad revenue, though its results rely on Bing and Google and offer lighter privacy controls.",
            Self::Custom(_) => "Uses your own search URL template with full control over your provider, though you are responsible for keeping the query URL working.",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSide {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabLayout {
    #[default]
    Balanced,
    Minimal,
    Focused,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTile {
    pub id: Uuid,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NewTabSettings {
    pub layout: NewTabLayout,
    pub show_top_sites: bool,
    pub show_hints: bool,
    pub wallpaper_path: Option<String>,
    pub wallpaper_dim: f64,
    pub custom_tiles: Vec<CustomTile>,
}

impl Default for NewTabSettings {
    fn default() -> Self {
        Self {
            layout: NewTabLayout::Balanced,
            show_top_sites: true,
            show_hints: true,
            wallpaper_path: None,
            wallpaper_dim: 0.35,
            custom_tiles: Vec::new(),
        }
    }
}

impl NewTabSettings {
    pub fn set_wallpaper_dim(&mut self, value: f64) {
        self.wallpaper_dim = if value.is_finite() {
            value.clamp(0.0, 0.85)
        } else {
            0.35
        };
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolbarItem {
    SidebarToggle,
    Back,
    Forward,
    Reload,
    Shield,
    Downloads,
    Inspector,
    Split,
    Settings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ToolbarSettings {
    pub visible_items: Vec<ToolbarItem>,
    pub compact_header: bool,
}

impl Default for ToolbarSettings {
    fn default() -> Self {
        Self {
            visible_items: vec![
                ToolbarItem::SidebarToggle,
                ToolbarItem::Back,
                ToolbarItem::Forward,
                ToolbarItem::Reload,
                ToolbarItem::Shield,
                ToolbarItem::Downloads,
                ToolbarItem::Inspector,
                ToolbarItem::Split,
            ],
            compact_header: false,
        }
    }
}

impl ToolbarSettings {
    pub fn is_visible(&self, item: ToolbarItem) -> bool {
        item == ToolbarItem::Settings || self.visible_items.contains(&item)
    }

    pub fn set_visible(&mut self, item: ToolbarItem, visible: bool) {
        if item == ToolbarItem::Settings {
            return;
        }
        if visible {
            if !self.visible_items.contains(&item) {
                self.visible_items.push(item);
            }
        } else {
            self.visible_items.retain(|candidate| *candidate != item);
        }
    }

    pub fn move_item(&mut self, item: ToolbarItem, delta: isize) {
        let Some(index) = self
            .visible_items
            .iter()
            .position(|candidate| *candidate == item)
        else {
            return;
        };
        let target = (index as isize)
            .saturating_add(delta)
            .clamp(0, self.visible_items.len() as isize - 1) as usize;
        if target != index {
            let item = self.visible_items.remove(index);
            self.visible_items.insert(target, item);
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PrivacySettings {
    pub block_third_party_cookies: bool,
    pub strip_tracking_params: bool,
    pub global_privacy_control: bool,
    pub do_not_track: bool,
    pub https_only: bool,
    pub webrtc_protection: bool,
    pub clear_on_exit: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            block_third_party_cookies: true,
            strip_tracking_params: true,
            global_privacy_control: true,
            do_not_track: true,
            https_only: true,
            webrtc_protection: true,
            clear_on_exit: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct DuskSettings {
    pub enabled: bool,
    pub follow_theme: bool,
    pub excluded_hosts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct BrowsingTools {
    pub horizontal_tabs: bool,
    /// Zero disables automatic sleeping. Explicit sleep is always available.
    pub sleep_minutes: u32,
    pub keep_awake: Vec<String>,
    pub side_panels: HashMap<String, String>,
    pub shortcuts: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    #[serde(default = "legacy_tools")]
    pub tools: BrowsingTools,
    pub version: u32,
    pub search_engine: SearchEngine,
    pub custom_search_template: String,
    pub zoom_levels: HashMap<String, f64>,
    #[serde(default)]
    pub onboarding_completed_version: u32,
    #[serde(default)]
    pub theme: ThemeSettings,
    #[serde(default)]
    pub sidebar_side: SidebarSide,
    #[serde(default)]
    pub new_tab: NewTabSettings,
    #[serde(default)]
    pub toolbar: ToolbarSettings,
    #[serde(default)]
    pub privacy: PrivacySettings,
    #[serde(default)]
    pub dusk: DuskSettings,
    #[serde(default)]
    pub translation: TranslationSettings,
    #[serde(default)]
    pub downloads: DownloadSettings,
    #[serde(default)]
    pub sync: SyncSettings,
    #[serde(default)]
    pub mcp: McpSettings,
    #[serde(default)]
    pub ai: LocalAiSettings,
}

// Profiles created before tab placement was configurable used the sidebar.
fn legacy_tools() -> BrowsingTools {
    BrowsingTools {
        sleep_minutes: 30,
        ..BrowsingTools::default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            tools: BrowsingTools {
                horizontal_tabs: true,
                ..legacy_tools()
            },
            search_engine: SearchEngine::Google,
            custom_search_template: DEFAULT_CUSTOM_TEMPLATE.to_string(),
            zoom_levels: HashMap::new(),
            onboarding_completed_version: 0,
            theme: ThemeSettings::default(),
            sidebar_side: SidebarSide::Left,
            new_tab: NewTabSettings::default(),
            toolbar: ToolbarSettings::default(),
            privacy: PrivacySettings::default(),
            dusk: DuskSettings::default(),
            translation: TranslationSettings::default(),
            downloads: DownloadSettings::default(),
            sync: SyncSettings::default(),
            mcp: McpSettings::default(),
            ai: LocalAiSettings::default(),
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

    pub fn export_settings_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn import_settings_json(json: &str) -> Result<Settings, serde_json::Error> {
        let mut settings: Settings = serde_json::from_str(json)?;
        settings.version = SETTINGS_VERSION;
        settings.zoom_levels = settings
            .zoom_levels
            .into_iter()
            .map(|(host, level)| {
                let normalized = if level.is_finite() {
                    level.clamp(0.5, 3.0)
                } else {
                    1.0
                };
                (host, normalized)
            })
            .collect();
        settings
            .new_tab
            .set_wallpaper_dim(settings.new_tab.wallpaper_dim);
        Ok(settings)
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
    let Ok(json) = String::from_utf8(bytes) else {
        return Settings::default();
    };
    Settings::import_settings_json(&json).unwrap_or_default()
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

    #[test]
    fn legacy_settings_json_migrates_with_defaults() {
        let legacy = r#"{"version":1,"search_engine":"google","custom_search_template":"https://example.com/?q=%s","zoom_levels":{"example.com":1.25}}"#;
        let settings = Settings::import_settings_json(legacy).expect("legacy settings deserialize");
        assert_eq!(settings.version, 2);
        assert_eq!(settings.zoom_for_host("example.com"), 1.25);
        assert_eq!(settings.sidebar_side, SidebarSide::Left);
        assert_eq!(settings.new_tab.layout, NewTabLayout::Balanced);
        assert_eq!(settings.theme.accent_id, "blue");
    }

    #[test]
    fn top_tabs_are_the_fresh_install_default_only() {
        assert!(Settings::default().tools.horizontal_tabs);
        let old = Settings::import_settings_json("{}").unwrap();
        assert!(!old.tools.horizontal_tabs);
        assert_eq!(old.tools.sleep_minutes, 30);
        for horizontal in [false, true] {
            let mut settings = Settings::default();
            settings.tools.horizontal_tabs = horizontal;
            let saved = settings.export_settings_json().unwrap();
            assert_eq!(
                Settings::import_settings_json(&saved)
                    .unwrap()
                    .tools
                    .horizontal_tabs,
                horizontal
            );
        }
    }

    #[test]
    fn settings_toolbar_item_is_always_visible_and_order_can_change() {
        let mut toolbar = ToolbarSettings::default();
        assert!(toolbar.is_visible(ToolbarItem::Settings));
        toolbar.set_visible(ToolbarItem::Settings, false);
        assert!(toolbar.is_visible(ToolbarItem::Settings));
        toolbar.move_item(ToolbarItem::Reload, -2);
        assert_eq!(toolbar.visible_items[1], ToolbarItem::Reload);
    }

    #[test]
    fn wallpaper_dim_is_clamped() {
        let mut settings = NewTabSettings::default();
        settings.set_wallpaper_dim(2.0);
        assert_eq!(settings.wallpaper_dim, 0.85);
        settings.set_wallpaper_dim(-1.0);
        assert_eq!(settings.wallpaper_dim, 0.0);
        settings.set_wallpaper_dim(f64::NAN);
        assert_eq!(settings.wallpaper_dim, 0.35);
    }

    #[test]
    fn settings_export_import_round_trip() {
        let original = Settings {
            search_engine: SearchEngine::Ecosia,
            onboarding_completed_version: CURRENT_ONBOARDING_VERSION,
            new_tab: NewTabSettings {
                wallpaper_dim: 0.6,
                ..NewTabSettings::default()
            },
            ..Settings::default()
        };
        let restored =
            Settings::import_settings_json(&original.export_settings_json().unwrap()).unwrap();
        assert_eq!(restored, original);
    }

    #[test]
    fn search_engine_summaries_are_populated() {
        for engine in SearchEngine::all_presets() {
            assert!(!engine.summary().trim().is_empty());
        }
        assert!(
            !SearchEngine::Custom("https://example.com/?q=%s".to_string())
                .summary()
                .trim()
                .is_empty()
        );
    }
}
