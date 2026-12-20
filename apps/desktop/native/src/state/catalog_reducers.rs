//! Live catalog ingestion, offline download completion, and contextual overlay reducers
//! (`state/catalog_reducers.rs`).

use seaowcore::taste::TasteSignalKind;

use crate::catalog::{
    entry_to_collection, entry_to_track, map_search_results, page_to_artist, page_to_collection,
    page_to_shelves,
};
use crate::state::library::{CatalogShelfEntry, OverlayModal};
use crate::state::player::TrackItem;
use crate::state::{AppState, Message};

impl AppState {
    pub(crate) fn apply_catalog_and_overlay_message(&mut self, message: Message) {
        match message {
            Message::HomeLoaded(res) => {
                self.library.loading_home = false;
                match res {
                    Ok(page) => {
                        let shelves = page_to_shelves(&page);
                        self.library.index_shelves(&shelves);
                        self.library.home_shelves = shelves;
                        self.library.last_error = None;
                    }
                    Err(err) => self.library.last_error = Some(err),
                }
            }
            Message::ExploreLoaded(section, res) => {
                self.library.loading_explore = false;
                match res {
                    Ok(page) => {
                        let shelves = page_to_shelves(&page);
                        self.library.index_shelves(&shelves);
                        match section {
                            crate::state::navigation::ExploreSection::Explore => {
                                self.library.explore_shelves = shelves;
                            }
                            crate::state::navigation::ExploreSection::NewReleases => {
                                self.library.explore_new_shelves = shelves;
                            }
                            crate::state::navigation::ExploreSection::Charts => {
                                self.library.explore_charts_shelves = shelves;
                            }
                            crate::state::navigation::ExploreSection::Podcasts => {
                                self.library.podcasts_shelves = shelves;
                            }
                        }
                        self.library.last_error = None;
                    }
                    Err(err) => {
                        if section == self.library.explore_section {
                            self.library.last_error = Some(err);
                        }
                    }
                }
            }
            Message::PodcastsLoaded(res) => {
                self.library.loading_podcasts = false;
                match res {
                    Ok(page) => {
                        let shelves = page_to_shelves(&page);
                        self.library.index_shelves(&shelves);
                        self.library.podcasts_shelves = shelves;
                        self.library.podcasts = self
                            .library
                            .podcasts_shelves
                            .iter()
                            .flat_map(|s| s.entries.iter())
                            .filter_map(|e| match e {
                                CatalogShelfEntry::Collection(c) => Some(c.clone()),
                                _ => None,
                            })
                            .collect();
                        self.library.last_error = None;
                    }
                    Err(err) => self.library.last_error = Some(err),
                }
            }
            Message::LibraryLoaded(res) => {
                self.library.loading_library = false;
                if let Ok(entries) = res {
                    let cols: Vec<_> = entries
                        .iter()
                        .filter(|e| e.id != "LM")
                        .map(entry_to_collection)
                        .collect();
                    for c in &cols {
                        self.library.index_collection(c.clone());
                    }
                    self.library.playlists = cols;
                }
            }
            Message::LikedSongsLoaded(Ok(entries)) => {
                let tracks: Vec<_> = entries.iter().map(entry_to_track).collect();
                self.library.liked_ids = tracks.iter().map(|t| t.id.clone()).collect();
                for t in &tracks {
                    self.library.index_track(t.clone());
                }
                self.library.liked_tracks = tracks;
            }
            Message::CollectionLoaded { id, kind, result } => {
                self.library.loading_collection = false;
                match result {
                    Ok(page) => {
                        let card = page_to_collection(&kind, &id, &page);
                        self.library.index_collection(card.clone());
                        if card.kind == seaowcore::catalog::model::Kind::Album
                            && !self.library.albums.iter().any(|a| a.id == card.id)
                        {
                            self.library.albums.push(card.clone());
                        }
                        self.library.active_collection = Some(card);
                        self.library.last_error = None;
                    }
                    Err(err) => self.library.last_error = Some(err),
                }
            }
            Message::CollectionPlayFetched {
                id,
                kind,
                shuffled,
                result: Ok(page),
            } => {
                let card = page_to_collection(&kind, &id, &page);
                self.library.index_collection(card.clone());
                if !card.tracks.is_empty() {
                    if shuffled {
                        self.player.shuffle = true;
                    }
                    self.player.replace_queue(card.tracks, 0);
                    if self.player.shuffle {
                        self.smart_rerank_upcoming_queue();
                    }
                    self.prepare_active_track_playback();
                }
            }
            Message::CollectionPlayFetched { result: Err(err), .. } => {
                self.library.last_error = Some(err);
            }
            Message::CollectionContinuationLoaded { id, result } => {
                self.library.loading_collection = false;
                if let Ok(page) = result {
                    let extra: Vec<TrackItem> = page.tracks.iter().map(entry_to_track).collect();
                    for t in &extra {
                        self.library.index_track(t.clone());
                    }
                    let updated_card = self.library.active_collection.as_mut().and_then(|active| {
                        if active.id == id {
                            active.tracks.extend(extra);
                            active.continuation = page.continuation;
                            Some(active.clone())
                        } else {
                            None
                        }
                    });
                    if let Some(card) = updated_card {
                        self.library.index_collection(card);
                    }
                }
            }
            Message::ArtistLoaded { id, result } => {
                self.library.loading_artist = false;
                match result {
                    Ok(page) => {
                        let artist = page_to_artist(&id, &page);
                        self.library.index_artist(artist.clone());
                        self.library.index_shelves(&artist.shelves);
                        if !self.library.artists.iter().any(|a| a.id == artist.id) {
                            self.library.artists.push(artist.clone());
                        }
                        self.library.active_artist = Some(artist);
                        self.library.last_error = None;
                    }
                    Err(err) => self.library.last_error = Some(err),
                }
            }
            Message::SearchLoaded { query, result } => {
                self.library.loading_search = false;
                if query.trim() == self.search_query.trim() {
                    match result {
                        Ok(sr) => {
                            let (top, entries) = map_search_results(&sr);
                            if let Some(ref e) = top {
                                self.index_shelf_entry(e);
                            }
                            for e in &entries {
                                self.index_shelf_entry(e);
                            }
                            self.library.search_top = top;
                            self.library.search_entries = entries;
                            self.library.last_error = None;
                        }
                        Err(err) => self.library.last_error = Some(err),
                    }
                }
            }
            Message::SuggestionsLoaded { query, result } => {
                if query.trim() == self.search_query.trim() {
                    if let Ok(suggestions) = result {
                        self.library.search_suggestions = suggestions;
                    }
                }
            }
            Message::OfflineDownloadFinished { track_id, result } => {
                self.library.downloading_ids.retain(|id| id != &track_id);
                if let Err(err) = result {
                    self.library.last_error = Some(err);
                }
                self.refresh_offline_state();
            }
            Message::CollectionDownloadFinished(res) => {
                if let Err(err) = res {
                    self.library.last_error = Some(err);
                }
                self.refresh_offline_state();
            }
            Message::ToggleLike(id) => {
                let next_liked = !self.library.is_liked(&id);
                self.library.set_liked_local(&id, next_liked);
                if next_liked {
                    if let Some(track) = self.find_playable_track(&id) {
                        self.record_taste_signal(TasteSignalKind::Liked, &track, None);
                    }
                }
            }
            Message::OpenTrackOverflow(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.overlay = Some(OverlayModal::TrackOverflow { track });
                }
            }
            Message::TogglePlaylistSave(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.overlay = Some(OverlayModal::PlaylistPicker {
                        track,
                        loading: true,
                        choices: Vec::new(),
                        new_playlist_title: String::new(),
                        error: None,
                    });
                }
            }
            Message::CloseOverlay => self.overlay = None,
            Message::PlaylistChoicesLoaded { track_id, result } => {
                if let Some(OverlayModal::PlaylistPicker {
                    track,
                    loading,
                    choices,
                    error,
                    ..
                }) = self.overlay.as_mut()
                {
                    if track.id == track_id {
                        *loading = false;
                        match result {
                            Ok(list) => {
                                let saved = list.iter().any(|c| c.contains);
                                self.library.mark_in_playlist(&track_id, saved);
                                *choices = list;
                                *error = None;
                            }
                            Err(e) => *error = Some(e),
                        }
                    }
                }
            }
            Message::ToggleTrackInPlaylist {
                playlist_id,
                track_id,
                currently_contains,
            } => {
                if let Some(OverlayModal::PlaylistPicker { choices, .. }) = self.overlay.as_mut() {
                    for c in choices.iter_mut() {
                        if c.id == playlist_id {
                            c.contains = !currently_contains;
                        }
                    }
                    let any = choices.iter().any(|c| c.contains);
                    self.library.mark_in_playlist(&track_id, any);
                }
            }
            Message::PlaylistPickerNewTitleChanged(val) => {
                if let Some(OverlayModal::PlaylistPicker {
                    new_playlist_title, ..
                }) = self.overlay.as_mut()
                {
                    *new_playlist_title = val.chars().take(120).collect();
                }
            }
            Message::OpenCreatePlaylistModal => {
                self.overlay = Some(OverlayModal::CreatePlaylist {
                    title: String::new(),
                    description: String::new(),
                    privacy: "PRIVATE".to_owned(),
                    submitting: false,
                    error: None,
                });
            }
            Message::OpenRenamePlaylistModal(playlist_id) => {
                if let Some(col) = self.library.find_collection(&playlist_id) {
                    self.overlay = Some(OverlayModal::RenamePlaylist {
                        playlist_id,
                        title: col.title,
                        description: col.description,
                        submitting: false,
                        error: None,
                    });
                }
            }
            Message::OpenDeletePlaylistModal(playlist_id) => {
                if let Some(col) = self.library.find_collection(&playlist_id) {
                    self.overlay = Some(OverlayModal::ConfirmDeletePlaylist {
                        playlist_id,
                        title: col.title,
                        submitting: false,
                    });
                }
            }
            Message::PlaylistModalTitleChanged(val) => match self.overlay.as_mut() {
                Some(OverlayModal::CreatePlaylist { title, .. })
                | Some(OverlayModal::RenamePlaylist { title, .. }) => {
                    *title = val.chars().take(120).collect();
                }
                _ => {}
            },
            Message::PlaylistModalDescriptionChanged(val) => match self.overlay.as_mut() {
                Some(OverlayModal::CreatePlaylist { description, .. })
                | Some(OverlayModal::RenamePlaylist { description, .. }) => {
                    *description = val.chars().take(400).collect();
                }
                _ => {}
            },
            Message::PlaylistModalPrivacyChanged(val) => {
                if let Some(OverlayModal::CreatePlaylist { privacy, .. }) = self.overlay.as_mut() {
                    *privacy = val;
                }
            }
            Message::PlaylistMutationCompleted(res) => match res {
                Ok(_) => self.overlay = None,
                Err(err) => match self.overlay.as_mut() {
                    Some(OverlayModal::CreatePlaylist {
                        submitting, error, ..
                    })
                    | Some(OverlayModal::RenamePlaylist {
                        submitting, error, ..
                    }) => {
                        *submitting = false;
                        *error = Some(err);
                    }
                    Some(OverlayModal::PlaylistPicker { error, .. }) => *error = Some(err),
                    _ => self.library.last_error = Some(err),
                },
            },
            Message::ArtistSubscribeCompleted {
                artist_id,
                subscribed,
                ok,
            } if ok => {
                if let Some(a) = self.library.active_artist.as_mut() {
                    if a.id == artist_id {
                        a.subscribed = Some(subscribed);
                    }
                }
                if let Some(a) = self.library.artist_index.get_mut(&artist_id) {
                    a.subscribed = Some(subscribed);
                }
            }
            _ => {}
        }
    }

    fn index_shelf_entry(&mut self, entry: &CatalogShelfEntry) {
        match entry {
            CatalogShelfEntry::Track(t) => self.library.index_track(t.clone()),
            CatalogShelfEntry::Collection(c) => self.library.index_collection(c.clone()),
            CatalogShelfEntry::Artist(a) => self.library.index_artist(a.clone()),
        }
    }
}
