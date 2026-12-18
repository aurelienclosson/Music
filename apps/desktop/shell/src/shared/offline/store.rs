//! Core `OfflineStore` lifecycle, encrypted `.seao` source validation, offline collection page
//! rendering, monotonic state snapshots, cover garbage collection, and atomic logout purge.
//!
//! Invariants:
//! - All disk commits and removals serialize under `mutation` (never held across an `.await`),
//!   and [`OfflineStore::write_if_current`] refuses writes when `generation`, job token, or
//!   `auth.offline_key()` has changed.
//! - Outbound HTTP media redirects are restricted to [`is_allowed_media_redirect`] with a max of
//!   5 hops.
//! - Signing out or calling [`OfflineStore::purge_all`] atomically increments `generation`,
//!   cancels all sync/download jobs, wipes `tracks/`, `covers/`, `lyrics/`, and `index.json`,
//!   and recreates `0700` owner-only directories.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::{redirect, Client};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use seaowcore::offline::seao::{
    extract_proxy_cover_hash, is_allowed_media_redirect, is_safe_id, read_container_header,
    OfflineSource,
};

use crate::auth::Auth;
use crate::fs_secure;
use crate::player::Player;
use crate::stream_proxy::StreamProxy;
use crate::ytm::model::{Entry, Header, Lyrics, Page};
use crate::ytm::USER_AGENT;

use super::model::{
    OfflineCollectionView, OfflineIndex, OfflineStateView, OfflineTrackRecord, OfflineTrackView,
};
use super::queue::{locked, QueueState, OFFLINE_EVENT, UNPLAYABLE_SYNC_COOLDOWN};

pub struct OfflineStore {
    pub(super) base_dir: PathBuf,
    pub(super) auth: Arc<Auth>,
    pub(super) http: Client,
    pub(super) index: Mutex<OfflineIndex>,
    pub(super) queue: Mutex<QueueState>,
    // Serializes disk commits with deletion. Never held across an await.
    pub(super) mutation: Mutex<()>,
    pub(super) sync: tokio::sync::Mutex<()>,
}

fn cleanup_stale_temps(dir: &Path) {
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

impl OfflineStore {
    pub fn new(base_dir: PathBuf, auth: Arc<Auth>) -> Arc<Self> {
        let _ = fs_secure::ensure_private_dir(&base_dir);
        let _ = fs_secure::ensure_private_dir(&base_dir.join("tracks"));
        let _ = fs_secure::ensure_private_dir(&base_dir.join("covers"));
        let _ = fs_secure::ensure_private_dir(&base_dir.join("lyrics"));
        cleanup_stale_temps(&base_dir.join("tracks"));
        cleanup_stale_temps(&base_dir.join("covers"));

        let index_file = base_dir.join("index.json");
        let mut index: OfflineIndex = fs::read_to_string(&index_file)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        // Filter out any orphan track records whose `.seao` container is missing on disk
        let tracks_dir = base_dir.join("tracks");
        index.tracks.retain(|t| {
            is_safe_id(&t.entry.id) && tracks_dir.join(format!("{}.seao", t.entry.id)).is_file()
        });
        let mut seen = HashSet::new();
        index.tracks.reverse();
        index
            .tracks
            .retain(|track| seen.insert(track.entry.id.clone()));
        index.tracks.reverse();
        for collection in &mut index.collections {
            collection.id = collection
                .id
                .strip_prefix("VL")
                .unwrap_or(&collection.id)
                .to_owned();
            let mut seen = HashSet::new();
            collection
                .track_ids
                .retain(|id| is_safe_id(id) && seen.insert(id.clone()));
        }
        let mut seen = HashSet::new();
        index.collections.reverse();
        index
            .collections
            .retain(|collection| is_safe_id(&collection.id) && seen.insert(collection.id.clone()));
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
                            .any(|collection| collection.track_ids.contains(&track.entry.id))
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

        let http = Client::builder()
            .user_agent(USER_AGENT)
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    attempt.error("too many redirects")
                } else if is_allowed_media_redirect(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("blocked redirect target")
                }
            }))
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .tcp_nodelay(true)
            .build()
            .unwrap_or_else(|_| Client::new());

        Arc::new(Self {
            base_dir,
            auth,
            http,
            index: Mutex::new(index),
            queue: Mutex::new(QueueState::default()),
            mutation: Mutex::new(()),
            sync: tokio::sync::Mutex::new(()),
        })
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.base_dir.join("covers")
    }

    pub fn track_path(&self, id: &str) -> PathBuf {
        self.base_dir.join("tracks").join(format!("{id}.seao"))
    }

    pub fn cover_path(&self, hash: &str) -> PathBuf {
        self.base_dir.join("covers").join(format!("{hash}.seao"))
    }

    pub fn lyrics_path(&self, id: &str) -> PathBuf {
        self.base_dir.join("lyrics").join(format!("{id}.json"))
    }

    pub(super) fn write_if_current<T>(
        &self,
        generation: u64,
        account_key: &[u8; 32],
        job: Option<(&str, u64)>,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let _mutation = locked(&self.mutation);
        let current = {
            let q = locked(&self.queue);
            q.generation == generation
                && job.is_none_or(|(id, token)| q.is_current(id, generation, token))
        };
        if !current || self.auth.offline_key().as_ref() != Some(account_key) {
            return Err("aborted".into());
        }
        write()
    }

    pub(super) fn save_index(&self, idx: &OfflineIndex) {
        if let Ok(raw) = serde_json::to_string(idx) {
            let _ = fs_secure::write_private_atomic(
                &self.base_dir.join("index.json"),
                raw.as_bytes(),
            );
        }
    }

    pub(super) fn gc_unused_covers(&self, idx: &OfflineIndex) {
        let mut referenced: HashSet<&str> = HashSet::new();
        for track in &idx.tracks {
            if let Some(h) = track.cover_hash.as_deref() {
                referenced.insert(h);
            }
        }
        for col in &idx.collections {
            if let Some(h) = col.cover_hash.as_deref() {
                referenced.insert(h);
            }
        }
        let Ok(entries) = fs::read_dir(self.covers_dir()) else {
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

    /// Returns a validated `OfflineSource` if `id` is downloaded and its `.seao` header matches
    /// the signed-in account.
    pub fn get_encrypted_source(&self, id: &str) -> Option<OfflineSource> {
        if !is_safe_id(id) {
            return None;
        }
        let account_key = self.auth.offline_key()?;
        let path = self.track_path(id);
        let mut f = File::open(&path).ok()?;
        let header = read_container_header(&mut f, &account_key).ok()?;
        if header.payload_len == 0 {
            return None;
        }
        Some(OfflineSource {
            path,
            account_key,
            salt: header.salt,
            payload_len: header.payload_len,
            chunk_size: header.chunk_size,
            mime_type: header.mime_type,
        })
    }

    /// Reads cached synchronized or plain lyrics for a downloaded track.
    pub fn get_lyrics(&self, id: &str) -> Option<Lyrics> {
        if !is_safe_id(id) {
            return None;
        }
        let raw = fs::read_to_string(self.lyrics_path(id)).ok()?;
        serde_json::from_str(&raw).ok()
    }

    fn rewrite_cover(
        &self,
        original: Option<&str>,
        cover_hash: Option<&str>,
        proxy: Option<&StreamProxy>,
    ) -> Option<String> {
        let effective_hash = cover_hash.or_else(|| original.and_then(extract_proxy_cover_hash));
        if let (Some(hash), Some(p)) = (effective_hash, proxy) {
            if self.cover_path(hash).is_file() {
                return Some(p.cover_url(hash));
            }
        }
        original
            .filter(|u| !u.trim().starts_with("http://127.0.0.1:"))
            .map(ToOwned::to_owned)
    }

    /// Builds a `Page` for an offline-downloaded collection (`album`, `playlist`, `podcast`) when
    /// offline.
    pub fn collection_page(
        &self,
        kind: &str,
        id: &str,
        proxy: Option<&StreamProxy>,
    ) -> Option<Page> {
        let bare_id = id.strip_prefix("VL").unwrap_or(id);
        let idx = locked(&self.index);
        let track_map: HashMap<&str, &OfflineTrackRecord> =
            idx.tracks.iter().map(|t| (t.entry.id.as_str(), t)).collect();

        if let Some(col) = idx
            .collections
            .iter()
            .find(|c| c.id == bare_id || c.id == id)
        {
            let mut tracks = Vec::with_capacity(col.track_ids.len());
            for tid in &col.track_ids {
                if let Some(rec) = track_map.get(tid.as_str()) {
                    let mut entry = rec.entry.clone();
                    entry.cover =
                        self.rewrite_cover(entry.cover.as_deref(), rec.cover_hash.as_deref(), proxy);
                    tracks.push(entry);
                }
            }
            let cover =
                self.rewrite_cover(col.cover.as_deref(), col.cover_hash.as_deref(), proxy);
            let header = Header {
                title: col.title.clone(),
                subtitle: col.subtitle.clone(),
                description: col.description.clone(),
                cover,
                artist: col.artist.clone(),
                artist_id: col.artist_id.clone(),
                stats: format!("{}", tracks.len()),
                order: None,
                ..Header::default()
            };
            return Some(Page {
                header: Some(header),
                tracks,
                shelves: Vec::new(),
                continuation: None,
                songs_playlist_id: None,
            });
        }

        // Fallback for an album whose tracks were downloaded individually
        if kind == "album" {
            let album_tracks: Vec<Entry> = idx
                .tracks
                .iter()
                .filter(|t| t.entry.album_id.as_deref() == Some(bare_id))
                .map(|rec| {
                    let mut e = rec.entry.clone();
                    e.cover =
                        self.rewrite_cover(e.cover.as_deref(), rec.cover_hash.as_deref(), proxy);
                    e
                })
                .collect();
            if !album_tracks.is_empty() {
                let first = &album_tracks[0];
                let header = Header {
                    title: if first.album.is_empty() {
                        first.title.clone()
                    } else {
                        first.album.clone()
                    },
                    subtitle: first.artist.clone(),
                    description: String::new(),
                    cover: first.cover.clone(),
                    artist: first.artist.clone(),
                    artist_id: first.artist_id.clone(),
                    stats: format!("{}", album_tracks.len()),
                    order: None,
                    ..Header::default()
                };
                return Some(Page {
                    header: Some(header),
                    tracks: album_tracks,
                    shelves: Vec::new(),
                    continuation: None,
                    songs_playlist_id: None,
                });
            }
        }
        None
    }

    pub fn state_view(&self, proxy: Option<&StreamProxy>) -> OfflineStateView {
        let _mutation = locked(&self.mutation);
        self.snapshot(proxy)
    }

    fn snapshot(&self, proxy: Option<&StreamProxy>) -> OfflineStateView {
        let idx = locked(&self.index);
        let q = locked(&self.queue);

        let downloaded_ids: HashSet<&str> = idx.tracks.iter().map(|t| t.entry.id.as_str()).collect();
        let mut total_bytes = 0u64;

        let mut tracks: Vec<OfflineTrackView> = idx
            .tracks
            .iter()
            .map(|rec| {
                total_bytes = total_bytes.saturating_add(rec.size_bytes);
                let mut entry = rec.entry.clone();
                entry.cover =
                    self.rewrite_cover(entry.cover.as_deref(), rec.cover_hash.as_deref(), proxy);
                OfflineTrackView {
                    entry,
                    size_bytes: rec.size_bytes,
                    downloaded_at: rec.downloaded_at,
                    has_lyrics: rec.has_lyrics,
                }
            })
            .collect();
        tracks.sort_by_key(|t| std::cmp::Reverse(t.downloaded_at));

        let mut collections: Vec<OfflineCollectionView> = idx
            .collections
            .iter()
            .map(|col| {
                let downloaded_count = col
                    .track_ids
                    .iter()
                    .filter(|id| downloaded_ids.contains(id.as_str()))
                    .count();
                let cover =
                    self.rewrite_cover(col.cover.as_deref(), col.cover_hash.as_deref(), proxy);
                OfflineCollectionView {
                    id: col.id.clone(),
                    kind: col.kind.clone(),
                    title: col.title.clone(),
                    subtitle: col.subtitle.clone(),
                    artist: col.artist.clone(),
                    artist_id: col.artist_id.clone(),
                    description: col.description.clone(),
                    cover,
                    total_count: col.track_ids.len(),
                    downloaded_count,
                    track_ids: col.track_ids.clone(),
                    downloaded_at: col.downloaded_at,
                    source_complete: col.source_complete,
                    last_synced_at: col.last_synced_at,
                    transfer_track_ids: q.collection_transfers.get(&col.id).cloned(),
                }
            })
            .collect();
        collections.sort_by_key(|c| std::cmp::Reverse(c.downloaded_at));

        let mut queue: Vec<String> = q.in_progress.keys().cloned().collect();
        for item in &q.queued {
            if !queue.contains(&item.entry.id) {
                queue.push(item.entry.id.clone());
            }
        }

        let mut unavailable_set: HashSet<String> = idx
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

        OfflineStateView {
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

    pub fn emit_state(&self, app: &AppHandle) {
        // Keep snapshot creation and delivery ordered with purge/removal/progress.
        let _mutation = locked(&self.mutation);
        let proxy = app.try_state::<Player>().and_then(|p| p.proxy().cloned());
        let state = self.snapshot(proxy.as_ref());
        let _ = app.emit(OFFLINE_EVENT, json!({ "type": "state", "state": state }));
    }

    pub(super) fn emit_progress(
        &self,
        app: &AppHandle,
        id: &str,
        percent: u8,
        generation: u64,
        revision: u64,
    ) {
        let _ = app.emit(
            OFFLINE_EVENT,
            json!({
                "type": "progress",
                "id": id,
                "percent": percent,
                "generation": generation,
                "revision": revision
            }),
        );
    }

    /// Purges all encrypted offline containers, covers, lyrics, and index metadata (called on
    /// logout, account switch, or settings clear).
    pub fn purge_all(&self, app: Option<&AppHandle>) {
        let mutation = locked(&self.mutation);
        {
            let mut q = locked(&self.queue);
            q.reset();
        }
        {
            let mut idx = locked(&self.index);
            idx.tracks.clear();
            idx.collections.clear();
            idx.standalone_track_ids = Some(HashSet::new());
            idx.suppressed_track_ids.clear();
            idx.unplayable_track_ids.clear();
            self.save_index(&idx);
        }
        let _ = fs::remove_dir_all(self.base_dir.join("tracks"));
        let _ = fs::remove_dir_all(self.base_dir.join("covers"));
        let _ = fs::remove_dir_all(self.base_dir.join("lyrics"));
        let _ = fs::remove_file(self.base_dir.join("index.json"));
        let _ = fs_secure::ensure_private_dir(&self.base_dir.join("tracks"));
        let _ = fs_secure::ensure_private_dir(&self.base_dir.join("covers"));
        let _ = fs_secure::ensure_private_dir(&self.base_dir.join("lyrics"));
        drop(mutation);

        if let Some(app) = app {
            self.emit_state(app);
        }
    }

    pub fn remove_track(&self, app: &AppHandle, id: &str) {
        self.remove_track_data(id);
        self.emit_state(app);
    }

    pub(super) fn remove_track_data(&self, id: &str) {
        if !is_safe_id(id) {
            return;
        }
        let _mutation = locked(&self.mutation);
        {
            let mut q = locked(&self.queue);
            q.cancel(id);
            q.next_job = q.next_job.wrapping_add(1);
            let version = q.next_job;
            q.suppression_versions.insert(id.to_owned(), version);
        }
        {
            let mut idx = locked(&self.index);
            idx.tracks.retain(|t| t.entry.id != id);
            idx.suppressed_track_ids.insert(id.to_owned());
            if let Some(ids) = &mut idx.standalone_track_ids {
                ids.remove(id);
            }
            self.save_index(&idx);
            self.gc_unused_covers(&idx);
        }
        self.remove_track_files(id);
    }

    pub(super) fn remove_track_files(&self, id: &str) {
        let _ = fs::remove_file(self.track_path(id));
        let _ = fs::remove_file(self.lyrics_path(id));
        let prefix = format!("{id}.seao.");
        if let Ok(entries) = fs::read_dir(self.base_dir.join("tracks")) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(&prefix) && name.ends_with(".tmp") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    pub fn remove_collection(&self, app: &AppHandle, id: &str) {
        self.remove_collection_data(id);
        self.emit_state(app);
    }

    pub(super) fn remove_collection_data(&self, id: &str) {
        let bare = id.strip_prefix("VL").unwrap_or(id);
        let _mutation = locked(&self.mutation);
        let removed_tracks = {
            let mut idx = locked(&self.index);
            let mut target_tracks = Vec::new();
            idx.collections.retain(|c| {
                if c.id == bare || c.id == id {
                    target_tracks.extend(c.track_ids.iter().cloned());
                    false
                } else {
                    true
                }
            });
            let to_delete = idx.detach_orphans(target_tracks);
            self.save_index(&idx);
            self.gc_unused_covers(&idx);
            to_delete
        };

        {
            let mut q = locked(&self.queue);
            q.collection_requests.remove(bare);
            q.collection_requests.remove(id);
            q.collection_transfers.remove(bare);
            q.collection_transfers.remove(id);
            for key in [bare, id] {
                if let Some((_, cancel)) = q.collection_syncs.remove(key) {
                    cancel.cancel();
                }
            }
            for tid in &removed_tracks {
                q.cancel(tid);
            }
            q.changed();
        }

        for tid in &removed_tracks {
            if is_safe_id(tid) {
                self.remove_track_files(tid);
            }
        }
    }
}
