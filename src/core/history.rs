use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const HISTORY_LIMIT: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub last_visited: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTab {
    pub id: Uuid,
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestionKind {
    OpenTab(Uuid),
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub kind: SuggestionKind,
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryStore {
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        let mut history: Self = serde_json::from_slice(&bytes).unwrap_or_default();
        history.trim_to_limit();
        history
    }

    pub fn record_visit(&mut self, url: &str, title: &str, now_unix: u64) {
        let scheme = url.get(..url.find(':').unwrap_or(0)).unwrap_or("");
        if url.is_empty()
            || scheme.eq_ignore_ascii_case("about")
            || scheme.eq_ignore_ascii_case("file")
        {
            return;
        }

        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.url == url) {
            entry.visit_count = entry.visit_count.saturating_add(1);
            entry.title = title.to_string();
            entry.last_visited = now_unix;
        } else {
            self.entries.push(HistoryEntry {
                url: url.to_string(),
                title: title.to_string(),
                visit_count: 1,
                last_visited: now_unix,
            });
        }

        self.trim_to_limit();
    }

    fn trim_to_limit(&mut self) {
        if self.entries.len() > HISTORY_LIMIT {
            self.entries.sort_by_key(|entry| entry.last_visited);
            let excess = self.entries.len() - HISTORY_LIMIT;
            self.entries.drain(..excess);
        }
    }

    pub fn suggest(&self, query: &str, open_tabs: &[OpenTab], limit: usize) -> Vec<Suggestion> {
        if query.trim().is_empty() || limit == 0 {
            return Vec::new();
        }
        let query = query.to_lowercase();
        let mut ranked = Vec::new();

        for (index, tab) in open_tabs.iter().enumerate() {
            if matches_query(&query, &tab.url, &tab.title) {
                ranked.push((
                    i64::MAX - index as i64,
                    Suggestion {
                        kind: SuggestionKind::OpenTab(tab.id),
                        url: tab.url.clone(),
                        title: tab.title.clone(),
                    },
                ));
            }
        }

        for entry in &self.entries {
            if matches_query(&query, &entry.url, &entry.title) {
                let age = now_unix().saturating_sub(entry.last_visited);
                let recency = match age {
                    0..=86_400 => 3_000,
                    86_401..=604_800 => 2_000,
                    604_801..=2_592_000 => 1_000,
                    _ => 0,
                };
                let prefix_bonus = if entry.url.to_lowercase().starts_with(&query)
                    || entry.title.to_lowercase().starts_with(&query)
                {
                    5_000
                } else {
                    0
                };
                let score =
                    i64::from(entry.visit_count.min(100_000)) * 100 + recency + prefix_bonus;
                ranked.push((
                    score,
                    Suggestion {
                        kind: SuggestionKind::History,
                        url: entry.url.clone(),
                        title: entry.title.clone(),
                    },
                ));
            }
        }

        ranked.sort_by(|(left_score, left), (right_score, right)| {
            right_score
                .cmp(left_score)
                .then_with(|| left.title.cmp(&right.title))
                .then_with(|| left.url.cmp(&right.url))
        });

        let mut seen = std::collections::HashSet::new();
        ranked
            .into_iter()
            .filter_map(|(_, suggestion)| seen.insert(suggestion.url.clone()).then_some(suggestion))
            .take(limit)
            .collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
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
}

fn matches_query(query: &str, url: &str, title: &str) -> bool {
    url.to_lowercase().contains(query) || title.to_lowercase().contains(query)
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_deduplicates_visits_and_ignores_local_pages() {
        let mut history = HistoryStore::default();
        history.record_visit("about:blank", "Blank", 1);
        history.record_visit("file:///tmp/x", "File", 2);
        history.record_visit("https://example.com", "Old", 3);
        history.record_visit("https://example.com", "Example", 4);

        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].title, "Example");
        assert_eq!(history.entries[0].visit_count, 2);
        assert_eq!(history.entries[0].last_visited, 4);
    }

    #[test]
    fn history_saves_and_loads_atomically() {
        let dir = std::env::temp_dir().join(format!("pane-history-{}", Uuid::new_v4()));
        let path = dir.join("history.json");
        let mut history = HistoryStore::default();
        history.record_visit("https://example.com", "Example", 42);

        history.save(&path).expect("history should save");
        assert_eq!(HistoryStore::load(&path), history);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn suggestions_rank_matching_open_tabs_and_frequent_history() {
        let tab = OpenTab {
            id: Uuid::new_v4(),
            url: "https://example.com".into(),
            title: "Example".into(),
        };
        let mut history = HistoryStore::default();
        for _ in 0..5 {
            history.record_visit("https://example.org", "Example Org", 100);
        }
        history.record_visit("https://other.test", "Unrelated", 100);

        let suggestions = history.suggest("exam", std::slice::from_ref(&tab), 10);
        assert_eq!(suggestions.len(), 2);
        assert_eq!(suggestions[0].kind, SuggestionKind::OpenTab(tab.id));
        assert_eq!(suggestions[1].url, "https://example.org");
    }

    #[test]
    fn evicts_oldest_entries_above_limit() {
        let mut history = HistoryStore::default();
        for index in 0..=HISTORY_LIMIT {
            history.record_visit(&format!("https://example{index}.com"), "", index as u64);
        }

        assert_eq!(history.entries.len(), HISTORY_LIMIT);
        assert!(!history
            .entries
            .iter()
            .any(|entry| entry.url == "https://example0.com"));
    }
}
