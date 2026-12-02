use std::collections::HashMap;

use uuid::Uuid;

use crate::core::address::fallback_title;
use crate::core::ids::PERSONAL_SPACE_ID;

/// Metadata for one tab.
///
/// Tabs restored from a previous session start with `is_built == false` so no
/// `WebKitWebView` (or web content process) is allocated until the user selects them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabEntry {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub is_built: bool,
    pub is_loading: bool,
    pub space_id: Uuid,
    pub pin_id: Option<Uuid>,
}

impl TabEntry {
    pub fn new_blank() -> Self {
        Self::new_blank_in_space(PERSONAL_SPACE_ID)
    }

    pub fn new_blank_in_space(space_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            url: String::new(),
            title: "New Tab".to_string(),
            is_built: false,
            is_loading: false,
            space_id,
            pin_id: None,
        }
    }

    pub fn new_with_url(url: String, title: Option<String>, is_built: bool) -> Self {
        Self::new_with_url_in_space(PERSONAL_SPACE_ID, url, title, is_built, None)
    }

    pub fn new_with_url_in_space(
        space_id: Uuid,
        url: String,
        title: Option<String>,
        is_built: bool,
        pin_id: Option<Uuid>,
    ) -> Self {
        let resolved_title = title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| fallback_title(&url));
        Self {
            id: Uuid::new_v4(),
            url,
            title: resolved_title,
            is_built,
            is_loading: false,
            space_id,
            pin_id,
        }
    }

    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            "New Tab"
        } else {
            &self.title
        }
    }
}

/// Ordered tabs with a separately remembered active tab for each Space.
#[derive(Debug, Default)]
pub struct TabList {
    tabs: Vec<TabEntry>,
    active_id: Option<Uuid>,
    active_by_space: HashMap<Uuid, Uuid>,
}

impl TabList {
    pub fn from_restored(tabs: Vec<TabEntry>, active_id: Option<Uuid>) -> Self {
        Self::from_restored_with_spaces(tabs, PERSONAL_SPACE_ID, active_id, HashMap::new())
    }

    pub fn from_restored_with_spaces(
        tabs: Vec<TabEntry>,
        active_space_id: Uuid,
        active_tab_id: Option<Uuid>,
        active_by_space: HashMap<Uuid, Uuid>,
    ) -> Self {
        let mut list = Self {
            tabs,
            active_id: None,
            active_by_space,
        };

        list.active_by_space.retain(|space_id, tab_id| {
            list.tabs
                .iter()
                .any(|tab| tab.id == *tab_id && tab.space_id == *space_id)
        });

        let mut spaces: Vec<Uuid> = list.tabs.iter().map(|tab| tab.space_id).collect();
        spaces.sort_unstable();
        spaces.dedup();
        for space_id in spaces {
            if !list.active_by_space.contains_key(&space_id) {
                if let Some(tab_id) = list
                    .tabs
                    .iter()
                    .find(|tab| tab.space_id == space_id)
                    .map(|tab| tab.id)
                {
                    list.active_by_space.insert(space_id, tab_id);
                }
            }
        }

        let saved_active = active_tab_id.filter(|id| {
            list.tabs
                .iter()
                .any(|tab| tab.id == *id && tab.space_id == active_space_id)
        });
        let active_id = saved_active
            .or_else(|| list.active_by_space.get(&active_space_id).copied())
            .or_else(|| {
                list.tabs
                    .iter()
                    .find(|tab| tab.space_id == active_space_id)
                    .map(|tab| tab.id)
            });
        let active_id = active_id.unwrap_or_else(|| {
            let blank = TabEntry::new_blank_in_space(active_space_id);
            let id = blank.id;
            list.tabs.push(blank);
            id
        });
        list.active_id = Some(active_id);
        list.active_by_space.insert(active_space_id, active_id);
        list
    }

    pub fn tabs(&self) -> &[TabEntry] {
        &self.tabs
    }

    pub fn active_id(&self) -> Option<Uuid> {
        self.active_id
    }

    pub fn active_by_space(&self) -> &HashMap<Uuid, Uuid> {
        &self.active_by_space
    }

    pub fn tabs_in_space(&self, space_id: Uuid) -> Vec<&TabEntry> {
        self.tabs
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .collect()
    }

    pub fn regular_tabs_in_space(&self, space_id: Uuid) -> Vec<&TabEntry> {
        self.tabs
            .iter()
            .filter(|tab| tab.space_id == space_id && tab.pin_id.is_none())
            .collect()
    }

    pub fn find_by_pin(&self, pin_id: Uuid) -> Option<&TabEntry> {
        self.tabs.iter().find(|tab| tab.pin_id == Some(pin_id))
    }

    pub fn active(&self) -> Option<&TabEntry> {
        let id = self.active_id?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get(&self, id: Uuid) -> Option<&TabEntry> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: Uuid) -> Option<&mut TabEntry> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn add(&mut self, tab: TabEntry, select: bool) -> Uuid {
        let id = tab.id;
        let space_id = tab.space_id;
        self.tabs.push(tab);
        if select || self.active_id.is_none() {
            self.active_id = Some(id);
        }
        if select || !self.active_by_space.contains_key(&space_id) {
            self.active_by_space.insert(space_id, id);
        }
        id
    }

    pub fn select(&mut self, id: Uuid) -> bool {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.id == id) {
            let space_id = tab.space_id;
            self.active_id = Some(id);
            self.active_by_space.insert(space_id, id);
            true
        } else {
            false
        }
    }

    pub fn select_index(&mut self, index: usize) -> Option<Uuid> {
        let id = self.tabs.get(index)?.id;
        self.select(id);
        Some(id)
    }

    pub fn select_relative(&mut self, delta: isize) -> Option<Uuid> {
        if self.tabs.is_empty() {
            return None;
        }
        let current = self
            .active_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let len = self.tabs.len() as isize;
        let next = (current as isize + delta).rem_euclid(len) as usize;
        self.select_index(next)
    }

    pub fn ensure_active_in_space(&mut self, space_id: Uuid) -> Uuid {
        let saved = self.active_by_space.get(&space_id).copied().filter(|id| {
            self.tabs
                .iter()
                .any(|tab| tab.id == *id && tab.space_id == space_id)
        });
        let id = saved
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|tab| tab.space_id == space_id)
                    .map(|tab| tab.id)
            })
            .unwrap_or_else(|| {
                let blank = TabEntry::new_blank_in_space(space_id);
                let id = blank.id;
                self.tabs.push(blank);
                id
            });
        self.active_id = Some(id);
        self.active_by_space.insert(space_id, id);
        id
    }

    pub fn select_relative_in_space(&mut self, space_id: Uuid, delta: isize) -> Option<Uuid> {
        let ids: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .map(|tab| tab.id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let current_id = self.active_by_space.get(&space_id).copied();
        let current = current_id
            .and_then(|id| ids.iter().position(|tab_id| *tab_id == id))
            .unwrap_or(0);
        let len = ids.len() as isize;
        let id = ids[(current as isize + delta).rem_euclid(len) as usize];
        self.select(id);
        Some(id)
    }

    pub fn select_index_in_space(&mut self, space_id: Uuid, index: usize) -> Option<Uuid> {
        let id = self
            .tabs
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .nth(index)?
            .id;
        self.select(id);
        Some(id)
    }

    pub fn move_to_space(&mut self, tab_id: Uuid, target_space_id: Uuid) -> Option<Uuid> {
        let index = self.tabs.iter().position(|tab| tab.id == tab_id)?;
        let old_space_id = self.tabs[index].space_id;
        if old_space_id == target_space_id {
            return self.active_by_space.get(&old_space_id).copied();
        }
        let space_idx = self.tabs[..index]
            .iter()
            .filter(|tab| tab.space_id == old_space_id)
            .count();
        let was_active = self.active_by_space.get(&old_space_id) == Some(&tab_id);
        let was_globally_active = self.active_id == Some(tab_id);
        self.tabs[index].space_id = target_space_id;
        self.tabs[index].pin_id = None;
        if !self.active_by_space.contains_key(&target_space_id) {
            self.active_by_space.insert(target_space_id, tab_id);
        }
        if !was_active {
            return None;
        }

        self.active_by_space.remove(&old_space_id);
        let remaining: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.space_id == old_space_id)
            .map(|tab| tab.id)
            .collect();
        let replacement = if remaining.is_empty() {
            let blank = TabEntry::new_blank_in_space(old_space_id);
            let id = blank.id;
            self.tabs.push(blank);
            id
        } else {
            remaining[space_idx.min(remaining.len() - 1)]
        };
        if was_globally_active {
            self.active_id = Some(replacement);
        }
        self.active_by_space.insert(old_space_id, replacement);
        Some(replacement)
    }

    pub fn close_in_space(&mut self, id: Uuid) -> Option<TabEntry> {
        let idx = self.tabs.iter().position(|tab| tab.id == id)?;
        let space_id = self.tabs[idx].space_id;
        let space_idx = self.tabs[..idx]
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .count();
        let was_active = self.active_by_space.get(&space_id) == Some(&id);
        let was_globally_active = self.active_id == Some(id);
        let removed = self.tabs.remove(idx);
        if !was_active {
            return Some(removed);
        }

        self.active_by_space.remove(&space_id);
        let remaining: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .map(|tab| tab.id)
            .collect();
        let replacement = if remaining.is_empty() {
            let blank = TabEntry::new_blank_in_space(space_id);
            let blank_id = blank.id;
            self.tabs.push(blank);
            blank_id
        } else {
            remaining[space_idx.min(remaining.len() - 1)]
        };
        if was_globally_active {
            self.active_id = Some(replacement);
        }
        self.active_by_space.insert(space_id, replacement);
        Some(removed)
    }

    pub fn remove_space_tabs(&mut self, space_id: Uuid) -> Vec<Uuid> {
        let removed: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.space_id == space_id)
            .map(|tab| tab.id)
            .collect();
        self.tabs.retain(|tab| tab.space_id != space_id);
        self.active_by_space.remove(&space_id);
        if self.active_id.is_some_and(|id| removed.contains(&id)) {
            if let Some(tab) = self.tabs.first() {
                self.active_id = Some(tab.id);
                self.active_by_space.insert(tab.space_id, tab.id);
            } else {
                let blank = TabEntry::new_blank_in_space(PERSONAL_SPACE_ID);
                let id = blank.id;
                self.tabs.push(blank);
                self.active_id = Some(id);
                self.active_by_space.insert(PERSONAL_SPACE_ID, id);
            }
        }
        removed
    }

    /// Removes `id` and picks a sensible neighbor if the active tab was closed.
    /// Always guarantees at least one tab remains (creates a blank tab if the last one closed).
    pub fn close(&mut self, id: Uuid) -> Option<TabEntry> {
        self.close_in_space(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_tabs_remain_unbuilt_and_pick_saved_active() {
        let t1 =
            TabEntry::new_with_url("https://example.com".into(), Some("Example".into()), false);
        let t2 =
            TabEntry::new_with_url("https://youtube.com".into(), Some("YouTube".into()), false);
        let t2_id = t2.id;

        let list = TabList::from_restored(vec![t1, t2], Some(t2_id));
        assert_eq!(list.active_id(), Some(t2_id));
        assert!(list.tabs().iter().all(|t| !t.is_built));
    }

    #[test]
    fn closing_active_tab_selects_neighbor_and_keeps_one_tab() {
        let mut list = TabList::from_restored(vec![], None);
        let first = list.active_id().unwrap();
        let second = list.add(
            TabEntry::new_with_url("https://docs.google.com".into(), None, false),
            true,
        );
        assert_eq!(list.active_id(), Some(second));

        list.close(second);
        assert_eq!(list.active_id(), Some(first));

        list.close(first);
        assert_eq!(list.tabs().len(), 1);
        assert_ne!(list.active_id(), Some(first));
    }

    #[test]
    fn relative_cycling_wraps_both_directions() {
        let mut list = TabList::from_restored(vec![], None);
        let first = list.active_id().unwrap();
        let second = list.add(TabEntry::new_blank(), false);

        assert_eq!(list.select_relative(1), Some(second));
        assert_eq!(list.select_relative(1), Some(first));
        assert_eq!(list.select_relative(-1), Some(second));
    }

    #[test]
    fn background_space_close_and_move_preserve_global_active_and_choose_neighbors() {
        let personal_id = Uuid::new_v4();
        let personal_neighbor = Uuid::new_v4();
        let work_first = Uuid::new_v4();
        let work_moved = Uuid::new_v4();
        let work_neighbor = Uuid::new_v4();
        let work_space = Uuid::new_v4();
        let reading_space = Uuid::new_v4();
        let tabs = vec![
            TabEntry {
                id: personal_id,
                space_id: PERSONAL_SPACE_ID,
                ..TabEntry::new_blank()
            },
            TabEntry {
                id: personal_neighbor,
                space_id: PERSONAL_SPACE_ID,
                ..TabEntry::new_blank()
            },
            TabEntry {
                id: work_first,
                space_id: work_space,
                ..TabEntry::new_blank()
            },
            TabEntry {
                id: work_moved,
                space_id: work_space,
                ..TabEntry::new_blank()
            },
            TabEntry {
                id: work_neighbor,
                space_id: work_space,
                ..TabEntry::new_blank()
            },
        ];
        let mut active_by_space = HashMap::new();
        active_by_space.insert(PERSONAL_SPACE_ID, personal_neighbor);
        active_by_space.insert(work_space, work_first);
        let mut tabs = TabList::from_restored_with_spaces(
            tabs,
            PERSONAL_SPACE_ID,
            Some(personal_neighbor),
            active_by_space,
        );

        assert_eq!(tabs.active_id(), Some(personal_neighbor));
        tabs.close_in_space(work_first)
            .expect("background tab should close");
        assert_eq!(tabs.active_by_space().get(&work_space), Some(&work_moved));
        assert_eq!(tabs.active_id(), Some(personal_neighbor));

        assert_eq!(
            tabs.move_to_space(work_moved, reading_space),
            Some(work_neighbor)
        );
        assert_eq!(
            tabs.active_by_space().get(&work_space),
            Some(&work_neighbor)
        );
        assert_eq!(
            tabs.active_by_space().get(&reading_space),
            Some(&work_moved)
        );
        assert_eq!(tabs.active_id(), Some(personal_neighbor));
    }
}
