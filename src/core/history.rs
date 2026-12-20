use std::fs;
use std::io;
use std::path::Path;
use std::{cmp::Ordering, collections::HashMap};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::address::normalized_host;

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
pub struct TopSite {
    pub url: String,
    pub title: String,
    pub host: String,
    pub visit_count: u32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryFilter {
    All,
    Day,
    Week,
    Month,
    Older,
    Frequent,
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

    pub fn top_sites(&self, limit: usize) -> Vec<TopSite> {
        #[derive(Clone)]
        struct SiteAggregate {
            total_visits: u32,
            representative: HistoryEntry,
        }

        let mut by_host: HashMap<String, SiteAggregate> = HashMap::new();
        for entry in &self.entries {
            let Some(host) = normalized_host(&entry.url) else {
                continue;
            };
            let aggregate = by_host.entry(host).or_insert_with(|| SiteAggregate {
                total_visits: 0,
                representative: entry.clone(),
            });
            aggregate.total_visits = aggregate.total_visits.saturating_add(entry.visit_count);
            let representative = &aggregate.representative;
            let order = entry
                .visit_count
                .cmp(&representative.visit_count)
                .then_with(|| entry.last_visited.cmp(&representative.last_visited))
                .then_with(|| representative.url.len().cmp(&entry.url.len()));
            if order == Ordering::Greater {
                aggregate.representative = entry.clone();
            }
        }

        let mut sites: Vec<_> = by_host
            .into_iter()
            .map(|(host, aggregate)| {
                (
                    TopSite {
                        url: aggregate.representative.url,
                        title: aggregate.representative.title,
                        host,
                        visit_count: aggregate.total_visits,
                    },
                    aggregate.representative.last_visited,
                )
            })
            .collect();
        sites.sort_by(|(left, left_last), (right, right_last)| {
            right
                .visit_count
                .cmp(&left.visit_count)
                .then_with(|| right_last.cmp(left_last))
                .then_with(|| left.host.cmp(&right.host))
        });
        sites.truncate(limit);
        sites.into_iter().map(|(site, _)| site).collect()
    }

    pub fn filtered(&self, query: &str, filter: HistoryFilter, now: u64) -> Vec<&HistoryEntry> {
        let query = query.trim().to_lowercase();
        let mut matches: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                let age = now.saturating_sub(entry.last_visited);
                let in_range = match filter {
                    HistoryFilter::All => true,
                    HistoryFilter::Day => age < 86_400,
                    HistoryFilter::Week => age < 7 * 86_400,
                    HistoryFilter::Month => age < 30 * 86_400,
                    HistoryFilter::Older => age >= 30 * 86_400,
                    HistoryFilter::Frequent => entry.visit_count >= 3,
                };
                in_range && matches_query(&query, &entry.url, &entry.title)
            })
            .collect();
        matches.sort_unstable_by_key(|e| std::cmp::Reverse(e.last_visited));
        matches
    }

    /// Re-importing the same browser snapshot must not multiply visit counts.
    pub fn merge_import(&mut self, visits: Vec<HistoryEntry>) -> usize {
        let mut indices: HashMap<String, usize> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.url.clone(), i))
            .collect();
        let mut changed = std::collections::HashSet::new();
        for visit in visits {
            let Some(&idx) = indices.get(&visit.url) else {
                indices.insert(visit.url.clone(), self.entries.len());
                changed.insert(visit.url.clone());
                self.entries.push(visit);
                continue;
            };
            let entry = &mut self.entries[idx];
            if entry.last_visited < visit.last_visited {
                entry.last_visited = visit.last_visited;
                entry.title = visit.title;
                changed.insert(visit.url.clone());
            }
            if visit.visit_count > entry.visit_count {
                entry.visit_count = visit.visit_count;
                changed.insert(visit.url);
            }
        }
        self.trim_to_limit();
        self.entries
            .iter()
            .filter(|e| changed.contains(&e.url))
            .count()
    }

    pub fn forget(&mut self, url: &str) {
        self.entries.retain(|e| e.url != url);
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
    fn search_filter_sort_and_forget_individual_urls() {
        let now = 4_000_000;
        let mut store = HistoryStore::default();
        for _ in 0..3 {
            store.record_visit("https://old.test/", "Older", now - 30 * 86_400);
        }
        store.record_visit("https://one.test/a", "Needle", now - 86_400);
        store.record_visit("https://one.test/b", "New", now);
        assert_eq!(
            store.filtered("one.TEST", HistoryFilter::All, now)[0].title,
            "New"
        );
        assert_eq!(
            store.filtered(" needLE ", HistoryFilter::Week, now).len(),
            1
        );
        assert_eq!(store.filtered("", HistoryFilter::Day, now).len(), 1);
        assert_eq!(store.filtered("", HistoryFilter::Month, now).len(), 2);
        assert_eq!(
            store.filtered("", HistoryFilter::Frequent, now),
            store.filtered("", HistoryFilter::Older, now)
        );
        store.forget("https://one.test/a");
        assert!(store.filtered("needle", HistoryFilter::All, now).is_empty());
        assert_eq!(store.filtered("one.test", HistoryFilter::All, now).len(), 1);
    }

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

    #[test]
    fn top_sites_deduplicates_by_host_and_ranks_by_visits() {
        let mut history = HistoryStore {
            entries: vec![
                HistoryEntry {
                    url: "https://www.example.com/".into(),
                    title: "Example Root".into(),
                    visit_count: 3,
                    last_visited: 30,
                },
                HistoryEntry {
                    url: "https://example.com/a/long/path".into(),
                    title: "Example Deep".into(),
                    visit_count: 3,
                    last_visited: 30,
                },
                HistoryEntry {
                    url: "https://youtube.com/watch?v=abc".into(),
                    title: "Video".into(),
                    visit_count: 8,
                    last_visited: 20,
                },
                HistoryEntry {
                    url: "https://alpha.com/".into(),
                    title: "Alpha".into(),
                    visit_count: 6,
                    last_visited: 30,
                },
                HistoryEntry {
                    url: "file:///tmp/page".into(),
                    title: "Local".into(),
                    visit_count: 100,
                    last_visited: 100,
                },
            ],
        };
        let sites = history.top_sites(10);
        assert_eq!(sites.len(), 3);
        assert_eq!(sites[0].host, "youtube.com");
        assert_eq!(sites[0].visit_count, 8);
        assert_eq!(sites[1].host, "alpha.com");
        assert_eq!(sites[2].host, "example.com");
        assert_eq!(sites[2].visit_count, 6);
        assert_eq!(sites[2].url, "https://www.example.com/");
        history.clear();
        assert!(history.top_sites(10).is_empty());
    }
}
