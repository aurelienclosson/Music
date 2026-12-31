//! Lightweight UI domain models mapped from `engine::catalog::model`.

#[cfg(not(target_os = "windows"))]
use std::time::{SystemTime, UNIX_EPOCH};

use engine::catalog::model::{Entry, Kind, Lyrics, Page, PlaylistChoice, SearchResults, Shelf};
use engine::taste::TasteTrackCandidate;
use mizu::geometry::Point;

/// Active navigation view route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Explore,
    Library,
    LikedSongs,
    Downloads,
    Collection { id: String, kind: String },
    Artist { id: String },
    Search(String),
}

/// Home mood tab selector (`Pour vous · Détente · Focus · Nuit · Podcasts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeMood {
    #[default]
    ForYou,
    Chill,
    Focus,
    Night,
    Podcasts,
}

impl HomeMood {
    pub const ALL: [Self; 5] = [Self::ForYou, Self::Chill, Self::Focus, Self::Night, Self::Podcasts];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn browse_slug(self) -> Option<&'static str> {
        match self {
            Self::ForYou => None,
            Self::Chill => Some("mood_chill"),
            Self::Focus => Some("mood_focus"),
            Self::Night => Some("mood_night"),
            Self::Podcasts => Some("podcasts"),
        }
    }
}

/// Explore view sub-tab (`À la une · Nouveautés · Classements`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExploreTab {
    #[default]
    Featured,
    NewReleases,
    Charts,
}

impl ExploreTab {
    pub const ALL: [Self; 3] = [Self::Featured, Self::NewReleases, Self::Charts];

    pub const fn index(self) -> usize {
        match self {
            Self::Featured => 0,
            Self::NewReleases => 1,
            Self::Charts => 2,
        }
    }

    pub const fn browse_slug(self) -> &'static str {
        match self {
            Self::Featured => "explore",
            Self::NewReleases => "new_releases",
            Self::Charts => "charts",
        }
    }
}

/// Library filter tab (`Playlists · Albums · Titres · Artistes · Téléchargés`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryTab {
    #[default]
    Playlists,
    Albums,
    Songs,
    Artists,
    Downloaded,
}

impl LibraryTab {
    pub const ALL: [Self; 5] = [
        Self::Playlists,
        Self::Albums,
        Self::Songs,
        Self::Artists,
        Self::Downloaded,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Playlists => 0,
            Self::Albums => 1,
            Self::Songs => 2,
            Self::Artists => 3,
            Self::Downloaded => 4,
        }
    }
}

/// Desktop right dock & Sanctuary tab (strictly 2 tabs: Lyrics & Queue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerTab {
    #[default]
    Lyrics,
    Queue,
}

/// Playback repeat mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Settings modal left-rail section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Sound,
    Account,
    App,
    Downloads,
    About,
}

impl SettingsSection {
    pub const fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::Sound => 1,
            Self::Account => 2,
            Self::App => 3,
            Self::Downloads => 4,
            Self::About => 5,
        }
    }
}

/// Desktop window layout mode (`Standard` full shell or `372x128` always-on-top `MiniPlayer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowMode {
    #[default]
    Standard,
    MiniPlayer,
}

/// Active modal or contextual popover rendered over the shell.
#[derive(Debug, Clone)]
pub enum OverlayState {
    None,
    Settings,
    TrackMenu {
        track: Track,
        anchor: Point,
    },
    PlaylistPicker {
        track: Track,
        choices: Vec<PlaylistChoice>,
        loading: bool,
        busy: bool,
    },
    CreatePlaylist {
        busy: bool,
    },
    EditPlaylist {
        id: String,
        title: String,
        cover_url: Option<String>,
        hue: u16,
        busy: bool,
    },
    DeletePlaylist {
        id: String,
        title: String,
        busy: bool,
    },
}

/// Lightweight track item displayed in lists, rows, and playback queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub set_video_id: Option<String>,
    pub duration_secs: u32,
    pub cover_url: Option<String>,
    pub hue: u16,
}

impl Track {
    /// Converts back to a catalog [`Entry`] for offline download & playlist mutations.
    pub fn to_entry(&self) -> Entry {
        Entry {
            id: self.id.clone(),
            kind: Kind::Track,
            title: self.title.clone(),
            subtitle: self.artist.clone(),
            artist: self.artist.clone(),
            artist_id: self.artist_id.clone(),
            album: self.album.clone(),
            album_id: self.album_id.clone(),
            duration: self.duration_secs,
            cover: self.cover_url.clone(),
            set_video_id: self.set_video_id.clone(),
            ..Entry::default()
        }
    }
}

/// Playlist, album, or podcast card item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub author: String,
    pub author_id: Option<String>,
    pub cover_url: Option<String>,
    pub hue: u16,
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
    pub editable: bool,
}

impl Collection {
    pub const fn kind_slug(&self) -> &'static str {
        match self.kind {
            Kind::Album => "album",
            Kind::Podcast => "podcast",
            Kind::Artist => "artist",
            _ => "playlist",
        }
    }
}

/// Dedicated Artist detail page model (`header + top songs + album/single/related shelves`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub description: String,
    pub cover_url: Option<String>,
    pub hue: u16,
    pub subscribed: bool,
    pub top_tracks: Vec<Track>,
    pub shelves: Vec<UiShelf>,
}

/// Artist tile displayed in shelves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistTile {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    pub hue: u16,
}

/// Unified shelf item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShelfItem {
    Track(Track),
    Collection(Collection),
    Artist(ArtistTile),
}

/// Named shelf rendered on Home, Explore, Artist, or Search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiShelf {
    pub title: String,
    pub items: Vec<ShelfItem>,
}

/// Spotlight slide shown inside the Home Hero card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroSlide {
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    pub hue: u16,
    pub collection_id: Option<String>,
    pub collection_kind: String,
    pub track_id: Option<String>,
}

/// Deterministically maps any string seed to a warm fallback hue (`0..360`).
pub fn hue_from_id(seed: &str) -> u16 {
    let mut hash: u32 = 2_166_136_261;
    for b in seed.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash % 360) as u16
}

/// Formats seconds into `M:SS` or `H:MM:SS`.
pub fn format_duration(total_secs: u32) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Formats a collection's author, track count, and total duration into one clean line.
pub fn format_collection_stats(
    author: &str,
    tracks: &[Track],
    singular: &str,
    plural: &str,
) -> String {
    let n = tracks.len();
    let unit = if n == 1 { singular } else { plural };
    let total_secs: u64 = tracks.iter().map(|t| u64::from(t.duration_secs)).sum();
    let mins = total_secs / 60;
    let dur = if mins >= 60 {
        let h = mins / 60;
        let rem = mins % 60;
        if rem > 0 {
            format!("{h} h {rem} min")
        } else {
            format!("{h} h")
        }
    } else if mins > 0 {
        format!("{mins} min")
    } else {
        String::new()
    };

    let mut parts = Vec::new();
    if !author.trim().is_empty() {
        parts.push(author.trim().to_owned());
    }
    if n > 0 {
        parts.push(format!("{n} {unit}"));
    }
    if !dur.is_empty() {
        parts.push(dur);
    }
    parts.join(" \u{2022} ")
}

/// Extracts compact first name for greeting and account chip.
pub fn extract_first_name(full_name: &str) -> Option<String> {
    let trimmed = full_name.trim().trim_start_matches('@').trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.split_whitespace().next()?.trim_matches(',');
    (!first.is_empty()).then(|| first.to_owned())
}

/// Derives up to 2 uppercase initials from a user's display name.
pub fn initials_from_name(full_name: &str) -> String {
    let mut out = String::new();
    for word in full_name.split_whitespace().take(2) {
        if let Some(ch) = word.chars().next() {
            for up in ch.to_uppercase() {
                out.push(up);
            }
        }
    }
    out
}

/// Finds the currently active synchronized lyric line index and whether we are inside an
/// instrumental interlude (`• • •` gap >= 4.5 seconds before the next line).
pub fn active_lyric_state(lyrics: &Lyrics, position_secs: f64) -> (Option<usize>, bool) {
    if !lyrics.synced || lyrics.lines.is_empty() {
        return (None, false);
    }
    let pos_ms = (position_secs.max(0.0) * 1000.0) as u64;
    let mut active: Option<usize> = None;
    for (i, line) in lyrics.lines.iter().enumerate() {
        if let Some(t) = line.start_ms {
            if t <= pos_ms + 200 {
                active = Some(i);
            } else {
                break;
            }
        }
    }
    let interlude = match active {
        None => lyrics
            .lines
            .first()
            .and_then(|l| l.start_ms)
            .is_some_and(|first| first > pos_ms.saturating_add(2500)),
        Some(idx) => {
            let cur_ms = lyrics.lines[idx].start_ms.unwrap_or(0);
            let next_ms = lyrics.lines.get(idx + 1).and_then(|l| l.start_ms);
            let cur_empty = lyrics.lines[idx].text.trim().is_empty();
            cur_empty
                || next_ms.is_some_and(|nxt| {
                    nxt.saturating_sub(cur_ms) >= 7_000
                        && pos_ms > cur_ms.saturating_add(4_000)
                        && nxt > pos_ms.saturating_add(1_500)
                })
        }
    };
    (active, interlude)
}

/// Converts a catalog [`Entry`] to [`Track`].
pub fn entry_to_track(e: &Entry) -> Track {
    let artist = if !e.artist.trim().is_empty() {
        e.artist.clone()
    } else if !e.artists.is_empty() {
        e.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        e.subtitle.clone()
    };
    let artist_id = e
        .artist_id
        .clone()
        .or_else(|| e.artists.first().map(|a| a.id.clone()));
    Track {
        id: e.id.clone(),
        title: e.title.clone(),
        artist,
        artist_id,
        album: e.album.clone(),
        album_id: e.album_id.clone(),
        set_video_id: e.set_video_id.clone(),
        duration_secs: e.duration,
        cover_url: e.cover.clone(),
        hue: hue_from_id(&e.id),
    }
}

/// Converts a local `TasteEngine` recommendation candidate into a [`Track`].
pub fn taste_to_track(c: &TasteTrackCandidate) -> Track {
    Track {
        id: c.id.clone(),
        title: c.title.clone(),
        artist: c.artist.clone(),
        artist_id: None,
        album: c.album.clone(),
        album_id: None,
        set_video_id: None,
        duration_secs: c.duration_secs,
        cover_url: c.cover_url.clone(),
        hue: hue_from_id(&c.id),
    }
}

/// Converts a catalog [`Entry`] to [`Collection`].
pub fn entry_to_collection(e: &Entry) -> Collection {
    let clean_id = e.id.strip_prefix("VL").unwrap_or(&e.id).to_owned();
    let author = if !e.artist.trim().is_empty() {
        e.artist.clone()
    } else {
        e.subtitle.clone()
    };
    let editable = e.kind == Kind::Playlist
        && !clean_id.eq_ignore_ascii_case("LM")
        && !clean_id.starts_with("RD")
        && !clean_id.starts_with("OLAK");
    Collection {
        id: clean_id.clone(),
        kind: e.kind,
        title: e.title.clone(),
        subtitle: e.subtitle.clone(),
        description: String::new(),
        author,
        author_id: e.artist_id.clone(),
        cover_url: e.cover.clone(),
        hue: hue_from_id(&clean_id),
        tracks: Vec::new(),
        continuation: None,
        editable,
    }
}

/// Maps any [`Entry`] to [`ShelfItem`].
pub fn entry_to_shelf_item(e: &Entry) -> Option<ShelfItem> {
    if e.id.trim().is_empty() || e.title.trim().is_empty() {
        return None;
    }
    match e.kind {
        Kind::Track | Kind::Episode => Some(ShelfItem::Track(entry_to_track(e))),
        Kind::Album | Kind::Playlist | Kind::Podcast => {
            Some(ShelfItem::Collection(entry_to_collection(e)))
        }
        Kind::Artist | Kind::Profile => Some(ShelfItem::Artist(ArtistTile {
            id: e.id.clone(),
            name: e.title.clone(),
            subtitle: e.subtitle.clone(),
            cover_url: e.cover.clone(),
            hue: hue_from_id(&e.id),
        })),
        Kind::Other => None,
    }
}

fn map_shelf(s: &Shelf) -> Option<UiShelf> {
    let items: Vec<ShelfItem> = s.entries.iter().filter_map(entry_to_shelf_item).collect();
    if items.is_empty() {
        None
    } else {
        Some(UiShelf {
            title: s.title.clone(),
            items,
        })
    }
}

/// Converts an InnerTube [`Page`] into displayable [`UiShelf`] sections.
pub fn page_to_shelves(page: &Page) -> Vec<UiShelf> {
    let mut out: Vec<UiShelf> = page.shelves.iter().filter_map(map_shelf).collect();
    if !page.tracks.is_empty() {
        let title = page
            .header
            .as_ref()
            .map(|h| h.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_default();
        out.insert(
            0,
            UiShelf {
                title,
                items: page
                    .tracks
                    .iter()
                    .map(|e| ShelfItem::Track(entry_to_track(e)))
                    .collect(),
            },
        );
    }
    out
}

/// Converts a collection [`Page`] (`playlist` / `album`) into a [`Collection`].
pub fn page_to_collection(kind: &str, id: &str, page: &Page) -> Collection {
    let clean_id = id.strip_prefix("VL").unwrap_or(id).to_owned();
    let mapped_kind = match kind {
        "album" => Kind::Album,
        "podcast" => Kind::Podcast,
        "artist" => Kind::Artist,
        _ => Kind::Playlist,
    };
    let header = page.header.as_ref();
    let tracks: Vec<Track> = page.tracks.iter().map(entry_to_track).collect();
    let cover_url = header
        .and_then(|h| h.cover.clone())
        .or_else(|| tracks.first().and_then(|t| t.cover_url.clone()));
    let subtitle = header
        .map(|h| {
            if !h.stats.is_empty() {
                h.stats.clone()
            } else {
                h.subtitle.clone()
            }
        })
        .unwrap_or_default();
    let editable = mapped_kind == Kind::Playlist
        && !clean_id.eq_ignore_ascii_case("LM")
        && !clean_id.starts_with("RD")
        && !clean_id.starts_with("OLAK");
    Collection {
        id: clean_id.clone(),
        kind: mapped_kind,
        title: header
            .map(|h| h.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| clean_id.clone()),
        subtitle,
        description: header.map(|h| h.description.clone()).unwrap_or_default(),
        author: header.map(|h| h.artist.clone()).unwrap_or_default(),
        author_id: header.and_then(|h| h.artist_id.clone()),
        cover_url,
        hue: hue_from_id(&clean_id),
        tracks,
        continuation: page.continuation.clone(),
        editable,
    }
}

/// Converts an artist [`Page`] into an [`ArtistPage`].
pub fn page_to_artist(id: &str, page: &Page) -> ArtistPage {
    let header = page.header.as_ref();
    let top_tracks: Vec<Track> = page.tracks.iter().map(entry_to_track).collect();
    let shelves: Vec<UiShelf> = page.shelves.iter().filter_map(map_shelf).collect();
    let cover_url = header
        .and_then(|h| h.cover.clone())
        .or_else(|| top_tracks.first().and_then(|t| t.cover_url.clone()));
    let subtitle = header
        .map(|h| if !h.subtitle.trim().is_empty() { h.subtitle.clone() } else { h.stats.clone() })
        .unwrap_or_default();
    ArtistPage {
        id: id.to_owned(),
        name: header.map(|h| h.title.clone()).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| id.to_owned()),
        subtitle,
        description: header.map(|h| h.description.clone()).unwrap_or_default(),
        cover_url,
        hue: hue_from_id(id),
        subscribed: header.is_some_and(|h| h.subscribed.unwrap_or(false)),
        top_tracks,
        shelves,
    }
}

/// Maps search results into flat track and card lists.
pub fn map_search_items(res: &SearchResults) -> (Vec<Track>, Vec<ShelfItem>) {
    let mut tracks = Vec::new();
    let mut others = Vec::new();
    let iter = res.top.iter().chain(res.entries.iter());
    for e in iter {
        if let Some(item) = entry_to_shelf_item(e) {
            match item {
                ShelfItem::Track(t) => {
                    if !tracks.iter().any(|ex: &Track| ex.id == t.id) {
                        tracks.push(t);
                    }
                }
                other => others.push(other),
            }
        }
    }
    (tracks, others)
}

/// Returns the current local wall-clock hour (`0..24`) for greeting & TasteEngine context.
pub fn current_local_hour() -> u8 {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(st: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin::default();
        unsafe { GetLocalTime(&mut st) };
        (st.hour % 24) as u8
    }
    #[cfg(not(target_os = "windows"))]
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        ((secs / 3600) % 24) as u8
    }
}
