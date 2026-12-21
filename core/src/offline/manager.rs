//! Headless encrypted `.seao` v2 offline vault manager, RAM-only cover/range decryption,
//! cached lyrics persistence, ownership-safe removals, and atomic logout purge.
//!
//! Zero Tauri or WebView dependencies; shared across Desktop and Android native builds:
//! - Rooted at `offline_dir` (`Seaow/<channel>/offline`) with `0700` owner-only subdirectories
//!   (`tracks/<id>.seao`, `covers/<hash>.seao`, `lyrics/<id>.json`) and atomic `0600` `index.json`.
//! - Streaming 64 KiB `ChaCha20-Poly1305` downloads and SSRF-safe cover encryption live in
//!   [`super::download`]; v1.0.x-compatible index models and queue state live in [`super::store`].
//! - [`OfflineManager::purge_all`] atomically bumps `generation`, aborts in-flight commits, wipes
//!   all encrypted files and metadata, and recreates owner-only `0700` directories.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use reqwest::Client;
use tokio::sync::watch;

use crate::catalog::model::{Lyrics, Page};
use crate::library::fs_secure;
use crate::offline::seao::{
    is_allowed_cover_url, is_allowed_stream_url, is_safe_id, normalize_cover_url,
    read_container_header, read_encrypted_blob, read_encrypted_range, SeaoHeader,
};
use crate::ytm::strip_vl_prefix;

pub use super::store::{
    OfflineCollectionRecord, OfflineCollectionSnapshot, OfflineSnapshot, OfflineTrackRecord,
    OfflineTrackSnapshot, OfflineTrackSource,
};
use super::store::{
    build_media_http_client, cleanup_stale_temps, locked, remove_track_files, OfflineIndex,
    QueueState,
};
use super::title::resolve_safe_collection_title;

/// Decoupled provider for the active account's 32-byte `.seao` offline vault master key.
pub trait OfflineVaultKeyProvider: Send + Sync {
    fn vault_key(&self) -> Option<[u8; 32]>;
}

/// Headless `.seao` v2 offline vault manager, streaming downloader, cover store, and lyrics cache.
pub struct OfflineManager {
    pub(super) offline_dir: PathBuf,
    pub(super) http: Client,
    key_provider: Option<Arc<dyn OfflineVaultKeyProvider>>,
    active_key: Mutex<Option<[u8; 32]>>,
    pub(super) index: Mutex<OfflineIndex>,
    pub(super) queue: Mutex<QueueState>,
    pub(super) mutation: Mutex<()>,
    snapshot_tx: watch::Sender<OfflineSnapshot>,
    #[cfg(test)]
    allow_loopback_for_tests: bool,
}

impl OfflineManager {
    /// Opens or initializes an encrypted offline vault rooted at `offline_dir`.
    pub fn new(offline_dir: PathBuf) -> Arc<Self> {
        Self::build(offline_dir, None, false)
    }

    /// Opens an offline vault wired to an external account vault key provider.
    pub fn with_key_provider(
        offline_dir: PathBuf,
        key_provider: Arc<dyn OfflineVaultKeyProvider>,
    ) -> Arc<Self> {
        Self::build(offline_dir, Some(key_provider), false)
    }

    #[cfg(test)]
    pub(crate) fn new_for_loopback_tests(offline_dir: PathBuf) -> Arc<Self> {
        Self::build(offline_dir, None, true)
    }

    fn build(
        offline_dir: PathBuf,
        key_provider: Option<Arc<dyn OfflineVaultKeyProvider>>,
        #[allow(unused_variables)] allow_loopback: bool,
    ) -> Arc<Self> {
        let _ = fs_secure::ensure_private_dir(&offline_dir);
        let _ = fs_secure::ensure_private_dir(&offline_dir.join("tracks"));
        let _ = fs_secure::ensure_private_dir(&offline_dir.join("covers"));
        let _ = fs_secure::ensure_private_dir(&offline_dir.join("lyrics"));
        cleanup_stale_temps(&offline_dir.join("tracks"));
        cleanup_stale_temps(&offline_dir.join("covers"));

        let index = OfflineIndex::load_and_sanitize(&offline_dir);
        let queue = QueueState::default();
        let initial_snap = index.build_snapshot(&queue);
        let (snapshot_tx, _) = watch::channel(initial_snap);

        #[cfg(not(test))]
        let loopback_flag = false;
        #[cfg(test)]
        let loopback_flag = allow_loopback;

        Arc::new(Self {
            offline_dir,
            http: build_media_http_client(loopback_flag),
            key_provider,
            active_key: Mutex::new(None),
            index: Mutex::new(index),
            queue: Mutex::new(queue),
            mutation: Mutex::new(()),
            snapshot_tx,
            #[cfg(test)]
            allow_loopback_for_tests: loopback_flag,
        })
    }

    pub fn set_vault_key(&self, key: Option<[u8; 32]>) {
        *locked(&self.active_key) = key;
    }

    pub fn vault_key(&self) -> Option<[u8; 32]> {
        self.key_provider
            .as_ref()
            .map_or_else(|| *locked(&self.active_key), |p| p.vault_key())
    }

    pub fn offline_dir(&self) -> &Path {
        &self.offline_dir
    }

    pub fn track_path(&self, id: &str) -> PathBuf {
        self.offline_dir.join("tracks").join(format!("{id}.seao"))
    }

    pub fn cover_path(&self, hash: &str) -> PathBuf {
        self.offline_dir.join("covers").join(format!("{hash}.seao"))
    }

    pub fn lyrics_path(&self, id: &str) -> PathBuf {
        self.offline_dir.join("lyrics").join(format!("{id}.json"))
    }

    /// Subscribes to live [`OfflineSnapshot`] updates over `tokio::sync::watch`.
    pub fn subscribe(&self) -> watch::Receiver<OfflineSnapshot> {
        self.snapshot_tx.subscribe()
    }

    /// Returns a consistent snapshot of all offline tracks, collections, and active progress.
    pub fn snapshot(&self) -> OfflineSnapshot {
        let _mutation = locked(&self.mutation);
        locked(&self.index).build_snapshot(&locked(&self.queue))
    }

    pub(super) fn publish_snapshot_locked(&self) {
        let snap = locked(&self.index).build_snapshot(&locked(&self.queue));
        let _ = self.snapshot_tx.send(snap);
    }

    pub(super) fn save_index(&self, idx: &OfflineIndex) {
        if let Ok(raw) = serde_json::to_string(idx) {
            let _ = fs_secure::write_private_atomic(
                &self.offline_dir.join("index.json"),
                raw.as_bytes(),
            );
        }
    }

    pub(super) fn write_if_current<T>(
        &self,
        generation: u64,
        vault_key: &[u8; 32],
        job: Option<(&str, u64)>,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let _mutation = locked(&self.mutation);
        let current = {
            let q = locked(&self.queue);
            q.generation == generation
                && job.is_none_or(|(id, token)| q.is_current(id, generation, token))
        };
        if !current || self.vault_key().is_some_and(|active| &active != vault_key) {
            return Err("aborted".into());
        }
        write()
    }

    pub(super) fn is_aborted(
        &self,
        id: &str,
        generation: u64,
        job: u64,
        vault_key: &[u8; 32],
    ) -> bool {
        !locked(&self.queue).is_current(id, generation, job)
            || self.vault_key().is_some_and(|active| &active != vault_key)
    }

    pub(super) fn report_progress(&self, id: &str, generation: u64, job: u64, percent: u8) {
        let _mutation = locked(&self.mutation);
        if locked(&self.queue).set_progress(id, generation, job, percent) {
            self.publish_snapshot_locked();
        }
    }

    pub(super) fn is_allowed_stream(&self, raw: &str) -> bool {
        #[cfg(not(test))]
        {
            is_allowed_stream_url(raw)
        }
        #[cfg(test)]
        {
            is_allowed_stream_url(raw)
                || (self.allow_loopback_for_tests
                    && reqwest::Url::parse(raw.trim())
                        .is_ok_and(|u| super::store::is_loopback_http(&u)))
        }
    }

    pub(super) fn is_allowed_cover(&self, raw: &str) -> bool {
        #[cfg(not(test))]
        {
            is_allowed_cover_url(raw)
        }
        #[cfg(test)]
        {
            is_allowed_cover_url(raw)
                || (self.allow_loopback_for_tests
                    && reqwest::Url::parse(raw.trim())
                        .is_ok_and(|u| super::store::is_loopback_http(&u)))
        }
    }

    /// Returns a validated [`OfflineTrackSource`] authenticated against the active vault key.
    pub fn get_encrypted_source(&self, track_id: &str) -> Option<OfflineTrackSource> {
        let key = self.vault_key()?;
        self.get_encrypted_source_with_key(track_id, &key)
    }

    /// Returns a validated [`OfflineTrackSource`] authenticated explicitly against `vault_key`.
    pub fn get_encrypted_source_with_key(
        &self,
        track_id: &str,
        vault_key: &[u8; 32],
    ) -> Option<OfflineTrackSource> {
        if !is_safe_id(track_id) {
            return None;
        }
        let path = self.track_path(track_id);
        let mut file = File::open(&path).ok()?;
        let header = read_container_header(&mut file, vault_key).ok()?;
        if header.payload_len == 0 {
            return None;
        }
        Some(OfflineTrackSource {
            path,
            key: *vault_key,
            salt: header.salt,
            chunk_size: header.chunk_size,
            mime_type: header.mime_type,
            total_bytes: header.payload_len,
        })
    }

    /// Authenticates and decrypts an inclusive byte range `[start..=end]` from `track_id` in RAM.
    pub fn read_decrypted_range(
        &self,
        track_id: &str,
        vault_key: &[u8; 32],
        start: u64,
        end: u64,
    ) -> Result<(Vec<u8>, SeaoHeader), String> {
        if !is_safe_id(track_id) {
            return Err("invalid track id".into());
        }
        read_encrypted_range(&self.track_path(track_id), vault_key, start, end)
    }

    /// Decrypts a cached `.seao` cover artwork in RAM from either its original URL or cover hash.
    pub fn read_decrypted_cover(
        &self,
        cover_url: &str,
        vault_key: &[u8; 32],
    ) -> Result<(Vec<u8>, String), String> {
        let trimmed = cover_url.trim();
        if trimmed.is_empty() {
            return Err("invalid_cover_url".into());
        }
        if is_safe_id(trimmed) {
            let direct = self.cover_path(trimmed);
            if direct.is_file() {
                return read_encrypted_blob(&direct, vault_key);
            }
        }
        let (_, hash) = normalize_cover_url(trimmed);
        read_encrypted_blob(&self.cover_path(&hash), vault_key)
    }

    /// Reads cached synchronized or plain lyrics for a downloaded track (`lyrics/<track_id>.json`).
    pub fn read_cached_lyrics(&self, track_id: &str) -> Option<Lyrics> {
        if !is_safe_id(track_id) {
            return None;
        }
        let raw = fs::read_to_string(self.lyrics_path(track_id)).ok()?;
        serde_json::from_str(&raw).ok()
    }

    /// Atomically persists cached lyrics for `track_id` (`0600`) and updates `has_lyrics`.
    pub fn write_cached_lyrics(&self, track_id: &str, lyrics: &Lyrics) -> Result<(), String> {
        if !is_safe_id(track_id) {
            return Err("invalid track id".into());
        }
        let raw = serde_json::to_vec(lyrics).map_err(|e| e.to_string())?;
        let _mutation = locked(&self.mutation);
        fs_secure::write_private_atomic(&self.lyrics_path(track_id), &raw)
            .map_err(|e| e.to_string())?;
        {
            let mut idx = locked(&self.index);
            if let Some(rec) = idx.tracks.iter_mut().find(|t| t.entry.id == track_id) {
                rec.has_lyrics = !lyrics.lines.is_empty();
                self.save_index(&idx);
                locked(&self.queue).changed();
            }
        }
        self.publish_snapshot_locked();
        Ok(())
    }

    /// Inserts or updates a collection record (`album`, `playlist`, `podcast`), pruning orphaned tracks.
    pub fn upsert_collection(&self, mut record: OfflineCollectionRecord) -> Result<(), String> {
        record.id = strip_vl_prefix(&record.id).to_owned();
        if !is_safe_id(&record.id) {
            return Err("invalid collection id".into());
        }
        let mut seen = HashSet::new();
        record
            .track_ids
            .retain(|id| is_safe_id(id) && seen.insert(id.clone()));

        let _mutation = locked(&self.mutation);
        let removed_tracks = {
            let mut idx = locked(&self.index);
            let mut previous = Vec::new();
            let mut existing_title: Option<String> = None;
            idx.collections.retain(|old| {
                if old.id == record.id {
                    if existing_title.is_none() {
                        existing_title = Some(old.title.clone());
                    }
                    previous.extend(old.track_ids.iter().cloned());
                    false
                } else {
                    true
                }
            });
            let first_track_album = record.track_ids.iter().find_map(|tid| {
                idx.tracks
                    .iter()
                    .find(|t| t.entry.id == *tid && !t.entry.album.trim().is_empty())
                    .map(|t| t.entry.album.as_str())
            });
            record.title = resolve_safe_collection_title(
                Some(&record.title),
                existing_title.as_deref(),
                first_track_album,
                &record.kind,
                &record.id,
            );
            idx.collections.push(record);
            let orphans = idx.detach_orphans(previous);
            self.save_index(&idx);
            idx.gc_unused_covers(&self.offline_dir.join("covers"));
            orphans
        };
        {
            let mut q = locked(&self.queue);
            for tid in &removed_tracks {
                q.cancel(tid);
            }
            q.changed();
        }
        for tid in &removed_tracks {
            remove_track_files(&self.offline_dir, tid);
        }
        self.publish_snapshot_locked();
        Ok(())
    }

    /// Renders an offline [`Page`] for a downloaded collection (`album`, `playlist`, `podcast`).
    pub fn collection_page(&self, kind: &str, id: &str) -> Option<Page> {
        locked(&self.index).collection_page(kind, id)
    }

    /// Removes a downloaded track, its `.seao` file, cached lyrics, and unreferenced covers.
    pub fn remove_track(&self, track_id: &str) {
        if !is_safe_id(track_id) {
            return;
        }
        let _mutation = locked(&self.mutation);
        locked(&self.queue).cancel(track_id);
        {
            let mut idx = locked(&self.index);
            idx.tracks.retain(|t| t.entry.id != track_id);
            idx.suppressed_track_ids.insert(track_id.to_owned());
            if let Some(ids) = &mut idx.standalone_track_ids {
                ids.remove(track_id);
            }
            self.save_index(&idx);
            idx.gc_unused_covers(&self.offline_dir.join("covers"));
        }
        remove_track_files(&self.offline_dir, track_id);
        self.publish_snapshot_locked();
    }

    /// Removes a downloaded collection and deletes ONLY tracks with zero remaining owners.
    pub fn remove_collection(&self, collection_id: &str) {
        let bare = strip_vl_prefix(collection_id);
        let _mutation = locked(&self.mutation);
        let removed_tracks = {
            let mut idx = locked(&self.index);
            let mut target_tracks = Vec::new();
            idx.collections.retain(|c| {
                if c.id == bare || c.id == collection_id {
                    target_tracks.extend(c.track_ids.iter().cloned());
                    false
                } else {
                    true
                }
            });
            let to_delete = idx.detach_orphans(target_tracks);
            self.save_index(&idx);
            idx.gc_unused_covers(&self.offline_dir.join("covers"));
            to_delete
        };
        {
            let mut q = locked(&self.queue);
            for tid in &removed_tracks {
                q.cancel(tid);
            }
            q.changed();
        }
        for tid in &removed_tracks {
            remove_track_files(&self.offline_dir, tid);
        }
        self.publish_snapshot_locked();
    }

    /// Atomically wipes all encrypted tracks, covers, lyrics, and index metadata (on sign-out
    /// or account switch) and recreates owner-only `0700` directories.
    pub fn purge_all(&self) {
        let _mutation = locked(&self.mutation);
        locked(&self.queue).reset();
        {
            let mut idx = locked(&self.index);
            idx.tracks.clear();
            idx.collections.clear();
            idx.standalone_track_ids = Some(HashSet::new());
            idx.suppressed_track_ids.clear();
            idx.unplayable_track_ids.clear();
        }
        let _ = fs::remove_dir_all(self.offline_dir.join("tracks"));
        let _ = fs::remove_dir_all(self.offline_dir.join("covers"));
        let _ = fs::remove_dir_all(self.offline_dir.join("lyrics"));
        let _ = fs::remove_file(self.offline_dir.join("index.json"));
        let _ = fs_secure::ensure_private_dir(&self.offline_dir.join("tracks"));
        let _ = fs_secure::ensure_private_dir(&self.offline_dir.join("covers"));
        let _ = fs_secure::ensure_private_dir(&self.offline_dir.join("lyrics"));
        self.publish_snapshot_locked();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::catalog::model::{Entry, Kind, LyricLine};
    use crate::offline::seao::{expected_container_len, write_encrypted_blob, SEAO_CHUNK_SIZE, SEAO_MAGIC};
    use crate::ytm::USER_AGENT;

    use super::*;

    fn temp_vault_dir(label: &str) -> PathBuf {
        let mut salt = [0u8; 6];
        let _ = getrandom::fill(&mut salt);
        let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
        std::env::temp_dir().join(format!("seaow-offline-mgr-{label}-{hex}"))
    }

    fn spawn_range_server(payload: Vec<u8>, cutoff: usize, mime: &'static str) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let Ok(mut stream) = stream else { break };
                let mut req_buf = [0u8; 4096];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&req_buf[..n]);
                let attempt = hits_bg.fetch_add(1, Ordering::SeqCst);
                let range_start = req.lines().find_map(|l| {
                    l.to_ascii_lowercase().strip_prefix("range: bytes=")?.split('-').next()?.trim().parse::<usize>().ok()
                });
                let total = payload.len();
                if let Some(start) = range_start {
                    let body = &payload[start.min(total)..];
                    let hdr = format!("HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{total}\r\nConnection: close\r\n\r\n", body.len(), total.saturating_sub(1));
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(body);
                } else {
                    let body = if attempt == 0 && cutoff < total { &payload[..cutoff] } else { &payload[..] };
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n");
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(body);
                }
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}/videoplayback"), hits)
    }

    #[tokio::test]
    async fn end_to_end_seao_v2_chunked_write_resume_range_decrypt_cover_and_atomic_purge() {
        let dir = temp_vault_dir("e2e");
        let mgr = OfflineManager::new_for_loopback_tests(dir.clone());
        let key = [0x3Cu8; 32];
        let wrong = [0x7Fu8; 32];
        mgr.set_vault_key(Some(key));
        let rx = mgr.subscribe();

        let plain: Vec<u8> = (0..153_600).map(|i| ((i * 37 + 11) % 251) as u8).collect();
        let (url, hits) = spawn_range_server(plain.clone(), 70_000, "audio/webm");
        let cover_bytes = b"\xff\xd8\xff\xe0SIMULATED-JPEG-COVER-12345".to_vec();
        let cover_url = "https://lh3.googleusercontent.com/coverABC=w120-h120-l90-rj";
        let cover_hash = mgr.store_cover_bytes(cover_url, &cover_bytes, "image/jpeg", &key).unwrap();

        let entry = Entry {
            kind: Kind::Track, id: "dQw4w9WgXcQ".into(), title: "Track".into(),
            artist: "Artist".into(), cover: Some(cover_url.into()), ..Default::default()
        };
        let rec = mgr.download_stream(entry, &url, USER_AGENT, &key).await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert_eq!(rec.size_bytes, expected_container_len(plain.len() as u64, SEAO_CHUNK_SIZE).unwrap());
        assert_eq!(rx.borrow().tracks.len(), 1);
        assert_eq!(&fs::read(mgr.track_path("dQw4w9WgXcQ")).unwrap()[0..8], SEAO_MAGIC);

        let src = mgr.get_encrypted_source("dQw4w9WgXcQ").unwrap();
        assert_eq!(src.total_bytes, plain.len() as u64);
        assert!(mgr.get_encrypted_source_with_key("dQw4w9WgXcQ", &wrong).is_none());

        for (start, end) in [(0u64, 31u64), (65_500, 65_600), (131_000, 153_599)] {
            let (slice, _) = mgr.read_decrypted_range("dQw4w9WgXcQ", &key, start, end).unwrap();
            assert_eq!(slice.as_slice(), &plain[start as usize..=end as usize]);
        }

        let (dec_cover, mime) = mgr
            .read_decrypted_cover("https://lh3.googleusercontent.com/coverABC=w544-h544-l90-rj", &key)
            .unwrap();
        assert_eq!((dec_cover, mime), (cover_bytes, "image/jpeg".into()));
        assert!(mgr.read_decrypted_cover(cover_url, &wrong).is_err());

        let lyrics = Lyrics { lines: vec![LyricLine { text: "Line".into(), start_ms: Some(1500) }], synced: true, source: Some("LRCLIB".into()) };
        mgr.write_cached_lyrics("dQw4w9WgXcQ", &lyrics).unwrap();
        assert_eq!(mgr.read_cached_lyrics("dQw4w9WgXcQ"), Some(lyrics));

        let exact = vec![0xABu8; (SEAO_CHUNK_SIZE as usize) * 2];
        let (exact_url, _) = spawn_range_server(exact.clone(), exact.len(), "audio/mp4");
        mgr.download_stream(Entry { kind: Kind::Track, id: "exact2chunk".into(), ..Default::default() }, &exact_url, USER_AGENT, &key).await.unwrap();
        assert_eq!(read_encrypted_blob(&mgr.track_path("exact2chunk"), &key).unwrap().0, exact);

        let gen_before = mgr.snapshot().generation;
        mgr.purge_all();
        assert!(mgr.snapshot().generation > gen_before);
        assert!(mgr.snapshot().tracks.is_empty());
        assert!(!mgr.track_path("dQw4w9WgXcQ").exists());
        assert!(!mgr.cover_path(&cover_hash).exists());
        assert!(mgr.read_cached_lyrics("dQw4w9WgXcQ").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ssrf_allowlist_and_collection_orphan_gc_enforce_invariants() {
        let dir = temp_vault_dir("ssrf-gc");
        let mgr = OfflineManager::new(dir.clone());
        let key = [0x55u8; 32];
        let track = Entry { kind: Kind::Track, id: "t1".into(), ..Default::default() };
        assert_eq!(mgr.download_stream(track, "http://127.0.0.1:8080/a", USER_AGENT, &key).await.unwrap_err(), "blocked_stream_host");
        assert_eq!(mgr.cache_cover("https://169.254.169.254/meta", &key).await.unwrap_err(), "blocked_cover_host");

        for id in ["shared", "only_a"] {
            write_encrypted_blob(&mgr.track_path(id), &key, b"audio", "audio/webm").unwrap();
            locked(&mgr.index).tracks.push(OfflineTrackRecord {
                entry: Entry { kind: Kind::Track, id: id.into(), ..Default::default() },
                size_bytes: 100, downloaded_at: 1, mime_type: "audio/webm".into(), cover_hash: None, has_lyrics: false,
            });
        }
        mgr.upsert_collection(OfflineCollectionRecord {
            id: "VLPL_A".into(), kind: "playlist".into(), title: "A".into(), subtitle: String::new(),
            artist: String::new(), artist_id: None, description: String::new(), cover: None,
            cover_hash: None, track_ids: vec!["shared".into(), "only_a".into()], downloaded_at: 1,
            source_complete: true, last_synced_at: None,
        }).unwrap();
        mgr.upsert_collection(OfflineCollectionRecord {
            id: "PL_B".into(), kind: "playlist".into(), title: "B".into(), subtitle: String::new(),
            artist: String::new(), artist_id: None, description: String::new(), cover: None,
            cover_hash: None, track_ids: vec!["shared".into()], downloaded_at: 2,
            source_complete: true, last_synced_at: None,
        }).unwrap();

        mgr.remove_collection("VLPL_A");
        assert!(!mgr.track_path("only_a").exists());
        assert!(mgr.track_path("shared").is_file());
        mgr.remove_collection("PL_B");
        assert!(!mgr.track_path("shared").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
