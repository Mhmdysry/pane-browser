use std::fmt;
use std::io::{Cursor, Read, Write};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const MAGIC: &[u8; 8] = b"PANEBKP1";
const FORMAT_VERSION: u8 = 1;
const ITERATIONS: u32 = 300_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const MAX_ENTRY_SIZE: u64 = 16 * 1024 * 1024;
const REQUIRED_FILES: &[&str] = &[
    "settings.json",
    "spaces.json",
    "pins.json",
    "website_blocker.json",
    "shield_lists.json",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupPayload {
    pub settings_json: String,
    pub spaces_json: String,
    pub pins_json: String,
    pub website_blocker_json: String,
    pub shield_lists_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct BackupManifest {
    format_version: u32,
    files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    InvalidHeader,
    UnsupportedVersion,
    WrongPassphraseOrTampered,
    InvalidArchive(String),
    MissingFile(&'static str),
    Io(String),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader => write!(f, "invalid Pane backup header"),
            Self::UnsupportedVersion => write!(f, "unsupported Pane backup version"),
            Self::WrongPassphraseOrTampered => {
                write!(f, "wrong passphrase or backup authentication failed")
            }
            Self::InvalidArchive(message) => write!(f, "invalid backup archive: {message}"),
            Self::MissingFile(name) => write!(f, "backup is missing {name}"),
            Self::Io(message) => write!(f, "backup I/O failed: {message}"),
        }
    }
}

impl std::error::Error for BackupError {}

pub fn export_encrypted_backup(
    passphrase: &str,
    payload: &BackupPayload,
) -> Result<Vec<u8>, BackupError> {
    if passphrase.is_empty() {
        return Err(BackupError::WrongPassphraseOrTampered);
    }
    let manifest = BackupManifest {
        format_version: u32::from(FORMAT_VERSION),
        files: REQUIRED_FILES
            .iter()
            .map(|name| (*name).to_string())
            .collect(),
    };
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    write_entry(
        &mut archive,
        "manifest.json",
        &serde_json::to_vec(&manifest).map_err(|error| BackupError::Io(error.to_string()))?,
        options,
    )?;
    for (name, contents) in payload_entries(payload) {
        write_entry(&mut archive, name, contents.as_bytes(), options)?;
    }
    let zip_bytes = archive
        .finish()
        .map_err(|error| BackupError::Io(error.to_string()))?
        .into_inner();

    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher = cipher_for(passphrase, &salt);
    let encrypted = cipher
        .encrypt(Nonce::from_slice(&nonce), zip_bytes.as_ref())
        .map_err(|_| BackupError::Io("encryption failed".to_string()))?;

    let mut output = Vec::with_capacity(MAGIC.len() + 1 + SALT_LEN + NONCE_LEN + encrypted.len());
    output.extend_from_slice(MAGIC);
    output.push(FORMAT_VERSION);
    output.extend_from_slice(&salt);
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&encrypted);
    Ok(output)
}

pub fn import_encrypted_backup(
    passphrase: &str,
    bytes: &[u8],
) -> Result<BackupPayload, BackupError> {
    let header_len = MAGIC.len() + 1 + SALT_LEN + NONCE_LEN;
    if bytes.len() < header_len || &bytes[..MAGIC.len()] != MAGIC {
        return Err(BackupError::InvalidHeader);
    }
    if bytes[MAGIC.len()] != FORMAT_VERSION {
        return Err(BackupError::UnsupportedVersion);
    }
    let salt_start = MAGIC.len() + 1;
    let nonce_start = salt_start + SALT_LEN;
    let payload_start = nonce_start + NONCE_LEN;
    let salt: [u8; SALT_LEN] = bytes[salt_start..nonce_start]
        .try_into()
        .map_err(|_| BackupError::InvalidHeader)?;
    let nonce: [u8; NONCE_LEN] = bytes[nonce_start..payload_start]
        .try_into()
        .map_err(|_| BackupError::InvalidHeader)?;
    let cipher = cipher_for(passphrase, &salt);
    let decrypted = cipher
        .decrypt(Nonce::from_slice(&nonce), &bytes[payload_start..])
        .map_err(|_| BackupError::WrongPassphraseOrTampered)?;
    read_archive(&decrypted)
}

fn cipher_for(passphrase: &str, salt: &[u8; SALT_LEN]) -> Aes256Gcm {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, ITERATIONS, &mut key);
    Aes256Gcm::new_from_slice(&key).expect("AES-256 key has a fixed valid length")
}

fn payload_entries(payload: &BackupPayload) -> [(&'static str, &str); 5] {
    [
        ("settings.json", &payload.settings_json),
        ("spaces.json", &payload.spaces_json),
        ("pins.json", &payload.pins_json),
        ("website_blocker.json", &payload.website_blocker_json),
        ("shield_lists.json", &payload.shield_lists_json),
    ]
}

fn write_entry(
    archive: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    contents: &[u8],
    options: SimpleFileOptions,
) -> Result<(), BackupError> {
    archive
        .start_file(name, options)
        .map_err(|error| BackupError::Io(error.to_string()))?;
    archive
        .write_all(contents)
        .map_err(|error| BackupError::Io(error.to_string()))
}

fn read_archive(bytes: &[u8]) -> Result<BackupPayload, BackupError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| BackupError::InvalidArchive(error.to_string()))?;
    let manifest_bytes = read_entry(&mut archive, "manifest.json")?;
    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| BackupError::InvalidArchive(error.to_string()))?;
    if manifest.format_version != u32::from(FORMAT_VERSION) {
        return Err(BackupError::UnsupportedVersion);
    }
    for name in REQUIRED_FILES {
        if !manifest.files.iter().any(|entry| entry == name) {
            return Err(BackupError::MissingFile(name));
        }
    }
    let mut values = Vec::with_capacity(REQUIRED_FILES.len());
    for name in REQUIRED_FILES {
        let bytes = read_entry(&mut archive, name)?;
        let value = String::from_utf8(bytes)
            .map_err(|error| BackupError::InvalidArchive(error.to_string()))?;
        values.push(value);
    }
    Ok(BackupPayload {
        settings_json: values.remove(0),
        spaces_json: values.remove(0),
        pins_json: values.remove(0),
        website_blocker_json: values.remove(0),
        shield_lists_json: values.remove(0),
    })
}

fn read_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &'static str,
) -> Result<Vec<u8>, BackupError> {
    let file = archive
        .by_name(name)
        .map_err(|_| BackupError::MissingFile(name))?;
    if file.size() > MAX_ENTRY_SIZE {
        return Err(BackupError::InvalidArchive(format!(
            "{name} exceeds the size limit"
        )));
    }
    let mut data = Vec::with_capacity(file.size() as usize);
    file.take(MAX_ENTRY_SIZE + 1)
        .read_to_end(&mut data)
        .map_err(|error| BackupError::InvalidArchive(error.to_string()))?;
    if data.len() as u64 > MAX_ENTRY_SIZE {
        return Err(BackupError::InvalidArchive(format!(
            "{name} exceeds the size limit"
        )));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> BackupPayload {
        BackupPayload {
            settings_json: r#"{"version":2}"#.into(),
            spaces_json: "[]".into(),
            pins_json: "{}".into(),
            website_blocker_json: "{}".into(),
            shield_lists_json: "{}".into(),
        }
    }

    #[test]
    fn encrypted_backup_round_trips() {
        let original = payload();
        let encrypted = export_encrypted_backup("correct horse battery", &original).unwrap();
        assert!(encrypted.starts_with(MAGIC));
        assert_eq!(
            import_encrypted_backup("correct horse battery", &encrypted).unwrap(),
            original
        );
    }

    #[test]
    fn wrong_passphrase_is_rejected() {
        let encrypted = export_encrypted_backup("right", &payload()).unwrap();
        assert_eq!(
            import_encrypted_backup("wrong", &encrypted),
            Err(BackupError::WrongPassphraseOrTampered)
        );
    }

    #[test]
    fn tampered_payload_fails_authentication() {
        let mut encrypted = export_encrypted_backup("secret", &payload()).unwrap();
        let last = encrypted.len() - 1;
        encrypted[last] ^= 0x80;
        assert_eq!(
            import_encrypted_backup("secret", &encrypted),
            Err(BackupError::WrongPassphraseOrTampered)
        );
    }
}
