use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::tab_model::TabEntry;

pub const SESSION_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedTab {
    pub id: Uuid,
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionData {
    pub version: u32,
    pub active_tab_id: Option<Uuid>,
    pub tabs: Vec<SavedTab>,
    #[serde(default = "default_true")]
    pub shield_enabled: bool,
    #[serde(default)]
    pub shield_paused_hosts: Vec<String>,
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
}

fn default_true() -> bool {
    true
}

impl Default for SessionData {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            active_tab_id: None,
            tabs: Vec::new(),
            shield_enabled: true,
            shield_paused_hosts: Vec::new(),
            sidebar_visible: true,
        }
    }
}

impl SessionData {
    /// Converts persisted tab records into lazy (`is_built = false`) `TabEntry` items.
    pub fn into_lazy_tabs(&self) -> Vec<TabEntry> {
        self.tabs
            .iter()
            .map(|saved| TabEntry {
                id: saved.id,
                url: saved.url.clone(),
                title: saved.title.clone(),
                is_built: false,
                is_loading: false,
            })
            .collect()
    }

    pub fn from_runtime(
        tabs: &[TabEntry],
        active_tab_id: Option<Uuid>,
        shield_enabled: bool,
        mut shield_paused_hosts: Vec<String>,
        sidebar_visible: bool,
    ) -> Self {
        shield_paused_hosts.sort();
        shield_paused_hosts.dedup();
        let saved_tabs = tabs
            .iter()
            .map(|t| SavedTab {
                id: t.id,
                url: t.url.clone(),
                title: t.title.clone(),
            })
            .collect();
        Self {
            version: SESSION_VERSION,
            active_tab_id,
            tabs: saved_tabs,
            shield_enabled,
            shield_paused_hosts,
            sidebar_visible,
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
    serde_json::from_slice(&bytes).unwrap_or_default()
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
        let saved = SessionData::from_runtime(
            &[tab],
            Some(tab_id),
            true,
            vec!["docs.google.com".into(), "docs.google.com".into()],
            false,
        );

        save_session(&path, &saved).expect("save should succeed");
        let loaded = load_session(&path);

        assert_eq!(loaded.version, SESSION_VERSION);
        assert_eq!(loaded.active_tab_id, Some(tab_id));
        assert_eq!(loaded.shield_paused_hosts, vec!["docs.google.com"]);
        assert!(!loaded.sidebar_visible);

        let restored = loaded.into_lazy_tabs();
        assert_eq!(restored.len(), 1);
        assert!(!restored[0].is_built, "restored tabs must stay lazy");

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

        let _ = fs::remove_dir_all(&dir);
    }
}
