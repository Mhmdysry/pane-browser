use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::address::fallback_title;
use crate::core::session::data_dir;

pub const PINS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinFolder {
    pub id: Uuid,
    pub space_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinEntry {
    pub id: Uuid,
    pub space_id: Uuid,
    pub home_url: String,
    pub title: String,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub folder_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinStore {
    #[serde(default = "default_pins_version")]
    pub version: u32,
    #[serde(default)]
    folders: Vec<PinFolder>,
    #[serde(default)]
    pins: Vec<PinEntry>,
}

impl Default for PinStore {
    fn default() -> Self {
        Self {
            version: PINS_VERSION,
            folders: Vec::new(),
            pins: Vec::new(),
        }
    }
}

fn default_pins_version() -> u32 {
    PINS_VERSION
}

impl PinStore {
    pub fn pins_path() -> PathBuf {
        data_dir().join("pins.json")
    }

    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_vec_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, payload)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    pub fn get_pin(&self, pin_id: Uuid) -> Option<&PinEntry> {
        self.pins.iter().find(|pin| pin.id == pin_id)
    }

    pub fn favorites_for(&self, space_id: Uuid) -> Vec<&PinEntry> {
        self.pins
            .iter()
            .filter(|pin| pin.space_id == space_id && pin.is_favorite)
            .collect()
    }

    pub fn root_pinned_rows_for(&self, space_id: Uuid) -> Vec<&PinEntry> {
        self.pins
            .iter()
            .filter(|pin| pin.space_id == space_id && !pin.is_favorite && pin.folder_id.is_none())
            .collect()
    }

    pub fn folders_for(&self, space_id: Uuid) -> Vec<&PinFolder> {
        self.folders
            .iter()
            .filter(|folder| folder.space_id == space_id)
            .collect()
    }

    pub fn pins_in_folder(&self, folder_id: Uuid) -> Vec<&PinEntry> {
        self.pins
            .iter()
            .filter(|pin| !pin.is_favorite && pin.folder_id == Some(folder_id))
            .collect()
    }

    pub fn add_pin(
        &mut self,
        space_id: Uuid,
        home_url: String,
        title: String,
        is_favorite: bool,
        folder_id: Option<Uuid>,
    ) -> Uuid {
        let id = Uuid::new_v4();
        let title = if title.trim().is_empty() {
            fallback_title(&home_url)
        } else {
            title.trim().to_string()
        };
        self.pins.push(PinEntry {
            id,
            space_id,
            home_url,
            title,
            is_favorite,
            folder_id: if is_favorite { None } else { folder_id },
        });
        id
    }

    pub fn remove_pin(&mut self, pin_id: Uuid) -> Option<PinEntry> {
        let index = self.pins.iter().position(|pin| pin.id == pin_id)?;
        Some(self.pins.remove(index))
    }

    pub fn set_favorite(&mut self, pin_id: Uuid, is_favorite: bool) -> bool {
        let Some(pin) = self.pins.iter_mut().find(|pin| pin.id == pin_id) else {
            return false;
        };
        pin.is_favorite = is_favorite;
        if is_favorite {
            pin.folder_id = None;
        }
        true
    }

    pub fn move_pin_to_folder(&mut self, pin_id: Uuid, folder_id: Option<Uuid>) -> bool {
        let Some(pin_space) = self
            .pins
            .iter()
            .find(|pin| pin.id == pin_id)
            .map(|pin| pin.space_id)
        else {
            return false;
        };
        if folder_id.is_some_and(|id| {
            !self
                .folders
                .iter()
                .any(|folder| folder.id == id && folder.space_id == pin_space)
        }) {
            return false;
        }
        let Some(pin) = self.pins.iter_mut().find(|pin| pin.id == pin_id) else {
            return false;
        };
        pin.is_favorite = false;
        pin.folder_id = folder_id;
        true
    }

    pub fn move_pin_to_space(&mut self, pin_id: Uuid, target_space_id: Uuid) -> bool {
        let Some(pin) = self.pins.iter_mut().find(|pin| pin.id == pin_id) else {
            return false;
        };
        pin.space_id = target_space_id;
        pin.folder_id = None;
        true
    }

    pub fn create_folder(&mut self, space_id: Uuid, name: String) -> Uuid {
        let id = Uuid::new_v4();
        let name = if name.trim().is_empty() {
            "Folder".to_string()
        } else {
            name.trim().to_string()
        };
        self.folders.push(PinFolder {
            id,
            space_id,
            name,
            collapsed: false,
        });
        id
    }

    pub fn rename_folder(&mut self, folder_id: Uuid, name: String) -> bool {
        let Some(folder) = self
            .folders
            .iter_mut()
            .find(|folder| folder.id == folder_id)
        else {
            return false;
        };
        if !name.trim().is_empty() {
            folder.name = name.trim().to_string();
        }
        true
    }

    pub fn toggle_folder_collapsed(&mut self, folder_id: Uuid) -> Option<bool> {
        let folder = self
            .folders
            .iter_mut()
            .find(|folder| folder.id == folder_id)?;
        folder.collapsed = !folder.collapsed;
        Some(folder.collapsed)
    }

    pub fn delete_folder(&mut self, folder_id: Uuid) -> bool {
        let Some(index) = self
            .folders
            .iter()
            .position(|folder| folder.id == folder_id)
        else {
            return false;
        };
        self.folders.remove(index);
        for pin in &mut self.pins {
            if pin.folder_id == Some(folder_id) {
                pin.folder_id = None;
            }
        }
        true
    }

    pub fn remove_space(&mut self, space_id: Uuid) {
        self.folders.retain(|folder| folder.space_id != space_id);
        self.pins.retain(|pin| pin.space_id != space_id);
    }

    pub fn folders(&self) -> &[PinFolder] {
        &self.folders
    }

    pub fn pins(&self) -> &[PinEntry] {
        &self.pins
    }

    pub fn replace_all(&mut self, folders: Vec<PinFolder>, pins: Vec<PinEntry>) {
        self.folders = folders;
        self.pins = pins;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::spaces::PERSONAL_SPACE_ID;

    #[test]
    fn favorite_and_row_pin_partitioning_per_space() {
        let mut store = PinStore::default();
        let work = Uuid::new_v4();
        let favorite = store.add_pin(
            PERSONAL_SPACE_ID,
            "https://example.com".into(),
            "Example".into(),
            true,
            None,
        );
        let row = store.add_pin(
            PERSONAL_SPACE_ID,
            "https://docs.example.com".into(),
            "Docs".into(),
            false,
            None,
        );
        store.add_pin(
            work,
            "https://work.example.com".into(),
            "Work".into(),
            true,
            None,
        );

        assert_eq!(store.favorites_for(PERSONAL_SPACE_ID)[0].id, favorite);
        assert_eq!(store.root_pinned_rows_for(PERSONAL_SPACE_ID)[0].id, row);
        assert_eq!(store.favorites_for(work).len(), 1);
    }

    #[test]
    fn folder_create_collapse_and_delete_unnests_pins() {
        let mut store = PinStore::default();
        let folder = store.create_folder(PERSONAL_SPACE_ID, "  ".into());
        let pin = store.add_pin(
            PERSONAL_SPACE_ID,
            "https://example.com".into(),
            "Example".into(),
            false,
            Some(folder),
        );
        assert_eq!(store.folders_for(PERSONAL_SPACE_ID)[0].name, "Folder");
        assert_eq!(store.toggle_folder_collapsed(folder), Some(true));
        assert!(store.delete_folder(folder));
        assert!(store.pins_in_folder(folder).is_empty());
        assert_eq!(store.get_pin(pin).unwrap().folder_id, None);
        assert_eq!(store.root_pinned_rows_for(PERSONAL_SPACE_ID).len(), 1);
    }

    #[test]
    fn promoting_folder_pin_to_favorite_clears_folder() {
        let mut store = PinStore::default();
        let folder = store.create_folder(PERSONAL_SPACE_ID, "Research".into());
        let pin = store.add_pin(
            PERSONAL_SPACE_ID,
            "https://example.com".into(),
            "Example".into(),
            false,
            Some(folder),
        );
        assert!(store.set_favorite(pin, true));
        assert!(store.get_pin(pin).unwrap().is_favorite);
        assert_eq!(store.get_pin(pin).unwrap().folder_id, None);
    }

    #[test]
    fn atomic_save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("pane-pins-{}", Uuid::new_v4()));
        let path = dir.join("pins.json");
        let mut store = PinStore::default();
        let folder = store.create_folder(PERSONAL_SPACE_ID, "Research".into());
        store.add_pin(
            PERSONAL_SPACE_ID,
            "https://example.com".into(),
            "Example".into(),
            false,
            Some(folder),
        );

        store.save(&path).expect("save should succeed");
        assert_eq!(PinStore::load(&path), store);
        let _ = fs::remove_dir_all(dir);
    }
}
