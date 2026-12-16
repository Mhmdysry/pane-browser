use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::session::data_dir;

pub use crate::core::ids::PERSONAL_SPACE_ID;

pub const SPACES_VERSION: u32 = 1;

pub const SPACE_ICONS: &[&str] = &[
    "home", "work", "code", "terminal", "reading", "music", "ideas", "globe", "heart", "shopping",
];

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SpaceAccent {
    #[default]
    None,
    Blue,
    Indigo,
    Violet,
    Pink,
    Red,
    Orange,
    Amber,
    Green,
    Teal,
    Cyan,
    Graphite,
}

impl SpaceAccent {
    pub const ALL: &'static [SpaceAccent] = &[
        SpaceAccent::None,
        SpaceAccent::Blue,
        SpaceAccent::Indigo,
        SpaceAccent::Violet,
        SpaceAccent::Pink,
        SpaceAccent::Red,
        SpaceAccent::Orange,
        SpaceAccent::Amber,
        SpaceAccent::Green,
        SpaceAccent::Teal,
        SpaceAccent::Cyan,
        SpaceAccent::Graphite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Default",
            Self::Blue => "Ocean Blue",
            Self::Indigo => "Indigo",
            Self::Violet => "Lavender",
            Self::Pink => "Rose",
            Self::Red => "Coral Red",
            Self::Orange => "Tangerine",
            Self::Amber => "Honey Gold",
            Self::Green => "Sage Green",
            Self::Teal => "Teal",
            Self::Cyan => "Sky",
            Self::Graphite => "Graphite",
        }
    }

    pub fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            Self::None => None,
            Self::Blue => Some((66, 133, 245)),
            Self::Indigo => Some((94, 92, 230)),
            Self::Violet => Some((165, 94, 234)),
            Self::Pink => Some((235, 83, 146)),
            Self::Red => Some((230, 84, 102)),
            Self::Orange => Some((245, 158, 51)),
            Self::Amber => Some((217, 173, 56)),
            Self::Green => Some((51, 168, 115)),
            Self::Teal => Some((45, 178, 172)),
            Self::Cyan => Some((56, 175, 224)),
            Self::Graphite => Some((134, 142, 154)),
        }
    }

    #[cfg(test)]
    pub fn wash_rgba(self, dark: bool) -> String {
        let Some((r, g, b)) = self.rgb() else {
            return "transparent".to_string();
        };
        let alpha = if dark { 0.11 } else { 0.07 };
        format!("rgba({r}, {g}, {b}, {alpha:.2})")
    }

    #[cfg(test)]
    pub fn ring_rgba(self) -> String {
        let Some((r, g, b)) = self.rgb() else {
            return "alpha(@window_fg_color, 0.32)".to_string();
        };
        format!("rgba({r}, {g}, {b}, 0.72)")
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProfileTintStrength {
    Off,
    Subtle,
    #[default]
    Balanced,
    Rich,
}

impl ProfileTintStrength {
    pub const ALL: &'static [ProfileTintStrength] = &[
        ProfileTintStrength::Off,
        ProfileTintStrength::Subtle,
        ProfileTintStrength::Balanced,
        ProfileTintStrength::Rich,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::Balanced => "Balanced",
            Self::Rich => "Rich",
        }
    }

    /// Returns `(window_blend, sidebar_blend, card_blend, newtab_ambient_alpha)`.
    pub fn blend_weights(self, is_dark: bool) -> (f64, f64, f64, f64) {
        match (self, is_dark) {
            (Self::Off, _) => (0.0, 0.0, 0.0, 0.0),
            (Self::Subtle, true) => (0.07, 0.09, 0.03, 0.06),
            (Self::Subtle, false) => (0.05, 0.07, 0.015, 0.05),
            (Self::Balanced, true) => (0.12, 0.16, 0.06, 0.11),
            (Self::Balanced, false) => (0.09, 0.13, 0.03, 0.09),
            (Self::Rich, true) => (0.19, 0.24, 0.10, 0.16),
            (Self::Rich, false) => (0.15, 0.20, 0.055, 0.14),
        }
    }
}

pub fn parse_profile_hex_rgb(input: &str) -> Option<(u8, u8, u8)> {
    let trimmed = input.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

pub fn normalize_profile_hex(input: &str) -> Option<String> {
    let (r, g, b) = parse_profile_hex_rgb(input)?;
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Space {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub accent: SpaceAccent,
    #[serde(default = "default_space_icon")]
    pub icon: String,
    /// If true, reuses Personal's NetworkSession (cookies/logins).
    /// Personal always uses the primary session regardless of this flag.
    #[serde(default)]
    pub shares_sign_ins: bool,
    #[serde(default)]
    pub custom_color: Option<String>,
    #[serde(default)]
    pub tint_strength: ProfileTintStrength,
    #[serde(default)]
    pub wallpaper_path: Option<String>,
}

impl Space {
    pub fn personal() -> Self {
        Self {
            id: PERSONAL_SPACE_ID,
            name: "Personal".to_string(),
            accent: SpaceAccent::None,
            icon: "home".to_string(),
            shares_sign_ins: true,
            custom_color: None,
            tint_strength: ProfileTintStrength::Balanced,
            wallpaper_path: None,
        }
    }

    pub fn is_personal(&self) -> bool {
        self.id == PERSONAL_SPACE_ID
    }

    pub fn icon_name(&self) -> String {
        let fallback = if self.is_personal() { "home" } else { "work" };
        let key = if SPACE_ICONS.contains(&self.icon.as_str()) {
            self.icon.as_str()
        } else {
            fallback
        };
        format!("pane-space-{key}-symbolic")
    }

    pub fn uses_isolated_session(&self) -> bool {
        !self.is_personal() && !self.shares_sign_ins
    }

    pub fn effective_rgb(&self) -> Option<(u8, u8, u8)> {
        self.custom_color
            .as_deref()
            .and_then(parse_profile_hex_rgb)
            .or_else(|| self.accent.rgb())
    }
}

fn default_space_icon() -> String {
    "home".to_string()
}

fn default_spaces_version() -> u32 {
    SPACES_VERSION
}

fn default_spaces() -> Vec<Space> {
    vec![Space::personal()]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceStore {
    #[serde(default = "default_spaces_version")]
    pub version: u32,
    #[serde(default = "default_spaces")]
    spaces: Vec<Space>,
}

impl Default for SpaceStore {
    fn default() -> Self {
        Self {
            version: SPACES_VERSION,
            spaces: default_spaces(),
        }
    }
}

impl SpaceStore {
    pub fn spaces_path() -> PathBuf {
        data_dir().join("spaces.json")
    }

    pub fn load(path: &Path) -> Self {
        let bytes = fs::read(path).ok();
        let mut store: Self = bytes
            .and_then(|payload| serde_json::from_slice(&payload).ok())
            .unwrap_or_default();
        store.ensure_personal();
        store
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

    pub fn spaces(&self) -> &[Space] {
        &self.spaces
    }

    pub fn get(&self, id: Uuid) -> Option<&Space> {
        self.spaces.iter().find(|space| space.id == id)
    }

    pub fn get_mut(&mut self, id: Uuid) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|space| space.id == id)
    }

    pub fn index_of(&self, id: Uuid) -> Option<usize> {
        self.spaces.iter().position(|space| space.id == id)
    }

    pub fn id_at(&self, index: usize) -> Option<Uuid> {
        self.spaces.get(index).map(|space| space.id)
    }

    pub fn relative_id(&self, current: Uuid, delta: isize) -> Option<Uuid> {
        let index = self.index_of(current)?;
        if self.spaces.is_empty() {
            return None;
        }
        let len = self.spaces.len() as isize;
        self.id_at((index as isize + delta).rem_euclid(len) as usize)
    }

    pub fn create(
        &mut self,
        name: String,
        accent: SpaceAccent,
        icon: String,
        shares_sign_ins: bool,
    ) -> Uuid {
        let id = Uuid::new_v4();
        let name = normalized_name(name, "Space");
        self.spaces.push(Space {
            id,
            name,
            accent,
            icon,
            shares_sign_ins,
            custom_color: None,
            tint_strength: ProfileTintStrength::Balanced,
            wallpaper_path: None,
        });
        id
    }

    pub fn update(
        &mut self,
        id: Uuid,
        name: String,
        accent: SpaceAccent,
        icon: String,
        shares_sign_ins: bool,
    ) -> bool {
        let Some(space) = self.get_mut(id) else {
            return false;
        };
        space.name = normalized_name(name, "Space");
        space.accent = accent;
        if accent != SpaceAccent::None {
            space.custom_color = None;
        }
        space.icon = icon;
        space.shares_sign_ins = if space.is_personal() {
            true
        } else {
            shares_sign_ins
        };
        true
    }

    pub fn update_profile_appearance(
        &mut self,
        id: Uuid,
        custom_color: Option<String>,
        tint_strength: ProfileTintStrength,
        wallpaper_path: Option<String>,
    ) -> bool {
        let Some(space) = self.get_mut(id) else {
            return false;
        };
        space.custom_color = custom_color.as_deref().and_then(normalize_profile_hex);
        space.tint_strength = tint_strength;
        space.wallpaper_path = wallpaper_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        true
    }

    pub fn delete(&mut self, id: Uuid) -> bool {
        if id == PERSONAL_SPACE_ID {
            return false;
        }
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.spaces.remove(index);
        true
    }

    pub fn replace_synced(&mut self, next: Vec<Space>) {
        self.spaces = next;
        self.ensure_personal();
    }

    fn ensure_personal(&mut self) {
        let mut seen = HashSet::new();
        self.spaces.retain(|space| seen.insert(space.id));
        let mut personal = self
            .spaces
            .iter()
            .find(|space| space.id == PERSONAL_SPACE_ID)
            .cloned()
            .unwrap_or_else(Space::personal);
        personal.shares_sign_ins = true;
        self.spaces.retain(|space| space.id != PERSONAL_SPACE_ID);
        self.spaces.insert(0, personal);
    }
}

fn normalized_name(name: String, fallback: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_always_contains_personal_and_refuses_to_delete_it() {
        let mut store = SpaceStore::default();
        assert_eq!(store.spaces()[0], Space::personal());
        assert!(!store.delete(PERSONAL_SPACE_ID));
        assert_eq!(store.spaces().len(), 1);
    }

    #[test]
    fn new_space_defaults_to_isolated_session_unless_shared() {
        let mut store = SpaceStore::default();
        let isolated = store.create(" Work ".into(), SpaceAccent::Blue, "work".into(), false);
        let shared = store.create(
            "Personal login".into(),
            SpaceAccent::None,
            "home".into(),
            true,
        );
        assert!(store.get(isolated).unwrap().uses_isolated_session());
        assert!(!store.get(shared).unwrap().uses_isolated_session());
        assert_eq!(store.get(isolated).unwrap().name, "Work");
    }

    #[test]
    fn atomic_save_and_load_round_trip_preserves_order_and_personal_guard() {
        let dir = std::env::temp_dir().join(format!("pane-spaces-{}", Uuid::new_v4()));
        let path = dir.join("spaces.json");
        let mut store = SpaceStore::default();
        let work = store.create("Work".into(), SpaceAccent::Blue, "work".into(), false);
        let reading = store.create("Reading".into(), SpaceAccent::Green, "reading".into(), true);

        store.save(&path).expect("save should succeed");
        let loaded = SpaceStore::load(&path);
        assert_eq!(loaded.spaces()[0].id, PERSONAL_SPACE_ID);
        assert_eq!(loaded.spaces()[1].id, work);
        assert_eq!(loaded.spaces()[2].id, reading);
        assert!(!loaded.clone().delete(PERSONAL_SPACE_ID));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_deduplicates_spaces_and_restores_personal_sign_in_sharing() {
        let dir = std::env::temp_dir().join(format!("pane-spaces-corrupt-{}", Uuid::new_v4()));
        let path = dir.join("spaces.json");
        let duplicate = Uuid::new_v4();
        let store = SpaceStore {
            version: SPACES_VERSION,
            spaces: vec![
                Space {
                    shares_sign_ins: false,
                    ..Space::personal()
                },
                Space {
                    id: duplicate,
                    name: "Work".into(),
                    accent: SpaceAccent::Blue,
                    icon: "work".into(),
                    shares_sign_ins: false,
                    ..Space::personal()
                },
                Space {
                    id: duplicate,
                    name: "Duplicate".into(),
                    accent: SpaceAccent::Red,
                    icon: "heart".into(),
                    shares_sign_ins: true,
                    ..Space::personal()
                },
            ],
        };
        store.save(&path).expect("save should succeed");

        let loaded = SpaceStore::load(&path);
        assert_eq!(loaded.spaces().len(), 2);
        assert_eq!(loaded.spaces()[0].id, PERSONAL_SPACE_ID);
        assert!(loaded.spaces()[0].shares_sign_ins);
        assert_eq!(loaded.spaces()[1].name, "Work");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn relative_navigation_wraps_around() {
        let mut store = SpaceStore::default();
        let work = store.create("Work".into(), SpaceAccent::Blue, "work".into(), false);
        let reading = store.create(
            "Reading".into(),
            SpaceAccent::Green,
            "reading".into(),
            false,
        );
        assert_eq!(store.relative_id(PERSONAL_SPACE_ID, -1), Some(reading));
        assert_eq!(store.relative_id(reading, 1), Some(PERSONAL_SPACE_ID));
        assert_eq!(store.relative_id(work, 1), Some(reading));
    }

    #[test]
    fn accent_wash_and_ring_rgba_formatting() {
        assert_eq!(SpaceAccent::None.wash_rgba(false), "transparent");
        assert_eq!(
            SpaceAccent::Blue.wash_rgba(false),
            "rgba(66, 133, 245, 0.07)"
        );
        assert_eq!(
            SpaceAccent::Blue.wash_rgba(true),
            "rgba(66, 133, 245, 0.11)"
        );
        assert_eq!(
            SpaceAccent::None.ring_rgba(),
            "alpha(@window_fg_color, 0.32)"
        );
        assert_eq!(SpaceAccent::Red.ring_rgba(), "rgba(230, 84, 102, 0.72)");
    }
}
