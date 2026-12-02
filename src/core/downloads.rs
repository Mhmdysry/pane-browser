use std::path::{Path, PathBuf};

pub fn default_download_dir() -> PathBuf {
    dirs::download_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Downloads")
    })
}

pub fn unique_destination_path(dir: &Path, suggested_filename: &str) -> PathBuf {
    unique_destination_path_avoiding(dir, suggested_filename, &[])
}

pub fn unique_destination_path_avoiding(
    dir: &Path,
    suggested_filename: &str,
    reserved: &[PathBuf],
) -> PathBuf {
    let sanitized = suggested_filename
        .replace("../", "_")
        .replace("..\\", "_")
        .replace('/', "_")
        .replace('\\', "_")
        .replace("..", "_");
    let filename = if sanitized.trim().is_empty() {
        "download"
    } else {
        sanitized.trim()
    };
    let name = Path::new(filename);
    let stem = name
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or("download");
    let extension = name.extension().and_then(|part| part.to_str());
    let candidate = |suffix: Option<usize>| {
        let mut file_name = stem.to_string();
        if let Some(suffix) = suffix {
            file_name.push_str(&format!(" ({suffix})"));
        }
        if let Some(extension) = extension {
            file_name.push('.');
            file_name.push_str(extension);
        }
        dir.join(file_name)
    };

    let initial = candidate(None);
    if !initial.exists() && !reserved.contains(&initial) {
        return initial;
    }
    (1..)
        .map(|suffix| candidate(Some(suffix)))
        .find(|path| !path.exists() && !reserved.contains(path))
        .expect("an available download filename must eventually exist")
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadState {
    InProgress { progress: f64, received_bytes: u64 },
    Finished,
    Failed(String),
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_path_components_and_empty_names() {
        let dir = std::env::temp_dir().join(format!("pane-download-name-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            unique_destination_path(&dir, "../bad/name.txt"),
            dir.join("_bad_name.txt")
        );
        assert_eq!(unique_destination_path(&dir, ""), dir.join("download"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn numbers_existing_filenames_without_losing_extension() {
        let dir = std::env::temp_dir().join(format!("pane-download-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file.tar.gz"), b"").unwrap();
        std::fs::write(dir.join("file.tar (1).gz"), b"").unwrap();

        assert_eq!(
            unique_destination_path(&dir, "file.tar.gz"),
            dir.join("file.tar (2).gz")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn skips_paths_reserved_by_active_downloads() {
        let dir =
            std::env::temp_dir().join(format!("pane-download-reserved-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let reserved = vec![dir.join("file.txt")];

        assert_eq!(
            unique_destination_path_avoiding(&dir, "file.txt", &reserved),
            dir.join("file (1).txt")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
