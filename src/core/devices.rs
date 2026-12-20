//! One snapshot per device, transported by a folder the user already syncs.
//! Consent and identity are local only, outside settings exports and backups.
use super::reading::web_address;
use super::session::data_dir;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const TTL: u64 = 7 * 86_400;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TABS: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sharing {
    pub folder: PathBuf,
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
}

impl Default for Sharing {
    fn default() -> Self {
        let id = Uuid::new_v4();
        Self {
            folder: PathBuf::new(),
            id,
            name: format!("Pane {}", &id.simple().to_string()[..6]),
            enabled: false,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    version: u8,
    id: Uuid,
    pub name: String,
    pub written: u64,
    pub addresses: Vec<String>,
}

fn atomic(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        out.write_all(&serde_json::to_vec(value)?)?;
        out.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn shareable(raw: &str) -> Option<String> {
    if raw.len() > 8192 {
        return None;
    }
    let mut parsed = url::Url::parse(&web_address(raw)?).ok()?;
    parsed.set_query(None);
    parsed.set_fragment(None);
    let url = parsed.to_string();
    (url.len() <= 8192).then_some(url)
}

fn addresses(input: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    input
        .iter()
        .filter_map(|s| shareable(s))
        .filter(|url| seen.insert(url.clone()))
        .take(MAX_TABS)
        .collect()
}

fn short_name(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(50)
        .collect()
}

impl Sharing {
    pub fn load() -> Self {
        fs::read(data_dir().join("sharing.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(data_dir())?;
        atomic(&data_dir().join("sharing.json"), self)
    }

    fn dir(&self) -> io::Result<PathBuf> {
        if !self.folder.is_absolute() || !self.folder.is_dir() {
            return Err(io::Error::other("Choose an available shared folder."));
        }
        let sync = self.folder.join("pane-sync");
        let path = sync.join("tabs");
        if sync.is_symlink() || path.is_symlink() {
            return Err(io::Error::other(
                "The tabs directory cannot be a symbolic link.",
            ));
        }
        Ok(path)
    }

    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_file(self.dir()?.join(format!("{}.json", self.id))) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn publish(&self, urls: Vec<String>, now: u64) -> io::Result<usize> {
        if !self.enabled {
            return Err(io::Error::other("Tab sharing is off."));
        }
        let dir = self.dir()?;
        fs::create_dir_all(&dir)?;
        let snapshot = Snapshot {
            version: 1,
            id: self.id,
            name: short_name(&self.name),
            written: now,
            addresses: addresses(urls),
        };
        atomic(&dir.join(format!("{}.json", self.id)), &snapshot)?;
        Ok(snapshot.addresses.len())
    }

    pub fn others(&self, now: u64) -> io::Result<Vec<Snapshot>> {
        if !self.enabled {
            return Ok(vec![]);
        }
        let mut output = vec![];
        for entry in fs::read_dir(self.dir()?)?.take(128).flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json")
                || !entry.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            let Ok(mut file) = fs::File::open(&path).map(|f| f.take(MAX_BYTES + 1)) else {
                continue;
            };
            let mut data = Vec::new();
            if !matches!(file.read_to_end(&mut data),Ok(n) if n<=MAX_BYTES as usize) {
                continue;
            }
            let Ok(mut item) = serde_json::from_slice::<Snapshot>(&data) else {
                continue;
            };
            if item.version != 1
                || item.id == self.id
                || item.written > now.saturating_add(300)
                || now.saturating_sub(item.written) > TTL
                || path.file_stem().and_then(|s| s.to_str()) != Some(&item.id.to_string())
            {
                continue;
            }
            item.name = short_name(&item.name);
            item.addresses = addresses(item.addresses);
            output.push(item);
            if output.len() >= 24 {
                break;
            }
        }
        output.sort_by_key(|s| std::cmp::Reverse(s.written));
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_devices_share_web_paths_and_can_revoke() {
        let folder = std::env::temp_dir().join(format!("pane-device-{}", Uuid::new_v4()));
        fs::create_dir(&folder).unwrap();
        let mut a = Sharing {
            folder: folder.clone(),
            ..Default::default()
        };
        let b = Sharing {
            folder: folder.clone(),
            enabled: true,
            ..Default::default()
        };
        assert!(a.publish(vec![], 123).is_err());
        assert!(!folder.join("pane-sync").exists());
        a.enabled = true;
        let count = a
            .publish(
                vec![
                    "https://example.org/a?token=private#private".into(),
                    "https://example.org/a".into(),
                    "https://secret@example.net".into(),
                    "file:///tmp/private".into(),
                    "pane://vault".into(),
                    "javascript:alert(1)".into(),
                ],
                1000,
            )
            .unwrap();
        assert_eq!(count, 1);
        assert!(a.others(1000).unwrap().is_empty());
        assert_eq!(
            b.others(1000).unwrap()[0].addresses,
            ["https://example.org/a"]
        );
        assert!(b.others(1001 + TTL).unwrap().is_empty());
        b.publish(vec!["http://www.example.com".into()], 1001)
            .unwrap();
        a.clear().unwrap();
        assert_eq!(a.others(1001).unwrap().len(), 1);
        assert!(b.others(1001).unwrap().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn unsafe_remote_files_are_ignored() {
        let folder = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&folder).unwrap();
        let a = Sharing {
            folder: folder.clone(),
            enabled: true,
            ..Default::default()
        };
        a.publish(vec![], 10).unwrap();
        let dir = a.dir().unwrap();
        let id = Uuid::new_v4();
        let mut snap = Snapshot {
            version: 1,
            id,
            name: "\nOffice".into(),
            written: 10,
            addresses: vec![
                "data:text/html,x".into(),
                "file:///x".into(),
                "https://host.org/a#test".into(),
            ],
        };
        atomic(&dir.join(format!("{id}.json")), &snap).unwrap();
        fs::write(dir.join("broken.json"), "{").unwrap();
        let others = a.others(10).unwrap();
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].addresses, ["https://host.org/a"]);
        snap.version = 2;
        atomic(&dir.join(format!("{id}.json")), &snap).unwrap();
        assert!(a.others(10).unwrap().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
