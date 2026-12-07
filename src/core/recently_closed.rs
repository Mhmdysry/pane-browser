use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::address::fallback_title;

pub const MAX_RECENTLY_CLOSED: usize = 25;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClosedTabRecord {
    pub url: String,
    pub title: String,
    pub space_id: Uuid,
    #[serde(default)]
    pub closed_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RecentlyClosedStack {
    pub entries: VecDeque<ClosedTabRecord>,
}

impl RecentlyClosedStack {
    pub fn push(&mut self, url: &str, title: &str, space_id: Uuid) {
        let url = url.trim();
        if url.is_empty() {
            return;
        }
        let resolved_title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                fallback_title(url)
            } else {
                trimmed.to_string()
            }
        };
        let closed_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.entries.push_front(ClosedTabRecord {
            url: url.to_string(),
            title: resolved_title,
            space_id,
            closed_at,
        });
        while self.entries.len() > MAX_RECENTLY_CLOSED {
            self.entries.pop_back();
        }
    }

    /// Reopens the most recently closed tab in `space_id`, falling back to any Space.
    pub fn pop_for_space_or_any(&mut self, space_id: Uuid) -> Option<ClosedTabRecord> {
        if let Some(idx) = self
            .entries
            .iter()
            .position(|entry| entry.space_id == space_id)
        {
            return self.entries.remove(idx);
        }
        self.entries.pop_front()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn latest(&self) -> Option<&ClosedTabRecord> {
        self.entries.front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_blank_urls_and_caps_history() {
        let space = Uuid::new_v4();
        let mut stack = RecentlyClosedStack::default();
        stack.push("   ", "New Tab", space);
        assert!(stack.is_empty());

        for i in 0..30 {
            stack.push(
                &format!("https://example.com/{i}"),
                &format!("Page {i}"),
                space,
            );
        }
        assert_eq!(stack.len(), MAX_RECENTLY_CLOSED);
        assert_eq!(stack.latest().unwrap().url, "https://example.com/29");
    }

    #[test]
    fn prefers_active_space_before_falling_back() {
        let space_a = Uuid::new_v4();
        let space_b = Uuid::new_v4();
        let mut stack = RecentlyClosedStack::default();
        stack.push("https://a.example", "A", space_a);
        stack.push("https://b.example", "B", space_b);

        assert_eq!(
            stack.pop_for_space_or_any(space_a).unwrap().url,
            "https://a.example"
        );
        assert_eq!(
            stack.pop_for_space_or_any(space_a).unwrap().url,
            "https://b.example"
        );
        assert!(stack.is_empty());
    }
}
