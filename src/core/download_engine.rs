use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::core::downloads::{default_download_dir, unique_destination_path_avoiding};
use crate::core::session::data_dir;

pub const MIN_MULTIPART_BYTES: u64 = 256 * 1024;
pub const DEFAULT_SEGMENTS: u8 = 4;
const STALL_TIMEOUT_SECS: u64 = 12;
const MAX_STALL_RETRIES: u8 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DownloadSettings {
    pub custom_save_dir: Option<String>,
    pub speed_limit_kbps: u64,
    pub segments_per_file: u8,
    pub auto_stall_retry: bool,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            custom_save_dir: None,
            speed_limit_kbps: 0,
            segments_per_file: DEFAULT_SEGMENTS,
            auto_stall_retry: true,
        }
    }
}

impl DownloadSettings {
    pub fn effective_dir(&self) -> PathBuf {
        self.custom_save_dir
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_download_dir)
    }

    pub fn effective_segments(&self) -> u8 {
        self.segments_per_file.clamp(1, 8)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SegmentState {
    pub index: u8,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: bool,
}

impl SegmentState {
    pub fn total(&self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }

    pub fn fraction(&self) -> f64 {
        let total = self.total();
        if total == 0 {
            1.0
        } else {
            (self.downloaded as f64 / total as f64).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ManagedDownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManagedDownloadItem {
    pub id: Uuid,
    pub url: String,
    pub filename: String,
    pub save_dir: PathBuf,
    pub destination: Option<PathBuf>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub status: ManagedDownloadStatus,
    pub segments: Vec<SegmentState>,
    pub supports_ranges: bool,
    #[allow(dead_code)]
    pub created_at: u64,
}

impl ManagedDownloadItem {
    pub fn progress_fraction(&self) -> f64 {
        match self.total_bytes {
            Some(total) if total > 0 => {
                (self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0)
            }
            _ if matches!(self.status, ManagedDownloadStatus::Completed) => 1.0,
            _ => 0.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DownloadHistoryStore {
    pub items: Vec<ManagedDownloadItem>,
}

impl DownloadHistoryStore {
    pub fn store_path() -> PathBuf {
        data_dir().join("downloads_queue.json")
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => {
                let mut parsed: Self = serde_json::from_slice(&bytes).unwrap_or_default();
                // Any download interrupted by process exit resumes in Paused state.
                for item in &mut parsed.items {
                    if matches!(
                        item.status,
                        ManagedDownloadStatus::Downloading | ManagedDownloadStatus::Queued
                    ) {
                        item.status = ManagedDownloadStatus::Paused;
                        item.speed_bps = 0;
                    }
                }
                parsed
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                eprintln!("pane: failed to read downloads queue: {err}");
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
}

pub fn validate_download_url(raw: &str) -> Result<String, &'static str> {
    let parsed = Url::parse(raw.trim()).map_err(|_| "Enter a valid http:// or https:// URL.")?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some() => Ok(parsed.to_string()),
        _ => Err("Only http:// and https:// download URLs are supported."),
    }
}

pub fn filename_from_url(raw_url: &str) -> String {
    if let Ok(parsed) = Url::parse(raw_url) {
        if let Some(seg) = parsed.path_segments().and_then(|mut s| s.next_back()) {
            let clean = seg.trim();
            if !clean.is_empty() {
                return clean.to_string();
            }
        }
    }
    "download.bin".to_string()
}

pub fn compute_segments(total_bytes: u64, requested_segments: u8) -> Vec<SegmentState> {
    if total_bytes == 0 {
        return Vec::new();
    }
    let count = if total_bytes < MIN_MULTIPART_BYTES {
        1
    } else {
        requested_segments.clamp(1, 8) as u64
    };
    let chunk = total_bytes / count;
    let mut segments = Vec::with_capacity(count as usize);
    let mut offset = 0u64;
    for idx in 0..count {
        let end = if idx + 1 == count {
            total_bytes - 1
        } else {
            offset + chunk - 1
        };
        segments.push(SegmentState {
            index: idx as u8,
            start: offset,
            end,
            downloaded: 0,
            done: false,
        });
        offset = end + 1;
    }
    segments
}

struct ActiveControl {
    paused: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct DownloadEngine {
    state: Arc<Mutex<DownloadHistoryStore>>,
    controls: Arc<Mutex<HashMap<Uuid, ActiveControl>>>,
    settings: Arc<Mutex<DownloadSettings>>,
}

impl DownloadEngine {
    pub fn load_default(settings: DownloadSettings) -> Self {
        let store = DownloadHistoryStore::load(&DownloadHistoryStore::store_path());
        Self {
            state: Arc::new(Mutex::new(store)),
            controls: Arc::new(Mutex::new(HashMap::new())),
            settings: Arc::new(Mutex::new(settings)),
        }
    }

    pub fn update_settings(&self, settings: DownloadSettings) {
        if let Ok(mut guard) = self.settings.lock() {
            *guard = settings;
        }
    }

    pub fn items_snapshot(&self) -> Vec<ManagedDownloadItem> {
        self.state
            .lock()
            .map(|s| s.items.clone())
            .unwrap_or_default()
    }

    pub fn enqueue(
        &self,
        raw_url: &str,
        custom_filename: Option<&str>,
    ) -> Result<Uuid, &'static str> {
        let url = validate_download_url(raw_url)?;
        let settings = self.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let save_dir = settings.effective_dir();
        let filename = custom_filename
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| filename_from_url(&url));

        let id = Uuid::new_v4();
        let item = ManagedDownloadItem {
            id,
            url,
            filename,
            save_dir,
            destination: None,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            status: ManagedDownloadStatus::Queued,
            segments: Vec::new(),
            supports_ranges: false,
            created_at: unix_now(),
        };
        {
            let mut store = self
                .state
                .lock()
                .map_err(|_| "Download queue lock error.")?;
            store.items.insert(0, item);
            let _ = store.save(&DownloadHistoryStore::store_path());
        }
        self.spawn_worker(id);
        Ok(id)
    }

    pub fn pause(&self, id: Uuid) {
        if let Ok(controls) = self.controls.lock() {
            if let Some(ctrl) = controls.get(&id) {
                ctrl.paused.store(true, Ordering::SeqCst);
            }
        }
        if let Ok(mut store) = self.state.lock() {
            if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                if matches!(
                    item.status,
                    ManagedDownloadStatus::Downloading | ManagedDownloadStatus::Queued
                ) {
                    item.status = ManagedDownloadStatus::Paused;
                    item.speed_bps = 0;
                    let _ = store.save(&DownloadHistoryStore::store_path());
                }
            }
        }
    }

    pub fn resume(&self, id: Uuid) {
        let should_spawn = {
            let Ok(mut store) = self.state.lock() else {
                return;
            };
            let Some(item) = store.items.iter_mut().find(|i| i.id == id) else {
                return;
            };
            if matches!(
                item.status,
                ManagedDownloadStatus::Paused | ManagedDownloadStatus::Failed(_)
            ) {
                item.status = ManagedDownloadStatus::Queued;
                let _ = store.save(&DownloadHistoryStore::store_path());
                true
            } else {
                false
            }
        };
        if should_spawn {
            self.spawn_worker(id);
        }
    }

    pub fn remove(&self, id: Uuid) {
        if let Ok(mut controls) = self.controls.lock() {
            if let Some(ctrl) = controls.remove(&id) {
                ctrl.cancelled.store(true, Ordering::SeqCst);
            }
        }
        if let Ok(mut store) = self.state.lock() {
            store.items.retain(|i| i.id != id);
            let _ = store.save(&DownloadHistoryStore::store_path());
        }
    }

    pub fn clear_finished(&self) {
        if let Ok(mut store) = self.state.lock() {
            store.items.retain(|i| {
                !matches!(
                    i.status,
                    ManagedDownloadStatus::Completed | ManagedDownloadStatus::Failed(_)
                )
            });
            let _ = store.save(&DownloadHistoryStore::store_path());
        }
    }

    fn spawn_worker(&self, id: Uuid) {
        let paused = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut controls) = self.controls.lock() {
            controls.insert(
                id,
                ActiveControl {
                    paused: paused.clone(),
                    cancelled: cancelled.clone(),
                },
            );
        }

        let engine = self.clone();
        thread::spawn(move || {
            engine.run_download(id, paused, cancelled);
            if let Ok(mut controls) = engine.controls.lock() {
                controls.remove(&id);
            }
        });
    }

    fn run_download(&self, id: Uuid, paused: Arc<AtomicBool>, cancelled: Arc<AtomicBool>) {
        let (
            url,
            save_dir,
            filename,
            existing_dest,
            existing_segments,
            existing_total,
            existing_ranges,
        ) = {
            let Ok(mut store) = self.state.lock() else {
                return;
            };
            let Some(item) = store.items.iter_mut().find(|i| i.id == id) else {
                return;
            };
            item.status = ManagedDownloadStatus::Downloading;
            (
                item.url.clone(),
                item.save_dir.clone(),
                item.filename.clone(),
                item.destination.clone(),
                item.segments.clone(),
                item.total_bytes,
                item.supports_ranges,
            )
        };

        if let Err(err) = fs::create_dir_all(&save_dir) {
            self.finish_failed(id, format!("Could not create save folder: {err}"));
            return;
        }

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(12))
            .timeout_read(Duration::from_secs(15))
            .build();

        let (total_bytes, supports_ranges, segments, dest_path) =
            match (existing_segments.is_empty(), existing_dest) {
                (false, Some(dest)) => (existing_total, existing_ranges, existing_segments, dest),
                _ => {
                    let (probed_len, ranges_ok) = probe_server(&agent, &url);
                    let reserved = self.reserved_paths(id);
                    let dest = unique_destination_path_avoiding(&save_dir, &filename, &reserved);
                    let seg_count = self
                        .settings
                        .lock()
                        .map(|s| s.effective_segments())
                        .unwrap_or(DEFAULT_SEGMENTS);
                    let segments = match probed_len {
                        Some(total) if ranges_ok && total > 0 => compute_segments(total, seg_count),
                        Some(total) if total > 0 => compute_segments(total, 1),
                        _ => Vec::new(),
                    };
                    (probed_len, ranges_ok, segments, dest)
                }
            };

        let part_path = part_file_path(&dest_path);
        if let Some(total) = total_bytes {
            if let Ok(file) = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .read(true)
                .open(&part_path)
            {
                let _ = file.set_len(total);
            } else {
                self.finish_failed(id, "Could not allocate destination file.".to_string());
                return;
            }
        }

        {
            if let Ok(mut store) = self.state.lock() {
                if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                    item.destination = Some(dest_path.clone());
                    item.total_bytes = total_bytes;
                    item.supports_ranges = supports_ranges;
                    item.segments = segments.clone();
                    item.downloaded_bytes = segments.iter().map(|s| s.downloaded).sum();
                    let _ = store.save(&DownloadHistoryStore::store_path());
                }
            }
        }

        if segments.is_empty() {
            self.run_single_stream(
                id, &agent, &url, &part_path, &dest_path, &paused, &cancelled,
            );
            return;
        }

        let shared_segments = Arc::new(Mutex::new(segments));
        let bytes_counter = Arc::new(AtomicU64::new(
            shared_segments
                .lock()
                .map(|s| s.iter().map(|seg| seg.downloaded).sum())
                .unwrap_or(0),
        ));
        let worker_errors: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let throttle = Arc::new(Mutex::new(SpeedThrottle::new()));
        let mut handles = Vec::new();

        let seg_count = shared_segments.lock().map(|s| s.len()).unwrap_or(0);
        for seg_idx in 0..seg_count {
            let engine = self.clone();
            let url = url.clone();
            let part_path = part_path.clone();
            let shared_segments = shared_segments.clone();
            let bytes_counter = bytes_counter.clone();
            let worker_errors = worker_errors.clone();
            let throttle = throttle.clone();
            let paused = paused.clone();
            let cancelled = cancelled.clone();
            let agent = agent.clone();

            handles.push(thread::spawn(move || {
                let mut retries = 0u8;
                loop {
                    if paused.load(Ordering::SeqCst) || cancelled.load(Ordering::SeqCst) {
                        return;
                    }
                    let (start, end, downloaded, done) = {
                        let Ok(segs) = shared_segments.lock() else {
                            return;
                        };
                        let seg = &segs[seg_idx];
                        (seg.start, seg.end, seg.downloaded, seg.done)
                    };
                    if done {
                        return;
                    }
                    let resume_offset = start + downloaded;
                    if resume_offset > end {
                        if let Ok(mut segs) = shared_segments.lock() {
                            segs[seg_idx].done = true;
                        }
                        return;
                    }

                    let res = download_range_chunk(RangeChunkArgs {
                        agent: &agent,
                        url: &url,
                        part_path: &part_path,
                        seg_idx,
                        resume_offset,
                        end,
                        shared_segments: &shared_segments,
                        bytes_counter: &bytes_counter,
                        throttle: &throttle,
                        settings: &engine.settings,
                        paused: &paused,
                        cancelled: &cancelled,
                    });
                    match res {
                        Ok(()) => return,
                        Err(err) => {
                            let auto_retry = engine
                                .settings
                                .lock()
                                .map(|s| s.auto_stall_retry)
                                .unwrap_or(true);
                            if auto_retry && retries < MAX_STALL_RETRIES {
                                retries += 1;
                                thread::sleep(Duration::from_millis(600));
                                continue;
                            }
                            if let Ok(mut guard) = worker_errors.lock() {
                                if guard.is_none() {
                                    *guard = Some(err);
                                }
                            }
                            return;
                        }
                    }
                }
            }));
        }

        // Progress sampler thread loop until all segment workers complete.
        let mut last_bytes = bytes_counter.load(Ordering::SeqCst);
        let mut last_tick = Instant::now();
        while handles.iter().any(|h| !h.is_finished()) {
            thread::sleep(Duration::from_millis(200));
            let now = Instant::now();
            let cur_bytes = bytes_counter.load(Ordering::SeqCst);
            let elapsed = now.duration_since(last_tick).as_secs_f64().max(0.05);
            let speed = ((cur_bytes.saturating_sub(last_bytes)) as f64 / elapsed) as u64;
            last_bytes = cur_bytes;
            last_tick = now;

            if let (Ok(segs), Ok(mut store)) = (shared_segments.lock(), self.state.lock()) {
                if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                    item.segments = segs.clone();
                    item.downloaded_bytes = cur_bytes;
                    item.speed_bps = speed;
                }
            }
        }
        for handle in handles {
            let _ = handle.join();
        }

        if cancelled.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&part_path);
            return;
        }
        if paused.load(Ordering::SeqCst) {
            if let (Ok(segs), Ok(mut store)) = (shared_segments.lock(), self.state.lock()) {
                if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                    item.segments = segs.clone();
                    item.downloaded_bytes = bytes_counter.load(Ordering::SeqCst);
                    item.speed_bps = 0;
                    item.status = ManagedDownloadStatus::Paused;
                    let _ = store.save(&DownloadHistoryStore::store_path());
                }
            }
            return;
        }
        if let Some(err) = worker_errors.lock().ok().and_then(|mut g| g.take()) {
            self.finish_failed(id, err);
            return;
        }
        if let Err(err) = fs::rename(&part_path, &dest_path) {
            self.finish_failed(id, format!("Could not finalize file: {err}"));
            return;
        }
        let segs_snapshot = shared_segments.lock().ok().map(|s| s.clone());
        if let (Some(segs), Ok(mut store)) = (segs_snapshot, self.state.lock()) {
            if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                item.segments = segs;
                item.downloaded_bytes = bytes_counter.load(Ordering::SeqCst);
                item.speed_bps = 0;
                item.status = ManagedDownloadStatus::Completed;
                let _ = store.save(&DownloadHistoryStore::store_path());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_single_stream(
        &self,
        id: Uuid,
        agent: &ureq::Agent,
        url: &str,
        part_path: &Path,
        dest_path: &Path,
        paused: &AtomicBool,
        cancelled: &AtomicBool,
    ) {
        let resp = match agent.get(url).call() {
            Ok(r) => r,
            Err(err) => {
                self.finish_failed(id, format!("Download error: {err}"));
                return;
            }
        };
        let mut reader = resp.into_reader();
        let mut file = match OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part_path)
        {
            Ok(f) => f,
            Err(err) => {
                self.finish_failed(id, format!("File write error: {err}"));
                return;
            }
        };
        let mut buf = [0u8; 16 * 1024];
        let mut total = 0u64;
        let mut throttle = SpeedThrottle::new();
        let mut last_tick = Instant::now();
        let mut tick_bytes = 0u64;
        loop {
            if cancelled.load(Ordering::SeqCst) {
                let _ = fs::remove_file(part_path);
                return;
            }
            if paused.load(Ordering::SeqCst) {
                if let Ok(mut store) = self.state.lock() {
                    if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                        item.status = ManagedDownloadStatus::Paused;
                        item.speed_bps = 0;
                        let _ = store.save(&DownloadHistoryStore::store_path());
                    }
                }
                return;
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(err) = io::Write::write_all(&mut file, &buf[..n]) {
                        self.finish_failed(id, format!("Disk error: {err}"));
                        return;
                    }
                    total += n as u64;
                    tick_bytes += n as u64;
                    let limit = self
                        .settings
                        .lock()
                        .map(|s| s.speed_limit_kbps)
                        .unwrap_or(0);
                    throttle.consume(n as u64, limit);
                    let now = Instant::now();
                    if now.duration_since(last_tick) >= Duration::from_millis(250) {
                        let speed = (tick_bytes as f64
                            / now.duration_since(last_tick).as_secs_f64().max(0.05))
                            as u64;
                        last_tick = now;
                        tick_bytes = 0;
                        if let Ok(mut store) = self.state.lock() {
                            if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                                item.downloaded_bytes = total;
                                item.speed_bps = speed;
                            }
                        }
                    }
                }
                Err(err) => {
                    self.finish_failed(id, format!("Stream error: {err}"));
                    return;
                }
            }
        }
        if let Err(err) = fs::rename(part_path, dest_path) {
            self.finish_failed(id, format!("Could not finalize file: {err}"));
            return;
        }
        if let Ok(mut store) = self.state.lock() {
            if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                item.downloaded_bytes = total;
                item.total_bytes = Some(total);
                item.speed_bps = 0;
                item.status = ManagedDownloadStatus::Completed;
                let _ = store.save(&DownloadHistoryStore::store_path());
            }
        }
    }

    fn finish_failed(&self, id: Uuid, message: String) {
        if let Ok(mut store) = self.state.lock() {
            if let Some(item) = store.items.iter_mut().find(|i| i.id == id) {
                item.status = ManagedDownloadStatus::Failed(message);
                item.speed_bps = 0;
                let _ = store.save(&DownloadHistoryStore::store_path());
            }
        }
    }

    fn reserved_paths(&self, exclude_id: Uuid) -> Vec<PathBuf> {
        self.state
            .lock()
            .map(|store| {
                store
                    .items
                    .iter()
                    .filter(|i| i.id != exclude_id)
                    .filter_map(|i| i.destination.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}

struct RangeChunkArgs<'a> {
    agent: &'a ureq::Agent,
    url: &'a str,
    part_path: &'a Path,
    seg_idx: usize,
    resume_offset: u64,
    end: u64,
    shared_segments: &'a Arc<Mutex<Vec<SegmentState>>>,
    bytes_counter: &'a Arc<AtomicU64>,
    throttle: &'a Arc<Mutex<SpeedThrottle>>,
    settings: &'a Arc<Mutex<DownloadSettings>>,
    paused: &'a Arc<AtomicBool>,
    cancelled: &'a Arc<AtomicBool>,
}

fn download_range_chunk(args: RangeChunkArgs<'_>) -> Result<(), String> {
    let range_hdr = format!("bytes={}-{}", args.resume_offset, args.end);
    let resp = args
        .agent
        .get(args.url)
        .set("Range", &range_hdr)
        .call()
        .map_err(|err| format!("Segment {} request failed: {err}", args.seg_idx + 1))?;
    let mut reader = resp.into_reader();
    let file = OpenOptions::new()
        .write(true)
        .open(args.part_path)
        .map_err(|err| format!("Could not open .part file: {err}"))?;

    let mut offset = args.resume_offset;
    let mut buf = [0u8; 16 * 1024];
    let mut last_progress = Instant::now();
    while offset <= args.end {
        if args.paused.load(Ordering::SeqCst) || args.cancelled.load(Ordering::SeqCst) {
            return Ok(());
        }
        let max_read = ((args.end - offset + 1) as usize).min(buf.len());
        match reader.read(&mut buf[..max_read]) {
            Ok(0) => break,
            Ok(n) => {
                file.write_all_at(&buf[..n], offset)
                    .map_err(|err| format!("Disk write failed: {err}"))?;
                offset += n as u64;
                last_progress = Instant::now();
                args.bytes_counter.fetch_add(n as u64, Ordering::SeqCst);
                if let Ok(mut segs) = args.shared_segments.lock() {
                    let seg = &mut segs[args.seg_idx];
                    seg.downloaded += n as u64;
                    if offset > seg.end {
                        seg.done = true;
                    }
                }
                let limit_kbps = args
                    .settings
                    .lock()
                    .map(|s| s.speed_limit_kbps)
                    .unwrap_or(0);
                if let Ok(mut t) = args.throttle.lock() {
                    t.consume(n as u64, limit_kbps);
                }
            }
            Err(err) => {
                if last_progress.elapsed() >= Duration::from_secs(STALL_TIMEOUT_SECS) {
                    return Err(format!("Segment {} stalled: {err}", args.seg_idx + 1));
                }
                return Err(format!("Segment {} read failed: {err}", args.seg_idx + 1));
            }
        }
    }
    if offset > args.end {
        if let Ok(mut segs) = args.shared_segments.lock() {
            segs[args.seg_idx].done = true;
        }
    }
    Ok(())
}

fn probe_server(agent: &ureq::Agent, url: &str) -> (Option<u64>, bool) {
    if let Ok(resp) = agent.head(url).call() {
        let len = resp
            .header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok());
        let ranges = resp
            .header("Accept-Ranges")
            .is_some_and(|v| v.to_ascii_lowercase().contains("bytes"));
        return (len, ranges);
    }
    (None, false)
}

fn part_file_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

struct SpeedThrottle {
    window_start: Instant,
    bytes_in_window: u64,
}

impl SpeedThrottle {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            bytes_in_window: 0,
        }
    }

    fn consume(&mut self, bytes: u64, limit_kbps: u64) {
        if limit_kbps == 0 {
            return;
        }
        let max_bytes_per_sec = limit_kbps.saturating_mul(1024);
        self.bytes_in_window += bytes;
        let elapsed = self.window_start.elapsed();
        let target =
            Duration::from_secs_f64(self.bytes_in_window as f64 / max_bytes_per_sec as f64);
        if target > elapsed {
            thread::sleep((target - elapsed).min(Duration::from_millis(250)));
        }
        if self.window_start.elapsed() >= Duration::from_secs(1) {
            self.window_start = Instant::now();
            self.bytes_in_window = 0;
        }
    }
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
    fn computes_single_or_multipart_byte_ranges_cleanly() {
        let small = compute_segments(100_000, 4);
        assert_eq!(small.len(), 1);
        assert_eq!((small[0].start, small[0].end), (0, 99_999));

        let large = compute_segments(1_000_003, 4);
        assert_eq!(large.len(), 4);
        assert_eq!(large.first().unwrap().start, 0);
        assert_eq!(large.last().unwrap().end, 1_000_002);
        let sum: u64 = large.iter().map(SegmentState::total).sum();
        assert_eq!(sum, 1_000_003);
    }

    #[test]
    fn validates_download_urls_and_resets_interrupted_items_on_load() {
        assert!(validate_download_url("https://example.com/archive.tar.gz").is_ok());
        assert!(validate_download_url("pane://settings").is_err());

        let dir = std::env::temp_dir().join(format!("pane-dl-store-{}", Uuid::new_v4()));
        let path = dir.join("downloads_queue.json");
        let store = DownloadHistoryStore {
            items: vec![ManagedDownloadItem {
                id: Uuid::new_v4(),
                url: "https://example.com/a.zip".into(),
                filename: "a.zip".into(),
                save_dir: dir.clone(),
                destination: None,
                total_bytes: Some(1000),
                downloaded_bytes: 500,
                speed_bps: 120,
                status: ManagedDownloadStatus::Downloading,
                segments: Vec::new(),
                supports_ranges: true,
                created_at: 10,
            }],
        };
        store.save(&path).unwrap();
        let loaded = DownloadHistoryStore::load(&path);
        assert_eq!(loaded.items[0].status, ManagedDownloadStatus::Paused);
        assert_eq!(loaded.items[0].speed_bps, 0);
        let _ = fs::remove_dir_all(dir);
    }
}
