//! Persisted offline vault index schema, snapshot DTOs, ownership/orphan pruning, collection page
//! rendering, download queue state machine, cover GC, and HTTP media/range helpers.
//!
//! Invariants:
//! - [`OfflineIndex`] preserves 100% camelCase JSON schema compatibility with v1.0.x Desktop
//!   `index.json` files, migrating legacy `standalone_track_ids == None` without losing solo tracks.
//! - A track remains owned while present in `standalone_track_ids` OR referenced by at least one
//!   collection in `collections`. [`OfflineIndex::detach_orphans`] removes only unowned tracks.
//! - Every `purge_all` increments `QueueState::generation` so stale in-flight downloads from a
//!   previous account or session can never commit files or index updates.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use reqwest::{redirect, Client, Url};
use serde::{Deserialize, Serialize};

use crate::catalog::model::{Entry, Header, Page};
use crate::library::fs_secure;
use crate::offline::seao::{
    is_allowed_cover_mime, is_allowed_media_redirect, is_safe_id, OfflineSource,
};
use crate::ytm::{strip_vl_prefix, USER_AGENT};

use super::title::resolve_safe_collection_title;

pub(crate) const MAX_COVER_BYTES: usize = 5 * 1024 * 1024;
pub(crate) const ORIGIN: &str = "https://music.youtube.com";
pub(crate) const UNPLAYABLE_SYNC_COOLDOWN: Duration = Duration::from_secs(6 * 3600);

fn default_source_complete() -> bool {
    true
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Validated `.seao` v2 encrypted audio source returned by [`super::manager::OfflineManager::get_encrypted_source`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfflineTrackSource {
    pub path: PathBuf,
    pub key: [u8; 32],
    pub salt: [u8; 32],
    pub chunk_size: u32,
    pub mime_type: String,
    pub total_bytes: u64,
}

impl OfflineTrackSource {
    /// Converts this validated source into the low-level [`OfflineSource`] expected by `.seao` readers.
    pub fn to_seao_source(&self) -> OfflineSource {
        OfflineSource {
            path: self.path.clone(),
            account_key: self.key,
            salt: self.salt,
            payload_len: self.total_bytes,
            chunk_size: self.chunk_size,
            mime_type: self.mime_type.clone(),
        }
    }
}

/// Persisted metadata for an encrypted offline track in `index.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTrackRecord {
    pub entry: Entry,
    pub size_bytes: u64,
    pub downloaded_at: u64,
    pub mime_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
    #[serde(default)]
    pub has_lyrics: bool,
}

/// Persisted metadata for an offline-pinned album, playlist, or podcast collection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineCollectionRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
    #[serde(default)]
    pub track_ids: Vec<String>,
    pub downloaded_at: u64,
    #[serde(default = "default_source_complete")]
    pub source_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<u64>,
}

/// Public read-only track snapshot emitted inside [`OfflineSnapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTrackSnapshot {
    pub entry: Entry,
    pub size_bytes: u64,
    pub downloaded_at: u64,
    pub has_lyrics: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
}

/// Public read-only collection snapshot emitted inside [`OfflineSnapshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineCollectionSnapshot {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
    pub track_ids: Vec<String>,
    pub downloaded_count: usize,
    pub total_count: usize,
    pub downloaded_at: u64,
    pub source_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<u64>,
}

/// Monotonic offline vault state published over `tokio::sync::watch::Sender<OfflineSnapshot>`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineSnapshot {
    pub generation: u64,
    pub revision: u64,
    pub tracks: Vec<OfflineTrackSnapshot>,
    pub collections: Vec<OfflineCollectionSnapshot>,
    pub queue: Vec<String>,
    pub progress: HashMap<String, u8>,
    pub total_bytes: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_track_ids: Vec<String>,
}

/// Persisted on-disk vault index (`<offline_dir>/index.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfflineIndex {
    #[serde(default)]
    pub(crate) tracks: Vec<OfflineTrackRecord>,
    #[serde(default)]
    pub(crate) collections: Vec<OfflineCollectionRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) standalone_track_ids: Option<HashSet<String>>,
    #[serde(default)]
    pub(crate) suppressed_track_ids: HashSet<String>,
    #[serde(default)]
    pub(crate) unplayable_track_ids: HashSet<String>,
}

impl OfflineIndex {
    /// Loads and sanitizes `index.json` against the actual `tracks/` directory on startup.
    pub(crate) fn load_and_sanitize(offline_dir: &Path) -> Self {
        let index_file = offline_dir.join("index.json");
        let mut index: Self = fs::read_to_string(&index_file)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let tracks_dir = offline_dir.join("tracks");
        index.tracks.retain(|t| {
            is_safe_id(&t.entry.id) && tracks_dir.join(format!("{}.seao", t.entry.id)).is_file()
        });

        let mut seen = HashSet::new();
        index.tracks.reverse();
        index.tracks.retain(|t| seen.insert(t.entry.id.clone()));
        index.tracks.reverse();

        let mut dirty = false;
        let track_albums: HashMap<String, String> = index
            .tracks
            .iter()
            .filter(|t| !t.entry.album.trim().is_empty())
            .map(|t| (t.entry.id.clone(), t.entry.album.clone()))
            .collect();

        for collection in &mut index.collections {
            let stripped = strip_vl_prefix(&collection.id);
            if stripped != collection.id {
                collection.id = stripped.to_owned();
                dirty = true;
            }
            let mut seen_tracks = HashSet::new();
            let before_len = collection.track_ids.len();
            collection
                .track_ids
                .retain(|id| is_safe_id(id) && seen_tracks.insert(id.clone()));
            if collection.track_ids.len() != before_len {
                dirty = true;
            }
            let first_track_album = collection
                .track_ids
                .iter()
                .find_map(|tid| track_albums.get(tid).map(String::as_str));
            let safe_title = resolve_safe_collection_title(
                Some(&collection.title),
                None,
                first_track_album,
                &collection.kind,
                &collection.id,
            );
            if safe_title != collection.title {
                collection.title = safe_title;
                dirty = true;
            }
        }

        let mut seen_cols = HashSet::new();
        index.collections.reverse();
        index
            .collections
            .retain(|c| is_safe_id(&c.id) && seen_cols.insert(c.id.clone()));
        index.collections.reverse();

        if index.standalone_track_ids.is_none() {
            index.standalone_track_ids = Some(
                index
                    .tracks
                    .iter()
                    .filter(|track| {
                        !index
                            .collections
                            .iter()
                            .any(|col| col.track_ids.contains(&track.entry.id))
                    })
                    .map(|track| track.entry.id.clone())
                    .collect(),
            );
        }
        if let Some(ids) = &mut index.standalone_track_ids {
            ids.retain(|id| is_safe_id(id));
        }
        index.suppressed_track_ids.retain(|id| is_safe_id(id));
        index.unplayable_track_ids.retain(|id| is_safe_id(id));
        if dirty && index_file.is_file() {
            if let Ok(raw) = serde_json::to_string(&index) {
                let _ = fs_secure::write_private_atomic(&index_file, raw.as_bytes());
            }
        }
        index
    }

    pub(crate) fn owns_track(&self, id: &str) -> bool {
        self.standalone_track_ids
            .as_ref()
            .is_some_and(|ids| ids.contains(id))
            || self
                .collections
                .iter()
                .any(|collection| collection.track_ids.iter().any(|track| track == id))
    }

    pub(crate) fn detach_orphans(&mut self, candidates: Vec<String>) -> Vec<String> {
        let mut seen = HashSet::new();
        let orphaned: Vec<String> = candidates
            .into_iter()
            .filter(|id| is_safe_id(id) && seen.insert(id.clone()) && !self.owns_track(id))
            .collect();
        let ids: HashSet<&str> = orphaned.iter().map(String::as_str).collect();
        self.tracks
            .retain(|track| !ids.contains(track.entry.id.as_str()));
        orphaned
    }

    pub(crate) fn build_snapshot(&self, q: &QueueState) -> OfflineSnapshot {
        let downloaded_ids: HashSet<&str> = self.tracks.iter().map(|t| t.entry.id.as_str()).collect();
        let mut total_bytes = 0u64;

        let mut tracks: Vec<OfflineTrackSnapshot> = self
            .tracks
            .iter()
            .map(|rec| {
                total_bytes = total_bytes.saturating_add(rec.size_bytes);
                OfflineTrackSnapshot {
                    entry: rec.entry.clone(),
                    size_bytes: rec.size_bytes,
                    downloaded_at: rec.downloaded_at,
                    has_lyrics: rec.has_lyrics,
                    cover_hash: rec.cover_hash.clone(),
                }
            })
            .collect();
        tracks.sort_by_key(|t| std::cmp::Reverse(t.downloaded_at));

        let track_albums: HashMap<&str, &str> = self
            .tracks
            .iter()
            .filter(|t| !t.entry.album.trim().is_empty())
            .map(|t| (t.entry.id.as_str(), t.entry.album.as_str()))
            .collect();

        let mut collections: Vec<OfflineCollectionSnapshot> = self
            .collections
            .iter()
            .map(|col| {
                let downloaded_count = col
                    .track_ids
                    .iter()
                    .filter(|id| downloaded_ids.contains(id.as_str()))
                    .count();
                let first_track_album = col
                    .track_ids
                    .iter()
                    .find_map(|tid| track_albums.get(tid.as_str()).copied());
                let safe_title = resolve_safe_collection_title(
                    Some(&col.title),
                    None,
                    first_track_album,
                    &col.kind,
                    &col.id,
                );
                OfflineCollectionSnapshot {
                    id: col.id.clone(),
                    kind: col.kind.clone(),
                    title: safe_title,
                    subtitle: col.subtitle.clone(),
                    artist: col.artist.clone(),
                    artist_id: col.artist_id.clone(),
                    description: col.description.clone(),
                    cover: col.cover.clone(),
                    cover_hash: col.cover_hash.clone(),
                    total_count: col.track_ids.len(),
                    downloaded_count,
                    track_ids: col.track_ids.clone(),
                    downloaded_at: col.downloaded_at,
                    source_complete: col.source_complete,
                    last_synced_at: col.last_synced_at,
                }
            })
            .collect();
        collections.sort_by_key(|c| std::cmp::Reverse(c.downloaded_at));

        let mut queue: Vec<String> = q.in_progress.keys().cloned().collect();
        queue.sort();

        let mut unavailable_set: HashSet<String> = self
            .unplayable_track_ids
            .iter()
            .filter(|id| !downloaded_ids.contains(id.as_str()))
            .cloned()
            .collect();
        for (id, at) in &q.unplayable_cooldown {
            if at.elapsed() < UNPLAYABLE_SYNC_COOLDOWN && !downloaded_ids.contains(id.as_str()) {
                unavailable_set.insert(id.clone());
            }
        }
        let mut unavailable_track_ids: Vec<String> = unavailable_set.into_iter().collect();
        unavailable_track_ids.sort();

        OfflineSnapshot {
            generation: q.generation,
            revision: q.revision,
            tracks,
            collections,
            queue,
            progress: q.in_progress.clone(),
            total_bytes,
            unavailable_track_ids,
        }
    }

    pub(crate) fn collection_page(&self, kind: &str, id: &str) -> Option<Page> {
        let bare_id = strip_vl_prefix(id);
        let track_map: HashMap<&str, &OfflineTrackRecord> = self
            .tracks
            .iter()
            .map(|t| (t.entry.id.as_str(), t))
            .collect();

        if let Some(col) = self
            .collections
            .iter()
            .find(|c| c.id == bare_id || c.id == id)
        {
            let tracks: Vec<Entry> = col
                .track_ids
                .iter()
                .filter_map(|tid| track_map.get(tid.as_str()).map(|rec| rec.entry.clone()))
                .collect();
            let header = Header {
                title: resolve_safe_collection_title(
                    Some(&col.title),
                    None,
                    tracks.first().map(|t| t.album.as_str()),
                    &col.kind,
                    &col.id,
                ),
                subtitle: col.subtitle.clone(),
                description: col.description.clone(),
                cover: col.cover.clone(),
                artist: col.artist.clone(),
                artist_id: col.artist_id.clone(),
                stats: format!("{}", tracks.len()),
                ..Header::default()
            };
            return Some(Page {
                header: Some(header),
                tracks,
                ..Page::default()
            });
        }

        if kind == "album" {
            let album_tracks: Vec<Entry> = self
                .tracks
                .iter()
                .filter(|t| t.entry.album_id.as_deref() == Some(bare_id))
                .map(|rec| rec.entry.clone())
                .collect();
            if !album_tracks.is_empty() {
                let first = &album_tracks[0];
                let raw_album = if first.album.trim().is_empty() {
                    first.title.as_str()
                } else {
                    first.album.as_str()
                };
                let header = Header {
                    title: resolve_safe_collection_title(
                        Some(raw_album),
                        None,
                        None,
                        "album",
                        bare_id,
                    ),
                    subtitle: first.artist.clone(),
                    cover: first.cover.clone(),
                    artist: first.artist.clone(),
                    artist_id: first.artist_id.clone(),
                    stats: format!("{}", album_tracks.len()),
                    ..Header::default()
                };
                return Some(Page {
                    header: Some(header),
                    tracks: album_tracks,
                    ..Page::default()
                });
            }
        }
        None
    }

    pub(crate) fn gc_unused_covers(&self, covers_dir: &Path) {
        let mut referenced: HashSet<&str> = HashSet::new();
        for track in &self.tracks {
            if let Some(h) = track.cover_hash.as_deref() {
                referenced.insert(h);
            }
        }
        for col in &self.collections {
            if let Some(h) = col.cover_hash.as_deref() {
                referenced.insert(h);
            }
        }
        let Ok(entries) = fs::read_dir(covers_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("seao") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                if !referenced.contains(stem) {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}

/// Active download progress, monotonic generation/revision counters, and job token registry.
#[derive(Default)]
pub(crate) struct QueueState {
    pub(crate) in_progress: HashMap<String, u8>,
    pub(crate) jobs: HashMap<String, u64>,
    pub(crate) next_job: u64,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) unplayable_cooldown: HashMap<String, Instant>,
}

impl QueueState {
    pub(crate) fn changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    pub(crate) fn start_job(&mut self, id: &str) -> (u64, u64) {
        self.next_job = self.next_job.wrapping_add(1);
        let job = self.next_job;
        self.jobs.insert(id.to_owned(), job);
        self.in_progress.insert(id.to_owned(), 0);
        self.changed();
        (self.generation, job)
    }

    pub(crate) fn is_current(&self, id: &str, generation: u64, job: u64) -> bool {
        self.generation == generation && self.jobs.get(id) == Some(&job)
    }

    pub(crate) fn set_progress(
        &mut self,
        id: &str,
        generation: u64,
        job: u64,
        percent: u8,
    ) -> bool {
        if !self.is_current(id, generation, job) {
            return false;
        }
        self.in_progress.insert(id.to_owned(), percent.min(100));
        self.changed();
        true
    }

    pub(crate) fn finish_job(&mut self, id: &str, generation: u64, job: u64) {
        if self.is_current(id, generation, job) {
            self.jobs.remove(id);
            self.in_progress.remove(id);
            self.changed();
        }
    }

    pub(crate) fn cancel(&mut self, id: &str) {
        self.jobs.remove(id);
        self.in_progress.remove(id);
        self.changed();
    }

    pub(crate) fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.in_progress.clear();
        self.jobs.clear();
        self.unplayable_cooldown.clear();
        self.changed();
    }
}

/// RAII temporary container guard removing only its own `.tmp` path on drop/error/cancel.
pub(crate) struct PendingDownload(pub(crate) PathBuf);

impl Drop for PendingDownload {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn is_loopback_http(url: &Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
}

pub(crate) fn build_media_http_client(allow_loopback: bool) -> Client {
    Client::builder()
        .user_agent(USER_AGENT)
        .redirect(redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("too many redirects")
            } else if is_allowed_media_redirect(attempt.url())
                || (allow_loopback && is_loopback_http(attempt.url()))
            {
                attempt.follow()
            } else {
                attempt.error("blocked redirect target")
            }
        }))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .tcp_nodelay(true)
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub(crate) fn decode_cover_data_uri(after_data: &str) -> Result<(Vec<u8>, String), String> {
    let (meta, b64) = after_data
        .split_once(',')
        .ok_or_else(|| "invalid_cover_data".to_owned())?;
    let mime = meta.split(';').next().unwrap_or("image/jpeg").trim();
    if !is_allowed_cover_mime(mime) || b64.len() > MAX_COVER_BYTES * 2 {
        return Err("unsupported_cover_mime".into());
    }
    let cleaned: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&cleaned)
        .map_err(|_| "invalid_cover_base64".to_owned())?;
    if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES {
        return Err("invalid_cover_size".into());
    }
    Ok((bytes, mime.to_owned()))
}

pub(crate) fn remove_track_files(offline_dir: &Path, id: &str) {
    let _ = fs::remove_file(offline_dir.join("tracks").join(format!("{id}.seao")));
    let _ = fs::remove_file(offline_dir.join("lyrics").join(format!("{id}.json")));
    let prefix = format!("{id}.seao.");
    if let Ok(entries) = fs::read_dir(offline_dir.join("tracks")) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix) && name.ends_with(".tmp") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

pub(crate) fn stream_download_error(error: reqwest::Error) -> String {
    error.without_url().to_string()
}

pub(crate) fn is_browser_user_agent(ua: &str) -> bool {
    !ua.contains("com.google.android") && !ua.contains("Dalvik")
}

pub(crate) fn content_range_starts_at(header_val: Option<&str>, expected_start: u64) -> bool {
    let Some(raw) = header_val.map(str::trim) else {
        return false;
    };
    let Some(rest) = raw.strip_prefix("bytes ") else {
        return false;
    };
    let Some((start_s, _)) = rest.trim().split_once('-') else {
        return false;
    };
    start_s.trim().parse::<u64>().ok() == Some(expected_start)
}

pub(crate) fn cleanup_stale_temps(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
            let _ = fs::remove_file(path);
        }
    }
}
