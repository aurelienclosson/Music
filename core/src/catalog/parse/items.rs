//! InnerTube item-level renderer parsers (`musicResponsiveListItemRenderer`,
//! `musicMultiRowListItemRenderer`, `musicTwoRowItemRenderer`, and `musicCardShelfRenderer`).
//!
//! Each parser converts a single catalog row, podcast episode item, shelf tile, or top search card
//! into a normalized [`Entry`], including its `set_video_id` when present for playlist removals.

use serde_json::Value;

use crate::catalog::model::{Entry, Kind};

use super::navigation::{
    contains_str, cover, credits, find_key, join_runs, main_target, main_target_with_clip,
    metadata_duration, parse_duration, parse_episode_duration, plain_credit, run_text, runs,
    strip_label, text, EXPLICIT, SEPARATOR,
};

fn valid_set_video_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic())
}

/// Searches a menu/endpoint JSON subtree for an `ACTION_REMOVE_VIDEO` action's `setVideoId`.
fn find_remove_set_video_id(v: &Value) -> Option<&str> {
    match v {
        Value::Object(map) => {
            if map.get("action").and_then(Value::as_str) == Some("ACTION_REMOVE_VIDEO") {
                if let Some(svid) = map
                    .get("setVideoId")
                    .and_then(Value::as_str)
                    .filter(|s| valid_set_video_id(s))
                {
                    return Some(svid);
                }
            }
            for child in map.values() {
                if let Some(found) = find_remove_set_video_id(child) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(find_remove_set_video_id),
        _ => None,
    }
}

/// Extracts the playlist item `playlistSetVideoId` used by YouTube Music to delete tracks from
/// playlists.
fn extract_set_video_id(item: &Value) -> Option<String> {
    item.pointer("/playlistItemData/playlistSetVideoId")
        .and_then(Value::as_str)
        .filter(|s| valid_set_video_id(s))
        .or_else(|| {
            find_key(item, "playlistSetVideoId")
                .and_then(Value::as_str)
                .filter(|s| valid_set_video_id(s))
        })
        .or_else(|| item.get("menu").and_then(find_remove_set_video_id))
        .map(str::to_owned)
}

/// A row of a list: search results, an album's songs, a playlist...
pub fn list_item(item: &Value, labelled: bool) -> Option<Entry> {
    let item = item.get("musicResponsiveListItemRenderer").unwrap_or(item);
    let flex = item.get("flexColumns")?.as_array()?;
    let mut col_iter = flex
        .iter()
        .filter_map(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"));
    let title = col_iter.next()?;
    let (kind, id, has_video_clip) = main_target_with_clip(item, runs(title))?;
    let mut e = Entry {
        kind,
        id,
        title: text(title).trim().to_owned(),
        cover: item
            .get("thumbnail")
            .or_else(|| item.get("thumbnailRenderer"))
            .and_then(cover),
        explicit: item
            .get("badges")
            .or_else(|| item.get("subtitleBadges"))
            .is_some_and(|b| contains_str(b, EXPLICIT)),
        has_video_clip,
        set_video_id: extract_set_video_id(item),
        ..Entry::default()
    };

    let mut all_runs: Vec<&Value> = Vec::with_capacity(8);
    let mut credit_line = None;
    for (i, col) in col_iter.enumerate() {
        let rs = runs(col);
        let shown = if labelled && i == 0 {
            strip_label(rs)
        } else {
            rs
        };
        let line = join_runs(shown);
        if !line.is_empty() {
            if credit_line.is_none() {
                credit_line = Some(line.clone());
            }
            if !e.subtitle.is_empty() {
                e.subtitle.push_str(SEPARATOR);
            }
            e.subtitle.push_str(&line);
        }
        all_runs.extend(rs);
    }
    credits(all_runs.iter().copied(), &mut e);
    if e.artist.is_empty() && matches!(e.kind, Kind::Track | Kind::Album) {
        if let Some(line) = credit_line.as_deref() {
            e.artist = plain_credit(line, &e).unwrap_or_default();
        }
    }

    e.duration = item
        .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text")
        .and_then(|t| parse_duration(&text(t)))
        .or_else(|| all_runs.iter().find_map(|r| parse_duration(run_text(r))))
        .or_else(|| {
            if e.kind == Kind::Episode {
                all_runs
                    .iter()
                    .find_map(|r| parse_episode_duration(run_text(r)))
            } else {
                None
            }
        })
        .or_else(|| metadata_duration(&e.subtitle, e.kind))
        .unwrap_or(0);
    Some(e)
}

/// A podcast episode row (`musicMultiRowListItemRenderer`) on a podcast show page or browse shelf.
pub fn multi_row(item: &Value) -> Option<Entry> {
    let item = item.get("musicMultiRowListItemRenderer").unwrap_or(item);
    let title = item.get("title")?;
    let (mut kind, id) = main_target(item, runs(title))?;
    if kind == Kind::Track {
        kind = Kind::Episode;
    }
    let mut e = Entry {
        kind,
        id,
        title: text(title).trim().to_owned(),
        cover: item
            .get("thumbnail")
            .or_else(|| item.get("thumbnailRenderer"))
            .and_then(cover),
        explicit: item
            .get("badges")
            .or_else(|| item.get("subtitleBadges"))
            .is_some_and(|b| contains_str(b, EXPLICIT)),
        set_video_id: extract_set_video_id(item),
        ..Entry::default()
    };

    let second = item.get("secondTitle").map(runs).unwrap_or(&[]);
    let strap = item.get("straplineTextOne").map(runs).unwrap_or(&[]);
    let sub = item.get("subtitle").map(runs).unwrap_or(&[]);

    let mut all_runs: Vec<&Value> = Vec::with_capacity(second.len() + strap.len() + sub.len());
    all_runs.extend(second);
    all_runs.extend(strap);
    all_runs.extend(sub);
    credits(all_runs.iter().copied(), &mut e);

    let second_line = join_runs(second);
    let sub_line = join_runs(sub);
    if !second_line.is_empty() && !sub_line.is_empty() {
        e.subtitle = format!("{second_line}{SEPARATOR}{sub_line}");
    } else if !second_line.is_empty() {
        e.subtitle = second_line;
    } else {
        e.subtitle = sub_line;
    }

    let progress_dur = item
        .pointer("/playbackProgress/musicPlaybackProgressRenderer/durationText")
        .or_else(|| {
            item.pointer("/playbackProgress/musicPlaybackProgressRenderer/playbackProgressText")
        });

    e.duration = progress_dur
        .and_then(|d| {
            runs(d)
                .iter()
                .find_map(|r| parse_episode_duration(run_text(r)))
                .or_else(|| parse_episode_duration(&text(d)))
        })
        .or_else(|| {
            all_runs
                .iter()
                .find_map(|r| parse_episode_duration(run_text(r)))
        })
        .or_else(|| {
            e.subtitle
                .split(SEPARATOR)
                .find_map(|part| parse_episode_duration(part.trim()))
        })
        .unwrap_or(0);

    Some(e)
}

pub(super) fn any_list_item(r: &Value, labelled: bool) -> Option<Entry> {
    r.get("musicResponsiveListItemRenderer")
        .and_then(|i| list_item(i, labelled))
        .or_else(|| r.get("musicMultiRowListItemRenderer").and_then(multi_row))
}

/// A tile of a shelf (home, an artist's albums...).
pub fn two_row(item: &Value) -> Option<Entry> {
    let item = item.get("musicTwoRowItemRenderer").unwrap_or(item);
    let title = item.get("title")?;
    let (kind, id, has_video_clip) = main_target_with_clip(item, runs(title))?;
    let mut e = Entry {
        kind,
        id,
        title: text(title).trim().to_owned(),
        cover: item
            .get("thumbnailRenderer")
            .or_else(|| item.get("thumbnail"))
            .and_then(cover),
        explicit: item
            .get("subtitleBadges")
            .or_else(|| item.get("badges"))
            .is_some_and(|b| contains_str(b, EXPLICIT)),
        has_video_clip,
        ..Entry::default()
    };
    let sub = item.get("subtitle").map(runs).unwrap_or(&[]);
    e.subtitle = join_runs(sub);
    credits(sub, &mut e);
    if e.artist.is_empty() && matches!(e.kind, Kind::Track | Kind::Album) {
        e.artist = plain_credit(&e.subtitle, &e).unwrap_or_default();
    }
    e.duration = metadata_duration(&e.subtitle, e.kind).unwrap_or(0);
    Some(e)
}

/// The highlighted "top result" card of a search.
pub(super) fn card(card: &Value) -> Option<Entry> {
    let title = card.get("title")?;
    let (kind, id, has_video_clip) = main_target_with_clip(card, runs(title))?;
    let mut e = Entry {
        kind,
        id,
        title: text(title).trim().to_owned(),
        cover: card.get("thumbnail").and_then(cover),
        explicit: card
            .get("subtitleBadges")
            .or_else(|| card.get("badges"))
            .is_some_and(|b| contains_str(b, EXPLICIT)),
        has_video_clip,
        ..Entry::default()
    };
    let sub = strip_label(card.get("subtitle").map(runs).unwrap_or(&[]));
    e.subtitle = join_runs(sub);
    credits(sub, &mut e);
    e.duration = metadata_duration(&e.subtitle, e.kind).unwrap_or(0);
    if e.artist.is_empty() && matches!(e.kind, Kind::Track | Kind::Album) {
        e.artist = plain_credit(&e.subtitle, &e).unwrap_or_default();
    }
    Some(e)
}
