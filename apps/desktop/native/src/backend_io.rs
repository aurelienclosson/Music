//! Capped-thread Tokio async bridge (`worker_threads = 2`) wired to `engine::SeaowRuntime`,
//! `DesktopSettings` (`Seaow/Music`), Last.fm, playlists CRUD, offline `.seao` v2, and Minisign OTA.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use engine::audio::Quality;
use engine::auth::{AuthError, AuthSnapshot};
use engine::catalog::model::{Entry, Kind, Lyrics, Page, PlaylistChoice, SearchResults};
use engine::desktop::storage::{
    load_settings_from_dir, save_settings_to_dir, DesktopSettings, ReleaseChannel,
};
use engine::desktop::updater::{self, DesktopUpdateStatus};
use engine::library::paths;
use engine::offline::manager::OfflineSnapshot;
use engine::runtime::{ResolvedPlaybackSource, SeaowRuntime};
use engine::sync::lastfm_session::LastFmStatus;
use engine::taste::{ListeningContext, TasteTrackCandidate};
use engine::ytm::LyricsTrackMeta;
use mizu::platform::WakeupHandle;

use crate::file_picker::PickedCover;
use crate::model::{current_local_hour, ExploreTab, HomeMood, Track};

/// Async events pushed from background Tokio tasks to the UI thread.
#[derive(Debug)]
pub enum BackendEvent {
    AuthUpdated(AuthSnapshot),
    HomeLoaded(Result<Page, String>),
    MoodLoaded {
        mood: HomeMood,
        result: Result<Page, String>,
    },
    ExploreLoaded {
        tab: ExploreTab,
        result: Result<Page, String>,
    },
    LibraryLoaded(Result<Vec<Entry>, String>),
    LikedLoaded(Result<Vec<Entry>, String>),
    OfflineUpdated(OfflineSnapshot),
    ForYouUpdated(Vec<TasteTrackCandidate>),
    CollectionLoaded {
        id: String,
        kind: String,
        result: Result<Page, String>,
        auto_play: bool,
        shuffled: bool,
    },
    CollectionContinued {
        id: String,
        result: Result<Page, String>,
    },
    ArtistLoaded {
        id: String,
        result: Result<Page, String>,
    },
    ArtistResolved {
        query: String,
        artist_id: Option<String>,
        result: Result<Page, String>,
    },
    SearchLoaded {
        query: String,
        result: Result<SearchResults, String>,
    },
    AudioResolved {
        epoch: u64,
        track_id: String,
        is_retry: bool,
        is_crossfade: bool,
        result: Result<ResolvedPlaybackSource, String>,
    },
    LyricsLoaded {
        track_id: String,
        result: Result<Lyrics, String>,
    },
    SignInFinished(Result<AuthSnapshot, String>),
    SignedOut,
    PlaylistsForTrackLoaded {
        track_id: String,
        result: Result<Vec<PlaylistChoice>, String>,
    },
    PlaylistMutationFinished {
        result: Result<(), String>,
        deleted_id: Option<String>,
    },
    PlaylistCoverPicked(Result<Option<PickedCover>, String>),
    TrackDownloadFinished {
        track_id: String,
        result: Result<OfflineSnapshot, String>,
    },
    CollectionDownloadFinished {
        result: Result<OfflineSnapshot, String>,
    },
    LastFmUpdated(LastFmStatus),
    LastFmLoginResult(Result<String, String>),
    UpdaterStatus(DesktopUpdateStatus),
    UpdateInstallResult(Result<(), String>),
}

/// Resolves the canonical `Seaow/Music` local data & roaming config directories.
pub fn resolve_seaow_music_dirs() -> (PathBuf, PathBuf) {
    if let Ok(custom) = std::env::var("SEAOW_DATA_DIR") {
        let base = PathBuf::from(custom);
        return (base.join("local"), base.join("config"));
    }
    let local = paths::desktop_local_dir_for_channel(paths::APP_DIR_RELEASE)
        .unwrap_or_else(|| std::env::temp_dir().join("Seaow").join("Music").join("local"));
    let config = paths::desktop_config_dir_for_channel(paths::APP_DIR_RELEASE)
        .unwrap_or_else(|| std::env::temp_dir().join("Seaow").join("Music").join("config"));
    (local, config)
}

/// Owns the capped 2-thread Tokio runtime and dispatches non-blocking `SeaowRuntime` requests.
pub struct BackendIo {
    tokio: Option<tokio::runtime::Runtime>,
    pub(crate) handle: Option<tokio::runtime::Handle>,
    pub(crate) runtime: Option<Arc<SeaowRuntime>>,
    pub(crate) local_dir: PathBuf,
    config_dir: PathBuf,
    pub(crate) tx: mpsc::Sender<BackendEvent>,
    pub(crate) wakeup: WakeupHandle,
    pub(crate) sign_in_cancel: Arc<AtomicBool>,
    pub(crate) lang: String,
    pub(crate) quality: Quality,
    pub(crate) installed_channel: ReleaseChannel,
}

impl BackendIo {
    /// Initializes a capped 2-thread Tokio runtime + `SeaowRuntime` on `Seaow/Music`.
    pub fn open_live(tx: mpsc::Sender<BackendEvent>, wakeup: WakeupHandle) -> Self {
        let (local_dir, config_dir) = resolve_seaow_music_dirs();
        let tokio = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(3)
            .enable_all()
            .thread_name("seaow-io")
            .build()
            .ok();
        let handle = tokio.as_ref().map(|rt| rt.handle().clone());
        let runtime = SeaowRuntime::open(local_dir.clone(), config_dir.clone()).ok();
        let settings = load_settings_from_dir(&config_dir);
        let lang = if settings.language == "en" { "en" } else { "fr" };

        Self {
            tokio,
            handle,
            runtime,
            local_dir,
            config_dir,
            tx,
            wakeup,
            sign_in_cancel: Arc::new(AtomicBool::new(false)),
            lang: lang.to_owned(),
            quality: settings.audio.quality_level(),
            installed_channel: ReleaseChannel::detect(),
        }
    }

    /// Creates a no-op disconnected bridge for deterministic headless UI unit tests.
    #[cfg(test)]
    pub fn disconnected(tx: mpsc::Sender<BackendEvent>) -> Self {
        let base = std::env::temp_dir().join("seaow_desktop_test");
        Self {
            tokio: None,
            handle: None,
            runtime: None,
            local_dir: base.join("local"),
            config_dir: base.join("config"),
            tx,
            wakeup: WakeupHandle::noop(),
            sign_in_cancel: Arc::new(AtomicBool::new(false)),
            lang: "fr".to_owned(),
            quality: Quality::Normal,
            installed_channel: ReleaseChannel::Nightly,
        }
    }

    pub fn shutdown(&mut self) {
        self.sign_in_cancel.store(true, Ordering::SeqCst);
        self.handle = None;
        if let Some(rt) = self.tokio.take() {
            rt.shutdown_timeout(Duration::from_millis(250));
        }
    }

    pub fn set_wakeup(&mut self, wakeup: WakeupHandle) {
        self.wakeup = wakeup;
    }

    pub fn set_lang(&mut self, lang: &str) {
        self.lang = if lang.eq_ignore_ascii_case("en") {
            "en".to_owned()
        } else {
            "fr".to_owned()
        };
    }

    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
    }

    pub fn installed_channel(&self) -> ReleaseChannel {
        self.installed_channel
    }

    pub fn runtime(&self) -> Option<Arc<SeaowRuntime>> {
        self.runtime.clone()
    }

    pub fn tokio_handle(&self) -> Option<tokio::runtime::Handle> {
        self.handle.clone()
    }

    pub fn local_dir(&self) -> PathBuf {
        self.local_dir.clone()
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.local_dir.join("cache")
    }

    pub fn load_settings(&self) -> DesktopSettings {
        let mut s = load_settings_from_dir(&self.config_dir);
        if self.installed_channel == ReleaseChannel::Nightly
            && s.update_channel == "release"
            && !self.config_dir.join("settings.json").exists()
        {
            s.update_channel = "nightly".to_owned();
        }
        s
    }

    pub fn save_settings(&self, settings: &DesktopSettings) {
        let _ = save_settings_to_dir(&self.config_dir, settings);
    }

    pub fn auth_snapshot(&self) -> AuthSnapshot {
        self.runtime
            .as_ref()
            .map(|rt| rt.auth_snapshot())
            .unwrap_or_default()
    }

    pub fn lastfm_status(&self) -> LastFmStatus {
        self.runtime
            .as_ref()
            .map(|rt| rt.lastfm_status())
            .unwrap_or_default()
    }

    pub fn updater_status_snapshot(&self) -> DesktopUpdateStatus {
        updater::status_snapshot()
    }

    pub fn bootstrap(&self) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let snap = rt.auth_snapshot();
        self.send(BackendEvent::AuthUpdated(snap.clone()));
        self.send(BackendEvent::OfflineUpdated(rt.offline_snapshot()));
        self.send(BackendEvent::LastFmUpdated(rt.lastfm_status()));
        let ctx = ListeningContext::new(current_local_hour());
        self.send(BackendEvent::ForYouUpdated(rt.taste_for_you_now(12, ctx)));

        if !snap.signed_in {
            return;
        }
        self.spawn_refresh_catalog(&rt, &handle);
    }

    fn spawn_refresh_catalog(&self, rt: &Arc<SeaowRuntime>, handle: &tokio::runtime::Handle) {
        {
            let rt = Arc::clone(rt);
            let tx = self.tx.clone();
            let wake = self.wakeup.clone();
            let lang = self.lang.clone();
            handle.spawn(async move {
                match rt.refresh_session().await {
                    Ok(fresh) => {
                        let still_signed_in = fresh.signed_in;
                        let _ = tx.send(BackendEvent::AuthUpdated(fresh));
                        wake.wake();
                        if still_signed_in {
                            let lib = rt.library(&lang).await;
                            if lib.as_ref().is_ok_and(|entries| !entries.is_empty()) {
                                let _ = tx.send(BackendEvent::LibraryLoaded(lib));
                                wake.wake();
                            }
                        } else {
                            let _ = tx.send(BackendEvent::SignedOut);
                            wake.wake();
                        }
                    }
                    Err(AuthError::AuthRejected | AuthError::SignInRequired) => {
                        log::warn!("startup session refresh rejected; notifying UI to sign out cleanly");
                        let _ = tx.send(BackendEvent::SignedOut);
                        wake.wake();
                    }
                    Err(err) => {
                        log::warn!("startup session refresh deferred: {err}");
                    }
                }
            });
        }
        {
            let rt = Arc::clone(rt);
            let tx = self.tx.clone();
            let wake = self.wakeup.clone();
            let lang = self.lang.clone();
            handle.spawn(async move {
                let res = rt.home(&lang).await;
                let _ = tx.send(BackendEvent::HomeLoaded(res));
                wake.wake();
            });
        }
        self.reload_library();
        {
            let rt = Arc::clone(rt);
            let tx = self.tx.clone();
            let wake = self.wakeup.clone();
            let lang = self.lang.clone();
            handle.spawn(async move {
                let res = rt.playlist_tracks("LM", &lang).await;
                let _ = tx.send(BackendEvent::LikedLoaded(res));
                wake.wake();
            });
        }
    }

    pub fn reload_library(&self) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let res = rt.library(&lang).await;
            let _ = tx.send(BackendEvent::LibraryLoaded(res));
            wake.wake();
        });
    }

    pub fn load_mood(&self, mood: HomeMood) {
        let Some(slug) = mood.browse_slug() else {
            return;
        };
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.browse(slug, &lang).await;
            let _ = tx.send(BackendEvent::MoodLoaded { mood, result });
            wake.wake();
        });
    }

    pub fn load_explore(&self, tab: ExploreTab) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        let slug = tab.browse_slug();
        handle.spawn(async move {
            let result = rt.browse(slug, &lang).await;
            let _ = tx.send(BackendEvent::ExploreLoaded { tab, result });
            wake.wake();
        });
    }

    pub fn load_collection(&self, kind: String, id: String, auto_play: bool, shuffled: bool) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = if kind == "playlist" {
                rt.load_full_playlist(&id, &lang).await
            } else {
                rt.page(&kind, &id, &lang).await
            };
            let _ = tx.send(BackendEvent::CollectionLoaded {
                id,
                kind,
                result,
                auto_play,
                shuffled,
            });
            wake.wake();
        });
    }

    /// Gently pre-warms the user's top sidebar playlists sequentially in the background so opening
    /// large playlists (e.g. 1,500+ tracks) is instantaneous (`0 ms`, zero 100-track batching).
    pub fn prewarm_playlists(&self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let lang = self.lang.clone();
        handle.spawn(async move {
            for id in ids.into_iter().take(8) {
                if !rt.auth().is_signed_in() {
                    break;
                }
                let _ = rt.load_full_playlist(&id, &lang).await;
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        });
    }

    pub fn load_artist(&self, id: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.page("artist", &id, &lang).await;
            let _ = tx.send(BackendEvent::ArtistLoaded { id, result });
            wake.wake();
        });
    }

    /// Resolves an artist name (when a track omitted `artist_id`) directly to its YouTube Music
    /// Artist channel page instead of dumping the user onto the Search page.
    pub fn resolve_and_open_artist(&self, query_name: String) {
        let primary = extract_primary_artist_name(&query_name);
        if primary.is_empty() {
            return;
        }
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let mut found_id: Option<String> = None;
            if let Ok(sr) = rt.search(&primary, &lang).await {
                let needle = primary.to_ascii_lowercase();
                let candidates: Vec<&Entry> = sr
                    .top
                    .iter()
                    .chain(sr.entries.iter())
                    .filter(|e| matches!(e.kind, Kind::Artist | Kind::Profile) && !e.id.is_empty())
                    .collect();
                found_id = candidates
                    .iter()
                    .find(|e| e.title.trim().to_ascii_lowercase() == needle)
                    .or_else(|| {
                        candidates
                            .iter()
                            .find(|e| e.title.trim().to_ascii_lowercase().starts_with(&needle))
                    })
                    .or_else(|| candidates.first())
                    .map(|e| e.id.clone());
            }
            if let Some(aid) = found_id {
                let result = rt.page("artist", &aid, &lang).await;
                let _ = tx.send(BackendEvent::ArtistResolved {
                    query: query_name,
                    artist_id: Some(aid),
                    result,
                });
            } else {
                let _ = tx.send(BackendEvent::ArtistResolved {
                    query: query_name,
                    artist_id: None,
                    result: Err("artist_not_found".to_owned()),
                });
            }
            wake.wake();
        });
    }

    pub fn continue_collection(&self, id: String, token: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.continue_page(&token, &lang).await;
            let _ = tx.send(BackendEvent::CollectionContinued { id, result });
            wake.wake();
        });
    }

    pub fn search(&self, query: String) {
        let trimmed = query.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.search(&trimmed, &lang).await;
            let _ = tx.send(BackendEvent::SearchLoaded {
                query: trimmed,
                result,
            });
            wake.wake();
        });
    }

    pub fn resolve_playback(&self, epoch: u64, track: Track, is_retry: bool, is_crossfade: bool) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let quality = self.quality;
        let track_id = track.id.clone();

        {
            let rt = Arc::clone(&rt);
            let tx = tx.clone();
            let wake = wake.clone();
            let tid = track_id.clone();
            handle.spawn(async move {
                if is_retry {
                    rt.note_playback_failure(&tid);
                }
                let result = rt.resolve_audio(&tid, quality).await;
                if result.is_err() && !rt.auth().is_signed_in() {
                    let _ = tx.send(BackendEvent::SignedOut);
                    wake.wake();
                    return;
                }
                let _ = tx.send(BackendEvent::AudioResolved {
                    epoch,
                    track_id: tid,
                    is_retry,
                    is_crossfade,
                    result,
                });
                wake.wake();
            });
        }

        if !is_retry {
            let lang = self.lang.clone();
            let meta = LyricsTrackMeta {
                title: Some(track.title.clone()),
                artist: Some(track.artist.clone()),
                album: (!track.album.is_empty()).then(|| track.album.clone()),
                duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
            };
            handle.spawn(async move {
                let result = rt.lyrics(&track_id, &lang, Some(&meta)).await;
                let _ = tx.send(BackendEvent::LyricsLoaded { track_id, result });
                wake.wake();
            });
        }
    }

    pub(crate) fn send(&self, ev: BackendEvent) {
        let _ = self.tx.send(ev);
        self.wakeup.wake();
    }
}

/// Extracts the primary artist name from a credited string (`"Artist A, Artist B"` -> `"Artist A"`).
pub(crate) fn extract_primary_artist_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let split = trimmed
        .split([',', '&', '•'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    let lower = split.to_ascii_lowercase();
    for sep in [" feat. ", " ft. ", " avec ", " x "] {
        if let Some(pos) = lower.find(sep) {
            let head = split[..pos].trim();
            if !head.is_empty() {
                return head.to_owned();
            }
        }
    }
    split.to_owned()
}
