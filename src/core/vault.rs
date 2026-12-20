use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use pbkdf2::pbkdf2_hmac;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroize;

const VAULT_MAGIC: &str = "pane-vault-v1";
const KDF_ITERATIONS: u32 = 210_000;
const KEY_LEN: usize = 32;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEYRING_APP_ATTR: &str = "pane-browser";
const KEYRING_PURPOSE_ATTR: &str = "password-vault-master-key";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyringBackend {
    SecretService,
    MasterPassphrase,
}

impl KeyringBackend {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::SecretService => "OS Keyring (Secret Service)",
            Self::MasterPassphrase => "Master Passphrase",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntryMeta {
    pub id: Uuid,
    pub origin: String,
    pub username: String,
    pub note: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    pub id: Uuid,
    pub origin: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub updated_at: u64,
}

impl VaultEntry {
    pub fn meta(&self) -> VaultEntryMeta {
        VaultEntryMeta {
            id: self.id,
            origin: self.origin.clone(),
            username: self.username.clone(),
            note: self.note.clone(),
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultEnvelope {
    magic: String,
    salt_hex: String,
    kdf_iterations: u32,
    nonce_hex: String,
    ciphertext_hex: String,
    #[serde(default)]
    keyring_sealed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VaultPlaintext {
    version: u32,
    entries: Vec<VaultEntry>,
}

pub struct VaultState {
    path: PathBuf,
    master_key: Option<[u8; KEY_LEN]>,
    salt: [u8; SALT_LEN],
    backend: KeyringBackend,
    entries: Vec<VaultEntry>,
}

impl Default for VaultState {
    fn default() -> Self {
        Self::new(default_vault_path())
    }
}

impl Drop for VaultState {
    fn drop(&mut self) {
        self.lock();
    }
}

impl VaultState {
    pub fn new(path: PathBuf) -> Self {
        let mut salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut salt);
        let backend = if probe_os_keyring_available() {
            KeyringBackend::SecretService
        } else {
            KeyringBackend::MasterPassphrase
        };
        Self {
            path,
            master_key: None,
            salt,
            backend,
            entries: Vec::new(),
        }
    }

    pub fn has_vault_file(&self) -> bool {
        self.path.exists()
    }

    pub fn is_unlocked(&self) -> bool {
        self.master_key.is_some()
    }

    pub fn backend(&self) -> KeyringBackend {
        self.backend
    }

    pub fn file_uses_keyring_seal(&self) -> bool {
        read_envelope(&self.path)
            .map(|env| env.keyring_sealed)
            .unwrap_or(self.backend == KeyringBackend::SecretService)
    }

    pub fn lock(&mut self) {
        if let Some(mut key) = self.master_key.take() {
            key.fill(0);
        }
        for entry in &mut self.entries {
            zero_string(&mut entry.password);
        }
        self.entries.clear();
    }

    pub fn unlock_with_os_keyring(&mut self) -> Result<(), String> {
        let existing_key = lookup_keyring_key()?;
        let key = match existing_key {
            Some(k) => k,
            None => {
                if self.path.exists() {
                    if let Ok(env) = read_envelope(&self.path) {
                        if !env.keyring_sealed {
                            return Err(
                                "Vault is sealed with a Master Passphrase; enter passphrase to unlock."
                                    .to_string(),
                            );
                        }
                    }
                }
                let mut generated = [0u8; KEY_LEN];
                OsRng.fill_bytes(&mut generated);
                store_keyring_key(&generated)?;
                generated
            }
        };
        self.unlock_with_raw_key(key, KeyringBackend::SecretService)
    }

    pub fn unlock_with_passphrase(&mut self, passphrase: &str) -> Result<(), String> {
        if passphrase.trim().is_empty() {
            return Err("Master passphrase cannot be empty.".to_string());
        }
        let salt = if self.path.exists() {
            let env = read_envelope(&self.path)?;
            decode_salt(&env.salt_hex)?
        } else {
            let mut fresh = [0u8; SALT_LEN];
            OsRng.fill_bytes(&mut fresh);
            fresh
        };
        self.salt = salt;
        let mut derived = [0u8; KEY_LEN];
        pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, KDF_ITERATIONS, &mut derived);
        let res = self.unlock_with_raw_key(derived, KeyringBackend::MasterPassphrase);
        derived.fill(0);
        res
    }

    pub(crate) fn unlock_with_raw_key(
        &mut self,
        key: [u8; KEY_LEN],
        backend: KeyringBackend,
    ) -> Result<(), String> {
        if self.path.exists() {
            let env = read_envelope(&self.path)?;
            if env.magic != VAULT_MAGIC {
                return Err("Unsupported vault envelope format.".to_string());
            }
            self.salt = decode_salt(&env.salt_hex)?;
            let nonce_bytes = hex_decode(&env.nonce_hex)?;
            if nonce_bytes.len() != NONCE_LEN {
                return Err("Corrupt vault nonce.".to_string());
            }
            let ciphertext = hex_decode(&env.ciphertext_hex)?;
            let cipher = Aes256Gcm::new_from_slice(&key)
                .map_err(|err| format!("Cipher init failed: {err}"))?;
            let plaintext = cipher
                .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
                .map_err(|_| "Failed to unlock vault (invalid key or passphrase).".to_string())?;
            let decoded: VaultPlaintext = serde_json::from_slice(&plaintext)
                .map_err(|err| format!("Vault payload corrupted: {err}"))?;
            self.entries = decoded.entries;
        } else {
            self.entries.clear();
        }
        self.backend = backend;
        self.master_key = Some(key);
        if !self.path.exists() {
            self.persist()?;
        }
        Ok(())
    }

    pub fn list_metadata(&self, origin_filter: Option<&str>) -> Vec<VaultEntryMeta> {
        if !self.is_unlocked() {
            return Vec::new();
        }
        let needle = origin_filter
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| q.to_ascii_lowercase());
        let mut out: Vec<VaultEntryMeta> = self
            .entries
            .iter()
            .filter(|entry| match needle.as_deref() {
                None => true,
                Some(q) => {
                    entry.origin.to_ascii_lowercase().contains(q)
                        || entry.username.to_ascii_lowercase().contains(q)
                        || entry.note.to_ascii_lowercase().contains(q)
                }
            })
            .map(VaultEntry::meta)
            .collect();
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.origin.cmp(&b.origin))
        });
        out
    }

    pub fn matching_origins(&self, page_url: &str) -> Vec<VaultEntryMeta> {
        let Some(origin) = origin_for_url(page_url) else {
            return Vec::new();
        };
        self.list_metadata(None)
            .into_iter()
            .filter(|meta| meta.origin.eq_ignore_ascii_case(&origin))
            .collect()
    }

    pub fn get_secret(&self, id: Uuid) -> Option<VaultEntry> {
        if !self.is_unlocked() {
            return None;
        }
        self.entries.iter().find(|entry| entry.id == id).cloned()
    }

    pub fn upsert(
        &mut self,
        origin_or_url: &str,
        username: &str,
        password: &str,
        note: &str,
    ) -> Result<Uuid, String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let origin = normalize_origin_input(origin_or_url).ok_or_else(|| {
            "Enter a valid site URL or origin (e.g. https://example.com).".to_string()
        })?;
        let trimmed_user = username.trim();
        if trimmed_user.is_empty() {
            return Err("Username or email cannot be empty.".to_string());
        }
        if password.is_empty() {
            return Err("Password cannot be empty.".to_string());
        }
        let now = unix_now();
        let trimmed_note = note.trim().to_string();
        if let Some(existing) = self.entries.iter_mut().find(|entry| {
            entry.origin.eq_ignore_ascii_case(&origin) && entry.username == trimmed_user
        }) {
            existing.password = password.to_string();
            existing.note = trimmed_note;
            existing.updated_at = now;
            let id = existing.id;
            self.persist()?;
            return Ok(id);
        }
        let id = Uuid::new_v4();
        self.entries.push(VaultEntry {
            id,
            origin,
            username: trimmed_user.to_string(),
            password: password.to_string(),
            note: trimmed_note,
            updated_at: now,
        });
        self.persist()?;
        Ok(id)
    }

    pub fn delete(&mut self, id: Uuid) -> Result<bool, String> {
        if !self.is_unlocked() {
            return Err("Vault is locked.".to_string());
        }
        let Some(pos) = self.entries.iter().position(|entry| entry.id == id) else {
            return Ok(false);
        };
        let mut removed = self.entries.remove(pos);
        zero_string(&mut removed.password);
        self.persist()?;
        Ok(true)
    }

    fn persist(&self) -> Result<(), String> {
        let Some(key) = self.master_key else {
            return Err("Vault is locked.".to_string());
        };
        let payload = VaultPlaintext {
            version: 1,
            entries: self.entries.clone(),
        };
        let plaintext = serde_json::to_vec(&payload)
            .map_err(|err| format!("Failed to serialize vault: {err}"))?;
        let mut nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let cipher =
            Aes256Gcm::new_from_slice(&key).map_err(|err| format!("Cipher init failed: {err}"))?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce), plaintext.as_ref())
            .map_err(|err| format!("Failed to encrypt vault: {err}"))?;
        let env = VaultEnvelope {
            magic: VAULT_MAGIC.to_string(),
            salt_hex: hex_encode(&self.salt),
            kdf_iterations: KDF_ITERATIONS,
            nonce_hex: hex_encode(&nonce),
            ciphertext_hex: hex_encode(&ciphertext),
            keyring_sealed: self.backend == KeyringBackend::SecretService,
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create vault directory: {err}"))?;
        }
        let encoded = serde_json::to_vec_pretty(&env)
            .map_err(|err| format!("Failed to encode vault envelope: {err}"))?;
        write_private_atomic(&self.path, &encoded)
            .map_err(|err| format!("Failed to write vault file: {err}"))?;
        Ok(())
    }
}

pub fn default_vault_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("pane")
        .join("vault.panevault")
}

pub fn origin_for_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    match parsed.port() {
        Some(port) => Some(format!("{scheme}://{host}:{port}")),
        None => Some(format!("{scheme}://{host}")),
    }
}

pub fn normalize_origin_input(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(origin) = origin_for_url(trimmed) {
        return Some(origin);
    }
    if !trimmed.contains("://") {
        return origin_for_url(&format!("https://{trimmed}"));
    }
    None
}

pub fn generate_password(length: usize) -> String {
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGITS: &[u8] = b"23456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*-_=+?";
    const ALL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_=+?";

    let target_len = length.clamp(8, 64);
    let mut chars = Vec::with_capacity(target_len);
    chars.push(pick_byte(UPPER));
    chars.push(pick_byte(LOWER));
    chars.push(pick_byte(DIGITS));
    chars.push(pick_byte(SYMBOLS));
    while chars.len() < target_len {
        chars.push(pick_byte(ALL));
    }
    // Fisher-Yates shuffle using OsRng so character positions are unpredictable.
    let mut rnd = [0u8; 8];
    for i in (1..chars.len()).rev() {
        OsRng.fill_bytes(&mut rnd);
        let j = (u64::from_le_bytes(rnd) as usize) % (i + 1);
        chars.swap(i, j);
    }
    String::from_utf8(chars).unwrap_or_default()
}

pub fn probe_os_keyring_available() -> bool {
    let Some(bin) = find_secret_tool() else {
        return false;
    };
    let output = Command::new(bin)
        .args([
            "lookup",
            "application",
            KEYRING_APP_ATTR,
            "purpose",
            "__pane_probe__",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match output {
        Ok(status) => matches!(status.code(), Some(0) | Some(1)),
        Err(_) => false,
    }
}

fn find_secret_tool() -> Option<PathBuf> {
    let direct = Path::new("/usr/bin/secret-tool");
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join("secret-tool");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn lookup_keyring_key() -> Result<Option<[u8; KEY_LEN]>, String> {
    let bin = find_secret_tool()
        .ok_or_else(|| "OS Keyring (secret-tool) is not available on this system.".to_string())?;
    let output = Command::new(bin)
        .args([
            "lookup",
            "application",
            KEYRING_APP_ATTR,
            "purpose",
            KEYRING_PURPOSE_ATTR,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Failed to invoke secret-tool: {err}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let hex = String::from_utf8(output.stdout)
        .map_err(|_| "OS Keyring entry is not UTF-8.".to_string())?;
    let trimmed = hex.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let bytes = hex_decode(trimmed)?;
    if bytes.len() != KEY_LEN {
        return Err("OS Keyring vault key has invalid length.".to_string());
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&bytes);
    Ok(Some(key))
}

fn store_keyring_key(key: &[u8; KEY_LEN]) -> Result<(), String> {
    let bin = find_secret_tool()
        .ok_or_else(|| "OS Keyring (secret-tool) is not available on this system.".to_string())?;
    let mut child = Command::new(bin)
        .args([
            "store",
            "--label=Pane Password Vault",
            "application",
            KEYRING_APP_ATTR,
            "purpose",
            KEYRING_PURPOSE_ATTR,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Failed to spawn secret-tool store: {err}"))?;
    let mut hex_secret = hex_encode(key);
    if let Some(mut stdin) = child.stdin.take() {
        let write_res = stdin.write_all(hex_secret.as_bytes());
        drop(stdin);
        zero_string(&mut hex_secret);
        write_res.map_err(|err| format!("Failed writing key to secret-tool: {err}"))?;
    } else {
        zero_string(&mut hex_secret);
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("secret-tool store failed: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "OS Keyring declined storing key: {}",
            stderr.trim()
        ));
    }
    Ok(())
}

fn read_envelope(path: &Path) -> Result<VaultEnvelope, String> {
    let bytes = fs::read(path).map_err(|err| format!("Failed reading vault file: {err}"))?;
    serde_json::from_slice(&bytes).map_err(|err| format!("Invalid vault file JSON: {err}"))
}

fn write_private_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("panevault.tmp");
    fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn pick_byte(pool: &[u8]) -> u8 {
    let mut byte = [0u8; 1];
    OsRng.fill_bytes(&mut byte);
    pool[(byte[0] as usize) % pool.len()]
}

fn zero_string(value: &mut String) {
    value.zeroize();
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn decode_salt(hex: &str) -> Result<[u8; SALT_LEN], String> {
    let bytes = hex_decode(hex)?;
    if bytes.len() != SALT_LEN {
        return Err("Corrupt vault KDF salt.".to_string());
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&bytes);
    Ok(salt)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(hex: &str) -> Result<Vec<u8>, String> {
    let clean = hex.trim();
    if !clean.len().is_multiple_of(2) {
        return Err("Invalid hex length in vault file.".to_string());
    }
    let bytes = clean.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err("Invalid hex character in vault file.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_vault_path() -> PathBuf {
        std::env::temp_dir()
            .join(format!("pane-vault-{}", Uuid::new_v4()))
            .join("vault.panevault")
    }

    #[test]
    fn vault_encrypt_decrypt_roundtrip_and_wrong_passphrase_rejected() {
        let path = temp_vault_path();
        let mut vault = VaultState::new(path.clone());
        vault
            .unlock_with_passphrase("correct-horse-battery")
            .expect("initial unlock");
        let id = vault
            .upsert(
                "https://github.com/login",
                "alice@example.com",
                "s3cr3t-pass!",
                "Work GitHub",
            )
            .expect("upsert");
        assert!(path.exists());

        // Lock clears in-memory secrets.
        vault.lock();
        assert!(!vault.is_unlocked());
        assert!(vault.list_metadata(None).is_empty());
        assert!(vault.get_secret(id).is_none());

        // Wrong passphrase fails cleanly.
        let mut wrong = VaultState::new(path.clone());
        assert!(wrong.unlock_with_passphrase("wrong-passphrase").is_err());

        // Correct passphrase restores entries + metadata.
        let mut reopened = VaultState::new(path.clone());
        reopened
            .unlock_with_passphrase("correct-horse-battery")
            .expect("reopen with passphrase");
        let matches = reopened.matching_origins("https://github.com/settings/profile");
        assert_eq!(matches.len(), 1);
        for other in [
            "https://github.com:8080",
            "https://github.com.evil.example",
            "http://github.com",
            "https://login.github.com",
            "https://user@github.com",
        ] {
            assert!(reopened.matching_origins(other).is_empty());
        }
        assert_eq!(
            reopened
                .matching_origins("https://github.com:443/path")
                .len(),
            1
        );
        assert_eq!(matches[0].origin, "https://github.com");
        assert_eq!(matches[0].username, "alice@example.com");
        assert_eq!(
            reopened.get_secret(id).expect("secret").password,
            "s3cr3t-pass!"
        );

        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn origin_normalization_and_password_generator_work() {
        assert_eq!(
            origin_for_url("https://Sub.Example.com:8443/login?next=/app"),
            Some("https://sub.example.com:8443".to_string())
        );
        assert_eq!(origin_for_url("pane://settings"), None);
        assert_eq!(
            normalize_origin_input("example.org"),
            Some("https://example.org".to_string())
        );

        let pw = generate_password(20);
        assert_eq!(pw.len(), 20);
        assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pw.chars().any(|c| c.is_ascii_digit()));
    }
}
