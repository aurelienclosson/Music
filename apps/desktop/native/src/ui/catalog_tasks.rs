//! Async `SeaowRuntime` catalog loaders, cover artwork prefetchers, debounced search/suggest,
//! library mutations, and `.seao` v2 offline download task builders (`src/ui/catalog_tasks.rs`).

use std::sync::Arc;

use iced::Task;
use seaowcore::ytm::LikeStatus;

use super::artwork::fetch_and_decode_cover;
use crate::state::library::OverlayModal;
use crate::state::navigation::{ExploreSection, ViewRoute};
use crate::state::{AppState, Message};

/// Kicks off initial signed-in catalog, offline, TasteEngine, resolver warm-up, and avatar tasks.
pub fn bootstrap_signed_in_tasks(state: &mut AppState) -> Task<Message> {
    if !state.is_signed_in() {
        return Task::none();
    }
    let rt = Arc::clone(&state.runtime);
    let lang = state.language.clone();
    state.library.loading_home = true;
    state.library.loading_library = true;
    state.refresh_offline_state();
    state.refresh_for_you_now();

    let mut tasks = vec![
        Task::perform(
            {
                let rt = Arc::clone(&rt);
                async move {
                    let _ = rt.warm_resolver().await;
                    Message::NoopResult
                }
            },
            |m| m,
        ),
        Task::perform(
            {
                let rt = Arc::clone(&rt);
                async move { rt.refresh_session().await.map_err(|e| e.to_string()) }
            },
            Message::AuthSessionRefreshed,
        ),
        Task::perform(
            {
                let rt = Arc::clone(&rt);
                let lang = lang.clone();
                async move { rt.home(&lang).await }
            },
            Message::HomeLoaded,
        ),
        Task::perform(
            {
                let rt = Arc::clone(&rt);
                let lang = lang.clone();
                async move { rt.library(&lang).await }
            },
            Message::LibraryLoaded,
        ),
        Task::perform(
            {
                let rt = Arc::clone(&rt);
                async move { rt.playlist_tracks("LM", &lang).await }
            },
            Message::LikedSongsLoaded,
        ),
    ];

    if let Some(avatar_url) = state.auth.avatar_url.clone() {
        tasks.push(schedule_cover_fetch(state, vec![avatar_url]));
    }
    if let Some(creds) = state.network.connect_credentials().cloned() {
        tasks.push(Task::perform(
            {
                let rt = Arc::clone(&rt);
                async move { rt.connect_devices(&creds).await.map_err(|e| e.to_string()) }
            },
            Message::ConnectDevicesSynced,
        ));
    }
    tasks.push(prefetch_visible_covers(state));
    Task::batch(tasks)
}

pub(super) fn schedule_cover_fetch(state: &mut AppState, urls: Vec<String>) -> Task<Message> {
    let mut batch = Vec::new();
    let cache_dir = state.banner.cache_dir();
    for url in urls {
        if state.artwork.claim_fetch(&url) {
            let rt = Arc::clone(&state.runtime);
            let cdir = cache_dir.clone();
            batch.push(Task::perform(
                async move {
                    match fetch_and_decode_cover(url.clone(), rt, cdir).await {
                        Ok((u, decoded)) => Message::CoverDecoded {
                            url: u,
                            result: Ok(decoded),
                        },
                        Err((u, err)) => Message::CoverDecoded {
                            url: u,
                            result: Err(err),
                        },
                    }
                },
                |m| m,
            ));
        }
    }
    if batch.is_empty() {
        Task::none()
    } else {
        Task::batch(batch)
    }
}

pub(super) fn prefetch_visible_covers(state: &mut AppState) -> Task<Message> {
    let mut urls = state.library.collect_cover_urls(48);
    if let Some(cur) = state.player.current_track() {
        if let Some(u) = &cur.cover_url {
            urls.insert(0, u.clone());
        }
    }
    if let Some(avatar) = &state.auth.avatar_url {
        urls.insert(0, avatar.clone());
    }
    schedule_cover_fetch(state, urls)
}

pub(super) fn route_load_task(state: &mut AppState, route: &ViewRoute) -> Task<Message> {
    if !state.is_signed_in() {
        return Task::none();
    }
    let rt = Arc::clone(&state.runtime);
    let lang = state.language.clone();
    match route {
        ViewRoute::Home => {
            state.refresh_for_you_now();
            if state.library.home_shelves.is_empty() && !state.library.loading_home {
                state.library.loading_home = true;
                Task::perform(async move { rt.home(&lang).await }, Message::HomeLoaded)
            } else {
                Task::none()
            }
        }
        ViewRoute::Explore => load_explore_section(state, state.library.explore_section),
        ViewRoute::Podcasts => {
            if state.library.podcasts_shelves.is_empty() && !state.library.loading_podcasts {
                state.library.loading_podcasts = true;
                Task::perform(
                    async move { rt.browse("podcasts", &lang).await },
                    Message::PodcastsLoaded,
                )
            } else {
                Task::none()
            }
        }
        ViewRoute::Library | ViewRoute::LikedSongs => {
            state.refresh_offline_state();
            let mut batch = Vec::new();
            if state.library.playlists.is_empty() && !state.library.loading_library {
                state.library.loading_library = true;
                let rt1 = Arc::clone(&rt);
                let l1 = lang.clone();
                batch.push(Task::perform(
                    async move { rt1.library(&l1).await },
                    Message::LibraryLoaded,
                ));
            }
            if state.library.liked_tracks.is_empty() {
                batch.push(Task::perform(
                    async move { rt.playlist_tracks("LM", &lang).await },
                    Message::LikedSongsLoaded,
                ));
            }
            Task::batch(batch)
        }
        ViewRoute::Offline => {
            state.refresh_offline_state();
            prefetch_visible_covers(state)
        }
        ViewRoute::Collection(id) => {
            let kind = state.library.infer_collection_kind(id).to_owned();
            let id_owned = id.clone();
            state.library.loading_collection = true;
            Task::perform(
                async move {
                    let result = rt.page(&kind, &id_owned, &lang).await;
                    Message::CollectionLoaded {
                        id: id_owned,
                        kind,
                        result,
                    }
                },
                |m| m,
            )
        }
        ViewRoute::Artist(id) => {
            let id_owned = id.clone();
            state.library.loading_artist = true;
            Task::perform(
                async move {
                    let result = rt.page("artist", &id_owned, &lang).await;
                    Message::ArtistLoaded {
                        id: id_owned,
                        result,
                    }
                },
                |m| m,
            )
        }
        ViewRoute::Search(q) => {
            let trimmed = q.trim().to_owned();
            if trimmed.is_empty() {
                Task::none()
            } else {
                run_search_and_suggest(state, trimmed)
            }
        }
    }
}

pub(super) fn load_explore_section(state: &mut AppState, section: ExploreSection) -> Task<Message> {
    let mut batch = Vec::new();
    let sections_to_warm: &[ExploreSection] = if section == ExploreSection::Explore {
        &ExploreSection::ALL
    } else {
        std::slice::from_ref(&section)
    };
    for &sec in sections_to_warm {
        let already_loaded = match sec {
            ExploreSection::Explore => !state.library.explore_shelves.is_empty(),
            ExploreSection::NewReleases => !state.library.explore_new_shelves.is_empty(),
            ExploreSection::Charts => !state.library.explore_charts_shelves.is_empty(),
            ExploreSection::Podcasts => !state.library.podcasts_shelves.is_empty(),
        };
        if !already_loaded || sec == section {
            if sec == section {
                state.library.loading_explore = true;
            }
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            let slug = sec.api_slug();
            batch.push(Task::perform(
                async move { rt.browse(slug, &lang).await },
                move |res| Message::ExploreLoaded(sec, res),
            ));
        }
    }
    if batch.is_empty() {
        Task::none()
    } else {
        Task::batch(batch)
    }
}

pub(super) fn run_search_and_suggest(state: &mut AppState, query: String) -> Task<Message> {
    state.library.loading_search = true;
    let rt1 = Arc::clone(&state.runtime);
    let rt2 = Arc::clone(&state.runtime);
    let l1 = state.language.clone();
    let l2 = state.language.clone();
    let q1 = query.clone();
    let q2 = query;
    Task::batch([
        Task::perform(
            async move {
                let result = rt1.search(&q1, &l1).await;
                Message::SearchLoaded { query: q1, result }
            },
            |m| m,
        ),
        Task::perform(
            async move {
                let result = rt2.suggest(&q2, &l2).await;
                Message::SuggestionsLoaded { query: q2, result }
            },
            |m| m,
        ),
    ])
}

/// Handles library mutations, playlist CRUD, artist subscriptions, and `.seao` v2 downloads.
pub(super) fn handle_mutation_task(state: &mut AppState, message: Message) -> Option<Task<Message>> {
    match message {
        Message::LoadCollectionContinuation(id) => {
            let Some(token) = state
                .library
                .active_collection
                .as_ref()
                .filter(|c| c.id == id)
                .and_then(|c| c.continuation.clone())
            else {
                return Some(Task::none());
            };
            state.library.loading_collection = true;
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let result = rt.continue_page(&token, &lang).await;
                    Message::CollectionContinuationLoaded { id, result }
                },
                |m| m,
            ))
        }
        Message::ToggleLike(id) => {
            state.apply(Message::ToggleLike(id.clone()));
            let status = if state.library.is_liked(&id) {
                LikeStatus::Like
            } else {
                LikeStatus::RemoveLike
            };
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let _ = rt.set_like(&id, status, &lang).await;
                    Message::NoopResult
                },
                |m| m,
            ))
        }
        Message::TogglePlaylistSave(id) => {
            state.apply(Message::TogglePlaylistSave(id.clone()));
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let result = rt.playlists_for(&id, &lang).await;
                    Message::PlaylistChoicesLoaded {
                        track_id: id,
                        result,
                    }
                },
                |m| m,
            ))
        }
        Message::ToggleTrackInPlaylist {
            playlist_id,
            track_id,
            currently_contains,
        } => {
            let set_vid = state
                .find_playable_track(&track_id)
                .and_then(|t| t.set_video_id);
            state.apply(Message::ToggleTrackInPlaylist {
                playlist_id: playlist_id.clone(),
                track_id: track_id.clone(),
                currently_contains,
            });
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let res = rt
                        .playlist_edit(
                            &playlist_id,
                            &track_id,
                            !currently_contains,
                            false,
                            set_vid.as_deref(),
                            &lang,
                        )
                        .await;
                    if let Err(err) = res {
                        Message::PlaylistMutationCompleted(Err(err))
                    } else {
                        Message::NoopResult
                    }
                },
                |m| m,
            ))
        }
        Message::CreatePlaylistWithTrack(track_id) => {
            let title = match &state.overlay {
                Some(OverlayModal::PlaylistPicker {
                    new_playlist_title, ..
                }) => new_playlist_title.trim().to_owned(),
                _ => String::new(),
            };
            if title.is_empty() {
                return Some(Task::none());
            }
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            state.library.mark_in_playlist(&track_id, true);
            Some(Task::perform(
                async move {
                    let res = rt
                        .playlist_create(&title, None, "PRIVATE", Some(&track_id), &lang)
                        .await;
                    Message::PlaylistMutationCompleted(res)
                },
                |m| m,
            ))
        }
        Message::SubmitPlaylistModal => {
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            match state.overlay.as_mut() {
                Some(OverlayModal::CreatePlaylist {
                    title,
                    description,
                    privacy,
                    submitting,
                    ..
                }) => {
                    let t = title.trim().to_owned();
                    let d = (!description.trim().is_empty()).then(|| description.trim().to_owned());
                    let p = privacy.clone();
                    if t.is_empty() {
                        return Some(Task::none());
                    }
                    *submitting = true;
                    Some(Task::perform(
                        async move {
                            let res = rt
                                .playlist_create(&t, d.as_deref(), &p, None, &lang)
                                .await;
                            Message::PlaylistMutationCompleted(res)
                        },
                        |m| m,
                    ))
                }
                Some(OverlayModal::RenamePlaylist {
                    playlist_id,
                    title,
                    description,
                    submitting,
                    ..
                }) => {
                    let pid = playlist_id.clone();
                    let t = title.trim().to_owned();
                    let d = description.trim().to_owned();
                    if t.is_empty() {
                        return Some(Task::none());
                    }
                    *submitting = true;
                    Some(Task::perform(
                        async move {
                            let res = rt
                                .playlist_update(&pid, Some(&t), Some(&d), &lang)
                                .await
                                .map(|()| pid);
                            Message::PlaylistMutationCompleted(res)
                        },
                        |m| m,
                    ))
                }
                _ => Some(Task::none()),
            }
        }
        Message::ConfirmDeletePlaylist => {
            let pid = match state.overlay.as_mut() {
                Some(OverlayModal::ConfirmDeletePlaylist {
                    playlist_id,
                    submitting,
                    ..
                }) => {
                    *submitting = true;
                    playlist_id.clone()
                }
                _ => return Some(Task::none()),
            };
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let res = rt.playlist_delete(&pid, &lang).await.map(|()| pid);
                    Message::PlaylistMutationCompleted(res)
                },
                |m| m,
            ))
        }
        Message::PlaylistMutationCompleted(res) => {
            let ok = res.is_ok();
            state.apply(Message::PlaylistMutationCompleted(res));
            if ok && state.is_signed_in() {
                let rt = Arc::clone(&state.runtime);
                let lang = state.language.clone();
                Some(Task::perform(
                    async move { rt.library(&lang).await },
                    Message::LibraryLoaded,
                ))
            } else {
                Some(Task::none())
            }
        }
        Message::ToggleArtistSubscribe(artist_id) => {
            let currently = state
                .library
                .find_artist(&artist_id)
                .and_then(|a| a.subscribed)
                .unwrap_or(false);
            let next = !currently;
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let ok = rt.toggle_subscribe(&artist_id, next, &lang).await.is_ok();
                    Message::ArtistSubscribeCompleted {
                        artist_id,
                        subscribed: next,
                        ok,
                    }
                },
                |m| m,
            ))
        }
        Message::ToggleSaveCollectionToLibrary(collection_id) => {
            let Some(col) = state.library.find_collection(&collection_id) else {
                return Some(Task::none());
            };
            let target_id = col.audio_playlist_id.unwrap_or_else(|| col.id.clone());
            let save = !col.in_library.unwrap_or(false);
            if let Some(active) = state.library.active_collection.as_mut() {
                if active.id == collection_id {
                    active.in_library = Some(save);
                }
            }
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            Some(Task::perform(
                async move {
                    let _ = rt.save_to_library(&target_id, save, &lang).await;
                    Message::NoopResult
                },
                |m| m,
            ))
        }
        Message::ToggleOfflineDownload(track_id) => {
            state.overlay = None;
            if state.library.is_downloaded(&track_id) {
                state.runtime.remove_offline_track(&track_id);
                state.refresh_offline_state();
                return Some(Task::none());
            }
            if state.library.is_downloading(&track_id) {
                return Some(Task::none());
            }
            let Some(track) = state.find_playable_track(&track_id) else {
                return Some(Task::none());
            };
            state.library.downloading_ids.push(track_id.clone());
            let entry = track.to_catalog_entry();
            let quality = state.settings.audio.quality_level();
            let rt = Arc::clone(&state.runtime);
            Some(Task::perform(
                async move {
                    let result = rt.download_track(entry, quality).await.map(|_| ());
                    Message::OfflineDownloadFinished { track_id, result }
                },
                |m| m,
            ))
        }
        Message::DownloadCollection(kind, id) => {
            let rt = Arc::clone(&state.runtime);
            let lang = state.language.clone();
            let quality = state.settings.audio.quality_level();
            Some(Task::perform(
                async move {
                    rt.download_collection(&kind, &id, &lang, quality)
                        .await
                        .map(|_| ())
                },
                Message::CollectionDownloadFinished,
            ))
        }
        _ => None,
    }
}
