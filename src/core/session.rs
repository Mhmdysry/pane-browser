use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::ids::PERSONAL_SPACE_ID;
use crate::core::recently_closed::ClosedTabRecord;
use crate::core::splits::TabSplit;
use crate::core::tab_model::TabEntry;

pub const SESSION_VERSION: u32 = 2;
pub const SIDEBAR_MIN_WIDTH: i32 = 180;
pub const SIDEBAR_MAX_WIDTH: i32 = 380;
pub const SIDEBAR_DEFAULT_WIDTH: i32 = 240;

pub fn clamp_sidebar_width(width: i32) -> i32 {
    width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedTab {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    #[serde(default = "default_personal_space_id")]
    pub space_id: Uuid,
    #[serde(default)]
    pub pin_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionData {
    pub version: u32,
    pub active_tab_id: Option<Uuid>,
    #[serde(default = "default_personal_space_id")]
    pub active_space_id: Uuid,
    #[serde(default)]
    pub active_tab_by_space: HashMap<Uuid, Uuid>,
    pub tabs: Vec<SavedTab>,
    #[serde(default)]
    pub splits: Vec<TabSplit>,
    #[serde(default = "default_true")]
    pub shield_enabled: bool,
    #[serde(default)]
    pub shield_paused_hosts: Vec<String>,
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default)]
    pub recently_closed: Vec<ClosedTabRecord>,
}

pub struct SessionSnapshot<'a> {
    pub tabs: &'a [TabEntry],
    pub active_tab_id: Option<Uuid>,
    pub active_space_id: Uuid,
    pub active_tab_by_space: &'a HashMap<Uuid, Uuid>,
    pub splits: &'a [TabSplit],
    pub shield_enabled: bool,
    pub shield_paused_hosts: &'a [String],
    pub sidebar_visible: bool,
    pub sidebar_width: i32,
    pub recently_closed: &'a [ClosedTabRecord],
}

fn default_personal_space_id() -> Uuid {
    PERSONAL_SPACE_ID
}

fn default_true() -> bool {
    true
}

fn default_sidebar_width() -> i32 {
    SIDEBAR_DEFAULT_WIDTH
}

impl Default for SessionData {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            active_tab_id: None,
            active_space_id: PERSONAL_SPACE_ID,
            active_tab_by_space: HashMap::new(),
            tabs: Vec::new(),
            splits: Vec::new(),
            shield_enabled: true,
            shield_paused_hosts: Vec::new(),
            sidebar_visible: true,
            sidebar_width: SIDEBAR_DEFAULT_WIDTH,
            recently_closed: Vec::new(),
        }
    }
}

impl SessionData {
    /// Converts persisted tab records into lazy (`is_built = false`) `TabEntry` items.
    pub fn to_lazy_tabs(&self) -> Vec<TabEntry> {
        self.tabs
            .iter()
            .map(|saved| TabEntry {
                id: saved.id,
                url: saved.url.clone(),
                title: saved.title.clone(),
                is_built: false,
                is_loading: false,
                is_playing_audio: false,
                is_muted: false,
                space_id: saved.space_id,
                pin_id: saved.pin_id,
            })
            .collect()
    }

    pub fn from_runtime_snapshot(snapshot: SessionSnapshot<'_>) -> Self {
        let mut shield_paused_hosts = snapshot.shield_paused_hosts.to_vec();
        shield_paused_hosts.sort();
        shield_paused_hosts.dedup();
        let saved_tabs = snapshot
            .tabs
            .iter()
            .map(|t| SavedTab {
                id: t.id,
                url: t.url.clone(),
                title: t.title.clone(),
                space_id: t.space_id,
                pin_id: t.pin_id,
            })
            .collect();
        Self {
            version: SESSION_VERSION,
            active_tab_id: snapshot.active_tab_id,
            active_space_id: snapshot.active_space_id,
            active_tab_by_space: snapshot.active_tab_by_space.clone(),
            tabs: saved_tabs,
            splits: snapshot.splits.to_vec(),
            shield_enabled: snapshot.shield_enabled,
            shield_paused_hosts,
            sidebar_visible: snapshot.sidebar_visible,
            sidebar_width: clamp_sidebar_width(snapshot.sidebar_width),
            recently_closed: snapshot.recently_closed.to_vec(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pane")
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pane")
}

pub fn session_path() -> PathBuf {
    data_dir().join("session.json")
}

/// Loads session from `path`, falling back cleanly to `SessionData::default()` if absent or corrupt.
pub fn load_session(path: &Path) -> SessionData {
    let Ok(bytes) = fs::read(path) else {
        return SessionData::default();
    };
    let mut session: SessionData = serde_json::from_slice(&bytes).unwrap_or_default();
    session.sidebar_width = clamp_sidebar_width(session.sidebar_width);
    session
}

/// Atomically writes `session` via a sibling temp file + rename so crashes never truncate state.
pub fn save_session(path: &Path, session: &SessionData) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_vec_pretty(session)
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
    fn atomic_save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("pane-session-test-{}", Uuid::new_v4()));
        let path = dir.join("session.json");

        let tab = TabEntry::new_with_url(
            "https://www.youtube.com/".into(),
            Some("YouTube".into()),
            true,
        );
        let tab_id = tab.id;
        let active_tab_by_space = HashMap::from([(PERSONAL_SPACE_ID, tab_id)]);
        let paused_hosts = vec!["docs.google.com".into(), "docs.google.com".into()];
        let saved = SessionData::from_runtime_snapshot(SessionSnapshot {
            tabs: &[tab],
            active_tab_id: Some(tab_id),
            active_space_id: PERSONAL_SPACE_ID,
            active_tab_by_space: &active_tab_by_space,
            splits: &[],
            shield_enabled: true,
            shield_paused_hosts: &paused_hosts,
            sidebar_visible: false,
            sidebar_width: 312,
            recently_closed: &[],
        });

        save_session(&path, &saved).expect("save should succeed");
        let loaded = load_session(&path);

        assert_eq!(loaded.version, SESSION_VERSION);
        assert_eq!(loaded.active_tab_id, Some(tab_id));
        assert_eq!(loaded.shield_paused_hosts, vec!["docs.google.com"]);
        assert!(!loaded.sidebar_visible);
        assert_eq!(loaded.sidebar_width, 312);

        let restored = loaded.to_lazy_tabs();
        assert_eq!(restored.len(), 1);
        assert!(!restored[0].is_built, "restored tabs must stay lazy");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_width_is_clamped_on_snapshot_and_load() {
        let dir = std::env::temp_dir().join(format!("pane-width-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");

        let active_tab_by_space = HashMap::new();
        let too_narrow = SessionData::from_runtime_snapshot(SessionSnapshot {
            tabs: &[],
            active_tab_id: None,
            active_space_id: PERSONAL_SPACE_ID,
            active_tab_by_space: &active_tab_by_space,
            splits: &[],
            shield_enabled: true,
            shield_paused_hosts: &[],
            sidebar_visible: true,
            sidebar_width: 40,
            recently_closed: &[],
        });
        assert_eq!(too_narrow.sidebar_width, SIDEBAR_MIN_WIDTH);

        fs::write(
            &path,
            r#"{
                "version": 2,
                "active_tab_id": null,
                "tabs": [],
                "sidebar_width": 920
            }"#,
        )
        .unwrap();
        let loaded = load_session(&path);
        assert_eq!(loaded.sidebar_width, SIDEBAR_MAX_WIDTH);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_session_returns_default() {
        let dir = std::env::temp_dir().join(format!("pane-corrupt-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        fs::write(&path, b"{not valid json").unwrap();

        let loaded = load_session(&path);
        assert!(loaded.tabs.is_empty());
        assert!(loaded.shield_enabled);
        assert_eq!(loaded.sidebar_width, SIDEBAR_DEFAULT_WIDTH);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v1_session_json_migrates_cleanly_to_personal_space() {
        let payload = r#"{
            "version": 1,
            "active_tab_id": "00000000-0000-0000-0000-000000000002",
            "tabs": [{
                "id": "00000000-0000-0000-0000-000000000002",
                "url": "https://example.com/",
                "title": "Example"
            }],
            "shield_enabled": true,
            "shield_paused_hosts": [],
            "sidebar_visible": true
        }"#;
        let session: SessionData =
            serde_json::from_str(payload).expect("v1 session should deserialize");

        assert_eq!(session.version, 1);
        assert_eq!(session.active_space_id, PERSONAL_SPACE_ID);
        assert!(session.active_tab_by_space.is_empty());
        assert!(session.splits.is_empty());
        assert_eq!(session.sidebar_width, SIDEBAR_DEFAULT_WIDTH);
        assert_eq!(session.tabs[0].space_id, PERSONAL_SPACE_ID);
        assert_eq!(session.tabs[0].pin_id, None);
        assert_eq!(session.to_lazy_tabs()[0].space_id, PERSONAL_SPACE_ID);
    }
}
