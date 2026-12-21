//! Playlist-specific InnerTube parsers: sort order detection, track count stats, fast streaming
//! continuation extractors, and add-to-playlist choice inspection.
//!
//! Invariants:
//! - User-editable playlists default to `"oldest-first"` (manual order appends at bottom) unless
//!   the server sort submenu explicitly selects `playlistVideoOrder == 1` (`"newest-first"`).
//! - Fast continuation extractors stream directly into the caller's `Vec` without allocating
//!   intermediate page structures or walking unrelated JSON branches.

use serde_json::Value;

use crate::catalog::model::{Entry, Header, Kind, Page, PlaylistChoice};

use super::browse::{continuation, main_list, token_from_shelf};
use super::items::any_list_item;
#[cfg(test)]
use super::navigation::main_target;
use super::navigation::{
    contains_str, cover, credits, find_all, find_key, is_genuine_music_video_type, is_valid_id,
    item_has_counterpart_clip, join_runs, metadata_duration, parse_duration,
    parse_episode_duration, plain_credit, runs, text, EXPLICIT,
};

/// Determines whether a playlist's tracks are returned `"newest-first"` or `"oldest-first"`
/// by inspecting YouTube Music's `sortFilterSubMenuRenderer` on the playlist shelf.
pub fn playlist_order(v: &Value) -> Option<String> {
    let is_playlist = find_key(v, "musicPlaylistShelfRenderer").is_some()
        || find_key(v, "musicEditablePlaylistDetailHeaderRenderer").is_some();
    if !is_playlist {
        return None;
    }

    if let Some(menu) = find_key(v, "sortFilterSubMenuRenderer") {
        if let Some(items) = menu.get("subMenuItems").and_then(Value::as_array) {
            let selected = items
                .iter()
                .find(|i| i.get("selected").and_then(Value::as_bool) == Some(true))
                .or_else(|| items.first());
            if let Some(item) = selected {
                if let Some(order_num) = item
                    .pointer("/serviceEndpoint/playlistEditEndpoint/actions/0/playlistVideoOrder")
                    .or_else(|| find_key(item, "playlistVideoOrder"))
                    .and_then(Value::as_u64)
                {
                    // On user-editable playlists:
                    // 0 = Manual order (YouTube appends newly added tracks at the bottom -> oldest-first)
                    // 1 = Newest first ("Les plus récents d'abord" -> newest-first)
                    // 2 = Oldest first ("Les plus anciens d'abord" -> oldest-first)
                    return Some(if order_num == 0 || order_num == 2 {
                        "oldest-first".to_owned()
                    } else {
                        "newest-first".to_owned()
                    });
                }
                if let Some(cmd_key) = item
                    .pointer("/navigationEndpoint/executeEntityCommand/commandEntityKey")
                    .and_then(Value::as_str)
                {
                    // Base64 of "OLDEST_ADDED" is "T0xERVNUX0FEREVE"
                    if cmd_key.contains("OLDEST_ADDED") || cmd_key.contains("T0xERVNUX0FEREVE") {
                        return Some("oldest-first".to_owned());
                    }
                    return Some("newest-first".to_owned());
                }
            }
        }
    }

    // Editable user playlists without a sort submenu (e.g. 0-1 tracks) default to manual (oldest-first);
    // system/curated playlists (e.g. Liked Music VLLM, charts, mixes) are newest/top-first.
    if find_key(v, "musicEditablePlaylistDetailHeaderRenderer").is_some() {
        Some("oldest-first".to_owned())
    } else {
        Some("newest-first".to_owned())
    }
}

/// Extracts the track count from a playlist or album header stats string
/// (e.g. `"756 titres • 45 heures"`, `"1,234 songs"`).
pub fn parse_stats_track_count(stats: &str) -> Option<usize> {
    let mut num_str = String::with_capacity(8);
    let mut found_digit = false;
    for c in stats.trim().chars() {
        if c.is_ascii_digit() {
            found_digit = true;
            num_str.push(c);
        } else if found_digit
            && (c == ' ' || c == ',' || c == '.' || c == '\u{a0}' || c == '\u{202f}')
        {
            continue;
        } else if found_digit {
            break;
        }
    }
    if found_digit && !num_str.is_empty() {
        num_str.parse::<usize>().ok()
    } else {
        None
    }
}

/// Extracts playlist tracks directly into `tracks` and retrieves the next continuation token.
/// Avoids allocating intermediate collections and avoids traversing unrelated sections of the JSON AST.
pub fn extract_playlist_continuation_into(v: &Value, tracks: &mut Vec<Entry>) -> Option<String> {
    // 1. Direct musicPlaylistShelfContinuation or musicShelfContinuation (standard browse / podcast show continuation)
    let shelf = v
        .pointer("/continuationContents/musicPlaylistShelfContinuation")
        .or_else(|| v.pointer("/continuationContents/musicShelfContinuation"))
        .or_else(|| v.get("musicPlaylistShelfContinuation"))
        .or_else(|| v.get("musicShelfContinuation"))
        .or_else(|| find_key(v, "musicPlaylistShelfContinuation"))
        .or_else(|| find_key(v, "musicShelfContinuation"));
    if let Some(shelf) = shelf {
        if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
            tracks.reserve(contents.len());
            for r in contents {
                if let Some(entry) = any_list_item(r, false) {
                    if matches!(entry.kind, Kind::Track | Kind::Episode) {
                        tracks.push(entry);
                    }
                }
            }
        }
        return token_from_shelf(shelf);
    }

    // 2. Action continuations (appendContinuationItemsAction / continuationItems)
    let items = v
        .pointer("/onResponseReceivedActions/0/appendContinuationItemsAction/continuationItems")
        .or_else(|| v.get("continuationItems"))
        .or_else(|| find_key(v, "continuationItems"))
        .and_then(Value::as_array);
    if let Some(items) = items {
        tracks.reserve(items.len());
        for r in items {
            if let Some(entry) = any_list_item(r, false) {
                if matches!(entry.kind, Kind::Track | Kind::Episode) {
                    tracks.push(entry);
                }
            }
        }
        return items.iter().find_map(token_from_shelf);
    }

    // 3. Fallback to generic main_list and continuation
    if let Some(contents) = main_list(v) {
        tracks.reserve(contents.len());
        for r in contents {
            if let Some(entry) = any_list_item(r, false) {
                if matches!(entry.kind, Kind::Track | Kind::Episode) {
                    tracks.push(entry);
                }
            }
        }
    }
    continuation(v)
}

/// Extracts playlist track IDs directly into `ids` and retrieves the next continuation token.
#[cfg(test)]
pub fn extract_playlist_continuation_ids_into(v: &Value, ids: &mut Vec<String>) -> Option<String> {
    let extract_id = |r: &Value| -> Option<String> {
        if let Some(item) = r.get("musicResponsiveListItemRenderer") {
            let flex = item.get("flexColumns")?.as_array()?;
            let title = flex
                .first()?
                .pointer("/musicResponsiveListItemFlexColumnRenderer/text")?;
            let (kind, id) = main_target(item, runs(title))?;
            return matches!(kind, Kind::Track | Kind::Episode).then_some(id);
        }
        if let Some(item) = r.get("musicMultiRowListItemRenderer") {
            let title = item.get("title")?;
            let (kind, id) = main_target(item, runs(title))?;
            return matches!(kind, Kind::Track | Kind::Episode).then_some(id);
        }
        None
    };

    if let Some(shelf) = v
        .pointer("/continuationContents/musicPlaylistShelfContinuation")
        .or_else(|| v.pointer("/continuationContents/musicShelfContinuation"))
        .or_else(|| v.get("musicPlaylistShelfContinuation"))
        .or_else(|| v.get("musicShelfContinuation"))
        .or_else(|| find_key(v, "musicPlaylistShelfContinuation"))
        .or_else(|| find_key(v, "musicShelfContinuation"))
    {
        if let Some(contents) = shelf.get("contents").and_then(Value::as_array) {
            ids.reserve(contents.len());
            for r in contents {
                if let Some(id) = extract_id(r) {
                    ids.push(id);
                }
            }
        }
        return token_from_shelf(shelf);
    }

    let items = v
        .pointer("/onResponseReceivedActions/0/appendContinuationItemsAction/continuationItems")
        .or_else(|| v.get("continuationItems"))
        .or_else(|| find_key(v, "continuationItems"))
        .and_then(Value::as_array);
    if let Some(items) = items {
        ids.reserve(items.len());
        for r in items {
            if let Some(id) = extract_id(r) {
                ids.push(id);
            }
        }
        return items.iter().find_map(token_from_shelf);
    }

    if let Some(contents) = main_list(v) {
        ids.reserve(contents.len());
        for r in contents {
            if let Some(id) = extract_id(r) {
                ids.push(id);
            }
        }
    }
    continuation(v)
}

/// Diagnostic summary of `playlist/get_add_to_playlist` responses containing only renderer field
/// names and membership flags (`ALL`/`NONE`), never user playlist titles.
pub fn choices_shape(v: &Value) -> String {
    let mut found = Vec::new();
    find_all(v, "playlistAddToOptionRenderer", &mut found);
    let Some(Value::Object(first)) = found.first() else {
        return format!("{} playlists", found.len());
    };
    let mut fields: Vec<String> = first
        .iter()
        .map(|(k, val)| match val {
            Value::String(s) if k.to_lowercase().contains("contain") && s.len() <= 24 => {
                format!("{k}={s}")
            }
            Value::Bool(b) if k.to_lowercase().contains("contain") => format!("{k}={b}"),
            _ => k.clone(),
        })
        .collect();
    fields.sort();
    format!("{} playlists; first: {}", found.len(), fields.join(", "))
}

/// The playlists offered by the "add to playlist" dialog, with what each already holds of the song.
/// Read from `playlist/get_add_to_playlist`: one `playlistAddToOptionRenderer` per playlist.
pub fn playlist_choices(v: &Value) -> Vec<PlaylistChoice> {
    let mut found = Vec::new();
    find_all(v, "playlistAddToOptionRenderer", &mut found);
    found
        .into_iter()
        .filter_map(|r| {
            let id = r.get("playlistId")?.as_str()?.to_owned();
            let title = r.get("title").map(text).filter(|t| !t.is_empty())?;
            let contains = matches!(
                r.get("containsSelectedVideos"),
                Some(Value::String(s)) if s == "ALL"
            ) || matches!(r.get("containsSelectedVideos"), Some(Value::Bool(true)));
            Some(PlaylistChoice {
                id,
                title,
                contains,
            })
        })
        .collect()
}

fn playlist_panel_item(item: &Value) -> Option<Entry> {
    let (primary, has_counterpart) = if let Some(wrapper) =
        item.get("playlistPanelVideoWrapperRenderer")
    {
        (
            wrapper.pointer("/primaryRenderer/playlistPanelVideoRenderer")?,
            item_has_counterpart_clip(wrapper),
        )
    } else {
        (item.get("playlistPanelVideoRenderer")?, false)
    };

    let video_id = primary
        .get("videoId")
        .or_else(|| primary.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)
        .filter(|id| is_valid_id(id))?;

    let music_video_type = primary
        .pointer(
            "/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType",
        )
        .or_else(|| find_key(primary, "musicVideoType"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let kind = if music_video_type.contains("PODCAST_EPISODE")
        || music_video_type.contains("NON_MUSIC_AUDIO")
    {
        Kind::Episode
    } else {
        Kind::Track
    };

    let has_video_clip =
        kind == Kind::Track && (is_genuine_music_video_type(music_video_type) || has_counterpart);

    let mut entry = Entry {
        kind,
        id: video_id.to_owned(),
        title: primary
            .get("title")
            .map(text)
            .unwrap_or_default()
            .trim()
            .to_owned(),
        cover: primary.get("thumbnail").and_then(cover),
        explicit: primary
            .get("badges")
            .is_some_and(|b| contains_str(b, EXPLICIT)),
        set_video_id: primary
            .get("playlistSetVideoId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()))
            .map(str::to_owned),
        has_video_clip,
        ..Entry::default()
    };

    let long_runs = primary.get("longBylineText").map(runs).unwrap_or(&[]);
    let short_runs = primary.get("shortBylineText").map(runs).unwrap_or(&[]);
    let sub_runs = if !long_runs.is_empty() {
        long_runs
    } else {
        short_runs
    };
    credits(sub_runs, &mut entry);
    entry.subtitle = join_runs(sub_runs);
    if entry.artist.is_empty() {
        let short_joined = join_runs(short_runs);
        if let Some(artist) = plain_credit(&short_joined, &entry)
            .or_else(|| plain_credit(&entry.subtitle, &entry))
        {
            entry.artist = artist;
        }
    }

    let length_text = primary.get("lengthText").map(text).unwrap_or_default();
    let length_trimmed = length_text.trim();
    entry.duration = (if kind == Kind::Episode {
        parse_episode_duration(length_trimmed)
    } else {
        parse_duration(length_trimmed)
    })
    .or_else(|| metadata_duration(&entry.subtitle, kind))
    .unwrap_or(0);

    Some(entry)
}

/// Parses an InnerTube `next` `playlistPanelRenderer` payload into a [`Page`].
///
/// Intentionally sets `continuation: None` because `/next` panel continuation tokens are
/// incompatible with `/browse?ctoken=...` continuations.
pub fn playlist_panel_page(v: &Value) -> Page {
    let Some(panel) = find_key(v, "playlistPanelRenderer") else {
        return Page::default();
    };
    let tracks: Vec<Entry> = panel
        .get("contents")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(playlist_panel_item).collect())
        .unwrap_or_default();

    let title = panel
        .get("title")
        .or_else(|| panel.get("titleText"))
        .map(text)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let byline = panel
        .get("shortBylineText")
        .or_else(|| panel.get("longBylineText"))
        .map(text)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let stats = panel
        .get("numItemsText")
        .map(text)
        .unwrap_or_default()
        .trim()
        .to_owned();

    let header = if !title.is_empty() {
        Some(Header {
            title,
            subtitle: byline.clone(),
            artist: byline,
            cover: tracks.first().and_then(|t| t.cover.clone()),
            stats,
            ..Header::default()
        })
    } else {
        None
    };

    Page {
        header,
        tracks,
        shelves: Vec::new(),
        continuation: None,
        songs_playlist_id: None,
    }
}
