use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::core::bookmarks::{BookmarkFolder, BookmarkItem, BookmarkStore};
use crate::core::curtain::CurtainStore;
use crate::core::pins::{PinEntry, PinFolder, PinStore};
use crate::core::settings::{
    DuskSettings, PrivacySettings, SearchEngine, Settings, SidebarSide, ToolbarSettings,
};
use crate::core::spaces::{Space, SpaceStore, PERSONAL_SPACE_ID};
use crate::core::theme_model::ThemeSettings;
use crate::core::translate::TranslationSettings;

pub const SYNC_FORMAT_VERSION: u32 = 1;
pub const TOMBSTONE_TTL_SECS: u64 = 365 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    pub enabled: bool,
    pub folder_path: Option<String>,
    pub device_id: String,
    pub interval_secs: u64,
    pub last_sync_unix: Option<u64>,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            folder_path: None,
            device_id: String::new(),
            interval_secs: 60,
            last_sync_unix: None,
        }
    }
}

impl SyncSettings {
    pub fn ensure_device_id(&mut self) -> &str {
        if self.device_id.trim().is_empty() {
            self.device_id = format!("pane-{}", Uuid::new_v4().simple());
        }
        &self.device_id
    }

    pub fn effective_device_id(&self) -> String {
        if self.device_id.trim().is_empty() {
            "pane-local".to_string()
        } else {
            self.device_id.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub v: Value,
    pub t: u64,
    #[serde(default)]
    pub d: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncFile {
    pub format: u32,
    pub device: String,
    pub name: String,
    pub scope: String,
    pub written: u64,
    pub items: BTreeMap<String, SyncEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncShadowState {
    #[serde(default)]
    pub scopes: BTreeMap<String, BTreeMap<String, SyncEntry>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub merged_scopes: usize,
    pub merged_items: usize,
    pub warnings: Vec<String>,
    pub timestamp_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SyncableSettings {
    search_engine: SearchEngine,
    custom_search_template: String,
    theme: ThemeSettings,
    sidebar_side: SidebarSide,
    toolbar: ToolbarSettings,
    privacy: PrivacySettings,
    dusk: DuskSettings,
    translation: TranslationSettings,
}

impl SyncableSettings {
    fn from_settings(s: &Settings) -> Self {
        Self {
            search_engine: s.search_engine.clone(),
            custom_search_template: s.custom_search_template.clone(),
            theme: s.theme.clone(),
            sidebar_side: s.sidebar_side,
            toolbar: s.toolbar.clone(),
            privacy: s.privacy.clone(),
            dusk: s.dusk.clone(),
            translation: s.translation.clone(),
        }
    }

    fn apply_to(self, target: &mut Settings) {
        target.search_engine = self.search_engine;
        target.custom_search_template = self.custom_search_template;
        target.theme = self.theme;
        target.sidebar_side = self.sidebar_side;
        target.toolbar = self.toolbar;
        target.privacy = self.privacy;
        target.dusk = self.dusk;
        target.translation = self.translation;
    }
}

pub fn default_sync_state_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pane")
        .join("sync-state.json")
}

pub fn load_shadow_state(path: &Path) -> SyncShadowState {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_shadow_state(path: &Path, state: &SyncShadowState) -> io::Result<()> {
    write_json_atomic(path, state)
}

pub fn merge_entries(
    local: &BTreeMap<String, SyncEntry>,
    remote: &BTreeMap<String, SyncEntry>,
    now_unix: u64,
) -> BTreeMap<String, SyncEntry> {
    let mut merged = BTreeMap::new();
    for (k, v) in local {
        if !is_expired_tombstone(v, now_unix) {
            merged.insert(k.clone(), v.clone());
        }
    }
    for (k, r) in remote {
        if is_expired_tombstone(r, now_unix) {
            continue;
        }
        match merged.get(k) {
            None => {
                merged.insert(k.clone(), r.clone());
            }
            Some(l) if remote_wins_lww(l, r) => {
                merged.insert(k.clone(), r.clone());
            }
            Some(_) => {}
        }
    }
    merged
}

pub fn check_whole_kind_safe(local_active: usize, remote_active: usize) -> bool {
    if local_active < 5 {
        return true;
    }
    // Reject catastrophic remote shrinkage (>80% drop when local has >= 5 items).
    remote_active.saturating_mul(5) >= local_active
}

pub fn merge_sync_file(
    local_items: &BTreeMap<String, SyncEntry>,
    remote_file: &SyncFile,
    whole_kind: bool,
    now_unix: u64,
) -> Result<BTreeMap<String, SyncEntry>, &'static str> {
    if remote_file.format != SYNC_FORMAT_VERSION {
        return Err("Unsupported remote sync format version.");
    }
    let merged = merge_entries(local_items, &remote_file.items, now_unix);
    if whole_kind {
        let local_active = local_items.values().filter(|e| !e.d).count();
        let merged_active = merged.values().filter(|e| !e.d).count();
        if !check_whole_kind_safe(local_active, merged_active) {
            return Err("Blocked suspicious remote wipe (>80% item drop); keeping local copy.");
        }
    }
    Ok(merged)
}

/// Diffs a snapshot of current local values against previous shadow CRDT entries,
/// updating timestamps for changed values and turning removed keys into tombstones.
pub fn snapshot_to_crdt(
    current: &BTreeMap<String, Value>,
    previous: &BTreeMap<String, SyncEntry>,
    now_unix: u64,
) -> BTreeMap<String, SyncEntry> {
    let mut out = BTreeMap::new();
    for (k, val) in current {
        match previous.get(k) {
            Some(prev) if !prev.d && prev.v == *val => {
                out.insert(k.clone(), prev.clone());
            }
            _ => {
                out.insert(
                    k.clone(),
                    SyncEntry {
                        v: val.clone(),
                        t: now_unix,
                        d: false,
                    },
                );
            }
        }
    }
    for (k, prev) in previous {
        if !current.contains_key(k) {
            if prev.d {
                if !is_expired_tombstone(prev, now_unix) {
                    out.insert(k.clone(), prev.clone());
                }
            } else {
                out.insert(
                    k.clone(),
                    SyncEntry {
                        v: Value::Null,
                        t: now_unix,
                        d: true,
                    },
                );
            }
        }
    }
    out
}

pub fn run_folder_sync(
    sync_settings: &SyncSettings,
    shadow_path: &Path,
    spaces: &mut SpaceStore,
    pins: &mut PinStore,
    bookmarks: &mut BookmarkStore,
    curtain: &mut CurtainStore,
    settings: &mut Settings,
) -> Result<SyncReport, String> {
    let Some(folder_raw) = sync_settings.folder_path.as_deref() else {
        return Err("Choose a sync folder first.".to_string());
    };
    let folder = PathBuf::from(folder_raw.trim());
    if folder_raw.trim().is_empty() || !folder.exists() {
        return Err("Selected sync folder does not exist.".to_string());
    }
    let sync_dir = folder.join("pane-sync");
    fs::create_dir_all(&sync_dir)
        .map_err(|err| format!("Failed creating pane-sync directory: {err}"))?;

    let now = unix_now();
    let mut shadow = load_shadow_state(shadow_path);
    let mut report = SyncReport {
        merged_scopes: 0,
        merged_items: 0,
        warnings: Vec::new(),
        timestamp_unix: now,
    };

    // 1. Spaces
    {
        let mut snap = BTreeMap::new();
        for sp in spaces.spaces() {
            snap.insert(
                format!("space:{}", sp.id),
                serde_json::to_value(sp).unwrap_or(Value::Null),
            );
        }
        let merged = sync_scope_file(
            &sync_dir.join("spaces.json"),
            "spaces",
            &sync_settings.effective_device_id(),
            &snap,
            &mut shadow,
            true,
            now,
            &mut report,
        )?;
        let mut next_spaces: Vec<Space> = merged
            .values()
            .filter(|e| !e.d)
            .filter_map(|e| serde_json::from_value(e.v.clone()).ok())
            .collect();
        if !next_spaces.iter().any(|s| s.id == PERSONAL_SPACE_ID) {
            if let Some(personal) = spaces.get(PERSONAL_SPACE_ID).cloned() {
                next_spaces.insert(0, personal);
            }
        }
        spaces.replace_synced(next_spaces);
    }

    // 2. Pins + Pin Folders
    {
        let mut snap = BTreeMap::new();
        for f in pins.folders() {
            snap.insert(
                format!("folder:{}", f.id),
                serde_json::to_value(f).unwrap_or(Value::Null),
            );
        }
        for p in pins.pins() {
            snap.insert(
                format!("pin:{}", p.id),
                serde_json::to_value(p).unwrap_or(Value::Null),
            );
        }
        let merged = sync_scope_file(
            &sync_dir.join("pins.json"),
            "pins",
            &sync_settings.effective_device_id(),
            &snap,
            &mut shadow,
            true,
            now,
            &mut report,
        )?;
        let mut next_folders = Vec::<PinFolder>::new();
        let mut next_pins = Vec::<PinEntry>::new();
        for (k, entry) in &merged {
            if entry.d {
                continue;
            }
            if k.starts_with("folder:") {
                if let Ok(folder) = serde_json::from_value(entry.v.clone()) {
                    next_folders.push(folder);
                }
            } else if k.starts_with("pin:") {
                if let Ok(pin) = serde_json::from_value(entry.v.clone()) {
                    next_pins.push(pin);
                }
            }
        }
        pins.replace_all(next_folders, next_pins);
    }

    // 3. Bookmarks + Folders
    {
        let mut snap = BTreeMap::new();
        for f in &bookmarks.folders {
            snap.insert(
                format!("bmfolder:{}", f.id),
                serde_json::to_value(f).unwrap_or(Value::Null),
            );
        }
        for b in &bookmarks.items {
            snap.insert(
                format!("bm:{}", b.id),
                serde_json::to_value(b).unwrap_or(Value::Null),
            );
        }
        let merged = sync_scope_file(
            &sync_dir.join("bookmarks.json"),
            "bookmarks",
            &sync_settings.effective_device_id(),
            &snap,
            &mut shadow,
            true,
            now,
            &mut report,
        )?;
        let mut next_folders = Vec::<BookmarkFolder>::new();
        let mut next_items = Vec::<BookmarkItem>::new();
        for (k, entry) in &merged {
            if entry.d {
                continue;
            }
            if k.starts_with("bmfolder:") {
                if let Ok(f) = serde_json::from_value(entry.v.clone()) {
                    next_folders.push(f);
                }
            } else if k.starts_with("bm:") {
                if let Ok(b) = serde_json::from_value(entry.v.clone()) {
                    next_items.push(b);
                }
            }
        }
        bookmarks.folders = next_folders;
        bookmarks.items = next_items;
    }

    // 4. Curtain rules
    {
        let mut snap = BTreeMap::new();
        for (host, rules) in &curtain.rules_by_host {
            snap.insert(format!("host:{host}"), json!(rules));
        }
        let merged = sync_scope_file(
            &sync_dir.join("curtain.json"),
            "curtain",
            &sync_settings.effective_device_id(),
            &snap,
            &mut shadow,
            false,
            now,
            &mut report,
        )?;
        let mut next_rules = BTreeMap::new();
        for (k, entry) in &merged {
            if entry.d {
                continue;
            }
            if let Some(host) = k.strip_prefix("host:") {
                if let Ok(list) = serde_json::from_value::<Vec<String>>(entry.v.clone()) {
                    if !list.is_empty() {
                        next_rules.insert(host.to_string(), list);
                    }
                }
            }
        }
        curtain.rules_by_host = next_rules;
    }

    // 5. Syncable Settings
    {
        let mut snap = BTreeMap::new();
        let subset = SyncableSettings::from_settings(settings);
        snap.insert(
            "preferences".to_string(),
            serde_json::to_value(subset).unwrap_or(Value::Null),
        );
        let merged = sync_scope_file(
            &sync_dir.join("settings.json"),
            "settings",
            &sync_settings.effective_device_id(),
            &snap,
            &mut shadow,
            false,
            now,
            &mut report,
        )?;
        if let Some(entry) = merged.get("preferences").filter(|e| !e.d) {
            if let Ok(synced) = serde_json::from_value::<SyncableSettings>(entry.v.clone()) {
                synced.apply_to(settings);
            }
        }
    }

    save_shadow_state(shadow_path, &shadow)
        .map_err(|err| format!("Failed saving local sync state: {err}"))?;
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn sync_scope_file(
    file_path: &Path,
    scope: &str,
    device_id: &str,
    local_snapshot: &BTreeMap<String, Value>,
    shadow: &mut SyncShadowState,
    whole_kind: bool,
    now_unix: u64,
    report: &mut SyncReport,
) -> Result<BTreeMap<String, SyncEntry>, String> {
    let prev = shadow.scopes.get(scope).cloned().unwrap_or_default();
    let local_crdt = snapshot_to_crdt(local_snapshot, &prev, now_unix);
    let merged = if file_path.exists() {
        let bytes = fs::read(file_path)
            .map_err(|err| format!("Failed reading {scope} sync file: {err}"))?;
        let remote: SyncFile = serde_json::from_slice(&bytes)
            .map_err(|err| format!("Invalid {scope} sync file JSON: {err}"))?;
        match merge_sync_file(&local_crdt, &remote, whole_kind, now_unix) {
            Ok(merged) => merged,
            Err(warn) => {
                report.warnings.push(format!("{scope}: {warn}"));
                local_crdt
            }
        }
    } else {
        local_crdt
    };

    let out_file = SyncFile {
        format: SYNC_FORMAT_VERSION,
        device: device_id.to_string(),
        name: scope.to_string(),
        scope: scope.to_string(),
        written: now_unix,
        items: merged.clone(),
    };
    write_json_atomic(file_path, &out_file)
        .map_err(|err| format!("Failed writing {scope} sync file: {err}"))?;
    report.merged_scopes += 1;
    report.merged_items += merged.values().filter(|e| !e.d).count();
    shadow.scopes.insert(scope.to_string(), merged.clone());
    Ok(merged)
}

fn remote_wins_lww(local: &SyncEntry, remote: &SyncEntry) -> bool {
    if remote.t != local.t {
        return remote.t > local.t;
    }
    if remote.d != local.d {
        return remote.d;
    }
    let remote_json = remote.v.to_string();
    let local_json = local.v.to_string();
    remote_json > local_json
}

fn is_expired_tombstone(entry: &SyncEntry, now_unix: u64) -> bool {
    entry.d && now_unix.saturating_sub(entry.t) > TOMBSTONE_TTL_SECS
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_vec_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, payload)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crdt_lww_tie_breaking_and_tombstone_pruning() {
        let now = 2_000_000_000;
        let mut local = BTreeMap::new();
        local.insert(
            "a".to_string(),
            SyncEntry {
                v: json!("old"),
                t: now - 100,
                d: false,
            },
        );
        local.insert(
            "tie".to_string(),
            SyncEntry {
                v: json!("alive"),
                t: now - 10,
                d: false,
            },
        );
        local.insert(
            "expired".to_string(),
            SyncEntry {
                v: Value::Null,
                t: now - TOMBSTONE_TTL_SECS - 5,
                d: true,
            },
        );

        let mut remote = BTreeMap::new();
        remote.insert(
            "a".to_string(),
            SyncEntry {
                v: json!("new"),
                t: now - 50,
                d: false,
            },
        );
        remote.insert(
            "tie".to_string(),
            SyncEntry {
                v: Value::Null,
                t: now - 10,
                d: true,
            },
        );

        let merged = merge_entries(&local, &remote, now);
        assert_eq!(merged["a"].v, json!("new"));
        // Same-timestamp race resolves deterministically in favor of tombstone.
        assert!(merged["tie"].d);
        assert!(!merged.contains_key("expired"));
    }

    #[test]
    fn whole_kind_safety_guard_prevents_catastrophic_wipe() {
        let now = 2_000_000_000;
        let mut local = BTreeMap::new();
        let mut remote_items = BTreeMap::new();
        for i in 0..10 {
            let key = format!("bm:{i}");
            local.insert(
                key.clone(),
                SyncEntry {
                    v: json!({ "id": i }),
                    t: now - 100,
                    d: false,
                },
            );
            if i < 9 {
                remote_items.insert(
                    key,
                    SyncEntry {
                        v: Value::Null,
                        t: now - 10,
                        d: true,
                    },
                );
            }
        }
        let remote = SyncFile {
            format: SYNC_FORMAT_VERSION,
            device: "other".to_string(),
            name: "bookmarks".to_string(),
            scope: "bookmarks".to_string(),
            written: now,
            items: remote_items,
        };
        assert!(merge_sync_file(&local, &remote, true, now).is_err());
        assert!(check_whole_kind_safe(10, 2));
        assert!(!check_whole_kind_safe(10, 1));
    }

    #[test]
    fn folder_sync_roundtrip_merges_two_peers() {
        let root = std::env::temp_dir().join(format!("pane-sync-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("sync dir");
        let shadow_a = root.join("shadow-a.json");
        let shadow_b = root.join("shadow-b.json");

        let cfg_a = SyncSettings {
            enabled: true,
            folder_path: Some(root.display().to_string()),
            device_id: "dev-a".to_string(),
            ..SyncSettings::default()
        };
        let cfg_b = SyncSettings {
            enabled: true,
            folder_path: Some(root.display().to_string()),
            device_id: "dev-b".to_string(),
            ..SyncSettings::default()
        };

        let mut spaces_a = SpaceStore::default();
        let mut pins_a = PinStore::default();
        let mut bm_a = BookmarkStore::default();
        bm_a.add_bookmark("Rust", "https://www.rust-lang.org", None)
            .expect("bookmark a");
        let mut curtain_a = CurtainStore::default();
        let mut settings_a = Settings::default();

        run_folder_sync(
            &cfg_a,
            &shadow_a,
            &mut spaces_a,
            &mut pins_a,
            &mut bm_a,
            &mut curtain_a,
            &mut settings_a,
        )
        .expect("sync a");

        let mut spaces_b = SpaceStore::default();
        let mut pins_b = PinStore::default();
        let mut bm_b = BookmarkStore::default();
        let mut curtain_b = CurtainStore::default();
        let mut settings_b = Settings::default();

        run_folder_sync(
            &cfg_b,
            &shadow_b,
            &mut spaces_b,
            &mut pins_b,
            &mut bm_b,
            &mut curtain_b,
            &mut settings_b,
        )
        .expect("sync b");

        assert_eq!(bm_b.items.len(), 1);
        assert_eq!(bm_b.items[0].title, "Rust");
        let _ = fs::remove_dir_all(root);
    }
}
