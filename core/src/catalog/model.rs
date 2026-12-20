//! What the UI gets from YouTube Music, in a shape of its own.
//!
//! The service answers with deeply nested, frequently changing JSON. `parse.rs` turns it into these
//! small types once, so nothing else in Seaow Music depends on that layout.

use serde::{Deserialize, Serialize};

/// Predicate for serde: omit zero durations from JSON payloads.
fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Predicate for serde: omit redundant artist arrays when empty or single-artist.
/// Single-artist details are already serialized in `artist` and `artistId`, which
/// the UI's `ArtistLinks` component uses directly whenever `artists.length <= 1`.
fn artists_is_redundant(v: &[ArtistRef]) -> bool {
    v.len() <= 1
}

/// What an entry opens or plays. Decided from where it points, never from the (translated) label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A song or a music video: anything with a `videoId` that is not a podcast episode.
    Track,
    Episode,
    Album,
    Playlist,
    Artist,
    /// A user's channel.
    Profile,
    Podcast,
    #[default]
    Other,
}

/// A song, album, playlist, artist... in a list, a shelf or a search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub kind: Kind,
    /// `videoId` for tracks and episodes, otherwise the id of the page it opens (album: `MPREb_…`,
    /// artist: `UC…`, playlist: the playlist id without the `VL` prefix).
    pub id: String,
    pub title: String,
    /// Everything under the title, as the service writes it ("Daft Punk • 2013").
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Artist names, joined; empty when the entry does not say.
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    /// Every credited artist with the page it opens (a song by two artists has two links).
    /// Omitted if redundant with `artist` and `artist_id` (single-artist or empty).
    #[serde(default, skip_serializing_if = "artists_is_redundant")]
    pub artists: Vec<ArtistRef>,
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub album: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    /// Seconds; 0 when unknown.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub duration: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub explicit: bool,
    /// True strictly when InnerTube metadata identifies an official/UGC music video or linked video counterpart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_video_clip: bool,
    /// Playlist-item specific identifier (`playlistSetVideoId`), required by YouTube Music's
    /// `ACTION_REMOVE_VIDEO` to reliably delete a track from user playlists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_video_id: Option<String>,
}

impl Entry {
    /// Strips heavy redundant metadata when individual fields (artist, album, duration)
    /// are already parsed.
    pub fn trim_metadata(&mut self) {
        if !self.artist.is_empty() {
            self.subtitle = String::new();
        }
        self.artists.shrink_to_fit();
    }
}

/// One credited artist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub name: String,
    pub id: String,
}

/// The title block of an album, playlist or artist page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub title: String,
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    /// "13 songs • 1 hour" and the like.
    #[serde(default, skip_serializing_if = "str::is_empty")]
    pub stats: String,
    /// For playlists: `"newest-first"` or `"oldest-first"` according to the playlist's active YouTube Music sort order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// For albums: the underlying playlist ID (`OLAK5uy_...`) used by YouTube Music to save or remove the album in the Library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_playlist_id: Option<String>,
    /// For albums and public playlists: whether the item is currently saved in the user's Library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_library: Option<bool>,
    /// For artists: whether the user is currently subscribed to this artist channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscribed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
}

/// An album, playlist, artist or home page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
    /// The page's main list of tracks (an album's songs, an artist's songs...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelves: Vec<Shelf>,
    /// Pass it to `ytm_continue` to get the rest of a long list or more shelves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<String>,
    /// For artist pages: the playlist ID (`OLAK5uy_...` / `PL...`) holding all of the artist's songs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub songs_playlist_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    /// The best match, when the service highlights one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
}

/// One line of a song's lyrics. `start_ms` is set when the lyrics are timed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
}

/// A song's lyrics: timed lines when the service has them (`synced`), else the plain text in lines.
/// Empty `lines` means the song has no lyrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    #[serde(default)]
    pub lines: Vec<LyricLine>,
    #[serde(default)]
    pub synced: bool,
    /// Who supplied them ("Source : LyricFind").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A playlist the account can add songs to, and whether it already holds the song asked about.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistChoice {
    pub id: String,
    pub title: String,
    pub contains: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entry_serialization_omits_unnecessary_fields() {
        let entry = Entry {
            kind: Kind::Track,
            id: "abc123xyz".into(),
            title: "Test Track".into(),
            artist: "Test Artist".into(),
            duration: 180,
            ..Default::default()
        };
        let json = serde_json::to_string(&entry).unwrap();
        // Null or empty fields should NOT be serialized
        assert!(!json.contains("cover"));
        assert!(!json.contains("artistId"));
        assert!(!json.contains("albumId"));
        assert!(!json.contains("album"));
        assert!(!json.contains("subtitle"));
        assert!(!json.contains("artists"));
        assert!(!json.contains("explicit"));
        assert!(!json.contains("hasVideoClip"));
        assert!(json.contains("\"kind\":\"track\""));
        assert!(json.contains("\"id\":\"abc123xyz\""));
        assert!(json.contains("\"title\":\"Test Track\""));
        assert!(json.contains("\"artist\":\"Test Artist\""));
        assert!(json.contains("\"duration\":180"));
    }

    #[test]
    fn test_entry_serialization_includes_explicit_and_multiple_artists() {
        let entry = Entry {
            kind: Kind::Track,
            id: "xyz".into(),
            title: "Explicit Track".into(),
            artist: "Artist A, Artist B".into(),
            artists: vec![
                ArtistRef { name: "Artist A".into(), id: "idA".into() },
                ArtistRef { name: "Artist B".into(), id: "idB".into() },
            ],
            explicit: true,
            cover: Some("https://example.com/cover.jpg".into()),
            album: "Test Album".into(),
            album_id: Some("album123".into()),
            artist_id: Some("idA".into()),
            duration: 200,
            ..Default::default()
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert!(json.contains("\"explicit\":true"));
        assert!(json.contains("\"artists\":["));
        assert!(json.contains("\"cover\":\"https://example.com/cover.jpg\""));
        assert!(json.contains("\"album\":\"Test Album\""));
        assert!(json.contains("\"albumId\":\"album123\""));
        assert!(json.contains("\"artistId\":\"idA\""));
    }

    #[test]
    fn test_single_artist_is_omitted_as_redundant() {
        let entry = Entry {
            kind: Kind::Track,
            id: "xyz".into(),
            title: "Single Artist".into(),
            artist: "Solo Artist".into(),
            artist_id: Some("artist1".into()),
            artists: vec![ArtistRef { name: "Solo Artist".into(), id: "artist1".into() }],
            ..Default::default()
        };
        let json = serde_json::to_string(&entry).unwrap();
        assert!(!json.contains("\"artists\":"));
        assert!(json.contains("\"artist\":\"Solo Artist\""));
        assert!(json.contains("\"artistId\":\"artist1\""));
    }

    #[test]
    fn test_1500_tracks_payload_savings() {
        let mut entries = Vec::with_capacity(1500);
        for i in 0..1500 {
            entries.push(Entry {
                kind: Kind::Track,
                id: format!("track_{i:04}"),
                title: format!("Title of Track {i}"),
                artist: "Daft Punk".into(),
                artist_id: Some("UC_x5XG1OV2P6uZZ5FSM9Ttw".into()),
                album: "Discovery".into(),
                album_id: Some("MPREb_album".into()),
                duration: 220,
                cover: Some("https://lh3.googleusercontent.com/some_cover_path_w544".into()),
                ..Default::default()
            });
        }
        let serialized = serde_json::to_string(&entries).unwrap();
        // Verify 1,500 tracks serialize cleanly without redundant fields
        assert!(!serialized.contains("\"explicit\":false"));
        assert!(!serialized.contains("\"subtitle\":\"\""));
        assert!(!serialized.contains("\"artists\":[]"));
        // 1,500 tracks size should be under 400 KB (down from ~900 KB unoptimized)
        assert!(serialized.len() < 400_000);
    }
}
