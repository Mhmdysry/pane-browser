use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::core::address::fallback_title;
use crate::core::session::data_dir;

pub const BOOKMARKS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookmarkFolder {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookmarkItem {
    pub id: Uuid,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BookmarkStore {
    pub version: u32,
    pub folders: Vec<BookmarkFolder>,
    pub items: Vec<BookmarkItem>,
}

impl Default for BookmarkStore {
    fn default() -> Self {
        Self {
            version: BOOKMARKS_VERSION,
            folders: Vec::new(),
            items: Vec::new(),
        }
    }
}

impl BookmarkStore {
    pub fn bookmarks_path() -> PathBuf {
        data_dir().join("bookmarks.json")
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                eprintln!("pane: failed to parse bookmarks: {err}");
                Self::default()
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                eprintln!("pane: failed to read bookmarks: {err}");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_vec_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(tmp, path)
    }

    pub fn add_folder(&mut self, name: &str, parent_id: Option<Uuid>) -> Option<Uuid> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let parent_id = parent_id.filter(|pid| self.folders.iter().any(|f| f.id == *pid));
        let id = Uuid::new_v4();
        self.folders.push(BookmarkFolder {
            id,
            name: name.to_string(),
            parent_id,
            created_at: unix_now(),
        });
        Some(id)
    }

    pub fn rename_folder(&mut self, id: Uuid, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        folder.name = name.to_string();
        true
    }

    pub fn delete_folder(&mut self, id: Uuid) -> bool {
        let Some(pos) = self.folders.iter().position(|f| f.id == id) else {
            return false;
        };
        let parent_id = self.folders[pos].parent_id;
        self.folders.remove(pos);
        for folder in &mut self.folders {
            if folder.parent_id == Some(id) {
                folder.parent_id = parent_id;
            }
        }
        for item in &mut self.items {
            if item.folder_id == Some(id) {
                item.folder_id = parent_id;
            }
        }
        true
    }

    pub fn add_bookmark(
        &mut self,
        title: &str,
        url: &str,
        folder_id: Option<Uuid>,
    ) -> Result<Uuid, &'static str> {
        let url = validate_bookmark_url(url)?;
        let folder_id = folder_id.filter(|fid| self.folders.iter().any(|f| f.id == *fid));
        let resolved_title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                fallback_title(&url)
            } else {
                trimmed.to_string()
            }
        };
        let id = Uuid::new_v4();
        self.items.push(BookmarkItem {
            id,
            title: resolved_title,
            url,
            folder_id,
            created_at: unix_now(),
        });
        Ok(id)
    }

    pub fn update_bookmark(
        &mut self,
        id: Uuid,
        title: &str,
        url: &str,
        folder_id: Option<Uuid>,
    ) -> Result<(), &'static str> {
        let url = validate_bookmark_url(url)?;
        let folder_id = folder_id.filter(|fid| self.folders.iter().any(|f| f.id == *fid));
        let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
            return Err("Bookmark not found.");
        };
        item.title = {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                fallback_title(&url)
            } else {
                trimmed.to_string()
            }
        };
        item.url = url;
        item.folder_id = folder_id;
        Ok(())
    }

    pub fn remove_bookmark(&mut self, id: Uuid) -> bool {
        let len_before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != len_before
    }

    pub fn find_by_url(&self, url: &str) -> Option<&BookmarkItem> {
        let normalized = normalize_compare_url(url)?;
        self.items
            .iter()
            .find(|item| normalize_compare_url(&item.url).as_deref() == Some(normalized.as_str()))
    }

    pub fn toggle_bookmark(&mut self, title: &str, url: &str) -> Result<bool, &'static str> {
        if let Some(existing_id) = self.find_by_url(url).map(|item| item.id) {
            self.remove_bookmark(existing_id);
            Ok(false)
        } else {
            self.add_bookmark(title, url, None)?;
            Ok(true)
        }
    }

    pub fn search(&self, query: &str, folder_filter: Option<Option<Uuid>>) -> Vec<&BookmarkItem> {
        let q = query.trim().to_ascii_lowercase();
        let mut results: Vec<&BookmarkItem> = self
            .items
            .iter()
            .filter(|item| match folder_filter {
                Some(target) => item.folder_id == target,
                None => true,
            })
            .filter(|item| {
                q.is_empty()
                    || item.title.to_ascii_lowercase().contains(&q)
                    || item.url.to_ascii_lowercase().contains(&q)
            })
            .collect();
        results.sort_by_key(|item| std::cmp::Reverse(item.created_at));
        results
    }

    pub fn folder_name(&self, folder_id: Option<Uuid>) -> Option<&str> {
        let id = folder_id?;
        self.folders
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.name.as_str())
    }

    pub fn export_netscape_html(&self) -> String {
        let mut out = String::from(
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
             <!-- This is an automatically generated file.\n\
                  It will be read and overwritten.\n\
                  DO NOT EDIT! -->\n\
             <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
             <TITLE>Bookmarks</TITLE>\n\
             <H1>Pane Bookmarks</H1>\n\
             <DL><p>\n",
        );
        self.write_html_level(&mut out, None, 1);
        out.push_str("</DL><p>\n");
        out
    }

    fn write_html_level(&self, out: &mut String, parent_id: Option<Uuid>, depth: usize) {
        let indent = "    ".repeat(depth);
        for item in self.items.iter().filter(|i| i.folder_id == parent_id) {
            out.push_str(&format!(
                "{indent}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                escape_html(&item.url),
                item.created_at,
                escape_html(&item.title),
            ));
        }
        for folder in self.folders.iter().filter(|f| f.parent_id == parent_id) {
            out.push_str(&format!(
                "{indent}<DT><H3 ADD_DATE=\"{}\">{}</H3>\n{indent}<DL><p>\n",
                folder.created_at,
                escape_html(&folder.name),
            ));
            self.write_html_level(out, Some(folder.id), depth + 1);
            out.push_str(&format!("{indent}</DL><p>\n"));
        }
    }

    pub fn import_netscape_html(&mut self, html: &str) -> usize {
        let mut imported = 0usize;
        let mut folder_stack: Vec<Option<Uuid>> = Vec::new();
        let mut pending_folder: Option<Uuid> = None;

        for raw_line in html.lines() {
            let line = raw_line.trim();
            let lower = line.to_ascii_lowercase();

            if lower.contains("<dl") {
                let target = pending_folder
                    .take()
                    .or_else(|| folder_stack.last().copied().flatten());
                folder_stack.push(target);
            }

            if let Some(folder_name) = extract_tag_text(line, "<h3", "</h3>") {
                let clean = unescape_html(&folder_name);
                let parent = folder_stack.last().copied().flatten();
                pending_folder = self.ensure_folder(&clean, parent);
            } else if let Some((href, title)) = extract_anchor(line) {
                let url = unescape_html(&href);
                let title = unescape_html(&title);
                let current_folder = folder_stack.last().copied().flatten();
                if let Ok(valid_url) = validate_bookmark_url(&url) {
                    let already_in_folder = self.items.iter().any(|existing| {
                        existing.folder_id == current_folder
                            && normalize_compare_url(&existing.url).as_deref()
                                == normalize_compare_url(&valid_url).as_deref()
                    });
                    if !already_in_folder
                        && self
                            .add_bookmark(&title, &valid_url, current_folder)
                            .is_ok()
                    {
                        imported += 1;
                    }
                }
            }

            if lower.contains("</dl>") && !folder_stack.is_empty() {
                folder_stack.pop();
            }
        }
        imported
    }

    fn ensure_folder(&mut self, name: &str, parent_id: Option<Uuid>) -> Option<Uuid> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return parent_id;
        }
        if let Some(existing) = self
            .folders
            .iter()
            .find(|f| f.parent_id == parent_id && f.name.eq_ignore_ascii_case(trimmed))
        {
            return Some(existing.id);
        }
        self.add_folder(trimmed, parent_id)
    }
}

pub fn validate_bookmark_url(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a URL.");
    }
    let parsed =
        Url::parse(trimmed).map_err(|_| "Enter a valid http://, https://, or pane:// URL.")?;
    match parsed.scheme() {
        "http" | "https" => {
            if parsed.host_str().is_none() {
                return Err("Bookmark URL must include a host.");
            }
            Ok(parsed.to_string())
        }
        "pane" => Ok(parsed.to_string()),
        _ => Err("Only http://, https://, and pane:// bookmarks are supported."),
    }
}

fn normalize_compare_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    Some(parsed.as_str().trim_end_matches('/').to_ascii_lowercase())
}

fn extract_tag_text(line: &str, open_prefix: &str, close_tag: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let start_idx = lower.find(open_prefix)?;
    let gt_rel = lower[start_idx..].find('>')?;
    let content_start = start_idx + gt_rel + 1;
    let end_rel = lower[content_start..].find(close_tag)?;
    Some(
        line[content_start..content_start + end_rel]
            .trim()
            .to_string(),
    )
}

fn extract_anchor(line: &str) -> Option<(String, String)> {
    let lower = line.to_ascii_lowercase();
    let a_start = lower.find("<a ")?;
    let gt_rel = lower[a_start..].find('>')?;
    let attrs = &line[a_start..a_start + gt_rel];
    let attrs_lower = &lower[a_start..a_start + gt_rel];
    let href_idx = attrs_lower.find("href=")?;
    let after_eq = attrs[href_idx + 5..].trim_start();
    let quote = after_eq.chars().next()?;
    let href = if quote == '"' || quote == '\'' {
        let rest = &after_eq[1..];
        let end = rest.find(quote)?;
        rest[..end].to_string()
    } else {
        after_eq
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let content_start = a_start + gt_rel + 1;
    let close_rel = lower[content_start..].find("</a>")?;
    let title = line[content_start..content_start + close_rel]
        .trim()
        .to_string();
    Some((href, title))
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn unescape_html(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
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
    fn netscape_html_round_trip_preserves_nested_folders_and_skips_unsafe_urls() {
        let mut store = BookmarkStore::default();
        let dev = store.add_folder("Dev & Docs", None).unwrap();
        let rust = store.add_folder("Rust", Some(dev)).unwrap();
        store
            .add_bookmark(
                "The Rust Book",
                "https://doc.rust-lang.org/book/",
                Some(rust),
            )
            .unwrap();
        store
            .add_bookmark("Pane Shield", "pane://shield", None)
            .unwrap();

        let html = store.export_netscape_html();
        assert!(html.contains("Dev &amp; Docs"));

        let mut imported = BookmarkStore::default();
        let injected = format!("{html}\n<DT><A HREF=\"javascript:alert(1)\">XSS</A>\n");
        let count = imported.import_netscape_html(&injected);
        assert_eq!(count, 2);
        assert_eq!(imported.folders.len(), 2);
        assert!(imported
            .folders
            .iter()
            .any(|f| f.name == "Dev & Docs" && f.parent_id.is_none()));
        assert!(imported
            .find_by_url("https://doc.rust-lang.org/book")
            .is_some());
        assert!(imported.find_by_url("javascript:alert(1)").is_none());

        // Re-importing the exact same HTML does not create duplicates.
        assert_eq!(imported.import_netscape_html(&html), 0);
    }

    #[test]
    fn search_and_folder_delete_reparent_cleanly() {
        let mut store = BookmarkStore::default();
        let parent = store.add_folder("Work", None).unwrap();
        let child = store.add_folder("Specs", Some(parent)).unwrap();
        let id = store
            .add_bookmark("Example", "https://example.com/a", Some(child))
            .unwrap();
        assert_eq!(store.search("example", None).len(), 1);
        assert!(store.delete_folder(child));
        let item = store.items.iter().find(|i| i.id == id).unwrap();
        assert_eq!(item.folder_id, Some(parent));
    }
}
