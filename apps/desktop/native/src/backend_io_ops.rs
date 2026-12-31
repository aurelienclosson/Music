//! Playlist CRUD, offline `.seao` v2 downloads, Last.fm, Listen Together, Taste, Google Auth,
//! and Minisign OTA updater methods for [`crate::backend_io::BackendIo`].

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use engine::desktop::browser_auth::{run_ephemeral_google_session, BrowserAuthError};
use engine::desktop::storage::ReleaseChannel;
use engine::desktop::updater;
use engine::sync::lastfm_http::LastFmTrack;
use engine::taste::{ListeningContext, TasteSignal, TasteSignalKind, TasteTrackCandidate};
use engine::ytm::LikeStatus;

use crate::backend_io::{BackendEvent, BackendIo};
use crate::model::{current_local_hour, Track};

impl BackendIo {
    pub fn register_playback_ping(&self, ping_url: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        handle.spawn(async move {
            let _ = rt.register_playback(&ping_url).await;
        });
    }

    pub fn set_like(&self, video_id: String, liked: bool) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let lang = self.lang.clone();
        let status = if liked { LikeStatus::Like } else { LikeStatus::RemoveLike };
        handle.spawn(async move {
            let _ = rt.set_like(&video_id, status, &lang).await;
        });
    }

    pub fn toggle_subscribe(&self, channel_id: String, subscribe: bool) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let lang = self.lang.clone();
        handle.spawn(async move {
            let _ = rt.toggle_subscribe(&channel_id, subscribe, &lang).await;
        });
    }

    pub fn load_playlists_for(&self, track_id: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.playlists_for(&track_id, &lang).await;
            let _ = tx.send(BackendEvent::PlaylistsForTrackLoaded { track_id, result });
            wake.wake();
        });
    }

    pub fn playlist_edit(&self, playlist_id: String, video_id: String, add: bool) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt
                .playlist_edit(&playlist_id, &video_id, add, false, None, &lang)
                .await;
            let _ = tx.send(BackendEvent::PlaylistMutationFinished {
                result,
                deleted_id: None,
            });
            wake.wake();
        });
    }

    pub fn playlist_create(
        &self,
        title: String,
        description: Option<String>,
        privacy: String,
        initial_video_id: Option<String>,
    ) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt
                .playlist_create(
                    &title,
                    description.as_deref(),
                    &privacy,
                    initial_video_id.as_deref(),
                    &lang,
                )
                .await
                .map(|_| ());
            let _ = tx.send(BackendEvent::PlaylistMutationFinished {
                result,
                deleted_id: None,
            });
            wake.wake();
        });
    }

    pub fn pick_playlist_cover(&self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        handle.spawn_blocking(move || {
            let res = crate::file_picker::pick_playlist_cover_blocking();
            let _ = tx.send(BackendEvent::PlaylistCoverPicked(res));
            wake.wake();
        });
    }

    pub fn playlist_update_with_cover(
        &self,
        id: String,
        title: String,
        description: String,
        cover_update: Option<Option<String>>,
    ) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let mut result = rt
                .playlist_update(&id, Some(&title), Some(&description), &lang)
                .await;
            if result.is_ok() {
                if let Some(cover_opt) = cover_update {
                    result = rt
                        .playlist_set_cover(&id, cover_opt.as_deref(), &lang)
                        .await;
                }
            }
            let _ = tx.send(BackendEvent::PlaylistMutationFinished {
                result,
                deleted_id: None,
            });
            wake.wake();
        });
    }

    pub fn playlist_delete(&self, id: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        handle.spawn(async move {
            let result = rt.playlist_delete(&id, &lang).await;
            let deleted_id = result.is_ok().then_some(id);
            let _ = tx.send(BackendEvent::PlaylistMutationFinished { result, deleted_id });
            wake.wake();
        });
    }

    pub fn download_track(&self, track: Track) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let quality = self.quality;
        let track_id = track.id.clone();
        let entry = track.to_entry();
        handle.spawn(async move {
            let result = rt
                .download_track(entry, quality)
                .await
                .map(|_| rt.offline_snapshot());
            let _ = tx.send(BackendEvent::TrackDownloadFinished { track_id, result });
            wake.wake();
        });
    }

    pub fn download_collection(&self, kind: String, id: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let lang = self.lang.clone();
        let quality = self.quality;
        handle.spawn(async move {
            let result = rt.download_collection(&kind, &id, &lang, quality).await;
            let _ = tx.send(BackendEvent::CollectionDownloadFinished { result });
            wake.wake();
        });
    }

    pub fn remove_offline_track(&self, track_id: &str) {
        if let Some(ref rt) = self.runtime {
            rt.remove_offline_track(track_id);
            self.send(BackendEvent::OfflineUpdated(rt.offline_snapshot()));
        }
    }

    pub fn purge_offline(&self) {
        if let Some(ref rt) = self.runtime {
            rt.purge_offline();
            self.send(BackendEvent::OfflineUpdated(rt.offline_snapshot()));
        }
    }

    pub fn lastfm_authenticate(&self, username: String, password: String) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        handle.spawn(async move {
            let res = rt
                .lastfm_authenticate(&username, &password)
                .await
                .map_err(|e| e.to_string());
            let status = rt.lastfm_status();
            let _ = tx.send(BackendEvent::LastFmUpdated(status));
            let _ = tx.send(BackendEvent::LastFmLoginResult(res));
            wake.wake();
        });
    }

    pub fn lastfm_disconnect(&self) {
        if let Some(ref rt) = self.runtime {
            let _ = rt.lastfm_disconnect();
            self.send(BackendEvent::LastFmUpdated(rt.lastfm_status()));
        }
    }

    pub fn lastfm_now_playing(&self, track: &Track) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let lfm = LastFmTrack {
            artist: track.artist.clone(),
            track: track.title.clone(),
            album: (!track.album.is_empty()).then(|| track.album.clone()),
            duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
        };
        handle.spawn(async move {
            let _ = rt.lastfm_now_playing(&lfm).await;
        });
    }

    pub fn lastfm_scrobble(&self, track: &Track) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let lfm = LastFmTrack {
            artist: track.artist.clone(),
            track: track.title.clone(),
            album: (!track.album.is_empty()).then(|| track.album.clone()),
            duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
        };
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        handle.spawn(async move {
            let _ = rt.lastfm_scrobble_track(&lfm, ts).await;
        });
    }

    pub fn record_taste_play(&self, track: &Track) {
        if let Some(ref rt) = self.runtime {
            let _ = rt.taste_record_signal(TasteSignal {
                kind: TasteSignalKind::ManualSearchPick,
                track: TasteTrackCandidate {
                    id: track.id.clone(),
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    duration_secs: track.duration_secs,
                    cover_url: track.cover_url.clone(),
                    has_video_clip: false,
                },
                context: ListeningContext::new(current_local_hour()),
                listened_secs: None,
                timestamp_secs: None,
            });
        }
    }

    pub fn reset_recommendations(&self) -> bool {
        if let Some(ref rt) = self.runtime {
            if rt.taste_reset().is_ok() {
                self.send(BackendEvent::ForYouUpdated(Vec::new()));
                return true;
            }
        }
        false
    }

    pub fn generate_together_code(&self) -> Result<String, String> {
        let Some(ref rt) = self.runtime else {
            return Ok("SEAO-W1234".to_owned());
        };
        rt.generate_together_short_code().map_err(|e| e.to_string())
    }

    pub fn validate_together_code(&self, raw: &str) -> Result<String, String> {
        let Some(ref rt) = self.runtime else {
            return Ok(raw.trim().to_ascii_uppercase());
        };
        rt.derive_together_short_code(raw)
            .map(|d| d.canonical_code)
            .map_err(|e| e.to_string())
    }

    pub fn check_updates(&self, target_channel: ReleaseChannel) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let installed = self.installed_channel;
        let current_version = env!("CARGO_PKG_VERSION").to_owned();
        let local_dir = self.local_dir.clone();
        let lang = self.lang.clone();
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        handle.spawn_blocking(move || {
            let status = updater::check_and_stage(
                None,
                target_channel,
                installed,
                current_version,
                local_dir,
                lang,
            );
            let _ = tx.send(BackendEvent::UpdaterStatus(status));
            wake.wake();
        });
    }

    pub fn install_update_and_restart(&self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let local_dir = self.local_dir.clone();
        let current_version = env!("CARGO_PKG_VERSION").to_owned();
        let lang = self.lang.clone();
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        handle.spawn_blocking(move || {
            let res = updater::install_and_restart(Some(local_dir), Some(current_version), &lang)
                .map(|_| ())
                .map_err(|e| e.to_string());
            let _ = tx.send(BackendEvent::UpdateInstallResult(res));
            wake.wake();
        });
    }

    pub fn start_google_sign_in(&self) {
        let (Some(rt), Some(handle)) = (self.runtime.clone(), self.handle.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        let wake = self.wakeup.clone();
        let cancel = Arc::clone(&self.sign_in_cancel);
        cancel.store(false, Ordering::SeqCst);
        let lang = self.lang.clone();
        let cache_dir = self.cache_dir();
        handle.spawn(async move {
            let res = match run_ephemeral_google_session(cache_dir, Arc::clone(&cancel)).await {
                Ok(cap) => rt
                    .verify_and_commit_cookies(cap.cookie_header, Some(cap.authuser), cap.page_id, 2)
                    .await
                    .map(|c| c.snapshot)
                    .map_err(|e| e.to_string()),
                Err(BrowserAuthError::NoBrowserFound) => Err("NO_BROWSER_FOUND".to_owned()),
                Err(BrowserAuthError::Cancelled | BrowserAuthError::WindowClosed) => {
                    Err("SIGN_IN_CANCELLED".to_owned())
                }
                Err(BrowserAuthError::Timeout) => Err("SIGN_IN_TIMEOUT".to_owned()),
                Err(err) => Err(format!("{err:?}")),
            };
            let signed_in = res.as_ref().is_ok_and(|s| s.signed_in);
            let _ = tx.send(BackendEvent::SignInFinished(res));
            wake.wake();
            if signed_in {
                if let Ok(page) = rt.home(&lang).await {
                    let _ = tx.send(BackendEvent::HomeLoaded(Ok(page)));
                    wake.wake();
                }
                if let Ok(lib) = rt.library(&lang).await {
                    let _ = tx.send(BackendEvent::LibraryLoaded(Ok(lib)));
                    wake.wake();
                }
                if let Ok(liked) = rt.playlist_tracks("LM", &lang).await {
                    let _ = tx.send(BackendEvent::LikedLoaded(Ok(liked)));
                    wake.wake();
                }
            }
        });
    }

    pub fn sign_out(&self) {
        if let Some(ref rt) = self.runtime {
            let _ = rt.sign_out();
            self.send(BackendEvent::SignedOut);
            self.send(BackendEvent::OfflineUpdated(rt.offline_snapshot()));
        }
    }
}
