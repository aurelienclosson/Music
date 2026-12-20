//! Stateful UniFFI object [`FfiSeaowRuntime`] exposing the entire headless [`SeaowRuntime`]
//! synchronously to Native Android Kotlin (`Dispatchers.IO`) and future Swift clients.
//!
//! Enforces these invariants:
//! - Owns an internal multi-thread `tokio::runtime::Runtime` (`worker_threads = 2`) plus
//!   `Arc<SeaowRuntime>` and bounded Connect / Listen Together WebSocket event queues.
//! - Uses strongly typed UniFFI records on hot paths ([`FfiResolvedStream`], [`FfiAuthSnapshot`],
//!   [`FfiOfflineCoverBytes`], [`FfiLyricsResult`]) and canonical serde JSON for rich recursive
//!   catalog and offline snapshot payloads.
//! - Shuts down live Connect / Listen Together WebSocket tasks cleanly on [`Drop`].

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::catalog::model::Entry;
use crate::connect::{ConnectClientFrame, ConnectCredentials, TogetherMessagePayload};
use crate::runtime::SeaowRuntime;
use crate::sync::lastfm_http::{LastFmCredentials, LastFmTrack};
use crate::ytm::LyricsTrackMeta;

use super::audio::FfiStreamQuality;
use super::connect::FfiSignOutResult;
use super::runtime_types::{
    from_json_str, map_auth_err, map_connect_err, map_lastfm_err, map_sign_out, map_string_err,
    parse_device_platform, parse_like_status, to_json_string, FfiAuthSnapshot, FfiCoreError,
    FfiLyricsResult, FfiOfflineCoverBytes, FfiResolvedStream, FfiResolvedVideoStream,
};
use super::runtime_ws::{
    send_connect_frame, send_together_payload, ConnectWsSlot, TogetherWsSlot, TogetherWsStartConfig,
};

/// Stateful UniFFI runtime bridging Native Android Kotlin directly to `seaowcore::SeaowRuntime`.
#[derive(uniffi::Object)]
pub struct FfiSeaowRuntime {
    tokio_rt: tokio::runtime::Runtime,
    runtime: Arc<SeaowRuntime>,
    connect_ws: Mutex<Option<ConnectWsSlot>>,
    together_ws: Mutex<Option<TogetherWsSlot>>,
}

impl Drop for FfiSeaowRuntime {
    fn drop(&mut self) {
        if let Some(slot) = self.connect_ws.lock().unwrap_or_else(|e| e.into_inner()).take() {
            slot.stop();
        }
        if let Some(slot) = self.together_ws.lock().unwrap_or_else(|e| e.into_inner()).take() {
            slot.stop();
        }
    }
}

impl FfiSeaowRuntime {
    pub(crate) fn inner_runtime(&self) -> &Arc<SeaowRuntime> {
        &self.runtime
    }
}

#[uniffi::export]
impl FfiSeaowRuntime {
    /// Opens a persistent [`FfiSeaowRuntime`] rooted at `local_dir` and `config_dir`.
    #[uniffi::constructor]
    pub fn open(local_dir: String, config_dir: String) -> Result<Arc<Self>, FfiCoreError> {
        let local = local_dir.trim();
        let config = config_dir.trim();
        if local.is_empty() || config.is_empty() {
            return Err(FfiCoreError::InvalidArgument {
                reason: "local_dir and config_dir must not be empty".into(),
            });
        }
        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(4)
            .thread_name("seaow-core")
            .enable_all()
            .build()
            .map_err(|e| FfiCoreError::Runtime {
                reason: format!("tokio runtime init failed: {e}"),
            })?;
        let runtime = SeaowRuntime::open(PathBuf::from(local), PathBuf::from(config))
            .map_err(map_string_err)?;
        Ok(Arc::new(Self {
            tokio_rt,
            runtime,
            connect_ws: Mutex::new(None),
            together_ws: Mutex::new(None),
        }))
    }

    // --- Authentication ---

    pub fn auth_snapshot(&self) -> FfiAuthSnapshot {
        self.runtime.auth_snapshot().into()
    }

    pub fn verify_and_commit_cookies(
        &self,
        cookie_header: String,
        authuser: Option<String>,
        page_id: Option<String>,
        cookie_scope_version: u32,
    ) -> Result<FfiAuthSnapshot, FfiCoreError> {
        let committed = self
            .tokio_rt
            .block_on(self.runtime.verify_and_commit_cookies(
                cookie_header,
                authuser,
                page_id,
                cookie_scope_version,
            ))
            .map_err(map_auth_err)?;
        Ok(committed.snapshot.into())
    }

    pub fn refresh_session(&self) -> Result<FfiAuthSnapshot, FfiCoreError> {
        let snap = self
            .tokio_rt
            .block_on(self.runtime.refresh_session())
            .map_err(map_auth_err)?;
        Ok(snap.into())
    }

    pub fn sign_out(&self) -> Result<FfiSignOutResult, FfiCoreError> {
        let outcome = self.runtime.sign_out().map_err(map_auth_err)?;
        Ok(map_sign_out(outcome))
    }

    pub fn offline_vault_key(&self) -> Option<Vec<u8>> {
        self.runtime.offline_vault_key().map(|k| k.to_vec())
    }

    // --- Catalog & Mutations ---

    pub fn home_json(&self, lang: String) -> Result<String, FfiCoreError> {
        let page = self
            .tokio_rt
            .block_on(self.runtime.home(&lang))
            .map_err(map_string_err)?;
        to_json_string(&page)
    }

    pub fn browse_json(&self, section: String, lang: String) -> Result<String, FfiCoreError> {
        let page = self
            .tokio_rt
            .block_on(self.runtime.browse(&section, &lang))
            .map_err(map_string_err)?;
        to_json_string(&page)
    }

    pub fn page_json(
        &self,
        kind: String,
        id: String,
        lang: String,
    ) -> Result<String, FfiCoreError> {
        let page = self
            .tokio_rt
            .block_on(self.runtime.page(&kind, &id, &lang))
            .map_err(map_string_err)?;
        to_json_string(&page)
    }

    pub fn continue_page_json(&self, token: String, lang: String) -> Result<String, FfiCoreError> {
        let page = self
            .tokio_rt
            .block_on(self.runtime.continue_page(&token, &lang))
            .map_err(map_string_err)?;
        to_json_string(&page)
    }

    pub fn library_json(&self, lang: String) -> Result<String, FfiCoreError> {
        let entries = self
            .tokio_rt
            .block_on(self.runtime.library(&lang))
            .map_err(map_string_err)?;
        to_json_string(&entries)
    }

    pub fn history_json(&self, lang: String) -> Result<String, FfiCoreError> {
        let page = self
            .tokio_rt
            .block_on(self.runtime.history(&lang))
            .map_err(map_string_err)?;
        to_json_string(&page)
    }

    pub fn playlist_tracks_json(&self, id: String, lang: String) -> Result<String, FfiCoreError> {
        let tracks = self
            .tokio_rt
            .block_on(self.runtime.playlist_tracks(&id, &lang))
            .map_err(map_string_err)?;
        to_json_string(&tracks)
    }

    pub fn search_json(&self, query: String, lang: String) -> Result<String, FfiCoreError> {
        let res = self
            .tokio_rt
            .block_on(self.runtime.search(&query, &lang))
            .map_err(map_string_err)?;
        to_json_string(&res)
    }

    pub fn suggest(&self, query: String, lang: String) -> Result<Vec<String>, FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.suggest(&query, &lang))
            .map_err(map_string_err)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn lyrics(
        &self,
        id: String,
        lang: String,
        title: Option<String>,
        artist: Option<String>,
        album: Option<String>,
        duration_secs: Option<u32>,
    ) -> Result<FfiLyricsResult, FfiCoreError> {
        let meta = LyricsTrackMeta {
            title,
            artist,
            album,
            duration_secs,
        };
        let has_meta = meta.title.is_some()
            || meta.artist.is_some()
            || meta.album.is_some()
            || meta.duration_secs.is_some();
        let lyrics = self
            .tokio_rt
            .block_on(self.runtime.lyrics(&id, &lang, has_meta.then_some(&meta)))
            .map_err(map_string_err)?;
        Ok(lyrics.into())
    }

    pub fn set_like(
        &self,
        video_id: String,
        status: String,
        lang: String,
    ) -> Result<(), FfiCoreError> {
        let parsed = parse_like_status(&status)?;
        self.tokio_rt
            .block_on(self.runtime.set_like(&video_id, parsed, &lang))
            .map_err(map_string_err)
    }

    pub fn save_to_library(
        &self,
        playlist_id: String,
        save: bool,
        lang: String,
    ) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.save_to_library(&playlist_id, save, &lang))
            .map_err(map_string_err)
    }

    pub fn toggle_subscribe(
        &self,
        channel_id: String,
        subscribe: bool,
        lang: String,
    ) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.toggle_subscribe(&channel_id, subscribe, &lang))
            .map_err(map_string_err)
    }

    pub fn playlist_create(
        &self,
        title: String,
        description: Option<String>,
        privacy: String,
        lang: String,
    ) -> Result<String, FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.playlist_create(
                &title,
                description.as_deref(),
                &privacy,
                None,
                &lang,
            ))
            .map_err(map_string_err)
    }

    pub fn playlist_delete(&self, playlist_id: String, lang: String) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.playlist_delete(&playlist_id, &lang))
            .map_err(map_string_err)
    }

    pub fn playlists_for_json(
        &self,
        video_id: String,
        lang: String,
    ) -> Result<String, FfiCoreError> {
        let choices = self
            .tokio_rt
            .block_on(self.runtime.playlists_for(&video_id, &lang))
            .map_err(map_string_err)?;
        to_json_string(&choices)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn playlist_edit(
        &self,
        playlist_id: String,
        video_id: String,
        add: bool,
        allow_duplicate: bool,
        set_video_id: Option<String>,
        lang: String,
    ) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.playlist_edit(
                &playlist_id,
                &video_id,
                add,
                allow_duplicate,
                set_video_id.as_deref(),
                &lang,
            ))
            .map_err(map_string_err)
    }

    pub fn playlist_update(
        &self,
        playlist_id: String,
        title: Option<String>,
        description: Option<String>,
        lang: String,
    ) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.playlist_update(
                &playlist_id,
                title.as_deref(),
                description.as_deref(),
                &lang,
            ))
            .map_err(map_string_err)
    }

    // --- Playback & Offline ---

    pub fn warm_resolver(&self) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.warm_resolver())
            .map_err(map_string_err)
    }

    pub fn resolve_audio_stream(
        &self,
        id: String,
        quality: FfiStreamQuality,
    ) -> Result<FfiResolvedStream, FfiCoreError> {
        let resolved = self
            .tokio_rt
            .block_on(self.runtime.resolve_audio(&id, quality.to_domain()))
            .map_err(map_string_err)?;
        Ok(resolved.into())
    }

    pub fn resolve_video_stream(
        &self,
        id: String,
        max_height: Option<u64>,
    ) -> Result<FfiResolvedVideoStream, FfiCoreError> {
        let video = self
            .tokio_rt
            .block_on(self.runtime.resolve_video(&id, max_height))
            .map_err(map_string_err)?;
        Ok(video.into())
    }

    pub fn note_playback_failure(&self, id: String) {
        self.runtime.note_playback_failure(&id);
    }

    pub fn register_playback(&self, ping_url: String) -> Result<(), FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.register_playback(&ping_url))
            .map_err(map_string_err)
    }

    pub fn offline_snapshot_json(&self) -> Result<String, FfiCoreError> {
        to_json_string(&self.runtime.offline_snapshot())
    }

    pub fn download_track_json(
        &self,
        track_json: String,
        quality: FfiStreamQuality,
    ) -> Result<String, FfiCoreError> {
        let entry: Entry = from_json_str(&track_json)?;
        let record = self
            .tokio_rt
            .block_on(self.runtime.download_track(entry, quality.to_domain()))
            .map_err(map_string_err)?;
        to_json_string(&record)
    }

    pub fn download_collection_json(
        &self,
        kind: String,
        id: String,
        lang: String,
        quality: FfiStreamQuality,
    ) -> Result<String, FfiCoreError> {
        let snap = self
            .tokio_rt
            .block_on(
                self.runtime
                    .download_collection(&kind, &id, &lang, quality.to_domain()),
            )
            .map_err(map_string_err)?;
        to_json_string(&snap)
    }

    pub fn remove_offline_track(&self, id: String) {
        self.runtime.remove_offline_track(&id);
    }

    pub fn remove_offline_collection(&self, id: String) {
        self.runtime.remove_offline_collection(&id);
    }

    pub fn read_offline_cover(&self, cover_url: String) -> Result<FfiOfflineCoverBytes, FfiCoreError> {
        let (bytes, mime_type) = self
            .runtime
            .read_offline_cover(&cover_url)
            .map_err(map_string_err)?;
        Ok(FfiOfflineCoverBytes { bytes, mime_type })
    }

    pub fn purge_offline(&self) {
        self.runtime.purge_offline();
    }

    // --- Seaow Connect / Listen Together / Last.fm ---

    pub fn connect_pair_create_json(
        &self,
        device_id: String,
        device_name: String,
        kind: String,
    ) -> Result<String, FfiCoreError> {
        let platform = parse_device_platform(&kind)?;
        let res = self
            .tokio_rt
            .block_on(
                self.runtime
                    .connect_pair_create(&device_id, &device_name, platform),
            )
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_pair_claim_json(
        &self,
        code: String,
        device_id: String,
        device_name: String,
        kind: String,
    ) -> Result<String, FfiCoreError> {
        let platform = parse_device_platform(&kind)?;
        let res = self
            .tokio_rt
            .block_on(
                self.runtime
                    .connect_pair_claim(&code, &device_id, &device_name, platform),
            )
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_devices_json(&self, creds_json: String) -> Result<String, FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        let res = self
            .tokio_rt
            .block_on(self.runtime.connect_devices(&creds))
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_unlink_device_json(
        &self,
        creds_json: String,
        target_device_id: String,
    ) -> Result<String, FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        let res = self
            .tokio_rt
            .block_on(self.runtime.connect_unlink_device(&creds, &target_device_id))
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_ws_start(&self, creds_json: String) -> Result<(), FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        self.connect_ws_stop();
        let slot = ConnectWsSlot::start(&self.tokio_rt, self.runtime.connect_client(), creds)?;
        *self.connect_ws.lock().unwrap_or_else(|e| e.into_inner()) = Some(slot);
        Ok(())
    }

    pub fn connect_ws_send(&self, message_json: String) -> Result<(), FfiCoreError> {
        let frame: ConnectClientFrame = from_json_str(&message_json)?;
        let sender = {
            let guard = self.connect_ws.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .as_ref()
                .map(ConnectWsSlot::sender)
                .ok_or_else(|| FfiCoreError::Runtime {
                    reason: "connect websocket not started".into(),
                })?
        };
        send_connect_frame(&self.tokio_rt, sender, frame)
    }

    pub fn connect_ws_poll_events(&self) -> Vec<String> {
        let guard = self.connect_ws.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map_or_else(Vec::new, ConnectWsSlot::poll_events)
    }

    pub fn connect_ws_stop(&self) {
        if let Some(slot) = self.connect_ws.lock().unwrap_or_else(|e| e.into_inner()).take() {
            slot.stop();
        }
    }

    pub fn together_ws_start(&self, room_session_json: String) -> Result<(), FfiCoreError> {
        let cfg: TogetherWsStartConfig = from_json_str(&room_session_json)?;
        self.together_ws_stop();
        let slot = TogetherWsSlot::start(&self.tokio_rt, cfg)?;
        *self.together_ws.lock().unwrap_or_else(|e| e.into_inner()) = Some(slot);
        Ok(())
    }

    pub fn together_ws_send(&self, payload_json: String) -> Result<(), FfiCoreError> {
        let payload: TogetherMessagePayload = from_json_str(&payload_json)?;
        let sender = {
            let guard = self.together_ws.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .as_ref()
                .map(TogetherWsSlot::sender)
                .ok_or_else(|| FfiCoreError::Runtime {
                    reason: "together websocket not started".into(),
                })?
        };
        send_together_payload(&self.tokio_rt, sender, payload)
    }

    pub fn together_ws_poll_events(&self) -> Vec<String> {
        let guard = self.together_ws.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .map_or_else(Vec::new, TogetherWsSlot::poll_events)
    }

    pub fn together_ws_stop(&self) {
        if let Some(slot) = self.together_ws.lock().unwrap_or_else(|e| e.into_inner()).take() {
            slot.stop();
        }
    }

    pub fn lastfm_update_now_playing(
        &self,
        creds_json: String,
        track_json: String,
    ) -> Result<(), FfiCoreError> {
        let creds: LastFmCredentials = from_json_str(&creds_json)?;
        let track: LastFmTrack = from_json_str(&track_json)?;
        self.tokio_rt
            .block_on(self.runtime.lastfm_update_now_playing(&creds, &track))
            .map(|_| ())
            .map_err(map_lastfm_err)
    }

    pub fn lastfm_scrobble(
        &self,
        creds_json: String,
        track_json: String,
        timestamp_secs: u64,
    ) -> Result<(), FfiCoreError> {
        let creds: LastFmCredentials = from_json_str(&creds_json)?;
        let track: LastFmTrack = from_json_str(&track_json)?;
        self.tokio_rt
            .block_on(self.runtime.lastfm_scrobble(&creds, &track, timestamp_secs))
            .map(|_| ())
            .map_err(map_lastfm_err)
    }
}
