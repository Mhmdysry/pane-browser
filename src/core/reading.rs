//! The offline reader only renders plain text. A saved page cannot run scripts,
//! contact trackers or silently fetch a live copy when opened.
use crate::core::session::data_dir;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Article {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub saved: u64,
    pub read: bool,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ReadingList {
    pub articles: Vec<Article>,
    #[serde(skip)]
    dir: PathBuf,
}

pub fn web_address(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.to_string())
}

impl ReadingList {
    pub fn open() -> io::Result<Self> {
        Self::load(data_dir().join("reading"))
    }

    fn load(dir: PathBuf) -> io::Result<Self> {
        let mut list: Self = match fs::read(dir.join("index.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e),
        };
        list.dir = dir;
        Ok(list)
    }

    fn save(&self) -> io::Result<()> {
        let tmp = self.dir.join("index.json.tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, self.dir.join("index.json"))
    }

    pub fn store(&mut self, url: &str, title: &str, text: &str, now: u64) -> io::Result<()> {
        let url = web_address(url)
            .ok_or_else(|| io::Error::other("Only regular web pages can be saved."))?;
        if text.trim().is_empty() || text.len() > 8 * 1024 * 1024 {
            return Err(io::Error::other(
                "This page has no readable text or exceeds 8 MiB.",
            ));
        }
        fs::create_dir_all(&self.dir)?;
        let id = Uuid::new_v4();
        let file = self.file(id);
        fs::write(&file, text.trim())?;
        let mut next = self.clone();
        let old = next.articles.iter().find(|a| a.url == url).map(|a| a.id);
        next.articles.retain(|a| a.url != url);
        next.articles.insert(
            0,
            Article {
                id,
                url,
                title: title.chars().take(512).collect(),
                saved: now,
                read: false,
            },
        );
        if let Err(err) = next.save() {
            let _ = fs::remove_file(file);
            return Err(err);
        }
        *self = next;
        if let Some(old) = old {
            let _ = fs::remove_file(self.file(old));
        }
        Ok(())
    }
    fn file(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("{id}.txt"))
    }
    pub fn read(&mut self, id: Uuid) -> io::Result<String> {
        let file = self.file(id);
        let article = self
            .articles
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| io::Error::other("This article was removed."))?;
        let text = fs::read_to_string(file)?;
        article.read = true;
        self.save()?;
        Ok(text)
    }
    pub fn remove(&mut self, id: Uuid) -> io::Result<()> {
        let mut next = self.clone();
        next.articles.retain(|a| a.id != id);
        next.save()?;
        *self = next;
        match fs::remove_file(self.file(id)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_round_trip_and_replacement() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let mut list = ReadingList::load(dir.clone()).unwrap();
        list.store("https://example.org", "One", "Hello", 1)
            .unwrap();
        let original = list.articles[0].id;
        list.store("https://example.org/", "Two", "Offline ✓", 2)
            .unwrap();
        assert!(!list.file(original).exists());
        let mut loaded = ReadingList::load(dir.clone()).unwrap();
        assert_eq!(loaded.articles.len(), 1);
        let id = loaded.articles[0].id;
        assert_eq!(loaded.read(id).unwrap(), "Offline ✓");
        assert!(ReadingList::load(dir.clone()).unwrap().articles[0].read);
        loaded.remove(id).unwrap();
        assert!(loaded.articles.is_empty() && !loaded.file(id).exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn approved_link_schemes_only() {
        for raw in [
            "file:///tmp/abc",
            "javascript:alert(1)",
            "data:text/plain,abc",
            "https://a:b@example.org",
            "pane://vault",
        ] {
            assert!(web_address(raw).is_none());
        }
        assert_eq!(
            web_address("https://EXAMPLE.ORG").unwrap(),
            "https://example.org/"
        );
    }
}
