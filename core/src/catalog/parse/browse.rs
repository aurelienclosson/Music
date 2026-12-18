//! Browse page, header, shelf, continuation, artist songs playlist, and listening history parsers.
//!
//! Invariants:
//! - Suggestions shelves (`"Suggestions"`, `"Recommandations"`, `"You might like"`, etc.) are
//!   explicitly excluded from `main_list` and `continuation` so empty user playlists never absorb
//!   recommended tracks.
//! - On artist and album pages, rows whose subtitle is only a play count are attributed to the page
//!   owner rather than showing a statistic as the artist name.
//! - [`page_shape`] emits only renderer/continuation key names and page types, never user content.

use serde_json::Value;

use crate::catalog::model::{ArtistRef, Entry, Header, Kind, Page, Shelf};

use super::items::{any_list_item, list_item, two_row};
use super::navigation::{
    cover, credits, find_all, find_key, fix_comma_spacing, is_stat, is_valid_id, parse_duration,
    runs, text, SEPARATOR,
};
use super::playlist::playlist_order;

fn like_playlist_id(endpoint: &Value) -> Option<&str> {
    endpoint
        .pointer("/likeEndpoint/target/playlistId")
        .and_then(Value::as_str)
        .map(|id| id.strip_prefix("VL").unwrap_or(id))
        .filter(|id| is_valid_id(id))
}

fn header_audio_playlist_id(h: &Value) -> Option<String> {
    let mut toggles = Vec::new();
    find_all(h, "toggleButtonRenderer", &mut toggles);
    find_all(h, "toggleMenuServiceItemRenderer", &mut toggles);
    for btn in toggles {
        if let Some(id) = btn
            .get("defaultServiceEndpoint")
            .and_then(like_playlist_id)
            .or_else(|| btn.get("toggledServiceEndpoint").and_then(like_playlist_id))
        {
            return Some(id.to_owned());
        }
    }
    if let Some(play) = find_key(h, "playNavigationEndpoint") {
        if let Some(id) = play
            .pointer("/watchEndpoint/playlistId")
            .or_else(|| play.pointer("/watchPlaylistEndpoint/playlistId"))
            .and_then(Value::as_str)
            .map(|id| id.strip_prefix("VL").unwrap_or(id))
            .filter(|id| is_valid_id(id))
        {
            return Some(id.to_owned());
        }
    }
    None
}

fn header_in_library(h: &Value) -> Option<bool> {
    let mut buttons = Vec::new();
    find_all(h, "toggleButtonRenderer", &mut buttons);
    for btn in buttons {
        let icon = btn
            .pointer("/defaultIcon/iconType")
            .and_then(Value::as_str)
            .unwrap_or("");
        let has_playlist_like = btn
            .get("defaultServiceEndpoint")
            .and_then(like_playlist_id)
            .is_some()
            || btn
                .get("toggledServiceEndpoint")
                .and_then(like_playlist_id)
                .is_some();
        let is_library_icon = matches!(
            icon,
            "LIBRARY_ADD" | "LIBRARY_SAVED" | "BOOKMARK_BORDER" | "BOOKMARK"
        );
        if has_playlist_like || is_library_icon {
            if let Some(toggled) = btn.get("isToggled").and_then(Value::as_bool) {
                return Some(toggled);
            }
            if let Some(status) = btn
                .pointer("/defaultServiceEndpoint/likeEndpoint/status")
                .and_then(Value::as_str)
            {
                if status == "INDIFFERENT" {
                    return Some(true);
                }
                if status == "LIKE" {
                    return Some(false);
                }
            }
            if matches!(icon, "LIBRARY_SAVED" | "BOOKMARK") {
                return Some(true);
            }
            if matches!(icon, "LIBRARY_ADD" | "BOOKMARK_BORDER") {
                return Some(false);
            }
        }
    }

    let mut menu_items = Vec::new();
    find_all(h, "toggleMenuServiceItemRenderer", &mut menu_items);
    for item in menu_items {
        let icon = item
            .pointer("/defaultIcon/iconType")
            .and_then(Value::as_str)
            .unwrap_or("");
        let has_playlist_like = item
            .get("defaultServiceEndpoint")
            .and_then(like_playlist_id)
            .is_some()
            || item
                .get("toggledServiceEndpoint")
                .and_then(like_playlist_id)
                .is_some();
        let is_library_icon = matches!(
            icon,
            "LIBRARY_ADD" | "LIBRARY_SAVED" | "BOOKMARK_BORDER" | "BOOKMARK"
        );
        if has_playlist_like || is_library_icon {
            if let Some(status) = item
                .pointer("/defaultServiceEndpoint/likeEndpoint/status")
                .and_then(Value::as_str)
            {
                if status == "INDIFFERENT" {
                    return Some(true);
                }
                if status == "LIKE" {
                    return Some(false);
                }
            }
            if matches!(icon, "LIBRARY_SAVED" | "BOOKMARK") {
                return Some(true);
            }
            if matches!(icon, "LIBRARY_ADD" | "BOOKMARK_BORDER") {
                return Some(false);
            }
        }
    }
    None
}

fn header_subscribed(h: &Value) -> Option<bool> {
    find_key(h, "subscribeButtonRenderer")
        .and_then(|btn| btn.get("subscribed"))
        .and_then(Value::as_bool)
}

fn plain_header_author(h: &Value) -> Option<String> {
    let raw = h.get("straplineTextOne").map(text).or_else(|| {
        h.pointer("/facepile/avatarStackViewModel/text/content")
            .and_then(Value::as_str)
            .map(str::to_owned)
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || is_stat(trimmed)
        || parse_duration(trimmed).is_some()
        || (trimmed.len() == 4 && trimmed.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if matches!(
        lower.as_str(),
        "playlist"
            | "privée"
            | "privee"
            | "publique"
            | "non répertoriée"
            | "non repertoriee"
            | "private"
            | "public"
            | "unlisted"
            | "album"
            | "single"
            | "ep"
    ) {
        return None;
    }
    Some(fix_comma_spacing(trimmed))
}

pub(super) fn header(v: &Value) -> Option<Header> {
    let h = [
        "musicResponsiveHeaderRenderer",
        "musicImmersiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicVisualHeaderRenderer",
    ]
    .iter()
    .find_map(|k| find_key(v, k))?;
    let sub = h.get("subtitle");
    let description = h
        .pointer("/description/musicDescriptionShelfRenderer/description")
        .or_else(|| h.get("description"));
    let mut who = Entry::default();
    credits(h.get("straplineTextOne").map(runs).unwrap_or(&[]), &mut who);
    if who.artist.is_empty() {
        credits(sub.map(runs).unwrap_or(&[]), &mut who);
    }
    if who.artist.is_empty() {
        if let Some(author) = plain_header_author(h) {
            who.artist = author;
        }
    }
    Some(Header {
        title: h
            .get("title")
            .map(text)
            .unwrap_or_default()
            .trim()
            .to_owned(),
        subtitle: sub.map(text).unwrap_or_default().trim().to_owned(),
        description: description.map(text).unwrap_or_default().trim().to_owned(),
        cover: h
            .get("thumbnail")
            .or_else(|| h.get("foregroundThumbnail"))
            .or_else(|| h.get("thumbnailRenderer"))
            .and_then(cover),
        artist: who.artist,
        artist_id: who.artist_id,
        stats: h
            .get("secondSubtitle")
            .map(text)
            .unwrap_or_default()
            .trim()
            .to_owned(),
        order: playlist_order(v),
        audio_playlist_id: header_audio_playlist_id(h),
        in_library: header_in_library(h),
        subscribed: header_subscribed(h),
    })
}

fn is_suggestions_shelf(shelf: &Value) -> bool {
    let t = shelf
        .get("title")
        .map(text)
        .unwrap_or_default()
        .to_lowercase();
    t.contains("suggest")
        || t.contains("suggér")
        || t.contains("recommand")
        || t.contains("recommend")
        || t.contains("tu pourrais aimer")
        || t.contains("you might like")
}

/// The rows of the page's main list, in a first page or in a continuation.
pub(super) fn main_list(v: &Value) -> Option<&Vec<Value>> {
    // 1. Direct playlist shelves (always the genuine playlist songs)
    if let Some(contents) = find_key(v, "musicPlaylistShelfRenderer")
        .and_then(|s| s.get("contents"))
        .and_then(Value::as_array)
    {
        return Some(contents);
    }
    if let Some(contents) = find_key(v, "musicPlaylistShelfContinuation")
        .and_then(|s| s.get("contents"))
        .and_then(Value::as_array)
    {
        return Some(contents);
    }
    if let Some(contents) = find_key(v, "musicShelfContinuation")
        .and_then(|s| s.get("contents"))
        .and_then(Value::as_array)
    {
        return Some(contents);
    }
    if let Some(items) = find_key(v, "continuationItems").and_then(Value::as_array) {
        return Some(items);
    }
    // 2. musicShelfRenderer (for albums, artists, podcasts, etc.), but NEVER a suggestions shelf
    let mut shelves = Vec::new();
    find_all(v, "musicShelfRenderer", &mut shelves);
    for shelf in shelves {
        if !is_suggestions_shelf(shelf) {
            if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
                return Some(contents);
            }
        }
    }
    None
}

pub(super) fn token_from_shelf(v: &Value) -> Option<String> {
    v.pointer("/continuationEndpoint/continuationCommand/token")
        .or_else(|| v.pointer("/continuations/0/nextContinuationData/continuation"))
        .or_else(|| find_key(v, "continuationCommand").and_then(|c| c.get("token")))
        .or_else(|| find_key(v, "nextContinuationData").and_then(|n| n.get("continuation")))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

pub(super) fn continuation(v: &Value) -> Option<String> {
    // 1. Direct playlist and podcast show shelves
    if let Some(shelf) = find_key(v, "musicPlaylistShelfRenderer") {
        return token_from_shelf(shelf);
    }
    if let Some(shelf) = find_key(v, "musicPlaylistShelfContinuation") {
        return token_from_shelf(shelf);
    }
    if let Some(shelf) = find_key(v, "musicShelfContinuation") {
        return token_from_shelf(shelf);
    }
    // 2. Action continuations for playlist items
    if let Some(items) = find_key(v, "continuationItems").and_then(Value::as_array) {
        if let Some(tok) = items.iter().find_map(token_from_shelf) {
            return Some(tok);
        }
    }
    // 3. Album or artist track shelves (never suggestions)
    let mut shelves = Vec::new();
    find_all(v, "musicShelfRenderer", &mut shelves);
    for shelf in shelves {
        if !is_suggestions_shelf(shelf) {
            if let Some(tok) = token_from_shelf(shelf) {
                return Some(tok);
            }
        }
    }
    // 4. Grid continuations (e.g. library playlists)
    if let Some(grid) = find_key(v, "gridContinuation").or_else(|| find_key(v, "gridRenderer")) {
        if let Some(tok) = token_from_shelf(grid) {
            return Some(tok);
        }
    }
    // 5. Fallback: general continuation
    token_from_shelf(v)
}

/// On an artist's or album's page the songs and videos give their play count under the title and
/// credit nobody, the page being the artist's. That count must not stand in for the artist: credit
/// the page's owner.
fn credit_owner(e: &mut Entry, name: &str, id: Option<&str>) {
    if e.kind != Kind::Track || !e.artist.is_empty() || name.is_empty() {
        return;
    }
    let parts: Vec<&str> = e
        .subtitle
        .split(SEPARATOR)
        .filter(|p| !p.trim().is_empty())
        .collect();
    let unexpected = |p: &&str| {
        !is_stat(p) && parse_duration(p.trim()).is_none() && p.trim() != e.album
    };
    if !parts.iter().any(|p| is_stat(p)) || parts.iter().any(unexpected) {
        return;
    }
    e.artist = name.to_owned();
    e.artist_id = id.map(str::to_owned);
    if let Some(id) = id {
        e.artists = vec![ArtistRef {
            name: name.to_owned(),
            id: id.to_owned(),
        }];
    }
    e.subtitle = name.to_owned();
}

/// Extracts the playlist ID (`OLAK5uy_...` / `PL...`, without `VL` prefix) of an artist's full
/// songs shelf.
pub fn artist_songs_playlist(v: &Value) -> Option<String> {
    let extract_pl_id = |ep: &Value| -> Option<String> {
        let id = ep
            .pointer("/browseEndpoint/browseId")
            .or_else(|| ep.pointer("/watchPlaylistEndpoint/playlistId"))
            .or_else(|| ep.pointer("/watchEndpoint/playlistId"))
            .and_then(Value::as_str)?;
        if id.starts_with("VL") || id.starts_with("PL") || id.starts_with("OLAK") {
            let bare = id.strip_prefix("VL").unwrap_or(id);
            if is_valid_id(bare) {
                return Some(bare.to_owned());
            }
        }
        None
    };

    let mut shelves = Vec::new();
    find_all(v, "musicShelfRenderer", &mut shelves);
    for shelf in shelves {
        if !is_suggestions_shelf(shelf) {
            if let Some(pl) = shelf
                .get("bottomEndpoint")
                .and_then(extract_pl_id)
                .or_else(|| {
                    shelf
                        .pointer("/title/runs/0/navigationEndpoint")
                        .and_then(extract_pl_id)
                })
                .or_else(|| find_key(shelf, "playNavigationEndpoint").and_then(extract_pl_id))
            {
                return Some(pl);
            }
        }
    }
    if let Some(hdr) =
        find_key(v, "musicImmersiveHeaderRenderer").or_else(|| find_key(v, "musicVisualHeaderRenderer"))
    {
        if let Some(pl) = hdr
            .pointer("/playButton/buttonRenderer/navigationEndpoint")
            .and_then(extract_pl_id)
            .or_else(|| {
                find_key(hdr, "watchPlaylistEndpoint")
                    .and_then(|w| extract_pl_id(&serde_json::json!({"watchPlaylistEndpoint": w})))
            })
        {
            return Some(pl);
        }
    }
    None
}

pub fn page(v: &Value) -> Page {
    let main_entries: Vec<Entry> = main_list(v)
        .map(|rows| rows.iter().filter_map(|r| any_list_item(r, false)).collect())
        .unwrap_or_default();

    let mut tracks: Vec<Entry> = Vec::with_capacity(main_entries.len());
    let mut non_track_shelf: Vec<Entry> = Vec::new();
    for entry in main_entries {
        if matches!(entry.kind, Kind::Track | Kind::Episode) {
            tracks.push(entry);
        } else if entry.kind != Kind::Other {
            non_track_shelf.push(entry);
        }
    }

    // Carousels (home, artist, explore, podcasts) and grids (new releases, library) both hold rows of cards.
    let mut carousels = Vec::new();
    find_all(v, "musicCarouselShelfRenderer", &mut carousels);
    find_all(v, "gridRenderer", &mut carousels);
    // The next part of a long grid (the library) comes as a continuation, not as a grid.
    find_all(v, "gridContinuation", &mut carousels);
    let mut shelves: Vec<Shelf> = carousels
        .into_iter()
        .filter_map(|c| {
            let title = c
                .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
                .or_else(|| c.pointer("/header/gridHeaderRenderer/title"))
                .map(text)
                .unwrap_or_default();
            let entries: Vec<Entry> = c
                .get("contents")
                .or_else(|| c.get("items"))?
                .as_array()?
                .iter()
                .filter_map(|x| {
                    x.get("musicTwoRowItemRenderer")
                        .and_then(two_row)
                        .or_else(|| any_list_item(x, false))
                })
                .collect();
            (!entries.is_empty()).then(|| Shelf {
                title: title.trim().to_owned(),
                entries,
            })
        })
        .collect();

    if !non_track_shelf.is_empty() {
        shelves.insert(
            0,
            Shelf {
                title: String::new(),
                entries: non_track_shelf,
            },
        );
    }

    let header = header(v);
    if let Some(h) = &header {
        // The page's owner: the credited artist of an album or playlist, or the artist themself.
        let (name, id) = if h.artist.is_empty() {
            (h.title.as_str(), None)
        } else {
            (h.artist.as_str(), h.artist_id.as_deref())
        };
        let unsigned = tracks
            .iter_mut()
            .chain(shelves.iter_mut().flat_map(|s| s.entries.iter_mut()));
        for e in unsigned {
            credit_owner(e, name, id);
        }
    }

    Page {
        header,
        tracks,
        shelves,
        continuation: continuation(v),
        songs_playlist_id: artist_songs_playlist(v),
    }
}

fn shelf_title(v: &Value) -> String {
    v.get("title")
        .or_else(|| v.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"))
        .or_else(|| v.pointer("/header/itemSectionHeaderRenderer/title"))
        .or_else(|| v.pointer("/header/musicShelfHeaderRenderer/title"))
        .or_else(|| v.pointer("/header/musicHeaderRenderer/title"))
        .or_else(|| v.pointer("/header/gridHeaderRenderer/title"))
        .map(text)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn parse_history_entries(contents: &[Value]) -> Vec<Entry> {
    contents
        .iter()
        .filter_map(|r| {
            let item = r.get("musicResponsiveListItemRenderer").unwrap_or(r);
            list_item(item, false)
                .or_else(|| two_row(r.get("musicTwoRowItemRenderer").unwrap_or(r)))
        })
        .collect()
}

fn collect_history_shelves(v: &Value, shelves: &mut Vec<Shelf>) {
    match v {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicShelfRenderer") {
                let entries = shelf
                    .get("contents")
                    .and_then(Value::as_array)
                    .map(|c| parse_history_entries(c))
                    .unwrap_or_default();
                if !entries.is_empty() {
                    shelves.push(Shelf {
                        title: shelf_title(shelf),
                        entries,
                    });
                }
                return;
            }
            if let Some(carousel) = map.get("musicCarouselShelfRenderer") {
                let entries = carousel
                    .get("contents")
                    .or_else(|| carousel.get("items"))
                    .and_then(Value::as_array)
                    .map(|c| parse_history_entries(c))
                    .unwrap_or_default();
                if !entries.is_empty() {
                    shelves.push(Shelf {
                        title: shelf_title(carousel),
                        entries,
                    });
                }
                return;
            }
            if let Some(section) = map.get("itemSectionRenderer") {
                let mut nested_shelves = Vec::new();
                if let Some(contents) = section.get("contents").and_then(Value::as_array) {
                    for item in contents {
                        collect_history_shelves(item, &mut nested_shelves);
                    }
                }
                if !nested_shelves.is_empty() {
                    let section_title = shelf_title(section);
                    for s in &mut nested_shelves {
                        if s.title.is_empty() && !section_title.is_empty() {
                            s.title = section_title.clone();
                        }
                    }
                    shelves.extend(nested_shelves);
                } else {
                    let entries = section
                        .get("contents")
                        .and_then(Value::as_array)
                        .map(|c| parse_history_entries(c))
                        .unwrap_or_default();
                    if !entries.is_empty() {
                        shelves.push(Shelf {
                            title: shelf_title(section),
                            entries,
                        });
                    }
                }
                return;
            }

            for child in map.values() {
                collect_history_shelves(child, shelves);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_history_shelves(item, shelves);
            }
        }
        _ => {}
    }
}

/// Listening history: every shelf of songs is one period, titled by the service.
/// History items can be rendered inside `musicShelfRenderer`, `itemSectionRenderer`, or
/// `musicCarouselShelfRenderer`.
pub fn history(v: &Value) -> Page {
    let mut shelves = Vec::new();
    collect_history_shelves(v, &mut shelves);
    Page {
        header: None,
        tracks: Vec::new(),
        shelves,
        continuation: continuation(v),
        songs_playlist_id: None,
    }
}

/// What a page looks like, without any of its content: how many times each kind of block (a key
/// ending in `Renderer` or `Continuation`) and each page type appears. Meant for the log when a
/// list is not what the service shows.
pub fn page_shape(v: &Value) -> String {
    fn walk(v: &Value, counts: &mut std::collections::BTreeMap<String, usize>) {
        match v {
            Value::Object(map) => {
                for (k, child) in map {
                    if k.ends_with("Renderer") || k.ends_with("Continuation") {
                        *counts.entry(k.clone()).or_default() += 1;
                    }
                    if k == "pageType" {
                        if let Some(kind) = child.as_str() {
                            *counts.entry(kind.to_owned()).or_default() += 1;
                        }
                    }
                    walk(child, counts);
                }
            }
            Value::Array(items) => items.iter().for_each(|i| walk(i, counts)),
            _ => {}
        }
    }
    let mut counts = std::collections::BTreeMap::new();
    walk(v, &mut counts);
    counts
        .iter()
        .map(|(k, n)| format!("{k}x{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}
