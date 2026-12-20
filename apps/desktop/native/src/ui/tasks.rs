//! Core `iced::Task` update dispatcher (`src/ui/tasks.rs`): window management, zero-WebView2 auth,
//! Connect pairing, lazy `resolve_audio` / `resolve_video` playback with single-retry failover,
//! synced lyrics, 8-second watch-history pings, Last.fm scrobbling, and shadow updater restart.

use std::sync::Arc;
use std::time::Duration;

use iced::widget::text_input;
use iced::{window, Size, Task};
use seaowcore::sync::lastfm_http::LastFmTrack;
use seaowcore::ytm::LyricsTrackMeta;

pub use super::catalog_tasks::bootstrap_signed_in_tasks;
use super::catalog_tasks::{
    handle_mutation_task, load_explore_section, prefetch_visible_covers, route_load_task,
    run_search_and_suggest, schedule_cover_fetch,
};
use super::topbar;
use crate::catalog::open_trusted_auth_url;
use crate::network::current_device_platform;
use crate::platform::autostart::WindowCloseAction;
use crate::platform::browser_auth::{run_ephemeral_google_session, BrowserAuthError};
use crate::state::navigation::{HomeMood, UpdateStatus};
use crate::state::player::{SanctuaryMediaMode, TrackItem};
use crate::state::{AppState, Message};
use crate::updater::{check_remote_updates, spawn_verified_shadow_update};

fn sync_window_geometry_task(state: &AppState) -> Task<Message> {
    let geo = state.os_runtime.window_modes.mode.geometry();
    let level = if geo.always_on_top {
        window::Level::AlwaysOnTop
    } else {
        window::Level::Normal
    };
    window::get_latest().and_then(move |id| {
        Task::batch([
            window::resize(id, Size::new(geo.width, geo.height)),
            window::change_level(id, level),
        ])
    })
}

fn spawn_playback_and_lyrics(state: &mut AppState, is_retry: bool) -> Task<Message> {
    let Some(track) = state.player.current_track().cloned() else {
        return Task::none();
    };
    let epoch = state.player.playback_request_epoch;
    let quality = state.settings.audio.quality_level();
    let rt = Arc::clone(&state.runtime);
    let track_id = track.id.clone();

    let mut tasks = vec![Task::perform(
        {
            let rt = Arc::clone(&rt);
            let tid = track_id.clone();
            async move {
                let result = rt.resolve_audio(&tid, quality).await;
                Message::AudioResolved {
                    epoch,
                    track_id: tid,
                    result,
                    is_retry,
                }
            }
        },
        |m| m,
    )];

    if !is_retry && !track.lyrics_loaded {
        let lang = state.language.clone();
        let meta = LyricsTrackMeta {
            title: (!track.title.trim().is_empty()).then(|| track.title.clone()),
            artist: (!track.artist.trim().is_empty()).then(|| track.artist.clone()),
            album: (!track.album.trim().is_empty()).then(|| track.album.clone()),
            duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
        };
        tasks.push(Task::perform(
            {
                let rt = Arc::clone(&rt);
                let tid = track_id.clone();
                async move {
                    let result = rt.lyrics(&tid, &lang, Some(&meta)).await;
                    Message::LyricsResolved {
                        track_id: tid,
                        result,
                    }
                }
            },
            |m| m,
        ));
    }

    if !is_retry && state.settings.lastfm_scrobbling {
        if let Some(creds) = state.network.lastfm_credentials() {
            let lfm_track = to_lastfm_track(&track);
            let rt = Arc::clone(&state.runtime);
            tasks.push(Task::perform(
                async move {
                    let _ = rt.lastfm_update_now_playing(&creds, &lfm_track).await;
                    Message::NoopResult
                },
                |m| m,
            ));
        }
    }

    if let Some(url) = track.cover_url.clone() {
        tasks.push(schedule_cover_fetch(state, vec![url]));
    }
    Task::batch(tasks)
}

fn to_lastfm_track(track: &TrackItem) -> LastFmTrack {
    LastFmTrack {
        artist: track.artist.clone(),
        track: track.title.clone(),
        album: (!track.album.trim().is_empty()).then(|| track.album.clone()),
        duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
    }
}

/// Primary `iced` update dispatcher combining pure state reducers with async `SeaowRuntime` `Task`s.
pub fn update(state: &mut AppState, message: Message) -> Task<Message> {
    match message {
        Message::NoopResult => Task::none(),
        Message::FocusSearchShortcut => {
            state.apply(Message::FocusSearchShortcut);
            text_input::focus(topbar::search_input_id())
        }
        Message::WindowMinimize => {
            window::get_latest().and_then(|id| window::minimize(id, true))
        }
        Message::WindowToggleMaximize => {
            if state.os_runtime.window_modes.mode.is_mini() {
                state.apply(Message::ToggleMiniPlayer);
                return sync_window_geometry_task(state);
            }
            state.apply(Message::WindowToggleMaximize);
            window::get_latest().and_then(window::toggle_maximize)
        }
        Message::WindowClose => match state.evaluate_window_close(false) {
            WindowCloseAction::HideToTray => {
                window::get_latest().and_then(|id| window::change_mode(id, window::Mode::Hidden))
            }
            WindowCloseAction::ExitProcess => window::get_latest().and_then(window::close),
        },
        Message::QuitApplication => {
            let _ = state.evaluate_window_close(true);
            window::get_latest().and_then(window::close)
        }
        Message::RestoreFromTray => {
            state.apply(Message::RestoreFromTray);
            window::get_latest().and_then(|id| {
                Task::batch([
                    window::change_mode(id, window::Mode::Windowed),
                    window::gain_focus(id),
                ])
            })
        }
        Message::WindowDragStart => window::get_latest().and_then(window::drag),
        Message::ToggleMiniPlayer => {
            state.apply(Message::ToggleMiniPlayer);
            sync_window_geometry_task(state)
        }
        Message::ToggleMiniAlwaysOnTop => {
            state.apply(Message::ToggleMiniAlwaysOnTop);
            let level = if state.os_runtime.window_modes.mode.always_on_top() {
                window::Level::AlwaysOnTop
            } else {
                window::Level::Normal
            };
            window::get_latest().and_then(move |id| window::change_level(id, level))
        }
        Message::StartGoogleSignIn => {
            state.apply(Message::StartGoogleSignIn);
            let Some(cancel) = state.onboarding.google_auth_cancel.clone() else {
                return Task::none();
            };
            let cache_dir = state.banner.cache_dir();
            Task::perform(
                async move {
                    match run_ephemeral_google_session(cache_dir, cancel).await {
                        Ok(session) => Ok(session),
                        Err(BrowserAuthError::NoBrowserFound) => Err("NO_BROWSER_FOUND".to_owned()),
                        Err(BrowserAuthError::Cancelled) => Err("CANCELLED".to_owned()),
                        Err(BrowserAuthError::WindowClosed) => Err("WINDOW_CLOSED".to_owned()),
                        Err(BrowserAuthError::Timeout) => Err("TIMEOUT".to_owned()),
                        Err(BrowserAuthError::LaunchFailed(e)) => Err(format!("LAUNCH_FAILED:{e}")),
                        Err(BrowserAuthError::Protocol(e)) => Err(format!("PROTOCOL:{e}")),
                    }
                },
                Message::GoogleSignInFinished,
            )
        }
        Message::CancelGoogleSignIn => {
            state.apply(Message::CancelGoogleSignIn);
            Task::none()
        }
        Message::GoogleSignInFinished(res) => {
            let captured = res.as_ref().ok().cloned();
            state.apply(Message::GoogleSignInFinished(res));
            if let Some(session) = captured {
                let rt = Arc::clone(&state.runtime);
                Task::perform(
                    async move {
                        rt.verify_and_commit_cookies(
                            session.cookie_header,
                            Some(session.authuser),
                            session.page_id,
                            2,
                        )
                        .await
                        .map(|r| r.snapshot)
                        .map_err(|e| e.to_string())
                    },
                    Message::AuthCommitCompleted,
                )
            } else {
                Task::none()
            }
        }
        Message::OpenBrowserSignIn => {
            if let Err(err) = open_trusted_auth_url("https://music.youtube.com") {
                state.onboarding.auth_error = Some(err);
            }
            Task::none()
        }
        Message::SubmitBrowserCookies => {
            let cookie = state.onboarding.cookie_input.trim().to_owned();
            if cookie.is_empty() {
                state.onboarding.auth_error = Some(state.tr().auth_err_empty_cookie.to_owned());
                return Task::none();
            }
            let authuser = (!state.onboarding.authuser_input.trim().is_empty())
                .then(|| state.onboarding.authuser_input.trim().to_owned());
            state.apply(Message::SubmitBrowserCookies);
            let rt = Arc::clone(&state.runtime);
            Task::perform(
                async move {
                    rt.verify_and_commit_cookies(cookie, authuser, None, 2)
                        .await
                        .map(|r| r.snapshot)
                        .map_err(|e| e.to_string())
                },
                Message::AuthCommitCompleted,
            )
        }
        Message::AuthCommitCompleted(res) => {
            let ok = res.is_ok();
            state.apply(Message::AuthCommitCompleted(res));
            if ok {
                bootstrap_signed_in_tasks(state)
            } else {
                Task::none()
            }
        }
        Message::ConnectCreatePairCode => {
            state.apply(Message::ConnectCreatePairCode);
            let rt = Arc::clone(&state.runtime);
            let dev_id = state.network.local_device_id().to_owned();
            let dev_name = state.network.local_device_name().to_owned();
            let kind = current_device_platform();
            Task::perform(
                async move {
                    rt.connect_pair_create(&dev_id, &dev_name, kind)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::ConnectPairCreated,
            )
        }
        Message::ConnectClaimPairCode => {
            let code = state.onboarding.pair_code_input.trim().to_owned();
            if code.is_empty() {
                return Task::none();
            }
            state.apply(Message::ConnectClaimPairCode);
            let rt = Arc::clone(&state.runtime);
            let dev_id = state.network.local_device_id().to_owned();
            let dev_name = state.network.local_device_name().to_owned();
            let kind = current_device_platform();
            Task::perform(
                async move {
                    rt.connect_pair_claim(&code, &dev_id, &dev_name, kind)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::ConnectPairClaimed,
            )
        }
        Message::ConnectUnlinkDevice(target_id) => {
            let Some(creds) = state.network.connect_credentials().cloned() else {
                return Task::none();
            };
            let rt = Arc::clone(&state.runtime);
            Task::perform(
                async move {
                    rt.connect_unlink_device(&creds, &target_id)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::ConnectDevicesSynced,
            )
        }
        Message::Navigate(route) => {
            state.apply(Message::Navigate(route.clone()));
            route_load_task(state, &route)
        }
        Message::NavigateBack => {
            state.apply(Message::NavigateBack);
            let route = state.nav.current().clone();
            route_load_task(state, &route)
        }
        Message::NavigateForward => {
            state.apply(Message::NavigateForward);
            let route = state.nav.current().clone();
            route_load_task(state, &route)
        }
        Message::SelectHomeMood(mood) => {
            state.apply(Message::SelectHomeMood(mood));
            if mood == HomeMood::Podcasts
                && state.is_signed_in()
                && state.library.podcasts_shelves.is_empty()
                && !state.library.loading_podcasts
            {
                state.library.loading_podcasts = true;
                let rt = Arc::clone(&state.runtime);
                let lang = state.language.clone();
                Task::perform(
                    async move { rt.browse("podcasts", &lang).await },
                    Message::PodcastsLoaded,
                )
            } else {
                Task::none()
            }
        }
        Message::SelectExploreSection(section) => {
            state.apply(Message::SelectExploreSection(section));
            load_explore_section(state, section)
        }
        Message::SearchInputChanged(q) => {
            state.apply(Message::SearchInputChanged(q.clone()));
            let seq = state.search_debounce_seq;
            let trimmed = q.trim().to_owned();
            if trimmed.is_empty() {
                return Task::none();
            }
            Task::perform(
                async move {
                    tokio::time::sleep(Duration::from_millis(260)).await;
                    Message::SearchDebounceFired(seq, trimmed)
                },
                |m| m,
            )
        }
        Message::SearchDebounceFired(seq, query) => {
            if seq == state.search_debounce_seq && !query.is_empty() {
                run_search_and_suggest(state, query)
            } else {
                Task::none()
            }
        }
        Message::ApplySearchSuggestion(s) => {
            state.apply(Message::ApplySearchSuggestion(s.clone()));
            run_search_and_suggest(state, s)
        }
        Message::SubmitSearch => {
            state.apply(Message::SubmitSearch);
            let q = state.search_query.trim().to_owned();
            if q.is_empty() {
                Task::none()
            } else {
                run_search_and_suggest(state, q)
            }
        }
        Message::PlayTrackById(id) => {
            state.apply(Message::PlayTrackById(id));
            spawn_playback_and_lyrics(state, false)
        }
        Message::PlayTrackList(tracks, idx) => {
            state.apply(Message::PlayTrackList(tracks, idx));
            Task::batch([
                spawn_playback_and_lyrics(state, false),
                prefetch_visible_covers(state),
            ])
        }
        Message::PlayTrackFromSearch(id) => {
            state.apply(Message::PlayTrackFromSearch(id));
            spawn_playback_and_lyrics(state, false)
        }
        Message::PlayCollectionById(id) => {
            if state
                .library
                .find_collection(&id)
                .is_some_and(|c| !c.tracks.is_empty())
            {
                state.apply(Message::PlayCollectionById(id));
                spawn_playback_and_lyrics(state, false)
            } else if state.is_signed_in() {
                let kind = state.library.infer_collection_kind(&id).to_owned();
                let rt = Arc::clone(&state.runtime);
                let lang = state.language.clone();
                Task::perform(
                    async move {
                        let result = rt.page(&kind, &id, &lang).await;
                        Message::CollectionPlayFetched {
                            id,
                            kind,
                            shuffled: false,
                            result,
                        }
                    },
                    |m| m,
                )
            } else {
                Task::none()
            }
        }
        Message::PlayCollectionShuffled(id) => {
            if state
                .library
                .find_collection(&id)
                .is_some_and(|c| !c.tracks.is_empty())
            {
                state.apply(Message::PlayCollectionShuffled(id));
                spawn_playback_and_lyrics(state, false)
            } else if state.is_signed_in() {
                let kind = state.library.infer_collection_kind(&id).to_owned();
                let rt = Arc::clone(&state.runtime);
                let lang = state.language.clone();
                Task::perform(
                    async move {
                        let result = rt.page(&kind, &id, &lang).await;
                        Message::CollectionPlayFetched {
                            id,
                            kind,
                            shuffled: true,
                            result,
                        }
                    },
                    |m| m,
                )
            } else {
                Task::none()
            }
        }
        Message::CollectionPlayFetched {
            id,
            kind,
            shuffled,
            result,
        } => {
            let ok = result.is_ok();
            state.apply(Message::CollectionPlayFetched {
                id,
                kind,
                shuffled,
                result,
            });
            if ok {
                Task::batch([
                    spawn_playback_and_lyrics(state, false),
                    prefetch_visible_covers(state),
                ])
            } else {
                Task::none()
            }
        }
        Message::NextTrack => {
            state.apply(Message::NextTrack);
            spawn_playback_and_lyrics(state, false)
        }
        Message::PrevTrack => {
            let restarted = state.player.position_secs > 3.5;
            state.apply(Message::PrevTrack);
            if restarted {
                Task::none()
            } else {
                spawn_playback_and_lyrics(state, false)
            }
        }
        Message::SelectSanctuaryMediaMode(mode) => {
            state.apply(Message::SelectSanctuaryMediaMode(mode));
            if mode == SanctuaryMediaMode::VideoClip {
                if let Some(cur) = state.player.current_track() {
                    let tid = cur.id.clone();
                    let epoch = state.player.playback_request_epoch;
                    let rt = Arc::clone(&state.runtime);
                    return Task::perform(
                        async move {
                            let result = rt
                                .resolve_video(&tid, Some(1080))
                                .await
                                .map(|v| v.video_url);
                            Message::VideoResolved { epoch, result }
                        },
                        |m| m,
                    );
                }
            }
            Task::none()
        }
        Message::AudioResolved {
            epoch,
            track_id,
            result,
            is_retry,
        } => {
            if epoch == state.player.playback_request_epoch && result.is_err() && !is_retry {
                state.runtime.note_playback_failure(&track_id);
                state.player.playback_retry_used = true;
                return spawn_playback_and_lyrics(state, true);
            }
            state.apply(Message::AudioResolved {
                epoch,
                track_id,
                result,
                is_retry,
            });
            Task::none()
        }
        Message::CheckForUpdates => {
            state.apply(Message::CheckForUpdates);
            let banner = state.banner.clone();
            Task::perform(
                async move { check_remote_updates(banner, env!("CARGO_PKG_VERSION")).await },
                Message::UpdateOutcomeResolved,
            )
        }
        Message::InstallAndRestartUpdate => {
            match spawn_verified_shadow_update(&state.banner, env!("CARGO_PKG_VERSION")) {
                Ok(()) => {
                    let _ = state.evaluate_window_close(true);
                    std::process::exit(0);
                }
                Err(err) => {
                    state.update_status = UpdateStatus::Error(err);
                    Task::none()
                }
            }
        }
        Message::AnimationTick(now) => {
            let effects = state.tick_playback(now);
            let mut tasks = Vec::new();
            if let Some(ping) = effects.fire_watch_history_ping {
                let rt = Arc::clone(&state.runtime);
                tasks.push(Task::perform(
                    async move {
                        let _ = rt.register_playback(&ping).await;
                        Message::NoopResult
                    },
                    |m| m,
                ));
            }
            if let Some((track, start_ts)) = effects.fire_lastfm_scrobble {
                if let Some(creds) = state.network.lastfm_credentials() {
                    let lfm_track = to_lastfm_track(&track);
                    let rt = Arc::clone(&state.runtime);
                    tasks.push(Task::perform(
                        async move {
                            let _ = rt.lastfm_scrobble(&creds, &lfm_track, start_ts).await;
                            Message::NoopResult
                        },
                        |m| m,
                    ));
                }
            }
            if let Some(err_tid) = effects.playback_error_track_id {
                if !state.player.playback_retry_used {
                    state.runtime.note_playback_failure(&err_tid);
                    state.player.playback_retry_used = true;
                    tasks.push(spawn_playback_and_lyrics(state, true));
                }
            } else if effects.auto_advanced_track.is_some() {
                tasks.push(spawn_playback_and_lyrics(state, false));
            }
            Task::batch(tasks)
        }
        other => {
            let mut msg = other;
            let needs_covers = matches!(
                msg,
                Message::HomeLoaded(Ok(_))
                    | Message::ExploreLoaded(_, Ok(_))
                    | Message::PodcastsLoaded(Ok(_))
                    | Message::LibraryLoaded(Ok(_))
                    | Message::LikedSongsLoaded(Ok(_))
                    | Message::CollectionLoaded { result: Ok(_), .. }
                    | Message::CollectionContinuationLoaded { result: Ok(_), .. }
                    | Message::ArtistLoaded { result: Ok(_), .. }
                    | Message::SearchLoaded { result: Ok(_), .. }
                    | Message::OfflineDownloadFinished { result: Ok(()), .. }
                    | Message::CollectionDownloadFinished(Ok(()))
                    | Message::AuthSessionRefreshed(Ok(_))
            );
            if matches!(
                msg,
                Message::LoadCollectionContinuation(_)
                    | Message::ToggleLike(_)
                    | Message::TogglePlaylistSave(_)
                    | Message::ToggleTrackInPlaylist { .. }
                    | Message::CreatePlaylistWithTrack(_)
                    | Message::SubmitPlaylistModal
                    | Message::ConfirmDeletePlaylist
                    | Message::PlaylistMutationCompleted(_)
                    | Message::ToggleArtistSubscribe(_)
                    | Message::ToggleSaveCollectionToLibrary(_)
                    | Message::ToggleOfflineDownload(_)
                    | Message::DownloadCollection(_, _)
            ) {
                if let Some(task) = handle_mutation_task(state, msg) {
                    return task;
                }
                return Task::none();
            }
            let was_mini = state.os_runtime.window_modes.mode.is_mini();
            if let Message::NoopResult = msg {
                msg = Message::NoopResult;
            }
            state.apply(msg);
            let mut tasks = Vec::new();
            if was_mini != state.os_runtime.window_modes.mode.is_mini() {
                tasks.push(sync_window_geometry_task(state));
            }
            if needs_covers {
                tasks.push(prefetch_visible_covers(state));
            }
            Task::batch(tasks)
        }
    }
}
