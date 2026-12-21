//! UniFFI catalog models and InnerTube JSON parser exports delegating directly to
//! [`crate::catalog::model`] and [`crate::catalog::parse`].
//!
//! Preserves all `seaowcore` catalog invariants:
//! - Suggestions shelves are excluded from playlist/album/artist track lists and continuations.
//! - Play-count subtitles on artist/album pages never overwrite the owner credit.
//! - Navigation endpoints (never translated labels) determine [`FfiItemKind`].

use serde::Serialize;
use serde_json::Value;

use crate::catalog::{
    model::{ArtistRef, Entry, Header, Kind, LyricLine, Lyrics, Page, SearchResults, Shelf},
    parse,
};

use super::FfiError;

/// FFI-safe projection of [`crate::catalog::model::Kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiItemKind {
    Track,
    Episode,
    Album,
    Playlist,
    Artist,
    Profile,
    Podcast,
    Other,
}

impl From<Kind> for FfiItemKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Track => Self::Track,
            Kind::Episode => Self::Episode,
            Kind::Album => Self::Album,
            Kind::Playlist => Self::Playlist,
            Kind::Artist => Self::Artist,
            Kind::Profile => Self::Profile,
            Kind::Podcast => Self::Podcast,
            Kind::Other => Self::Other,
        }
    }
}

/// FFI-safe artist link credit matching [`crate::catalog::model::ArtistRef`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiArtistCredit {
    pub id: String,
    pub name: String,
}

impl From<ArtistRef> for FfiArtistCredit {
    fn from(a: ArtistRef) -> Self {
        Self {
            id: a.id,
            name: a.name,
        }
    }
}

/// FFI-safe catalog item / track record matching [`crate::catalog::model::Entry`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTrack {
    pub kind: FfiItemKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub artists: Vec<FfiArtistCredit>,
    pub album: String,
    pub album_id: Option<String>,
    pub cover: Option<String>,
    pub duration_seconds: u32,
    pub explicit: bool,
    pub has_video_clip: bool,
    pub set_video_id: Option<String>,
}

impl From<Entry> for FfiTrack {
    fn from(entry: Entry) -> Self {
        Self {
            kind: entry.kind.into(),
            id: entry.id,
            title: entry.title,
            subtitle: entry.subtitle,
            artist: entry.artist,
            artist_id: entry.artist_id,
            artists: entry.artists.into_iter().map(Into::into).collect(),
            album: entry.album,
            album_id: entry.album_id,
            cover: entry.cover,
            duration_seconds: entry.duration,
            explicit: entry.explicit,
            has_video_clip: entry.has_video_clip,
            set_video_id: entry.set_video_id,
        }
    }
}

/// FFI-safe collection header matching [`crate::catalog::model::Header`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCollectionHeader {
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub cover: Option<String>,
    pub artist: String,
    pub artist_id: Option<String>,
    pub stats: String,
    pub order: Option<String>,
    pub audio_playlist_id: Option<String>,
    pub in_library: Option<bool>,
    pub subscribed: Option<bool>,
}

impl From<Header> for FfiCollectionHeader {
    fn from(h: Header) -> Self {
        Self {
            title: h.title,
            subtitle: h.subtitle,
            description: h.description,
            cover: h.cover,
            artist: h.artist,
            artist_id: h.artist_id,
            stats: h.stats,
            order: h.order,
            audio_playlist_id: h.audio_playlist_id,
            in_library: h.in_library,
            subscribed: h.subscribed,
        }
    }
}

/// FFI-safe shelf of catalog items matching [`crate::catalog::model::Shelf`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiHomeShelf {
    pub title: String,
    pub items: Vec<FfiTrack>,
}

impl From<Shelf> for FfiHomeShelf {
    fn from(shelf: Shelf) -> Self {
        Self {
            title: shelf.title,
            items: shelf.entries.into_iter().map(Into::into).collect(),
        }
    }
}

/// FFI-safe collection page (album, playlist, artist, or explore) matching [`crate::catalog::model::Page`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCollection {
    pub header: Option<FfiCollectionHeader>,
    pub tracks: Vec<FfiTrack>,
    pub shelves: Vec<FfiHomeShelf>,
    pub continuation: Option<String>,
    pub songs_playlist_id: Option<String>,
}

impl From<Page> for FfiCollection {
    fn from(page: Page) -> Self {
        Self {
            header: page.header.map(Into::into),
            tracks: page.tracks.into_iter().map(Into::into).collect(),
            shelves: page.shelves.into_iter().map(Into::into).collect(),
            continuation: page.continuation,
            songs_playlist_id: page.songs_playlist_id,
        }
    }
}

/// FFI-safe search response matching [`crate::catalog::model::SearchResults`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSearchResults {
    pub top: Option<FfiTrack>,
    pub items: Vec<FfiTrack>,
}

impl From<SearchResults> for FfiSearchResults {
    fn from(res: SearchResults) -> Self {
        Self {
            top: res.top.map(Into::into),
            items: res.entries.into_iter().map(Into::into).collect(),
        }
    }
}

/// Single line of timed or plain lyrics matching [`crate::catalog::model::LyricLine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiLyricsLine {
    pub text: String,
    pub start_ms: Option<u64>,
}

impl From<LyricLine> for FfiLyricsLine {
    fn from(line: LyricLine) -> Self {
        Self {
            text: line.text,
            start_ms: line.start_ms,
        }
    }
}

/// Parsed lyrics payload (timed karaoke cues or plain lines) matching [`crate::catalog::model::Lyrics`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLyrics {
    pub lines: Vec<FfiLyricsLine>,
    pub synced: bool,
    pub source: Option<String>,
}

impl From<Lyrics> for FfiLyrics {
    fn from(lyrics: Lyrics) -> Self {
        Self {
            lines: lyrics.lines.into_iter().map(Into::into).collect(),
            synced: lyrics.synced,
            source: lyrics.source,
        }
    }
}

fn parse_json_value(raw_json: &str) -> Result<Value, FfiError> {
    serde_json::from_str(raw_json).map_err(|_| FfiError::InvalidJson {
        reason: "Unable to read catalog data.".into(),
    })
}

fn parse_collection_json(raw_json: &str) -> Result<FfiCollection, FfiError> {
    let value = parse_json_value(raw_json)?;
    Ok(parse::page(&value).into())
}

/// Parses an InnerTube Home browse response into ordered shelves.
#[uniffi::export]
pub fn ffi_parse_home_json(raw_json: String) -> Result<Vec<FfiHomeShelf>, FfiError> {
    let value = parse_json_value(&raw_json)?;
    let parsed = parse::page(&value);
    let mut shelves: Vec<FfiHomeShelf> = parsed.shelves.into_iter().map(Into::into).collect();
    if !parsed.tracks.is_empty() {
        let title = parsed
            .header
            .map(|h| h.title)
            .unwrap_or_default();
        shelves.insert(
            0,
            FfiHomeShelf {
                title,
                items: parsed.tracks.into_iter().map(Into::into).collect(),
            },
        );
    }
    Ok(shelves)
}

/// Parses an InnerTube Explore / Charts / New Releases browse response.
#[uniffi::export]
pub fn ffi_parse_explore_json(raw_json: String) -> Result<FfiCollection, FfiError> {
    parse_collection_json(&raw_json)
}

/// Parses an InnerTube Playlist browse or continuation response.
#[uniffi::export]
pub fn ffi_parse_playlist_json(raw_json: String) -> Result<FfiCollection, FfiError> {
    parse_collection_json(&raw_json)
}

/// Parses an InnerTube Album browse response.
#[uniffi::export]
pub fn ffi_parse_album_json(raw_json: String) -> Result<FfiCollection, FfiError> {
    parse_collection_json(&raw_json)
}

/// Parses an InnerTube Artist channel browse response.
#[uniffi::export]
pub fn ffi_parse_artist_json(raw_json: String) -> Result<FfiCollection, FfiError> {
    parse_collection_json(&raw_json)
}

/// Parses an InnerTube Search response into a highlighted top card and deduplicated items.
#[uniffi::export]
pub fn ffi_parse_search_json(raw_json: String) -> Result<FfiSearchResults, FfiError> {
    let value = parse_json_value(&raw_json)?;
    Ok(parse::search(&value).into())
}

/// Parses InnerTube search autocomplete query suggestions.
#[uniffi::export]
pub fn ffi_parse_suggestions_json(raw_json: String) -> Result<Vec<String>, FfiError> {
    let value = parse_json_value(&raw_json)?;
    Ok(parse::suggestions(&value))
}

/// Parses timed karaoke lyrics (`timedLyricsData`) or plain web lyrics (`musicDescriptionShelfRenderer`).
#[uniffi::export]
pub fn ffi_parse_lyrics_json(raw_json: String) -> Result<FfiLyrics, FfiError> {
    let value = parse_json_value(&raw_json)?;
    let parsed = parse::lyrics_timed(&value)
        .or_else(|| parse::lyrics_plain(&value))
        .unwrap_or_default();
    Ok(parsed.into())
}
