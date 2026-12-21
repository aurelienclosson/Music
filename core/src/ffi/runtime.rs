//! Stateful UniFFI object [`FfiSeaowRuntime`] exposing [`SeaowRuntime`] synchronously to Native
//! Android Kotlin (`Dispatchers.IO`) and future Swift clients.
//!
//! Social, Connect, Listen Together, Last.fm, and Taste extension methods are implemented in
//! [`super::runtime_social`] and [`super::runtime_taste`] so every file stays well below 700 LOC.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::catalog::model::Entry;
use crate::runtime::SeaowRuntime;
use crate::ytm::LyricsTrackMeta;

use super::audio::FfiStreamQuality;
use super::connect::FfiSignOutResult;
use super::runtime_types::{
    from_json_str, map_auth_err, map_sign_out, map_string_err, parse_like_status, to_json_string,
    FfiAuthSnapshot, FfiCoreError, FfiLyricsResult, FfiOfflineCoverBytes, FfiResolvedStream,
    FfiResolvedVideoStream,
};
use super::runtime_ws::{ConnectWsSlot, TogetherWsSlot};

type RegistryKey = (PathBuf, PathBuf);

static RUNTIME_REGISTRY: OnceLock<Mutex<HashMap<RegistryKey, Weak<FfiSeaowRuntime>>>> =
    OnceLock::new();

fn runtime_registry() -> &'static Mutex<HashMap<RegistryKey, Weak<FfiSeaowRuntime>>> {
    RUNTIME_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut rooted = false;
    let mut normal_depth: usize = 0;

    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => {
                out.push(prefix.as_os_str());
                rooted = true;
            }
            Component::RootDir => {
                out.push(comp.as_os_str());
                rooted = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if normal_depth > 0 {
                    out.pop();
                    normal_depth -= 1;
                } else if !rooted {
                    out.push(comp.as_os_str());
                }
            }
            Component::Normal(seg) => {
                out.push(seg);
                normal_depth += 1;
            }
        }
    }

    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

#[cfg(not(windows))]
fn finalize_registry_key(path: PathBuf) -> PathBuf {
    path
}

#[cfg(windows)]
fn finalize_registry_key(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    let stripped = if text.len() >= 6 && text.starts_with(r"\\?\") && text.as_bytes()[5] == b':' {
        &text[4..]
    } else {
        text.as_ref()
    };
    PathBuf::from(stripped.to_lowercase())
}

/// Normalizes a storage path into a deterministic process-wide registry key by resolving
/// existing prefix components (preserving POSIX symlink + `..` semantics) and lexically collapsing
/// any not-yet-created suffix segments.
pub(crate) fn normalize_registry_path(raw: &str) -> PathBuf {
    let raw_path = Path::new(raw);
    let abs = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(raw_path)
    } else {
        raw_path.to_path_buf()
    };

    if let Ok(canon) = std::fs::canonicalize(&abs) {
        return finalize_registry_key(canon);
    }

    let mut cur = PathBuf::new();
    let mut existing_prefix = true;
    for comp in abs.components() {
        match comp {
            Component::Prefix(prefix) => cur.push(prefix.as_os_str()),
            Component::RootDir => cur.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if existing_prefix {
                    let candidate = cur.join("..");
                    if let Ok(canon) = std::fs::canonicalize(&candidate) {
                        cur = canon;
                    } else {
                        cur = lexical_normalize(&candidate);
                        existing_prefix = false;
                    }
                } else {
                    cur = lexical_normalize(&cur.join(".."));
                }
            }
            Component::Normal(seg) => {
                cur.push(seg);
                if existing_prefix {
                    if let Ok(canon) = std::fs::canonicalize(&cur) {
                        cur = canon;
                    } else {
                        existing_prefix = false;
                    }
                }
            }
        }
    }

    if cur.as_os_str().is_empty() {
        cur = lexical_normalize(&abs);
    }
    finalize_registry_key(cur)
}

/// Stateful UniFFI runtime bridging Native Android Kotlin and Flutter `dart:ffi` directly to
/// `seaowcore::SeaowRuntime`.
#[derive(uniffi::Object)]
pub struct FfiSeaowRuntime {
    tokio_rt: Arc<tokio::runtime::Runtime>,
    runtime: Arc<SeaowRuntime>,
    connect_ws: Mutex<Option<ConnectWsSlot>>,
    together_ws: Mutex<Option<TogetherWsSlot>>,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    desktop_audio: Arc<crate::desktop::audio::DesktopAudioController>,
}

impl Drop for FfiSeaowRuntime {
    fn drop(&mut self) {
        // Never lock RUNTIME_REGISTRY inside Drop to prevent lock-inversion deadlocks.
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

    pub(crate) fn tokio_rt(&self) -> &tokio::runtime::Runtime {
        &self.tokio_rt
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn desktop_audio(&self) -> &Arc<crate::desktop::audio::DesktopAudioController> {
        &self.desktop_audio
    }

    pub(crate) fn connect_ws_slot(&self) -> &Mutex<Option<ConnectWsSlot>> {
        &self.connect_ws
    }

    pub(crate) fn together_ws_slot(&self) -> &Mutex<Option<TogetherWsSlot>> {
        &self.together_ws
    }

    #[cfg(test)]
    pub(crate) fn registry_contains_key_for_test(local: &str, config: &str) -> bool {
        let key = (
            normalize_registry_path(local.trim()),
            normalize_registry_path(config.trim()),
        );
        runtime_registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&key)
    }
}

#[uniffi::export]
impl FfiSeaowRuntime {
    /// Opens or reuses a process-shared [`FfiSeaowRuntime`] rooted at `local_dir` and `config_dir`.
    #[uniffi::constructor]
    pub fn open(local_dir: String, config_dir: String) -> Result<Arc<Self>, FfiCoreError> {
        let local = local_dir.trim();
        let config = config_dir.trim();
        if local.is_empty()
            || config.is_empty()
            || local.contains('\0')
            || config.contains('\0')
        {
            return Err(FfiCoreError::InvalidArgument {
                reason: "Storage folder paths cannot be empty.".into(),
            });
        }

        let mut registry = runtime_registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        registry.retain(|_, weak| weak.strong_count() > 0);

        let pre_key = (
            normalize_registry_path(local),
            normalize_registry_path(config),
        );
        if let Some(existing) = registry.get(&pre_key).and_then(Weak::upgrade) {
            return Ok(existing);
        }

        let tokio_rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(4)
                .thread_name("seaow-core")
                .enable_all()
                .build()
                .map_err(|_| FfiCoreError::Runtime {
                    reason: "Unable to start audio engine.".into(),
                })?,
        );
        let runtime = SeaowRuntime::open(PathBuf::from(local), PathBuf::from(config))
            .map_err(map_string_err)?;

        // Re-canonicalize now that both directories exist on disk so POSIX symlink + `..` paths
        // always map to the exact same canonical key as subsequent opens.
        let canonical_key = (
            normalize_registry_path(local),
            normalize_registry_path(config),
        );
        if let Some(existing) = registry.get(&canonical_key).and_then(Weak::upgrade) {
            return Ok(existing);
        }

        let arc = Arc::new(Self {
            tokio_rt,
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            desktop_audio: crate::desktop::audio::DesktopAudioController::new_uninitialized(
                Arc::clone(&runtime),
            ),
            runtime,
            connect_ws: Mutex::new(None),
            together_ws: Mutex::new(None),
        });
        registry.insert(canonical_key, Arc::downgrade(&arc));
        Ok(arc)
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

    // --- Playback, Authoritative Video Clips & Offline ---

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

    pub fn video_clip_id(&self, id: String) -> Result<Option<String>, FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.video_clip_id(&id))
            .map_err(map_string_err)
    }

    pub fn has_video_clip(&self, id: String) -> Result<bool, FfiCoreError> {
        self.tokio_rt
            .block_on(self.runtime.has_video_clip(&id))
            .map_err(map_string_err)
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
}
