//! Explicit one-way imports. Only the selected public history/bookmark files
//! are opened. Cookies, sessions and browser credential stores stay untouched.
use super::bookmarks::{BookmarkFolder, BookmarkItem, BookmarkStore};
use super::history::{HistoryEntry, HISTORY_LIMIT};
use super::reading::web_address;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const BOOKMARK_LIMIT: usize = 50_000;
const SOURCE_BUSY: &str =
    "Close the source browser so its latest changes are saved, then try again.";
const CHROME_EPOCH: i64 = 11_644_473_600;

pub struct Profile {
    pub name: String,
    pub path: PathBuf,
}

pub fn profiles() -> Vec<Profile> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let Some(home) = dirs::home_dir() else {
        return found;
    };
    let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    let mut scan = |name: &str, root: PathBuf| {
        let dirs = fs::read_dir(&root)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .take(256)
            .map(|e| e.path());
        for path in std::iter::once(root.clone()).chain(dirs) {
            if !(path.join("places.sqlite").is_file()
                || path.join("History").is_file()
                || path.join("Bookmarks").is_file())
            {
                continue;
            }
            if !seen.insert(path.clone()) {
                continue;
            }
            let folder = path.file_name().unwrap_or_default().to_string_lossy();
            found.push(Profile {
                name: format!("{name} · {folder}"),
                path,
            });
        }
    };
    for (name, subdir) in [
        ("Chrome", "google-chrome"),
        ("Chromium", "chromium"),
        ("Chrome Beta", "google-chrome-beta"),
        ("Brave", "BraveSoftware/Brave-Browser"),
        ("Edge", "microsoft-edge"),
        ("Vivaldi", "vivaldi"),
        ("Opera", "opera"),
        ("Firefox", "mozilla/firefox"),
        ("Firefox", "mozilla/firefox/Profiles"),
        ("LibreWolf", "librewolf"),
        ("Zen", "zen"),
    ] {
        scan(name, config.join(subdir));
    }
    for (name, subdir) in [
        ("Firefox", ".mozilla/firefox"),
        ("LibreWolf", ".librewolf"),
        ("Zen", ".zen"),
        ("Firefox", "snap/firefox/common/.mozilla/firefox"),
        ("Chromium", "snap/chromium/common/chromium"),
        ("Firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"),
        (
            "Firefox",
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
        ),
        (
            "Brave",
            ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
        ),
        ("Chromium", ".var/app/org.chromium.Chromium/config/chromium"),
        ("Chrome", ".var/app/com.google.Chrome/config/google-chrome"),
    ] {
        scan(name, home.join(subdir));
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

struct SavedLink {
    folders: Vec<String>,
    title: String,
    url: String,
}

#[derive(Default)]
pub struct Import {
    links: Vec<SavedLink>,
    pub visits: Vec<HistoryEntry>,
    pub skipped: usize,
}

fn clean(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect()
}

fn address(raw: &str) -> Option<String> {
    if raw.len() > 16_384 {
        return None;
    }
    web_address(raw)
}

/// SQLite's immutable reader avoids writes to the source directory. Refuse
/// uncheckpointed data rather than accidentally skipping its newest entries.
fn database(path: &Path) -> Result<Connection, String> {
    let absolute = path
        .canonicalize()
        .map_err(|_| "No history database in this profile.")?;
    for suffix in ["-wal", "-journal"] {
        let mut other = absolute.as_os_str().to_owned();
        other.push(suffix);
        if fs::metadata(other).is_ok_and(|m| m.len() != 0) {
            return Err(SOURCE_BUSY.into());
        }
    }
    if !absolute.is_file() {
        return Err("Choose a browser profile directory.".into());
    }
    let mut uri = url::Url::from_file_path(&absolute).map_err(|_| "Invalid profile path.")?;
    uri.set_query(Some("immutable=1&mode=ro"));
    let conn = Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "The history database could not be opened.")?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .map_err(|_| "Cannot read this profile safely.")?;
    Ok(conn)
}

impl Import {
    pub fn read(path: &Path, bookmarks: bool, history: bool) -> Result<Self, String> {
        if !bookmarks && !history {
            return Err("Select bookmarks or history first.".into());
        }
        let mut data = Self::default();
        if path.join("places.sqlite").is_file() {
            let conn = database(&path.join("places.sqlite"))?;
            if bookmarks {
                data.firefox(&conn)
                    .map_err(|_| "Could not read Firefox bookmarks.")?;
            }
            if history {
                data.history(&conn, false)
                    .map_err(|_| "Could not read Firefox history.")?;
            }
        } else {
            if bookmarks {
                let file = path.join("Bookmarks");
                if !file
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024 * 1024)
                {
                    return Err("Choose a profile containing Bookmarks (up to 64 MiB), or import history only.".into());
                }
                let file = fs::read(file).map_err(|_| "Could not read Bookmarks.")?;
                let tree: Value =
                    serde_json::from_slice(&file).map_err(|_| "Invalid Chromium bookmarks.")?;
                for node in tree["roots"]
                    .as_object()
                    .ok_or("Missing Chromium bookmark folders.")?
                    .values()
                {
                    data.chromium(node, &mut Vec::new());
                }
            }
            if history {
                let conn = database(&path.join("History"))?;
                data.history(&conn, true)
                    .map_err(|_| "Could not read Chromium history.")?;
            }
        }
        Ok(data)
    }

    pub fn link_count(&self) -> usize {
        self.links.len()
    }

    fn add_link(&mut self, folders: &[String], title: &str, raw: &str) {
        if let Some(url) = address(raw).filter(|_| self.links.len() < BOOKMARK_LIMIT) {
            self.links.push(SavedLink {
                folders: folders.to_vec(),
                title: clean(title),
                url,
            });
        } else {
            self.skipped += 1;
        }
    }

    fn chromium(&mut self, node: &Value, folders: &mut Vec<String>) {
        let name = node["name"].as_str().unwrap_or("");
        if let Some(raw) = node["url"].as_str() {
            self.add_link(folders, name, raw);
        } else if let Some(children) = node["children"].as_array() {
            let name = clean(name);
            let nested = !name.is_empty() && folders.len() < 32;
            if nested {
                folders.push(name);
            }
            for child in children {
                self.chromium(child, folders);
            }
            if nested {
                folders.pop();
            }
        }
    }

    fn firefox(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let mut stmt = conn.prepare(
            "SELECT id, parent, coalesce(title, '') FROM moz_bookmarks WHERE type = 2 LIMIT 50000",
        )?;
        let folders: HashMap<i64, (i64, String)> = stmt
            .query_map([], |row| {
                Ok((row.get(0)?, (row.get(1)?, clean(&row.get::<_, String>(2)?))))
            })?
            .collect::<Result<_, _>>()?;
        let mut stmt = conn.prepare(
            "SELECT b.parent, coalesce(b.title, p.title, ''), p.url
            FROM moz_bookmarks AS b JOIN moz_places AS p ON b.fk=p.id
            WHERE b.type=1 ORDER BY b.parent,b.position LIMIT 50000",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let mut id = row.get(0)?;
            let mut chain = vec![];
            let mut seen = HashSet::new();
            while let Some((parent, name)) = folders.get(&id) {
                if !seen.insert(id) || seen.len() > 32 {
                    break;
                }
                if !name.is_empty() {
                    chain.push(name.clone());
                }
                id = *parent;
            }
            chain.reverse();
            self.add_link(&chain, &row.get::<_, String>(1)?, &row.get::<_, String>(2)?);
        }
        Ok(())
    }

    fn history(&mut self, conn: &Connection, chromium: bool) -> rusqlite::Result<()> {
        let query = if chromium {
            "SELECT url, coalesce(title,''), visit_count, last_visit_time FROM urls
            WHERE last_visit_time > 0 AND hidden=0 ORDER BY last_visit_time DESC LIMIT ?"
        } else {
            "SELECT url, coalesce(title,''), visit_count, last_visit_date FROM moz_places
            WHERE last_visit_date > 0 AND hidden=0 ORDER BY last_visit_date DESC LIMIT ?"
        };
        let mut stmt = conn.prepare(query)?;
        let mut rows = stmt.query([HISTORY_LIMIT as i64])?;
        while let Some(row) = rows.next()? {
            let time = row.get::<_, i64>(3)? / 1_000_000 - if chromium { CHROME_EPOCH } else { 0 };
            let Some(url) = address(&row.get::<_, String>(0)?).filter(|_| time > 0) else {
                self.skipped += 1;
                continue;
            };
            let title = clean(&row.get::<_, String>(1)?);
            self.visits.push(HistoryEntry {
                title: if title.is_empty() { url.clone() } else { title },
                url,
                visit_count: row.get::<_, i64>(2)?.clamp(1, i64::from(u32::MAX)) as u32,
                last_visited: time as u64,
            });
        }
        Ok(())
    }

    pub fn add_bookmarks(&self, store: &mut BookmarkStore, now: u64) -> usize {
        let before = store.items.len();
        let mut seen: HashSet<_> = store.items.iter().filter_map(|b| address(&b.url)).collect();
        let mut folders: HashMap<_, _> = store
            .folders
            .iter()
            .map(|f| ((f.parent_id, f.name.clone()), f.id))
            .collect();
        for link in &self.links {
            if !seen.insert(link.url.clone()) {
                continue;
            }
            let mut parent_id = None;
            for name in &link.folders {
                let key = (parent_id, name.clone());
                let id = *folders.entry(key).or_insert_with(|| {
                    let id = Uuid::new_v4();
                    store.folders.push(BookmarkFolder {
                        id,
                        name: name.clone(),
                        parent_id,
                        created_at: now,
                    });
                    id
                });
                parent_id = Some(id);
            }
            store.items.push(BookmarkItem {
                id: Uuid::new_v4(),
                title: if link.title.is_empty() {
                    link.url.clone()
                } else {
                    link.title.clone()
                },
                url: link.url.clone(),
                folder_id: parent_id,
                created_at: now,
            });
        }
        store.items.len() - before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::history::{HistoryFilter, HistoryStore};

    #[test]
    fn chromium_folders_history_and_repeated_imports() {
        let path = std::env::temp_dir().join(format!("pane profile #{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"name":"Bar","children":[
            {"name":"Work","children":[{"name":"Test","url":"https://example.org"}]},
            {"name":"Duplicate","url":"https://example.org/"},
            {"name":"Script","url":"javascript:alert(1)"}
        ]}}}"#,
        )
        .unwrap();
        let db = path.join("History");
        Connection::open(&db).unwrap().execute_batch("CREATE TABLE urls (url TEXT,title TEXT,visit_count INT,last_visit_time INT,hidden INT);
            INSERT INTO urls VALUES ('https://example.org', 'Page', 3, 13344473600123456, 0),
            ('file:///local', 'Private', 1, 13344473600123456, 0);").unwrap();
        let original = fs::read(&db).unwrap();
        let data = Import::read(&path, true, true).unwrap();
        assert_eq!(data.skipped, 2);
        assert_eq!(data.visits.len(), 1);
        assert_eq!(data.visits[0].last_visited, 1_700_000_000);
        let mut store = BookmarkStore::default();
        assert_eq!(data.add_bookmarks(&mut store, 1), 1);
        assert_eq!(data.add_bookmarks(&mut store, 2), 0);
        assert_eq!(store.folders.len(), 2);
        assert_eq!(store.folders[1].parent_id, Some(store.folders[0].id));
        let mut history = HistoryStore::default();
        assert_eq!(history.merge_import(data.visits.clone()), 1);
        assert_eq!(history.merge_import(data.visits), 0);
        assert_eq!(
            history.filtered("", HistoryFilter::All, 0)[0].visit_count,
            3
        );
        assert_eq!(fs::read(db).unwrap(), original);
        fs::write(path.join("History-wal"), "pending").unwrap();
        assert!(Import::read(&path, false, true).is_err());
        assert!(Import::read(&path, true, false).unwrap().visits.is_empty());
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn firefox_folders_and_microseconds_are_preserved() {
        let path = std::env::temp_dir().join(format!("pane-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Connection::open(path.join("places.sqlite")).unwrap().execute_batch("
        CREATE TABLE moz_places(id INT,title TEXT,url TEXT,visit_count INT,last_visit_date INT, hidden INT);
        CREATE TABLE moz_bookmarks(id INT,parent INT,type INT,title TEXT,fk INT,position INT);
        INSERT INTO moz_places VALUES (21,'Visit','https://example.org/a',5,1710000000123456,0);
        INSERT INTO moz_bookmarks VALUES (3,0,2,'Toolbar',NULL,0),(4,3,1,'My title',21,1);").unwrap();
        let data = Import::read(&path, true, true).unwrap();
        assert_eq!(data.links[0].folders, ["Toolbar"]);
        assert_eq!(data.links[0].title, "My title");
        assert_eq!(data.visits[0].last_visited, 1_710_000_000);
        assert_eq!(data.visits[0].title, "Visit");
        assert_eq!(Import::read(&path, false, true).unwrap().link_count(), 0);
        fs::remove_dir_all(path).unwrap();
    }
}
