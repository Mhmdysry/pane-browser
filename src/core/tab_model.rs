use uuid::Uuid;

use crate::core::address::fallback_title;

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
}

impl TabEntry {
    pub fn new_blank() -> Self {
        Self {
            id: Uuid::new_v4(),
            url: String::new(),
            title: "New Tab".to_string(),
            is_built: false,
            is_loading: false,
        }
    }

    pub fn new_with_url(url: String, title: Option<String>, is_built: bool) -> Self {
        let resolved_title = title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| fallback_title(&url));
        Self {
            id: Uuid::new_v4(),
            url,
            title: resolved_title,
            is_built,
            is_loading: false,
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

/// Ordered list of tabs for the prototype's single window.
#[derive(Debug, Default)]
pub struct TabList {
    tabs: Vec<TabEntry>,
    active_id: Option<Uuid>,
}

impl TabList {
    pub fn from_restored(tabs: Vec<TabEntry>, active_id: Option<Uuid>) -> Self {
        let mut list = Self {
            tabs,
            active_id: None,
        };
        if list.tabs.is_empty() {
            let blank = TabEntry::new_blank();
            let id = blank.id;
            list.tabs.push(blank);
            list.active_id = Some(id);
            return list;
        }
        if let Some(id) = active_id {
            if list.tabs.iter().any(|t| t.id == id) {
                list.active_id = Some(id);
                return list;
            }
        }
        list.active_id = list.tabs.first().map(|t| t.id);
        list
    }

    pub fn tabs(&self) -> &[TabEntry] {
        &self.tabs
    }

    pub fn active_id(&self) -> Option<Uuid> {
        self.active_id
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
        self.tabs.push(tab);
        if select || self.active_id.is_none() {
            self.active_id = Some(id);
        }
        id
    }

    pub fn select(&mut self, id: Uuid) -> bool {
        if self.tabs.iter().any(|t| t.id == id) {
            self.active_id = Some(id);
            true
        } else {
            false
        }
    }

    pub fn select_index(&mut self, index: usize) -> Option<Uuid> {
        let id = self.tabs.get(index)?.id;
        self.active_id = Some(id);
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

    /// Removes `id` and picks a sensible neighbor if the active tab was closed.
    /// Always guarantees at least one tab remains (creates a blank tab if the last one closed).
    pub fn close(&mut self, id: Uuid) -> Option<TabEntry> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let removed = self.tabs.remove(idx);

        if self.tabs.is_empty() {
            let fresh = TabEntry::new_blank();
            let fresh_id = fresh.id;
            self.tabs.push(fresh);
            self.active_id = Some(fresh_id);
        } else if self.active_id == Some(id) {
            let next_idx = idx.min(self.tabs.len() - 1);
            self.active_id = Some(self.tabs[next_idx].id);
        }

        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_tabs_remain_unbuilt_and_pick_saved_active() {
        let t1 = TabEntry::new_with_url("https://example.com".into(), Some("Example".into()), false);
        let t2 = TabEntry::new_with_url("https://youtube.com".into(), Some("YouTube".into()), false);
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
}
