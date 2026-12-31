//! Unified headless [`SeaowRuntime`] orchestrating authentication, YouTube Music catalog/mutations/
//! lyrics, pure-Rust stream resolution, offline downloads, Seaow Connect / Listen Together
//! transports, Last.fm session scrobbling, and on-device recommendations.
//!
//! Shared directly by Desktop Native Rust (`apps/desktop/native/`) and Native Android Kotlin
//! (`apps/android/` via UniFFI [`crate::ffi::FfiSeaowRuntime`]). Enforces these invariants:
//! - [`AuthStore`] implements [`YtmAuthProvider`] and [`OfflineVaultKeyProvider`] with zero
//!   circular ownership (session lifecycle callbacks capture `Weak` handles so `Drop` zeroizes
//!   credentials cleanly).
//! - `SignedIn` / `Refreshed` syncs the offline vault key and `YtmClient` account epoch;
//!   `AccountSwitched` / `SignedOut` flushes `ytm.clear_page_cache()`, resets `resolver.reset()`,
//!   purges `offline.purge_all()`, and wipes `taste.reset_and_delete()`.
//! - [`SeaowRuntime::resolve_audio`] always checks [`OfflineManager::get_encrypted_source`] first
//!   before performing any network lookup.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::audio::Quality;
use crate::auth::{AuthCommitResult, AuthError, AuthSessionEvent, AuthSnapshot, AuthStore};
use crate::catalog::model::{Entry, Lyrics, Page, PlaylistChoice, SearchResults};
use crate::connect::ConnectClient;
use crate::library::fs_secure;
use crate::offline::manager::{OfflineManager, OfflineVaultKeyProvider};
use crate::offline::seao::is_safe_id;
use crate::resolver::{InnerTubeStreamResolver, ResolvedVideoStream};
use crate::sync::account_guard::SignOutOutcome;
use crate::sync::lastfm_http::LastFmHttpClient;
use crate::sync::lastfm_session::LastFmSessionStore;
use crate::taste::{ListeningContext, TasteEngine};
use crate::ytm::{LikeStatus, LyricsTrackMeta, YtmAuthHeaders, YtmAuthProvider, YtmClient};

pub use crate::error::{friendly_error_message, CoreError, CoreErrorKind};

#[path = "runtime_offline.rs"]
mod runtime_offline;
#[path = "runtime_social.rs"]
mod runtime_social;

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;

pub(crate) fn clean_err(raw: String) -> String {
    CoreError::from_raw_message(&raw).to_string()
}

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
    /// Downloaded offline audio track on local storage (zero network required).
    #[serde(rename_all = "camelCase")]
    Offline {
        track_id: String,
        offline_seao_path: PathBuf,
        mime_type: String,
        total_bytes: u64,
        chunk_size: u32,
    },
    /// Signed HTTPS audio stream resolved via YouTube Music.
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
    /// Returns `true` when playback is served from a downloaded local file.
    pub const fn is_offline(&self) -> bool {
        matches!(self, Self::Offline { .. })
    }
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
    pub lastfm_session: Arc<LastFmSessionStore>,
    pub local_dir: PathBuf,
    pub config_dir: PathBuf,
    pub offline_dir: PathBuf,
}

impl SeaowRuntime {
    /// Opens a persistent [`SeaowRuntime`] rooted at `local_dir` and `config_dir`, automatically
    /// migrating legacy v1.0.x account and Last.fm sessions.
    pub fn open(local_dir: PathBuf, config_dir: PathBuf) -> Result<Arc<Self>, String> {
        fs_secure::ensure_private_dir(&local_dir)
            .map_err(|_| "Unable to prepare local storage folder.".to_owned())?;
        fs_secure::ensure_private_dir(&config_dir)
            .map_err(|_| "Unable to prepare settings folder.".to_owned())?;

        let auth = AuthStore::open(&local_dir).map_err(|e| CoreError::from(e).to_string())?;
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
        let lastfm_session = Arc::new(LastFmSessionStore::open(
            &local_dir,
            &config_dir,
            Arc::clone(&lastfm),
        ));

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
            lastfm_session,
            local_dir,
            config_dir,
            offline_dir,
        }))
    }

    pub fn auth(&self) -> &Arc<AuthStore> {
        &self.auth
    }
    pub fn ytm(&self) -> &Arc<YtmClient> {
        &self.ytm
    }
    pub fn resolver(&self) -> &Arc<InnerTubeStreamResolver> {
        &self.resolver
    }
    pub fn offline(&self) -> &Arc<OfflineManager> {
        &self.offline
    }
    pub fn taste(&self) -> &Arc<TasteEngine> {
        &self.taste
    }
    pub fn connect_client(&self) -> &Arc<ConnectClient> {
        &self.connect
    }
    pub fn lastfm(&self) -> &Arc<LastFmHttpClient> {
        &self.lastfm
    }
    pub fn local_dir(&self) -> &Path {
        &self.local_dir
    }
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }
    pub fn offline_dir(&self) -> &Path {
        &self.offline_dir
    }

    // --- Authentication ---

    pub fn auth_snapshot(&self) -> AuthSnapshot {
        self.auth.snapshot()
    }
    pub fn check_playback(&self) -> Result<(), AuthError> {
        self.auth.check_playback()
    }
    pub fn sign_out(&self) -> Result<SignOutOutcome, AuthError> {
        self.auth.sign_out()
    }
    pub fn offline_vault_key(&self) -> Option<[u8; 32]> {
        self.auth.derive_offline_vault_key()
    }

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

    pub async fn home(&self, lang: &str) -> Result<Page, String> {
        self.ytm.home(lang).await.map_err(clean_err)
    }
    pub async fn browse(&self, section: &str, lang: &str) -> Result<Page, String> {
        self.ytm.browse(section, lang).await.map_err(clean_err)
    }

    /// Loads an album, playlist, artist, profile, or podcast page, falling back transparently to
    /// an offline-pinned collection page when the network is unavailable.
    pub async fn page(&self, kind: &str, id: &str, lang: &str) -> Result<Page, String> {
        match self.ytm.page(kind, id, lang).await {
            Ok(page) => Ok(page),
            Err(err) => self
                .offline
                .collection_page(kind, id)
                .ok_or_else(|| clean_err(err)),
        }
    }

    pub async fn continue_page(&self, token: &str, lang: &str) -> Result<Page, String> {
        self.ytm.continue_page(token, lang).await.map_err(clean_err)
    }
    /// Loads a playlist completely across all continuation pages using fast single-buffer HTTP/2
    /// streaming and caches the full result in memory (`continuation: None`).
    pub async fn load_full_playlist(&self, id: &str, lang: &str) -> Result<Page, String> {
        match self.ytm.load_full_playlist(id, lang, None).await {
            Ok(page) => Ok(page),
            Err(err) => self
                .offline
                .collection_page("playlist", id)
                .ok_or_else(|| clean_err(err)),
        }
    }
    pub async fn library(&self, lang: &str) -> Result<Vec<Entry>, String> {
        self.ytm.library(lang).await.map_err(clean_err)
    }
    pub async fn history(&self, lang: &str) -> Result<Page, String> {
        self.ytm.history(lang).await.map_err(clean_err)
    }
    pub async fn playlist_tracks(&self, id: &str, lang: &str) -> Result<Vec<Entry>, String> {
        self.ytm
            .playlist_tracks(id, lang, None)
            .await
            .map_err(clean_err)
    }
    pub async fn search(&self, query: &str, lang: &str) -> Result<SearchResults, String> {
        let results = self.ytm.search(query, lang).await.map_err(clean_err)?;
        Ok(self.taste.rerank_search_results_for_query(
            results,
            Some(query),
            ListeningContext::now_utc(),
        ))
    }
    pub async fn suggest(&self, query: &str, lang: &str) -> Result<Vec<String>, String> {
        self.ytm.suggest(query, lang).await.map_err(clean_err)
    }

    /// Resolves lyrics via the 4-tier cascade.
    pub async fn lyrics(
        &self,
        id: &str,
        lang: &str,
        meta: Option<&LyricsTrackMeta>,
    ) -> Result<Lyrics, String> {
        self.ytm
            .fetch_lyrics_with_offline(id, lang, meta, Some(&self.offline))
            .await
            .map_err(clean_err)
    }

    pub async fn set_like(
        &self,
        video_id: &str,
        status: LikeStatus,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .set_like(video_id, status, lang)
            .await
            .map_err(clean_err)
    }
    pub async fn save_to_library(
        &self,
        playlist_id: &str,
        save: bool,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .save_to_library(playlist_id, save, lang)
            .await
            .map_err(clean_err)
    }
    pub async fn toggle_subscribe(
        &self,
        channel_id: &str,
        subscribe: bool,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .toggle_subscribe(channel_id, subscribe, lang)
            .await
            .map_err(clean_err)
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
            .map_err(clean_err)
    }
    pub async fn playlist_delete(&self, id: &str, lang: &str) -> Result<(), String> {
        self.ytm.playlist_delete(id, lang).await.map_err(clean_err)
    }
    pub async fn playlists_for(
        &self,
        video_id: &str,
        lang: &str,
    ) -> Result<Vec<PlaylistChoice>, String> {
        self.ytm
            .playlists_for(video_id, lang)
            .await
            .map_err(clean_err)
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
            .map_err(clean_err)
    }
    pub async fn playlist_add_tracks(
        &self,
        playlist: &str,
        ids: Vec<String>,
        lang: &str,
    ) -> Result<usize, String> {
        self.ytm
            .playlist_add_tracks(playlist, ids, lang)
            .await
            .map_err(clean_err)
    }
    pub async fn playlist_update(
        &self,
        playlist_id: &str,
        title: Option<&str>,
        description: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .playlist_update(playlist_id, title, description, lang)
            .await
            .map_err(clean_err)
    }
    pub async fn playlist_set_cover(
        &self,
        playlist_id: &str,
        image_data: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        self.ytm
            .playlist_set_cover(playlist_id, image_data, lang)
            .await
            .map_err(clean_err)
    }

    // --- Streams, Authoritative Video Clips & Offline Storage ---

    pub async fn warm_resolver(&self) -> Result<(), String> {
        self.resolver.warm().await.map_err(clean_err)
    }

    /// Resolves audio playback for `id`, checking local offline downloads FIRST before
    /// performing any network stream lookup.
    pub async fn resolve_audio(
        &self,
        id: &str,
        quality: Quality,
    ) -> Result<ResolvedPlaybackSource, String> {
        if !is_safe_id(id) {
            return Err("Invalid track identifier.".into());
        }
        self.auth
            .check_playback()
            .map_err(|e| CoreError::from(e).to_string())?;
        if let Some(src) = self.offline.get_encrypted_source(id) {
            return Ok(ResolvedPlaybackSource::Offline {
                track_id: id.to_owned(),
                offline_seao_path: src.path,
                mime_type: src.mime_type,
                total_bytes: src.total_bytes,
                chunk_size: src.chunk_size,
            });
        }
        let stream = self
            .resolver
            .resolve_audio(id, quality)
            .await
            .map_err(clean_err)?;
        Ok(ResolvedPlaybackSource::Stream {
            track_id: id.to_owned(),
            url: stream.url,
            user_agent: stream.user_agent,
            expires_at: stream.expires_at,
            ping_url: stream.ping_url,
        })
    }

    /// Returns the authoritative music video `videoId` paired with `id` when a genuine clip exists.
    pub async fn video_clip_id(&self, id: &str) -> Result<Option<String>, String> {
        if !is_safe_id(id) {
            return Err("Invalid track identifier.".into());
        }
        self.ytm
            .authoritative_video_clip_id(id)
            .await
            .map_err(clean_err)
    }

    /// Returns `true` strictly when an official/UGC music video or linked counterpart exists for `id`.
    pub async fn has_video_clip(&self, id: &str) -> Result<bool, String> {
        Ok(self.video_clip_id(id).await?.is_some())
    }

    /// Resolves video playback strictly for the authoritative music video counterpart of `id`.
    pub async fn resolve_video(
        &self,
        id: &str,
        max_height: Option<u64>,
    ) -> Result<ResolvedVideoStream, String> {
        self.auth
            .check_playback()
            .map_err(|e| CoreError::from(e).to_string())?;
        let clip_id = self
            .video_clip_id(id)
            .await?
            .ok_or_else(|| "No video clip is available for this track.".to_owned())?;
        self.resolver
            .resolve_video(&clip_id, max_height)
            .await
            .map_err(clean_err)
    }

    pub fn note_playback_failure(&self, id: &str) {
        self.resolver.note_playback_failure(id);
    }

    pub async fn register_playback(&self, ping_url: &str) -> Result<(), String> {
        self.resolver
            .register_playback(ping_url)
            .await
            .map_err(clean_err)
    }
}
