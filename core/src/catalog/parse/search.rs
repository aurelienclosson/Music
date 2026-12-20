//! InnerTube search response and query autocomplete suggestion parsers.
//!
//! Deduplicates results by `(kind, id)`, attributes uncredited songs nested under an artist top
//! card back to that artist, and backfills missing top-card metadata from matching list rows.

use serde_json::Value;

use crate::catalog::model::{ArtistRef, Entry, Kind, SearchResults};

use super::items::{card, list_item, multi_row, two_row};
use super::navigation::{find_all, find_key, text};

pub fn search(v: &Value) -> SearchResults {
    let card_node = find_key(v, "musicCardShelfRenderer");
    let mut top = card_node.and_then(card);

    // The songs listed under an artist's card only show a duration: they are that artist's.
    let mut items = Vec::new();
    if let Some(node) = card_node {
        find_all(node, "musicResponsiveListItemRenderer", &mut items);
    }
    let mut from_card: Vec<Entry> = items.drain(..).filter_map(|i| list_item(i, true)).collect();
    if let Some(artist) = top.as_ref().filter(|t| t.kind == Kind::Artist) {
        for e in from_card
            .iter_mut()
            .filter(|e| e.kind == Kind::Track && e.artist.is_empty())
        {
            e.artist = artist.title.clone();
            e.artist_id = Some(artist.id.clone());
            e.artists = vec![ArtistRef {
                name: artist.title.clone(),
                id: artist.id.clone(),
            }];
        }
    }

    find_all(v, "musicResponsiveListItemRenderer", &mut items);
    let mut multi_items = Vec::new();
    find_all(v, "musicMultiRowListItemRenderer", &mut multi_items);
    let mut two_row_items = Vec::new();
    find_all(v, "musicTwoRowItemRenderer", &mut two_row_items);

    let mut entries: Vec<Entry> = Vec::new();
    for e in from_card
        .into_iter()
        .chain(items.into_iter().filter_map(|i| list_item(i, true)))
        .chain(multi_items.into_iter().filter_map(multi_row))
        .chain(two_row_items.into_iter().filter_map(two_row))
    {
        if !entries.iter().any(|x| x.kind == e.kind && x.id == e.id) {
            entries.push(e);
        }
    }

    if let Some(ref mut top_entry) = top {
        if let Some(matching) = entries
            .iter()
            .find(|e| e.kind == top_entry.kind && e.id == top_entry.id)
        {
            if top_entry.artist.is_empty() {
                top_entry.artist = matching.artist.clone();
            }
            if top_entry.artist_id.is_none() {
                top_entry.artist_id = matching.artist_id.clone();
            }
            if top_entry.artists.is_empty() {
                top_entry.artists = matching.artists.clone();
            }
            if top_entry.album.is_empty() {
                top_entry.album = matching.album.clone();
            }
            if top_entry.album_id.is_none() {
                top_entry.album_id = matching.album_id.clone();
            }
            if top_entry.duration == 0 {
                top_entry.duration = matching.duration;
            }
            if !top_entry.explicit && matching.explicit {
                top_entry.explicit = true;
            }
            if !top_entry.has_video_clip && matching.has_video_clip {
                top_entry.has_video_clip = true;
            }
        }
    }

    SearchResults { top, entries }
}

pub fn suggestions(v: &Value) -> Vec<String> {
    let mut found = Vec::new();
    find_all(v, "searchSuggestionRenderer", &mut found);
    let mut out: Vec<String> = Vec::new();
    for s in found {
        let q = s
            .get("suggestion")
            .map(text)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if !q.is_empty() && !out.contains(&q) {
            out.push(q);
        }
    }
    out
}
