//! Unified headless [`SeaowRuntime`] orchestrating authentication, YouTube Music InnerTube
//! catalog/mutations/lyrics, pure-Rust stream resolution, `.seao` v2 offline downloads, Seaow
//! Connect / Listen Together transports, and Last.fm HTTPS scrobbling.
//!
//! Shared directly by Desktop Native Rust (`apps/desktop/native/`) and Native Android Kotlin
//! (`apps/android/` via UniFFI [`crate::ffi::FfiSeaowRuntime`]). Enforces these invariants:
//! - [`AuthStore`] implements [`YtmAuthProvider`] and [`OfflineVaultKeyProvider`] with zero
//!   circular ownership (session lifecycle callbacks capture `Weak` handles so `Drop` zeroizes
//!   credentials cleanly).
//! - `SignedIn` / `Refreshed` syncs the HKDF-SHA256 `.seao` vault key and `YtmClient` account
//!   epoch; `AccountSwitched` / `SignedOut` flushes `ytm.clear_page_cache()`, resets
//!   `resolver.reset()`, purges `offline.purge_all()`, and wipes `taste.reset_and_delete()`.
//! - [`SeaowRuntime::resolve_audio`] always checks [`OfflineManager::get_encrypted_source`] first
//!   before performing any network lookup.

use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::audio::Quality;
use crate::auth::{AuthCommitResult, AuthError, AuthSessionEvent, AuthSnapshot, AuthStore};
use crate::catalog::model::{Entry, Lyrics, Page, PlaylistChoice, SearchResults};
use crate::connect::{
    ConnectClient, ConnectCredentials, ConnectDevicesResponse, ConnectTransportError,
    DevicePlatform, PairClaimResult, PairCreateResult,
};
use crate::library::fs_secure;
use crate::offline::manager::{
    OfflineCollectionRecord, OfflineManager, OfflineSnapshot, OfflineTrackRecord,
    OfflineVaultKeyProvider,
};
use crate::offline::seao::is_safe_id;
use crate::resolver::{InnerTubeStreamResolver, ResolvedVideoStream};
use crate::sync::account_guard::SignOutOutcome;
use crate::sync::lastfm_http::{LastFmCredentials, LastFmError, LastFmHttpClient, LastFmTrack};
use crate::taste::{ListeningContext, TasteEngine, TasteSignal, TasteTrackCandidate};
use crate::ytm::{LikeStatus, LyricsTrackMeta, YtmAuthHeaders, YtmAuthProvider, YtmClient};

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;

const COLLECTION_DOWNLOAD_CONCURRENCY: usize = 3;

impl YtmAuthProvider for AuthStore {
    fn auth_headers(&self) -> Option<YtmAuthHeaders> {
        self.request_headers().map(|hdr| YtmAuthHeaders {
            cookie: hdr.cookie,
            authorization: hdr.authorization,
            authuser: hdr.authuser,
            page_id: hdr.page_id,
        })
    }

    fn account_epoch(&self) -> u64 {
        self.session_epoch()
    }
}

impl OfflineVaultKeyProvider for AuthStore {
    fn vault_key(&self) -> Option<[u8; 32]> {
        self.derive_offline_vault_key()
    }
}

/// Resolved audio playback target returned by [`SeaowRuntime::resolve_audio`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResolvedPlaybackSource {
    /// Authenticated `.seao` v2 offline audio track on local storage (zero network required).
    #[serde(rename_all = "camelCase")]
    Offline {
        track_id: String,
        offline_seao_path: PathBuf,
        mime_type: String,
        total_bytes: u64,
        chunk_size: u32,
    },
    /// Signed HTTPS audio stream resolved via InnerTube (`WEB_REMIX` / `ANDROID_VR`).
    #[serde(rename_all = "camelCase")]
    Stream {
        track_id: String,
        url: String,
        user_agent: String,
        expires_at: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ping_url: Option<String>,
    },
}

impl ResolvedPlaybackSource {
    /// Returns `true` when playback is served from an encrypted local `.seao` v2 file.
    pub const fn is_offline(&self) -> bool {
        matches!(self, Self::Offline { .. })
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Headless, thread-safe Seaow Music domain runtime shared by Native Desktop and Android.
pub struct SeaowRuntime {
    pub auth: Arc<AuthStore>,
    pub ytm: Arc<YtmClient>,
    pub resolver: Arc<InnerTubeStreamResolver>,
    pub offline: Arc<OfflineManager>,
    pub taste: Arc<TasteEngine>,
    pub connect: Arc<ConnectClient>,
    pub lastfm: Arc<LastFmHttpClient>,
    pub local_dir: PathBuf,
    pub config_dir: PathBuf,
    pub offline_dir: PathBuf,
}

impl SeaowRuntime {
    /// Opens a persistent [`SeaowRuntime`] rooted at `local_dir` (auth + `.seao` offline vault +
    /// private `taste.json`, automatically migrating v1.0.x `identity.json` + `master.key`) and
    /// `config_dir`.
    pub fn open(local_dir: PathBuf, config_dir: PathBuf) -> Result<Arc<Self>, String> {
        fs_secure::ensure_private_dir(&local_dir).map_err(|e| e.to_string())?;
        fs_secure::ensure_private_dir(&config_dir).map_err(|e| e.to_string())?;

        let auth = AuthStore::open(&local_dir).map_err(|e| e.to_string())?;
        let offline_dir = local_dir.join("offline");
        let key_provider: Arc<dyn OfflineVaultKeyProvider> = Arc::<AuthStore>::clone(&auth);
        let offline = OfflineManager::with_key_provider(offline_dir.clone(), key_provider);
        offline.set_vault_key(auth.derive_offline_vault_key());

        let ytm_auth: Arc<dyn YtmAuthProvider> = Arc::<AuthStore>::clone(&auth);
        let ytm = Arc::new(YtmClient::new(ytm_auth));
        let resolver = Arc::new(InnerTubeStreamResolver::new(Arc::clone(&auth)));
        let taste = Arc::new(TasteEngine::open(local_dir.join("taste.json")));
        let connect = Arc::new(ConnectClient::new());
        let lastfm = Arc::new(LastFmHttpClient::new());

        let auth_weak = Arc::downgrade(&auth);
        let ytm_weak = Arc::downgrade(&ytm);
        let resolver_weak = Arc::downgrade(&resolver);
        let offline_weak = Arc::downgrade(&offline);
        let taste_weak = Arc::downgrade(&taste);

        auth.on_session_event(Arc::new(move |event| match event {
            AuthSessionEvent::SignedIn { .. } | AuthSessionEvent::Refreshed { .. } => {
                if let (Some(a), Some(o)) = (auth_weak.upgrade(), offline_weak.upgrade()) {
                    o.set_vault_key(a.derive_offline_vault_key());
                }
                if let Some(y) = ytm_weak.upgrade() {
                    y.sync_account_epoch();
                }
            }
            AuthSessionEvent::AccountSwitched { .. } => {
                if let Some(y) = ytm_weak.upgrade() {
                    y.clear_page_cache();
                }
                if let Some(r) = resolver_weak.upgrade() {
                    r.reset();
                }
                if let Some(t) = taste_weak.upgrade() {
                    let _ = t.reset_and_delete();
                }
                if let Some(o) = offline_weak.upgrade() {
                    o.purge_all();
                    if let Some(a) = auth_weak.upgrade() {
                        o.set_vault_key(a.derive_offline_vault_key());
                    }
                }
            }
            AuthSessionEvent::SignedOut { .. } => {
                if let Some(y) = ytm_weak.upgrade() {
                    y.clear_page_cache();
                }
                if let Some(r) = resolver_weak.upgrade() {
                    r.reset();
                }
                if let Some(t) = taste_weak.upgrade() {
                    let _ = t.reset_and_delete();
                }
                if let Some(o) = offline_weak.upgrade() {
                    o.set_vault_key(None);
                    o.purge_all();
                }
            }
        }));

        Ok(Arc::new(Self {
            auth,
            ytm,
            resolver,
            offline,
            taste,
            connect,
            lastfm,
            local_dir,
            config_dir,
            offline_dir,
        }))
    }

    pub fn auth(&self) -> &Arc<AuthStore> { &self.auth }
    pub fn ytm(&self) -> &Arc<YtmClient> { &self.ytm }
    pub fn resolver(&self) -> &Arc<InnerTubeStreamResolver> { &self.resolver }
    pub fn offline(&self) -> &Arc<OfflineManager> { &self.offline }
    pub fn taste(&self) -> &Arc<TasteEngine> { &self.taste }
    pub fn connect_client(&self) -> &Arc<ConnectClient> { &self.connect }
    pub fn lastfm(&self) -> &Arc<LastFmHttpClient> { &self.lastfm }
    pub fn local_dir(&self) -> &Path { &self.local_dir }
    pub fn config_dir(&self) -> &Path { &self.config_dir }
    pub fn offline_dir(&self) -> &Path { &self.offline_dir }

    // --- Authentication ---

    pub fn auth_snapshot(&self) -> AuthSnapshot { self.auth.snapshot() }
    pub fn check_playback(&self) -> Result<(), AuthError> { self.auth.check_playback() }
    pub fn sign_out(&self) -> Result<SignOutOutcome, AuthError> { self.auth.sign_out() }
    pub fn offline_vault_key(&self) -> Option<[u8; 32]> { self.auth.derive_offline_vault_key() }

    pub async fn verify_and_commit_cookies(
        &self,
        cookie_header: String,
        authuser: Option<String>,
        page_id: Option<String>,
        cookie_scope_version: u32,
    ) -> Result<AuthCommitResult, AuthError> {
        self.auth
            .verify_and_commit_cookies(cookie_header, authuser, page_id, cookie_scope_version)
            .await
    }

    pub async fn refresh_session(&self) -> Result<AuthSnapshot, AuthError> {
        self.auth.refresh_session().await
    }

    // --- Catalog & Mutations ---

    pub async fn home(&self, lang: &str) -> Result<Page, String> { self.ytm.home(lang).await }
    pub async fn browse(&self, section: &str, lang: &str) -> Result<Page, String> {
        self.ytm.browse(section, lang).await
    }

    /// Loads an album, playlist, artist, profile, or podcast page, falling back transparently to
    /// an offline-pinned collection page when the network is unavailable.
    pub async fn page(&self, kind: &str, id: &str, lang: &str) -> Result<Page, String> {
        match self.ytm.page(kind, id, lang).await {
            Ok(page) => Ok(page),
            Err(err) => self.offline.collection_page(kind, id).ok_or(err),
        }
    }

    pub async fn continue_page(&self, token: &str, lang: &str) -> Result<Page, String> {
        self.ytm.continue_page(token, lang).await
    }
    pub async fn library(&self, lang: &str) -> Result<Vec<Entry>, String> {
        self.ytm.library(lang).await
    }
    pub async fn history(&self, lang: &str) -> Result<Page, String> {
        self.ytm.history(lang).await
    }
    pub async fn playlist_tracks(&self, id: &str, lang: &str) -> Result<Vec<Entry>, String> {
        self.ytm.playlist_tracks(id, lang, None).await
    }
    pub async fn search(&self, query: &str, lang: &str) -> Result<SearchResults, String> {
        let results = self.ytm.search(query, lang).await?;
        Ok(self.taste.rerank_search_results_for_query(
            results,
            Some(query),
            ListeningContext::now_utc(),
        ))
    }
    pub async fn suggest(&self, query: &str, lang: &str) -> Result<Vec<String>, String> {
        self.ytm.suggest(query, lang).await
    }

    /// Resolves lyrics via the 4-tier cascade: offline cache -> `IOS_MUSIC` timed -> LRCLIB ->
    /// `WEB_REMIX` plain lyrics.
    pub async fn lyrics(
        &self,
        id: &str,
        lang: &str,
        meta: Option<&LyricsTrackMeta>,
    ) -> Result<Lyrics, String> {
        self.ytm
            .fetch_lyrics_with_offline(id, lang, meta, Some(&self.offline))
            .await
    }

    pub async fn set_like(&self, video_id: &str, status: LikeStatus, lang: &str) -> Result<(), String> {
        self.ytm.set_like(video_id, status, lang).await
    }
    pub async fn save_to_library(&self, playlist_id: &str, save: bool, lang: &str) -> Result<(), String> {
        self.ytm.save_to_library(playlist_id, save, lang).await
    }
    pub async fn toggle_subscribe(&self, channel_id: &str, subscribe: bool, lang: &str) -> Result<(), String> {
        self.ytm.toggle_subscribe(channel_id, subscribe, lang).await
    }
    pub async fn playlist_create(
        &self,
        title: &str,
        description: Option<&str>,
        privacy: &str,
        initial_video_id: Option<&str>,
        lang: &str,
    ) -> Result<String, String> {
        self.ytm
            .playlist_create(title, description, privacy, initial_video_id, lang)
            .await
    }
    pub async fn playlist_delete(&self, id: &str, lang: &str) -> Result<(), String> {
        self.ytm.playlist_delete(id, lang).await
    }
    pub async fn playlists_for(&self, video_id: &str, lang: &str) -> Result<Vec<PlaylistChoice>, String> {
        self.ytm.playlists_for(video_id, lang).await
    }
    pub async fn playlist_edit(
        &self,
        playlist: &str,
        video_id: &str,
        add: bool,
        allow_duplicate: bool,
        set_video_id: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .playlist_edit(playlist, video_id, add, allow_duplicate, set_video_id, lang)
            .await
    }
    pub async fn playlist_add_tracks(&self, playlist: &str, ids: Vec<String>, lang: &str) -> Result<usize, String> {
        self.ytm.playlist_add_tracks(playlist, ids, lang).await
    }
    pub async fn playlist_update(
        &self,
        playlist_id: &str,
        title: Option<&str>,
        description: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm.playlist_update(playlist_id, title, description, lang).await
    }
    pub async fn playlist_set_cover(
        &self,
        playlist_id: &str,
        image_data: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm.playlist_set_cover(playlist_id, image_data, lang).await
    }

    // --- Streams & Offline Vault ---

    pub async fn warm_resolver(&self) -> Result<(), String> { self.resolver.warm().await }

    /// Resolves audio playback for `id`, checking the local `.seao` v2 offline vault FIRST before
    /// invoking InnerTube (`WEB_REMIX` <-> `ANDROID_VR`).
    pub async fn resolve_audio(&self, id: &str, quality: Quality) -> Result<ResolvedPlaybackSource, String> {
        if !is_safe_id(id) {
            return Err("invalid track id".into());
        }
        self.auth.check_playback().map_err(|e| e.to_string())?;
        if let Some(src) = self.offline.get_encrypted_source(id) {
            return Ok(ResolvedPlaybackSource::Offline {
                track_id: id.to_owned(),
                offline_seao_path: src.path,
                mime_type: src.mime_type,
                total_bytes: src.total_bytes,
                chunk_size: src.chunk_size,
            });
        }
        let stream = self.resolver.resolve_audio(id, quality).await?;
        Ok(ResolvedPlaybackSource::Stream {
            track_id: id.to_owned(),
            url: stream.url,
            user_agent: stream.user_agent,
            expires_at: stream.expires_at,
            ping_url: stream.ping_url,
        })
    }

    pub async fn resolve_video(&self, id: &str, max_height: Option<u64>) -> Result<ResolvedVideoStream, String> {
        self.auth.check_playback().map_err(|e| e.to_string())?;
        self.resolver.resolve_video(id, max_height).await
    }
    pub fn note_playback_failure(&self, id: &str) { self.resolver.note_playback_failure(id); }
    pub async fn register_playback(&self, ping_url: &str) -> Result<(), String> {
        self.resolver.register_playback(ping_url).await
    }
    pub fn offline_snapshot(&self) -> OfflineSnapshot { self.offline.snapshot() }

    /// Resolves an audio stream, encrypts it into 64 KiB `.seao` v2 chunks, caches encrypted
    /// cover art, and best-effort persists lyrics in the offline vault.
    pub async fn download_track(&self, meta: Entry, quality: Quality) -> Result<OfflineTrackRecord, String> {
        self.download_track_with_lang(meta, "en", quality).await
    }

    async fn download_track_with_lang(
        &self,
        meta: Entry,
        lang: &str,
        quality: Quality,
    ) -> Result<OfflineTrackRecord, String> {
        self.auth.check_playback().map_err(|e| e.to_string())?;
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "sign-in required".to_owned())?;
        if !is_safe_id(&meta.id) {
            return Err("invalid track id".into());
        }
        let stream = self.resolver.resolve_audio(&meta.id, quality).await?;
        let mut record = self
            .offline
            .download_stream(meta.clone(), &stream.url, &stream.user_agent, &vault_key)
            .await?;

        self.cache_track_lyrics_best_effort(&meta, lang, &mut record)
            .await;
        Ok(record)
    }

    async fn cache_track_lyrics_best_effort(
        &self,
        meta: &Entry,
        lang: &str,
        record: &mut OfflineTrackRecord,
    ) {
        if self.offline.read_cached_lyrics(&meta.id).is_some() {
            record.has_lyrics = true;
            return;
        }
        let lyrics_meta = LyricsTrackMeta {
            title: (!meta.title.trim().is_empty()).then(|| meta.title.clone()),
            artist: (!meta.artist.trim().is_empty()).then(|| meta.artist.clone()),
            album: (!meta.album.trim().is_empty()).then(|| meta.album.clone()),
            duration_secs: (meta.duration > 0).then_some(meta.duration),
        };
        if let Ok(lyrics) = self
            .ytm
            .fetch_lyrics(&meta.id, lang, Some(&lyrics_meta), None)
            .await
        {
            if !lyrics.lines.is_empty()
                && self.offline.write_cached_lyrics(&meta.id, &lyrics).is_ok()
            {
                record.has_lyrics = true;
            }
        }
    }

    /// Resolves and downloads an entire album, playlist, or podcast collection into the `.seao` v2
    /// offline vault with bounded concurrency and atomic abort on sign-out/account switch.
    pub async fn download_collection(
        &self,
        kind: &str,
        id: &str,
        lang: &str,
        quality: Quality,
    ) -> Result<OfflineSnapshot, String> {
        self.auth.check_playback().map_err(|e| e.to_string())?;
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "sign-in required".to_owned())?;
        let bare_id = id.strip_prefix("VL").unwrap_or(id).trim().to_owned();
        if !is_safe_id(&bare_id) {
            return Err("invalid collection id".into());
        }

        let normalized_kind = kind.trim().to_ascii_lowercase();
        let is_podcast = normalized_kind == "podcast" || bare_id.starts_with("MPSP");
        let page = if normalized_kind == "album" {
            self.ytm.page("album", &bare_id, lang).await?
        } else if is_podcast {
            self.ytm.load_full_playlist(&bare_id, lang, None).await?
        } else {
            self.ytm.load_playlist_snapshot_strict(&bare_id, lang, None).await?
        };
        if page.tracks.is_empty() && normalized_kind == "album" {
            return Err("empty_collection".into());
        }

        let header = page.header.as_ref();
        let cover = header
            .and_then(|h| h.cover.clone())
            .or_else(|| page.tracks.first().and_then(|t| t.cover.clone()));
        let cover_hash = match cover.as_deref() {
            Some(url) => self.offline.cache_cover(url, &vault_key).await.ok(),
            None => None,
        };
        let now = now_unix_secs();
        let track_ids: Vec<String> = page.tracks.iter().map(|t| t.id.clone()).collect();
        let record = OfflineCollectionRecord {
            id: bare_id.clone(),
            kind: if normalized_kind.is_empty() { "playlist".into() } else { normalized_kind },
            title: header
                .map(|h| h.title.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| bare_id.clone()),
            subtitle: header.map(|h| h.subtitle.clone()).unwrap_or_default(),
            artist: header.map(|h| h.artist.clone()).unwrap_or_default(),
            artist_id: header.and_then(|h| h.artist_id.clone()),
            description: header.map(|h| h.description.clone()).unwrap_or_default(),
            cover,
            cover_hash,
            track_ids,
            downloaded_at: now,
            source_complete: true,
            last_synced_at: Some(now),
        };
        self.offline.upsert_collection(record)?;

        let aborted = AtomicBool::new(false);
        stream::iter(page.tracks)
            .for_each_concurrent(COLLECTION_DOWNLOAD_CONCURRENCY, |track| {
                let aborted_ref = &aborted;
                async move {
                    if aborted_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    if self.offline_vault_key().as_ref() != Some(&vault_key) {
                        aborted_ref.store(true, Ordering::Relaxed);
                        return;
                    }
                    if self
                        .offline
                        .get_encrypted_source_with_key(&track.id, &vault_key)
                        .is_some()
                    {
                        return;
                    }
                    if let Err(err) = self.download_track_with_lang(track, lang, quality).await {
                        if err == "aborted" {
                            aborted_ref.store(true, Ordering::Relaxed);
                        } else {
                            log::warn!("offline collection track download skipped: {err}");
                        }
                    }
                }
            })
            .await;

        if aborted.load(Ordering::Relaxed) || self.offline_vault_key().as_ref() != Some(&vault_key) {
            return Err("aborted".into());
        }
        Ok(self.offline.snapshot())
    }

    pub fn remove_offline_track(&self, id: &str) { self.offline.remove_track(id); }
    pub fn remove_offline_collection(&self, id: &str) { self.offline.remove_collection(id); }
    pub fn purge_offline(&self) { self.offline.purge_all(); }

    pub fn read_offline_cover(&self, cover_url: &str) -> Result<(Vec<u8>, String), String> {
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "sign-in required".to_owned())?;
        self.offline.read_decrypted_cover(cover_url, &vault_key)
    }

    // --- Seaow Connect & Last.fm ---

    pub async fn connect_pair_create(
        &self,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairCreateResult, ConnectTransportError> {
        self.connect.create_pairing_code(device_id, device_name, kind).await
    }

    pub async fn connect_pair_claim(
        &self,
        code: &str,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairClaimResult, ConnectTransportError> {
        self.connect.claim_pairing_code(code, device_id, device_name, kind).await
    }

    pub async fn connect_devices(
        &self,
        creds: &ConnectCredentials,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        self.connect.list_devices(creds).await
    }

    pub async fn connect_unlink_device(
        &self,
        creds: &ConnectCredentials,
        target_device_id: &str,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        self.connect.unlink_device(creds, target_device_id).await
    }

    pub async fn lastfm_update_now_playing(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
    ) -> Result<Value, LastFmError> {
        self.lastfm.update_now_playing(creds, track).await
    }

    pub async fn lastfm_scrobble(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<Value, LastFmError> {
        self.lastfm.scrobble(creds, track, timestamp_secs).await
    }

    // --- On-Device Smart Flow Taste Engine ---

    pub fn taste_record_signal(&self, signal: TasteSignal) -> Result<(), String> {
        self.taste.record_signal(signal)
    }
    pub fn taste_rank_queue(&self, candidates: &[TasteTrackCandidate], current_track_id: Option<&str>, recent_ids: &[String], ctx: ListeningContext) -> Vec<TasteTrackCandidate> {
        self.taste.rank_shuffle_queue(candidates, current_track_id, recent_ids, ctx)
    }
    pub fn taste_pick_next(&self, candidates: &[TasteTrackCandidate], current_track_id: Option<&str>, recent_ids: &[String], ctx: ListeningContext) -> Option<TasteTrackCandidate> {
        self.taste.pick_next_smart_track(candidates, current_track_id, recent_ids, ctx)
    }
    pub fn taste_rerank_search(&self, results: SearchResults, ctx: ListeningContext) -> SearchResults {
        self.taste.rerank_search_results(results, ctx)
    }
    pub fn taste_for_you_now(&self, limit: usize, ctx: ListeningContext) -> Vec<TasteTrackCandidate> {
        self.taste.build_for_you_now(limit, ctx)
    }
    pub fn taste_reset(&self) -> Result<(), String> { self.taste.reset_and_delete() }
}
