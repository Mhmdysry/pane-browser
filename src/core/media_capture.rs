use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use url::Url;

use crate::core::downloads::unique_destination_path_avoiding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    HlsStream,
    DashManifest,
    Audio,
    Subtitle,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::HlsStream => "HLS Stream",
            Self::DashManifest => "DASH Stream",
            Self::Audio => "Audio",
            Self::Subtitle => "Subtitles",
        }
    }

    pub fn needs_remux(self) -> bool {
        matches!(self, Self::HlsStream | Self::DashManifest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedMediaItem {
    pub url: String,
    pub mime_type: String,
    pub label: String,
    pub kind: MediaKind,
}

#[derive(Debug, Deserialize)]
pub struct SniffedMediaPayload {
    pub url: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub label: String,
}

pub fn classify_media_url(raw_url: &str, mime: Option<&str>) -> Option<MediaKind> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let path_lower = parsed.path().to_ascii_lowercase();
    let mime_lower = mime.unwrap_or("").to_ascii_lowercase();

    if path_lower.ends_with(".m3u8") || mime_lower.contains("mpegurl") {
        return Some(MediaKind::HlsStream);
    }
    if path_lower.ends_with(".mpd") || mime_lower.contains("dash+xml") {
        return Some(MediaKind::DashManifest);
    }
    if path_lower.ends_with(".vtt")
        || path_lower.ends_with(".srt")
        || path_lower.ends_with(".ass")
        || mime_lower.contains("text/vtt")
        || mime_lower.contains("subrip")
    {
        return Some(MediaKind::Subtitle);
    }
    if path_lower.ends_with(".mp4")
        || path_lower.ends_with(".webm")
        || path_lower.ends_with(".m4v")
        || mime_lower.starts_with("video/")
    {
        return Some(MediaKind::Video);
    }
    if path_lower.ends_with(".mp3")
        || path_lower.ends_with(".m4a")
        || path_lower.ends_with(".ogg")
        || path_lower.ends_with(".opus")
        || mime_lower.starts_with("audio/")
    {
        return Some(MediaKind::Audio);
    }
    None
}

pub fn detect_ffmpeg() -> Option<PathBuf> {
    let output = Command::new("which").arg("ffmpeg").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

pub fn suggested_media_filename(item: &CapturedMediaItem, use_ffmpeg: bool) -> String {
    let base = item
        .label
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let stem = if base.trim_matches('_').is_empty() {
        "media"
    } else {
        base.trim_matches('_')
    };
    let ext: String = if item.kind.needs_remux() && use_ffmpeg {
        "mp4".to_string()
    } else if let Ok(parsed) = Url::parse(&item.url) {
        parsed
            .path_segments()
            .and_then(|mut s| s.next_back())
            .and_then(|seg| Path::new(seg).extension().and_then(|e| e.to_str()))
            .filter(|e| !e.is_empty() && e.len() <= 6)
            .unwrap_or(match item.kind {
                MediaKind::Video => "mp4",
                MediaKind::HlsStream => "m3u8",
                MediaKind::DashManifest => "mpd",
                MediaKind::Audio => "m4a",
                MediaKind::Subtitle => "vtt",
            })
            .to_string()
    } else {
        "bin".to_string()
    };
    format!("{stem}.{ext}")
}

pub fn build_ffmpeg_remux_args(url: &str, dest: &Path) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-i".to_string(),
        url.to_string(),
        "-c".to_string(),
        "copy".to_string(),
        "-bsf:a".to_string(),
        "aac_adtstoasc".to_string(),
        dest.to_string_lossy().to_string(),
    ]
}

pub fn remux_or_fetch_media(item: &CapturedMediaItem, save_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(save_dir).map_err(|e| format!("Could not create directory: {e}"))?;
    let ffmpeg = detect_ffmpeg();
    let filename = suggested_media_filename(item, ffmpeg.is_some());
    let dest = unique_destination_path_avoiding(save_dir, &filename, &[]);

    if item.kind.needs_remux() {
        if let Some(ffmpeg_bin) = ffmpeg {
            let args = build_ffmpeg_remux_args(&item.url, &dest);
            let output = Command::new(ffmpeg_bin)
                .args(&args)
                .output()
                .map_err(|err| format!("Failed to run ffmpeg: {err}"))?;
            if output.status.success() {
                return Ok(dest);
            }
        }
    }

    // Direct stream fallback (downloads playlist/media file via ureq).
    let resp = ureq::get(&item.url)
        .call()
        .map_err(|err| format!("Direct media download failed: {err}"))?;
    let mut reader = resp.into_reader();
    let mut file =
        fs::File::create(&dest).map_err(|err| format!("Could not create file: {err}"))?;
    std::io::copy(&mut reader, &mut file)
        .map_err(|err| format!("Failed writing media file: {err}"))?;
    file.flush().map_err(|err| format!("Flush failed: {err}"))?;
    Ok(dest)
}

/// Clean-room JS media sniffer posting MP4/HLS/DASH/subtitle URLs via `paneMedia`.
pub const MEDIA_CAPTURE_SCRIPT: &str = r#"(function() {
    if (window.__paneMediaSnifferInstalled) return;
    window.__paneMediaSnifferInstalled = true;
    const seen = new Set();

    function emit(url, mime, label) {
        if (!url || typeof url !== "string") return;
        if (!/^https?:\/\//i.test(url)) return;
        if (seen.has(url)) return;
        seen.add(url);
        try {
            window.webkit?.messageHandlers?.paneMedia?.postMessage(JSON.stringify({
                url: url,
                mime: mime || "",
                label: label || document.title || "media"
            }));
        } catch (_) {}
    }

    function looksLikeMedia(url) {
        return /\.(mp4|webm|m4v|m3u8|mpd|vtt|srt|ass|mp3|m4a|ogg|opus)(\?|$|#)/i.test(url);
    }

    function scanDom() {
        for (const el of document.querySelectorAll("video, audio, source, track")) {
            const src = el.currentSrc || el.src || el.getAttribute("src");
            if (src) {
                emit(src, el.type || "", el.label || el.title || document.title || "media");
            }
        }
    }

    const origFetch = window.fetch;
    if (origFetch) {
        window.fetch = function(input, init) {
            try {
                const u = typeof input === "string" ? input : input?.url;
                if (u && looksLikeMedia(u)) emit(u, "", document.title || "stream");
            } catch (_) {}
            return origFetch.apply(this, arguments);
        };
    }

    const origOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function(method, url) {
        try {
            if (typeof url === "string" && looksLikeMedia(url)) {
                emit(new URL(url, location.href).href, "", document.title || "stream");
            }
        } catch (_) {}
        return origOpen.apply(this, arguments);
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", scanDom);
    } else {
        scanDom();
    }
    new MutationObserver(scanDom).observe(document.documentElement, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["src"]
    });
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_mp4_hls_dash_and_subtitles() {
        assert_eq!(
            classify_media_url("https://cdn.example/video/1080p.mp4?token=1", None),
            Some(MediaKind::Video)
        );
        assert_eq!(
            classify_media_url("https://cdn.example/live/master.m3u8", None),
            Some(MediaKind::HlsStream)
        );
        assert_eq!(
            classify_media_url("https://cdn.example/manifest.mpd", None),
            Some(MediaKind::DashManifest)
        );
        assert_eq!(
            classify_media_url("https://cdn.example/subs/en.vtt", None),
            Some(MediaKind::Subtitle)
        );
        assert_eq!(
            classify_media_url(
                "https://cdn.example/stream",
                Some("application/vnd.apple.mpegurl")
            ),
            Some(MediaKind::HlsStream)
        );
        assert_eq!(
            classify_media_url("blob:https://example.com/123", None),
            None
        );
    }

    #[test]
    fn builds_clean_ffmpeg_args_and_output_filenames() {
        let item = CapturedMediaItem {
            url: "https://cdn.example/master.m3u8".into(),
            mime_type: String::new(),
            label: "Lecture #1".into(),
            kind: MediaKind::HlsStream,
        };
        assert_eq!(suggested_media_filename(&item, true), "Lecture__1.mp4");
        assert_eq!(suggested_media_filename(&item, false), "Lecture__1.m3u8");
        let args = build_ffmpeg_remux_args(&item.url, Path::new("/tmp/out.mp4"));
        assert!(args.contains(&"-c".to_string()));
        assert!(args.contains(&"/tmp/out.mp4".to_string()));
    }
}
