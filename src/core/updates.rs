//! Stable release updates for the per-user Linux install. No update channel
//! or executable URL is taken from a website, a synced preference or a backup.
use super::session::data_dir;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use uuid::Uuid;

const REPO: &str = "Mhmdysry/pane-browser";
const GH: &str = "/usr/bin/gh";
const MAX_BINARY: u64 = 64 * 1024 * 1024;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MANAGED: &str =
    "For this installation, update Pane through your package manager or installer.";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub automatic: bool,
    pub last_check: u64,
    pub status: String,
}

impl Preferences {
    pub fn load() -> Self {
        fs::read(data_dir().join("updates.json"))
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        let dir = data_dir();
        fs::create_dir_all(&dir)?;
        let path = dir.join("updates.json");
        let tmp = dir.join(format!(".updates-{}.tmp", Uuid::new_v4()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)
    }
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut result = [0; 3];
    let mut components = text.split('.');
    for v in &mut result {
        let part = components.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *v = part.parse().ok()?;
    }
    components.next().is_none().then_some(result)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
}

impl Release {
    fn available(&self, current: &str) -> Result<Option<u64>, String> {
        let target = self
            .tag_name
            .strip_prefix('v')
            .and_then(version)
            .ok_or("Unexpected release tag.")?;
        if self.draft
            || self.prerelease
            || target <= version(current).ok_or("Invalid installed version.")?
        {
            return Ok(None);
        }
        self.assets
            .iter()
            .find(|a| a.name == "pane-linux-x86_64" && (1..=MAX_BINARY).contains(&a.size))
            .map(|asset| Some(asset.size))
            .ok_or_else(|| "No compatible Linux binary was published for this release.".into())
    }
}

fn destination() -> Result<PathBuf, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(MANAGED.into());
    }
    let parent = dirs::home_dir().ok_or(MANAGED)?.join(".local/bin");
    let path = parent.join("pane");
    let uid = fs::metadata("/proc/self").map_err(|_| MANAGED)?.uid();
    let dir = fs::symlink_metadata(&parent).map_err(|_| MANAGED)?;
    let installed = fs::symlink_metadata(&path).map_err(|_| MANAGED)?;
    if uid == 0
        || !dir.is_dir()
        || !installed.is_file()
        || dir.uid() != uid
        || installed.uid() != uid
        || (dir.mode() | installed.mode()) & 0o022 != 0
        || std::env::current_exe().map_err(|_| MANAGED)? != path
    {
        return Err(MANAGED.into());
    }
    Ok(path)
}

pub fn install_support() -> Result<(), String> {
    destination()?;
    if !Path::new(GH).is_file() {
        return Err(
            "Install the github-cli package and sign in with gh to verify releases.".into(),
        );
    }
    Ok(())
}

fn verify(path: &Path, tag: &str) -> Result<(), String> {
    let mut child = Command::new(GH)
        .args(["attestation", "verify"])
        .arg(path)
        .args([
            "--hostname",
            "github.com",
            "--repo",
            REPO,
            "--signer-workflow",
            &format!("{REPO}/.github/workflows/build.yml"),
            "--source-ref",
            &format!("refs/tags/{tag}"),
            "--deny-self-hosted-runners",
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start GitHub CLI for release verification.")?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success()=>return Ok(()),
            Ok(Some(_))=>return Err("Could not verify this release. Check your GitHub CLI sign-in and connection. Nothing was installed.".into()),
            Ok(None) if start.elapsed()<Duration::from_secs(90)=>std::thread::sleep(Duration::from_millis(150)),
            _=>{
                let _=child.kill();
                let _=child.wait();
                return Err("Release verification timed out. Nothing was installed.".into());
            }
        }
    }
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn stage_and_replace(
    target: &Path,
    expected: u64,
    source: impl Read,
    authenticate: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let path = target.with_file_name(format!(".pane-{}.download", Uuid::new_v4()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let staged = Temporary(path);
    let len = io::copy(&mut source.take(MAX_BINARY + 1), &mut file).map_err(|e| e.to_string())?;
    if len != expected || !(1..=MAX_BINARY).contains(&len) {
        return Err("Incomplete or oversized update. Nothing was installed.".into());
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    authenticate(&staged.0)?;
    fs::set_permissions(&staged.0, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    let backup = target.with_file_name(format!(".pane-{}.backup", Uuid::new_v4()));
    fs::hard_link(target, &backup)
        .map_err(|e| format!("Could not preserve the previous version. {e}"))?;
    let backup = Temporary(backup);
    fs::rename(&backup.0, target.with_file_name("pane.previous")).map_err(|e| e.to_string())?;
    fs::rename(&staged.0, target).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn check(install: bool) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .timeout(Duration::from_secs(90))
        .timeout_connect(Duration::from_secs(12))
        .user_agent(&format!("Pane/{VERSION}"))
        .build();
    let response = match agent
        .get(&format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => {
            return Ok("No stable release has been published yet.".into())
        }
        Err(_) => {
            return Err(
                "Could not reach GitHub Releases. Check your connection and try again later."
                    .into(),
            )
        }
    };
    let release: Release = serde_json::from_reader(response.into_reader().take(1024 * 1024))
        .map_err(|_| "Could not read the latest release information.")?;
    let Some(expected) = release.available(VERSION)? else {
        return Ok(format!("Pane {VERSION} is up to date."));
    };
    let tag = &release.tag_name;
    if !install {
        return Ok(format!("Pane {tag} is available."));
    }
    install_support()?;
    let target = destination()?;
    let binary = agent
        .get(&format!(
            "https://github.com/{REPO}/releases/download/{tag}/pane-linux-x86_64"
        ))
        .call()
        .map_err(|_| "Could not download the release binary.")?;
    stage_and_replace(&target, expected, binary.into_reader(), |path| {
        verify(path, tag)?;
        if destination()? != target {
            return Err("The installation changed during verification. Restart Pane.".into());
        }
        Ok(())
    })?;
    Ok(format!(
        "Installed Pane {tag}. Restart the browser to use it."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_stable_release_tags_with_sized_assets_are_accepted() {
        let mut release = Release {
            tag_name: "v0.10.0".into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: "pane-linux-x86_64".into(),
                size: 1024,
            }],
        };
        assert_eq!(release.available("0.9.9").unwrap(), Some(1024));
        assert_eq!(release.available("0.10.0").unwrap(), None);
        assert_eq!(release.available("1.0.0").unwrap(), None);
        release.prerelease = true;
        assert_eq!(release.available("0.1.0").unwrap(), None);
        release.prerelease = false;
        release.assets[0].size = MAX_BINARY + 1;
        assert!(release.available("0.1.0").is_err());
        for invalid in [
            "v1.2.3",
            "01.2.3",
            "1.2",
            "1.2.3-rc.1",
            "1.2.3/../../x",
            "1.2.3.4",
            "+1.2.3",
            "1.2.3\n",
        ] {
            assert!(version(invalid).is_none());
        }
    }

    #[test]
    fn failed_verification_preserves_the_installed_file() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("pane");
        fs::write(&file, b"original").unwrap();
        assert!(
            stage_and_replace(&file, 10, &b"short"[..], |_| panic!("incomplete download")).is_err()
        );
        assert!(stage_and_replace(&file, 3, &b"bad"[..], |_| Err("unverified".into())).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"original");
        assert_eq!(dir.read_dir().unwrap().count(), 1);
        stage_and_replace(&file, 3, &b"new"[..], |path| {
            assert_eq!(fs::read(path).unwrap(), b"new");
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("pane.previous")).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }
}
