//! Async [`BackendEvent`] ingestion for [`crate::state::MusicApp`].

use std::collections::{HashMap, HashSet};

use engine::auth::AuthSnapshot;
use mizu::geometry::Rect;
use mizu::scene::{ImageCache, ImageId};

use crate::backend_io::BackendEvent;
use crate::model::{
    entry_to_collection, entry_to_track, map_search_items, page_to_artist, page_to_collection,
    page_to_shelves, taste_to_track, HeroSlide, OverlayState, Route, ShelfItem, Track,
};
use crate::state::MusicApp;
use crate::state_anim::ModalCoverEdit;

const MAX_AUTO_PLAYLIST_TRACKS: usize = 4000;
const MODAL_COVER_PREVIEW_ID: ImageId = ImageId(0x5E40_C0FE_1337_0001);

impl MusicApp {
    /// Schedules a GPU + working-set trim strictly after `frames` clean renders complete so
    /// newly freed Direct2D `PushLayer` and resize staging buffers are reclaimed immediately.
    pub fn schedule_memory_trim(&mut self, frames: u8) {
        self.pending_compact_frames = self.pending_compact_frames.max(frames.max(1));
    }

    /// Records the exact `14x14` stage coordinates of a visible animated 3-bar playing spectrum so
    /// the 2-rect DXGI `Present1` path animates BOTH `PixelWave` and the spectrum at native 120 Hz.
    pub fn record_stage_playing_bars(
        &mut self,
        stage_clip: Rect,
        row_rect: Rect,
        has_rank: bool,
        is_current: bool,
        is_playing: bool,
    ) {
        if !is_current || !is_playing {
            return;
        }
        let bars_rect = if has_rank {
            Rect::new(row_rect.x + 15.0, row_rect.y + (row_rect.height - 14.0) * 0.5, 14.0, 14.0)
        } else {
            let x = row_rect.x + 10.0 + 48.0 + 12.0;
            Rect::new(x, row_rect.center().y - 16.0, 14.0, 14.0)
        };
        let inside_stage = bars_rect.y >= stage_clip.y + 4.0
            && bars_rect.bottom() <= stage_clip.bottom() - 4.0
            && bars_rect.x >= stage_clip.x + 2.0
            && bars_rect.right() <= stage_clip.right() - 2.0;
        if !inside_stage {
            return;
        }
        if self.stage_playing_bars.len() < 4 {
            self.stage_playing_bars.push(bars_rect);
        }
    }

    /// Sorts `self.playlists` to match `self.settings.playlist_order` (new playlists append cleanly).
    pub fn apply_saved_playlist_order(&mut self) {
        if self.settings.playlist_order.is_empty() || self.playlists.len() <= 1 {
            return;
        }
        let rank: HashMap<&str, usize> = self
            .settings
            .playlist_order
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        self.playlists.sort_by_key(|pl| {
            rank.get(pl.id.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }

    /// Moves sidebar playlist `from_idx` into `insert_slot` (`0..=len`) and persists the new order.
    pub fn reorder_playlist(&mut self, from_idx: usize, insert_slot: usize) -> bool {
        let len = self.playlists.len();
        if from_idx >= len || len <= 1 {
            return false;
        }
        let clamped_slot = insert_slot.min(len);
        let dest = if clamped_slot > from_idx {
            clamped_slot.saturating_sub(1)
        } else {
            clamped_slot
        };
        if dest == from_idx {
            return false;
        }
        let moved = self.playlists.remove(from_idx);
        self.playlists.insert(dest, moved);
        self.settings.playlist_order = self.playlists.iter().map(|p| p.id.clone()).collect();
        self.persist_settings();
        self.mark_full_redraw();
        true
    }

    fn remember_tracks_artist_ids(&mut self, tracks: &[Track]) {
        for t in tracks {
            if let Some(ref aid) = t.artist_id {
                if !aid.is_empty() && !t.artist.trim().is_empty() {
                    let key = crate::backend_io::extract_primary_artist_name(&t.artist)
                        .to_ascii_lowercase();
                    if !key.is_empty() {
                        self.artist_id_cache.entry(key).or_insert_with(|| aid.clone());
                    }
                }
            }
        }
    }

    fn remember_shelves_artist_ids(&mut self, shelves: &[crate::model::UiShelf]) {
        for shelf in shelves {
            for item in &shelf.items {
                match item {
                    ShelfItem::Track(t) => {
                        if let Some(ref aid) = t.artist_id {
                            let key = crate::backend_io::extract_primary_artist_name(&t.artist)
                                .to_ascii_lowercase();
                            if !key.is_empty() {
                                self.artist_id_cache.entry(key).or_insert_with(|| aid.clone());
                            }
                        }
                    }
                    ShelfItem::Artist(a) => {
                        let key = a.name.trim().to_ascii_lowercase();
                        if !key.is_empty() && !a.id.is_empty() {
                            self.artist_id_cache.insert(key, a.id.clone());
                        }
                    }
                    ShelfItem::Collection(_) => {}
                }
            }
        }
    }

    pub(crate) fn handle_backend_event(&mut self, ev: BackendEvent, images: &mut ImageCache) {
        let s = self.strings();
        match ev {
            BackendEvent::AuthUpdated(snap) => {
                let was_signed_in = self.auth.signed_in;
                self.auth = snap;
                self.sign_in_busy = false;
                if was_signed_in && !self.auth.signed_in {
                    // Expired / invalidated session: clear stale catalog so Sign-In appears cleanly.
                    self.loading_home = false;
                    self.home_shelves.clear();
                    self.mood_shelves.clear();
                    self.explore_shelves.clear();
                    self.playlists.clear();
                    self.liked_tracks.clear();
                    self.liked_ids.clear();
                    self.active_collection = None;
                    self.active_artist = None;
                    self.audio.shutdown();
                    self.sync_os_playback();
                }
            }
            BackendEvent::SignInFinished(res) => {
                self.sign_in_busy = false;
                match res {
                    Ok(snap) => {
                        self.auth = snap;
                        self.loading_home = true;
                    }
                    Err(e) if e == "SIGN_IN_CANCELLED" => {}
                    Err(e) if e == "NO_BROWSER_FOUND" => {
                        self.set_user_error("google sign-in", &e, s.err_no_browser);
                    }
                    Err(e) if e == "SIGN_IN_TIMEOUT" => {
                        self.set_user_error("google sign-in", &e, s.err_sign_in_timeout);
                    }
                    Err(e) => self.set_user_error("google sign-in", &e, s.err_sign_in_failed),
                }
            }
            BackendEvent::SignedOut => {
                self.auth = AuthSnapshot::default();
                self.loading_home = false;
                self.loading_collection = false;
                self.loading_artist = false;
                self.home_shelves.clear();
                self.mood_shelves.clear();
                self.explore_shelves.clear();
                self.playlists.clear();
                self.liked_tracks.clear();
                self.liked_ids.clear();
                self.active_collection = None;
                self.active_artist = None;
                self.artist_id_cache.clear();
                self.prewarmed_playlists = false;
                self.overlay = OverlayState::None;
                self.audio.shutdown();
                self.sync_os_playback();
                self.pending_heap_compact = true;
            }
            BackendEvent::HomeLoaded(res) => {
                self.loading_home = false;
                match res {
                    Ok(page) => {
                        self.home_shelves = page_to_shelves(&page);
                        let shelves = self.home_shelves.clone();
                        self.remember_shelves_artist_ids(&shelves);
                        self.pending_heap_compact = true;
                    }
                    Err(e) => self.set_user_error("home", &e, s.err_catalog_unavailable),
                }
            }
            BackendEvent::MoodLoaded { mood, result } => match result {
                Ok(page) => {
                    self.mood_shelves.insert(mood.index(), page_to_shelves(&page));
                }
                Err(e) => self.set_user_error("mood", &e, s.err_catalog_unavailable),
            },
            BackendEvent::ExploreLoaded { tab, result } => match result {
                Ok(page) => {
                    self.explore_shelves.insert(tab.index(), page_to_shelves(&page));
                }
                Err(e) => self.set_user_error("explore", &e, s.err_catalog_unavailable),
            },
            BackendEvent::LibraryLoaded(res) => match res {
                Ok(entries) => {
                    self.playlists = entries
                        .iter()
                        .filter(|e| !e.id.eq_ignore_ascii_case("LM") && !e.id.eq_ignore_ascii_case("VLLM"))
                        .map(entry_to_collection)
                        .collect();
                    self.apply_saved_playlist_order();
                    if !self.prewarmed_playlists && !self.playlists.is_empty() {
                        self.prewarmed_playlists = true;
                        let ids: Vec<String> =
                            self.playlists.iter().map(|p| p.id.clone()).collect();
                        self.io.prewarm_playlists(ids);
                    }
                }
                Err(e) => log::warn!("library load failed: {e}"),
            },
            BackendEvent::LikedLoaded(res) => match res {
                Ok(entries) => {
                    self.liked_tracks = entries.iter().map(entry_to_track).collect();
                    let tracks = self.liked_tracks.clone();
                    self.remember_tracks_artist_ids(&tracks);
                    self.liked_ids = self.liked_tracks.iter().map(|t| t.id.clone()).collect();
                }
                Err(e) => log::warn!("liked songs load failed: {e}"),
            },
            BackendEvent::OfflineUpdated(snap) => {
                self.offline_tracks = snap.tracks.iter().map(|r| entry_to_track(&r.entry)).collect();
                self.offline_ids = self.offline_tracks.iter().map(|t| t.id.clone()).collect();
            }
            BackendEvent::ForYouUpdated(cands) => {
                self.for_you_tracks = cands.iter().map(taste_to_track).collect();
            }
            BackendEvent::CollectionLoaded {
                id,
                kind,
                result,
                auto_play,
                shuffled,
            } => {
                match result {
                    Ok(page) => {
                        let col = page_to_collection(&kind, &id, &page);
                        let tracks = col.tracks.clone();
                        self.remember_tracks_artist_ids(&tracks);
                        let next_cont = col.continuation.clone();
                        let col_id = col.id.clone();
                        let is_active_route =
                            matches!(&self.route, Route::Collection { id: cur, .. } if cur == &col_id);
                        if is_active_route {
                            self.active_collection = Some(col);
                        }
                        if is_active_route {
                            if let Some(tok) = next_cont {
                                self.loading_collection = true;
                                self.io.continue_collection(col_id, tok);
                            } else {
                                self.loading_collection = false;
                            }
                        } else {
                            self.loading_collection = false;
                        }
                        if auto_play && !tracks.is_empty() {
                            self.play_tracks(tracks, 0, shuffled);
                        }
                    }
                    Err(e) => {
                        self.loading_collection = false;
                        self.set_user_error("collection", &e, s.err_catalog_unavailable);
                    }
                }
            }
            BackendEvent::CollectionContinued { id, result } => match result {
                Ok(page) => {
                    let mut next_tok = None;
                    if let Some(ref mut col) = self.active_collection {
                        if col.id == id {
                            let added = page.tracks.len();
                            col.tracks.extend(page.tracks.iter().map(entry_to_track));
                            col.continuation = page.continuation;
                            if added > 0 && col.tracks.len() < MAX_AUTO_PLAYLIST_TRACKS {
                                next_tok = col.continuation.clone();
                            } else {
                                col.continuation = None;
                            }
                        }
                    }
                    if let Some(tok) = next_tok {
                        self.loading_collection = true;
                        self.io.continue_collection(id, tok);
                    } else {
                        self.loading_collection = false;
                    }
                }
                Err(_) => {
                    self.loading_collection = false;
                }
            },
            BackendEvent::ArtistLoaded { id, result } => {
                self.loading_artist = false;
                match result {
                    Ok(page) => {
                        let artist = page_to_artist(&id, &page);
                        if !artist.name.trim().is_empty() {
                            self.artist_id_cache
                                .insert(artist.name.trim().to_ascii_lowercase(), id.clone());
                        }
                        self.remember_tracks_artist_ids(&artist.top_tracks);
                        if matches!(&self.route, Route::Artist { id: cur } if cur == &id) {
                            self.active_artist = Some(artist);
                        }
                    }
                    Err(e) => self.set_user_error("artist", &e, s.err_catalog_unavailable),
                }
            }
            BackendEvent::ArtistResolved {
                query,
                artist_id,
                result,
            } => {
                let pending_route_id = format!("resolve:{query}");
                let still_waiting =
                    matches!(&self.route, Route::Artist { id: cur } if cur == &pending_route_id);
                self.loading_artist = false;
                match (artist_id, result) {
                    (Some(aid), Ok(page)) => {
                        let artist = page_to_artist(&aid, &page);
                        let key = query.trim().to_ascii_lowercase();
                        if !key.is_empty() {
                            self.artist_id_cache.insert(key, aid.clone());
                        }
                        if !artist.name.trim().is_empty() {
                            self.artist_id_cache
                                .insert(artist.name.trim().to_ascii_lowercase(), aid.clone());
                        }
                        self.remember_tracks_artist_ids(&artist.top_tracks);
                        if still_waiting {
                            self.route = Route::Artist { id: aid };
                            self.active_artist = Some(artist);
                        }
                    }
                    _ => {
                        if still_waiting {
                            self.navigate(Route::Search(query), false);
                        }
                    }
                }
            }
            BackendEvent::SearchLoaded { query, result } => {
                if matches!(&self.route, Route::Search(cur) if cur == &query) {
                    self.loading_search = false;
                    match result {
                        Ok(res) => {
                            let (tracks, others) = map_search_items(&res);
                            self.search_tracks = tracks;
                            self.search_others = others;
                        }
                        Err(e) => self.set_user_error("search", &e, s.err_catalog_unavailable),
                    }
                }
            }
            BackendEvent::AudioResolved {
                epoch,
                track_id,
                is_retry,
                is_crossfade,
                result,
            } => {
                if epoch != self.audio.playback_epoch {
                    return;
                }
                match result {
                    Ok(source) => {
                        if let Err(err) = self.audio.apply_resolved_source(epoch, &source, is_crossfade) {
                            self.set_user_error("audio deck", &err, s.err_playback_unavailable);
                            self.audio.playing = false;
                        } else {
                            if let Some(trk) = self.audio.current_track().cloned() {
                                self.io.record_taste_play(&trk);
                                if self.settings.lastfm_scrobbling && self.lastfm.connected {
                                    self.io.lastfm_now_playing(&trk);
                                }
                            }
                            if let Some(url) = self.audio.pending_ping_url.take() {
                                if !self.audio.ping_sent {
                                    self.audio.ping_sent = true;
                                    self.io.register_playback_ping(url);
                                }
                            }
                            self.sync_os_playback();
                            self.pending_heap_compact = true;
                        }
                    }
                    Err(err) => {
                        if !is_retry {
                            if let Some((retry_ep, trk)) = self.audio.prepare_mid_track_retry() {
                                self.io.resolve_playback(retry_ep, trk, true, false);
                                return;
                            }
                        }
                        self.audio.resolving = false;
                        self.audio.playing = false;
                        self.set_user_error(
                            &format!("resolve audio {track_id}"),
                            &err,
                            s.err_playback_unavailable,
                        );
                        self.sync_os_playback();
                    }
                }
            }
            BackendEvent::LyricsLoaded { track_id, result } => {
                if self.audio.current_track().is_some_and(|t| t.id == track_id) {
                    if let Ok(lyrics) = result {
                        self.audio.active_lyrics = lyrics;
                        self.last_active_lyric_idx = None;
                        self.dock_synced_lyric_idx = None;
                    }
                }
            }
            BackendEvent::PlaylistsForTrackLoaded { track_id, result } => {
                if let OverlayState::PlaylistPicker {
                    ref track,
                    ref mut choices,
                    ref mut loading,
                    ..
                } = self.overlay
                {
                    if track.id == track_id {
                        *loading = false;
                        match result {
                            Ok(list) => *choices = list,
                            Err(e) => self.set_user_error("playlists_for", &e, s.err_action_failed),
                        }
                    }
                }
            }
            BackendEvent::PlaylistCoverPicked(res) => match res {
                Ok(Some(picked)) => {
                    images.insert(MODAL_COVER_PREVIEW_ID, picked.preview);
                    self.modal_cover_edit = ModalCoverEdit::Replace {
                        data_uri: picked.data_uri,
                        preview_id: MODAL_COVER_PREVIEW_ID,
                    };
                }
                Ok(None) => {}
                Err(e) => self.set_user_error("pick cover", &e, s.err_invalid_image),
            },
            BackendEvent::PlaylistMutationFinished { result, deleted_id } => match result {
                Ok(()) => {
                    let toast = if deleted_id.is_some() {
                        s.toast_playlist_deleted
                    } else {
                        s.toast_playlist_saved
                    };
                    self.overlay = OverlayState::None;
                    self.modal_cover_edit = ModalCoverEdit::Unchanged;
                    self.schedule_memory_trim(2);
                    self.show_toast(toast);
                    if let Some(ref did) = deleted_id {
                        if matches!(&self.route, Route::Collection { id, .. } if id == did) {
                            self.navigate(Route::Library, false);
                        }
                    } else if let Route::Collection { ref id, ref kind } = self.route {
                        self.io.load_collection(kind.clone(), id.clone(), false, false);
                    }
                    self.io.reload_library();
                }
                Err(e) => {
                    self.overlay = OverlayState::None;
                    self.modal_cover_edit = ModalCoverEdit::Unchanged;
                    self.set_user_error("playlist mutation", &e, s.err_action_failed);
                }
            },
            BackendEvent::TrackDownloadFinished { track_id, result } => {
                self.downloading_ids.remove(&track_id);
                match result {
                    Ok(snap) => {
                        self.offline_tracks =
                            snap.tracks.iter().map(|r| entry_to_track(&r.entry)).collect();
                        self.offline_ids = self.offline_tracks.iter().map(|t| t.id.clone()).collect();
                        self.show_toast(s.toast_download_done);
                    }
                    Err(e) => self.set_user_error("download track", &e, s.err_action_failed),
                }
            }
            BackendEvent::CollectionDownloadFinished { result } => match result {
                Ok(snap) => {
                    self.offline_tracks =
                        snap.tracks.iter().map(|r| entry_to_track(&r.entry)).collect();
                    self.offline_ids = self.offline_tracks.iter().map(|t| t.id.clone()).collect();
                    self.show_toast(s.toast_download_done);
                }
                Err(e) => self.set_user_error("download collection", &e, s.err_action_failed),
            },
            BackendEvent::LastFmUpdated(status) => {
                self.lastfm = status;
                if let Some(ref user) = self.lastfm.username {
                    self.settings.lastfm_username = user.clone();
                }
            }
            BackendEvent::LastFmLoginResult(res) => {
                self.lastfm_busy = false;
                match res {
                    Ok(user) => {
                        self.lastfm_error = None;
                        self.lastfm_pass_input.clear();
                        self.settings.lastfm_scrobbling = true;
                        self.settings.lastfm_username = user;
                        self.persist_settings();
                    }
                    Err(_) => {
                        self.lastfm_error = Some(s.lastfm_error.to_owned());
                    }
                }
            }
            BackendEvent::UpdaterStatus(status) => {
                let auto_switch = self.pending_channel_switch_install && status.stage == "ready";
                if status.stage != "checking" && status.stage != "downloading" && status.stage != "verifying" {
                    self.pending_channel_switch_install = false;
                }
                self.updater = status;
                if auto_switch {
                    self.updater.stage = "installing".to_owned();
                    self.persist_settings();
                    self.io.install_update_and_restart();
                }
            }
            BackendEvent::UpdateInstallResult(res) => match res {
                Ok(()) => self.exit_requested = true,
                Err(e) => self.set_user_error("update install", &e, s.about_update_error),
            },
        }
    }

    pub fn rotation_tracks(&self) -> Vec<Track> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for shelf in self.active_home_shelves() {
            for item in &shelf.items {
                if let ShelfItem::Track(t) = item {
                    if seen.insert(t.id.clone()) {
                        out.push(t.clone());
                        if out.len() >= 12 {
                            return out;
                        }
                    }
                }
            }
        }
        for t in self.liked_tracks.iter().chain(self.for_you_tracks.iter()) {
            if seen.insert(t.id.clone()) {
                out.push(t.clone());
                if out.len() >= 12 {
                    break;
                }
            }
        }
        out
    }

    pub fn hero_slides(&self, rotation: &[Track]) -> Vec<HeroSlide> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for shelf in self.active_home_shelves() {
            for item in &shelf.items {
                if let ShelfItem::Collection(col) = item {
                    if col.cover_url.is_some() && seen.insert(col.id.clone()) {
                        out.push(HeroSlide {
                            title: col.title.clone(),
                            subtitle: if !col.subtitle.is_empty() {
                                col.subtitle.clone()
                            } else {
                                col.author.clone()
                            },
                            cover_url: col.cover_url.clone(),
                            hue: col.hue,
                            collection_id: Some(col.id.clone()),
                            collection_kind: col.kind_slug().to_owned(),
                            track_id: None,
                        });
                        if out.len() >= 5 {
                            return out;
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            for pl in &self.playlists {
                if seen.insert(pl.id.clone()) {
                    out.push(HeroSlide {
                        title: pl.title.clone(),
                        subtitle: pl.subtitle.clone(),
                        cover_url: pl.cover_url.clone(),
                        hue: pl.hue,
                        collection_id: Some(pl.id.clone()),
                        collection_kind: pl.kind_slug().to_owned(),
                        track_id: None,
                    });
                    if out.len() >= 5 {
                        return out;
                    }
                }
            }
        }
        if out.is_empty() {
            for trk in rotation.iter().take(4) {
                out.push(HeroSlide {
                    title: trk.title.clone(),
                    subtitle: trk.artist.clone(),
                    cover_url: trk.cover_url.clone(),
                    hue: trk.hue,
                    collection_id: None,
                    collection_kind: String::new(),
                    track_id: Some(trk.id.clone()),
                });
            }
        }
        out
    }

    pub fn for_you_section_tracks(&self, rotation: &[Track]) -> Vec<Track> {
        if !self.for_you_tracks.is_empty() {
            return self.for_you_tracks.iter().take(8).cloned().collect();
        }
        if rotation.len() > 4 {
            return rotation.iter().skip(4).take(8).cloned().collect();
        }
        self.liked_tracks.iter().take(8).cloned().collect()
    }
}
