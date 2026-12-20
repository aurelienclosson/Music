//! Production desktop catalog, playlists, albums, artists, podcasts, liked songs, `.seao` v2
//! offline snapshot, and modal overlay state (100% live YouTube Music + `TasteEngine` — ZERO mock data).

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use seaowcore::catalog::model::{Kind, PlaylistChoice};
use seaowcore::offline::seao;
use seaowcore::ytm::LikeStatus;

use super::navigation::{ExploreSection, HomeMood};
use super::player::TrackItem;
use crate::theme::CoverPaletteSamples;

/// Album, Playlist, or Podcast collection card populated strictly from live YouTube Music or `.seao`.
#[derive(Debug, Clone)]
pub struct CollectionCard {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub artist_id: Option<String>,
    pub description: String,
    pub hue: u16,
    pub cover_url: Option<String>,
    pub cover_override: Option<CoverPaletteSamples>,
    pub tracks: Vec<TrackItem>,
    pub continuation: Option<String>,
    pub in_library: Option<bool>,
    pub audio_playlist_id: Option<String>,
}

impl CollectionCard {
    pub fn cover_samples(&self) -> CoverPaletteSamples {
        self.cover_override
            .unwrap_or_else(|| CoverPaletteSamples::from_hue(self.hue))
    }

    pub fn page_kind_str(&self) -> &'static str {
        match self.kind {
            Kind::Album => "album",
            Kind::Podcast => "podcast",
            _ => "playlist",
        }
    }

    pub fn is_editable_user_playlist(&self) -> bool {
        self.kind == Kind::Playlist && self.id.starts_with("PL") && self.id != "LM"
    }
}

/// Live artist profile populated from `SeaowRuntime::page("artist", id, lang)`.
#[derive(Debug, Clone)]
pub struct ArtistProfile {
    pub id: String,
    pub name: String,
    pub subscribers_label: String,
    pub bio: String,
    pub hue: u16,
    pub cover_url: Option<String>,
    pub subscribed: Option<bool>,
    pub top_tracks: Vec<TrackItem>,
    pub shelves: Vec<CatalogShelf>,
    pub songs_playlist_id: Option<String>,
}

/// Unified shelf item rendered inside Home, Explore, Podcasts, Artist, and Search views.
#[derive(Debug, Clone)]
pub enum CatalogShelfEntry {
    Track(TrackItem),
    Collection(CollectionCard),
    Artist(ArtistProfile),
}

/// Editorial or personalized catalog shelf returned by InnerTube or `TasteEngine`.
#[derive(Debug, Clone)]
pub struct CatalogShelf {
    pub title: String,
    pub entries: Vec<CatalogShelfEntry>,
}

/// Interactive modal / contextual overlay state (Track Overflow, Playlist Picker, Playlist CRUD).
#[derive(Debug, Clone)]
pub enum OverlayModal {
    TrackOverflow {
        track: TrackItem,
    },
    PlaylistPicker {
        track: TrackItem,
        loading: bool,
        choices: Vec<PlaylistChoice>,
        new_playlist_title: String,
        error: Option<String>,
    },
    CreatePlaylist {
        title: String,
        description: String,
        privacy: String,
        submitting: bool,
        error: Option<String>,
    },
    RenamePlaylist {
        playlist_id: String,
        title: String,
        description: String,
        submitting: bool,
        error: Option<String>,
    },
    ConfirmDeletePlaylist {
        playlist_id: String,
        title: String,
        submitting: bool,
    },
}

/// Signed-out onboarding & zero-WebView2 sign-in / Connect pairing UI state.
#[derive(Debug, Clone, Default)]
pub struct OnboardingState {
    pub google_auth_in_progress: bool,
    pub google_auth_cancel: Option<Arc<AtomicBool>>,
    pub show_manual_import: bool,
    pub google_status: Option<String>,
    pub cookie_input: String,
    pub cookie_visible: bool,
    pub authuser_input: String,
    pub auth_busy: bool,
    pub auth_error: Option<String>,
    pub pair_code_input: String,
    pub pair_busy: bool,
    pub pair_error: Option<String>,
    pub active_pair_code: Option<String>,
    pub active_pair_qr_uri: Option<String>,
    pub show_switch_account_form: bool,
}

/// Complete live in-memory library & catalog cache (starts empty until hydrated by `SeaowRuntime`).
#[derive(Debug, Clone)]
pub struct LibraryState {
    pub home_mood: HomeMood,
    pub hero_slide: usize,
    pub for_you_now: Vec<TrackItem>,
    pub home_shelves: Vec<CatalogShelf>,
    pub explore_section: ExploreSection,
    pub explore_shelves: Vec<CatalogShelf>,
    pub explore_new_shelves: Vec<CatalogShelf>,
    pub explore_charts_shelves: Vec<CatalogShelf>,
    pub podcasts_shelves: Vec<CatalogShelf>,
    pub playlists: Vec<CollectionCard>,
    pub albums: Vec<CollectionCard>,
    pub podcasts: Vec<CollectionCard>,
    pub artists: Vec<ArtistProfile>,
    pub liked_tracks: Vec<TrackItem>,
    pub liked_ids: Vec<String>,
    pub offline_tracks: Vec<TrackItem>,
    pub offline_collections: Vec<CollectionCard>,
    pub downloaded_ids: Vec<String>,
    pub downloading_ids: Vec<String>,
    pub playlist_saved_ids: Vec<String>,
    pub active_collection: Option<CollectionCard>,
    pub active_artist: Option<ArtistProfile>,
    pub search_top: Option<CatalogShelfEntry>,
    pub search_entries: Vec<CatalogShelfEntry>,
    pub search_suggestions: Vec<String>,
    pub track_index: HashMap<String, TrackItem>,
    pub collection_index: HashMap<String, CollectionCard>,
    pub artist_index: HashMap<String, ArtistProfile>,
    pub loading_home: bool,
    pub loading_explore: bool,
    pub loading_library: bool,
    pub loading_podcasts: bool,
    pub loading_collection: bool,
    pub loading_artist: bool,
    pub loading_search: bool,
    pub last_error: Option<String>,
    /// Validated `.seao` v2 AEAD chunk size (`64 KiB`, `seaowcore::offline::seao`).
    pub offline_chunk_bytes: u32,
}

impl Default for LibraryState {
    fn default() -> Self {
        let offline_chunk_bytes = if seao::SEAO_MAGIC.starts_with(b"SEAO") {
            seao::SEAO_CHUNK_SIZE
        } else {
            65_536
        };
        Self {
            home_mood: HomeMood::ForYou,
            hero_slide: 0,
            for_you_now: Vec::new(),
            home_shelves: Vec::new(),
            explore_section: ExploreSection::Explore,
            explore_shelves: Vec::new(),
            explore_new_shelves: Vec::new(),
            explore_charts_shelves: Vec::new(),
            podcasts_shelves: Vec::new(),
            playlists: Vec::new(),
            albums: Vec::new(),
            podcasts: Vec::new(),
            artists: Vec::new(),
            liked_tracks: Vec::new(),
            liked_ids: Vec::new(),
            offline_tracks: Vec::new(),
            offline_collections: Vec::new(),
            downloaded_ids: Vec::new(),
            downloading_ids: Vec::new(),
            playlist_saved_ids: Vec::new(),
            active_collection: None,
            active_artist: None,
            search_top: None,
            search_entries: Vec::new(),
            search_suggestions: Vec::new(),
            track_index: HashMap::new(),
            collection_index: HashMap::new(),
            artist_index: HashMap::new(),
            loading_home: false,
            loading_explore: false,
            loading_library: false,
            loading_podcasts: false,
            loading_collection: false,
            loading_artist: false,
            loading_search: false,
            last_error: None,
            offline_chunk_bytes,
        }
    }
}

impl LibraryState {
    pub fn reset_all(&mut self) {
        let chunk = self.offline_chunk_bytes;
        *self = Self {
            offline_chunk_bytes: chunk,
            ..Self::default()
        };
    }

    pub fn index_track(&mut self, mut track: TrackItem) {
        if self.is_liked(&track.id) {
            track.like_status = LikeStatus::Like;
        }
        if let Some(existing) = self.track_index.get(&track.id) {
            if track.lyrics.lines.is_empty() && !existing.lyrics.lines.is_empty() {
                track.lyrics = existing.lyrics.clone();
                track.lyrics_loaded = existing.lyrics_loaded;
            }
            if track.cover_url.is_none() {
                track.cover_url = existing.cover_url.clone();
            }
            if track.cover_override.is_none() {
                track.cover_override = existing.cover_override;
            }
        }
        self.track_index.insert(track.id.clone(), track);
    }

    pub fn index_collection(&mut self, card: CollectionCard) {
        for t in &card.tracks {
            self.index_track(t.clone());
        }
        self.collection_index.insert(card.id.clone(), card);
    }

    pub fn index_artist(&mut self, artist: ArtistProfile) {
        for t in &artist.top_tracks {
            self.index_track(t.clone());
        }
        self.artist_index.insert(artist.id.clone(), artist);
    }

    pub fn index_shelves(&mut self, shelves: &[CatalogShelf]) {
        for shelf in shelves {
            for entry in &shelf.entries {
                match entry {
                    CatalogShelfEntry::Track(t) => self.index_track(t.clone()),
                    CatalogShelfEntry::Collection(c) => self.index_collection(c.clone()),
                    CatalogShelfEntry::Artist(a) => self.index_artist(a.clone()),
                }
            }
        }
    }

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_ids.iter().any(|id| id == track_id)
    }

    pub fn set_liked_local(&mut self, track_id: &str, liked: bool) {
        if liked {
            if !self.liked_ids.iter().any(|id| id == track_id) {
                self.liked_ids.insert(0, track_id.to_owned());
            }
            if let Some(trk) = self.track_index.get_mut(track_id) {
                trk.like_status = LikeStatus::Like;
                let cloned = trk.clone();
                if !self.liked_tracks.iter().any(|t| t.id == track_id) {
                    self.liked_tracks.insert(0, cloned);
                }
            }
        } else {
            self.liked_ids.retain(|id| id != track_id);
            self.liked_tracks.retain(|t| t.id != track_id);
            if let Some(trk) = self.track_index.get_mut(track_id) {
                trk.like_status = LikeStatus::RemoveLike;
            }
        }
    }

    pub fn is_in_playlist(&self, track_id: &str) -> bool {
        self.playlist_saved_ids.iter().any(|id| id == track_id)
    }

    pub fn mark_in_playlist(&mut self, track_id: &str, saved: bool) {
        if saved {
            if !self.playlist_saved_ids.iter().any(|id| id == track_id) {
                self.playlist_saved_ids.push(track_id.to_owned());
            }
        } else {
            self.playlist_saved_ids.retain(|id| id != track_id);
        }
    }

    pub fn is_downloaded(&self, track_id: &str) -> bool {
        self.downloaded_ids.iter().any(|id| id == track_id)
    }

    pub fn is_downloading(&self, track_id: &str) -> bool {
        self.downloading_ids.iter().any(|id| id == track_id)
    }

    pub fn purge_offline(&mut self) {
        self.downloaded_ids.clear();
        self.downloading_ids.clear();
        self.offline_tracks.clear();
        self.offline_collections.clear();
    }

    pub fn liked_tracks(&self) -> Vec<TrackItem> {
        if !self.liked_tracks.is_empty() {
            return self.liked_tracks.clone();
        }
        self.liked_ids
            .iter()
            .filter_map(|id| self.track_index.get(id).cloned())
            .collect()
    }

    pub fn offline_tracks(&self) -> Vec<TrackItem> {
        self.offline_tracks.clone()
    }

    pub fn all_known_songs(&self) -> Vec<TrackItem> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for t in self
            .liked_tracks
            .iter()
            .chain(self.offline_tracks.iter())
            .chain(self.for_you_now.iter())
            .chain(self.track_index.values())
        {
            if seen.insert(t.id.clone()) {
                out.push(t.clone());
            }
        }
        out
    }

    pub fn find_track(&self, track_id: &str) -> Option<TrackItem> {
        self.track_index.get(track_id).cloned()
    }

    pub fn find_collection(&self, id: &str) -> Option<CollectionCard> {
        if let Some(active) = &self.active_collection {
            if active.id == id {
                return Some(active.clone());
            }
        }
        self.collection_index
            .get(id)
            .cloned()
            .or_else(|| self.playlists.iter().find(|c| c.id == id).cloned())
            .or_else(|| self.albums.iter().find(|c| c.id == id).cloned())
            .or_else(|| self.podcasts.iter().find(|c| c.id == id).cloned())
            .or_else(|| self.offline_collections.iter().find(|c| c.id == id).cloned())
    }

    pub fn infer_collection_kind(&self, id: &str) -> &'static str {
        if let Some(c) = self.find_collection(id) {
            return c.page_kind_str();
        }
        let clean = id.trim();
        if clean.starts_with("MPREb_") || clean.starts_with("OLAK") {
            "album"
        } else if clean.starts_with("MPSP") {
            "podcast"
        } else {
            "playlist"
        }
    }

    pub fn find_artist(&self, id: &str) -> Option<ArtistProfile> {
        if let Some(active) = &self.active_artist {
            if active.id == id {
                return Some(active.clone());
            }
        }
        self.artist_index
            .get(id)
            .cloned()
            .or_else(|| self.artists.iter().find(|a| a.id == id).cloned())
    }

    /// Collects all unique cover URLs currently visible in loaded shelves, collections, and tracks.
    pub fn collect_cover_urls(&self, limit: usize) -> Vec<String> {
        let mut urls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut push = |u: &Option<String>| {
            if urls.len() < limit {
                if let Some(s) = u {
                    if !s.is_empty() && seen.insert(s.clone()) {
                        urls.push(s.clone());
                    }
                }
            }
        };
        if let Some(c) = &self.active_collection {
            push(&c.cover_url);
            for t in &c.tracks {
                push(&t.cover_url);
            }
        }
        if let Some(a) = &self.active_artist {
            push(&a.cover_url);
            for t in &a.top_tracks {
                push(&t.cover_url);
            }
        }
        for t in &self.for_you_now {
            push(&t.cover_url);
        }
        for shelf in self
            .home_shelves
            .iter()
            .chain(self.explore_shelves.iter())
            .chain(self.explore_new_shelves.iter())
            .chain(self.explore_charts_shelves.iter())
            .chain(self.podcasts_shelves.iter())
        {
            for entry in &shelf.entries {
                match entry {
                    CatalogShelfEntry::Track(t) => push(&t.cover_url),
                    CatalogShelfEntry::Collection(c) => push(&c.cover_url),
                    CatalogShelfEntry::Artist(a) => push(&a.cover_url),
                }
            }
        }
        for c in self
            .playlists
            .iter()
            .chain(self.albums.iter())
            .chain(self.podcasts.iter())
        {
            push(&c.cover_url);
        }
        for t in self.liked_tracks.iter().chain(self.offline_tracks.iter()) {
            push(&t.cover_url);
        }
        for entry in self.search_top.iter().chain(self.search_entries.iter()) {
            match entry {
                CatalogShelfEntry::Track(t) => push(&t.cover_url),
                CatalogShelfEntry::Collection(c) => push(&c.cover_url),
                CatalogShelfEntry::Artist(a) => push(&a.cover_url),
            }
        }
        urls
    }
}
