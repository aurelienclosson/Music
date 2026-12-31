//! Expanded InnerTube page header parser supporting standard YouTube Music header renderers,
//! editable playlist headers (`musicEditablePlaylistDetailHeaderRenderer` + `editHeader`),
//! `musicHeaderRenderer`, `pageHeaderViewModel`, and guarded `microformatDataRenderer` fallbacks.

use serde_json::Value;

use crate::catalog::model::{Entry, Header};
use crate::ytm::strip_vl_prefix;

use super::navigation::{
    cover, credits, find_all, find_key, fix_comma_spacing, is_stat, is_valid_id, parse_duration,
    runs, sanitize_unicode_spaces, text, SEPARATOR,
};
use super::playlist::playlist_order;

const STANDARD_HEADER_KEYS: [&str; 4] = [
    "musicResponsiveHeaderRenderer",
    "musicImmersiveHeaderRenderer",
    "musicDetailHeaderRenderer",
    "musicVisualHeaderRenderer",
];

const EDITABLE_INNER_HEADER_KEYS: [&str; 5] = [
    "musicResponsiveHeaderRenderer",
    "musicImmersiveHeaderRenderer",
    "musicDetailHeaderRenderer",
    "musicVisualHeaderRenderer",
    "musicHeaderRenderer",
];

fn like_playlist_id(endpoint: &Value) -> Option<&str> {
    endpoint
        .pointer("/likeEndpoint/target/playlistId")
        .and_then(Value::as_str)
        .map(strip_vl_prefix)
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
            .map(strip_vl_prefix)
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
    let raw = h
        .get("straplineTextOne")
        .map(text)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            h.pointer("/facepile/avatarStackViewModel/text/content")
                .and_then(Value::as_str)
                .map(sanitize_unicode_spaces)
                .filter(|s| !s.trim().is_empty())
        })?;
    let cleaned = sanitize_unicode_spaces(&raw);
    let trimmed = cleaned.trim();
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

fn cover_or_sources(v: &Value) -> Option<String> {
    if let Some(url) = cover(v) {
        return Some(url);
    }
    let sources = find_key(v, "sources")?.as_array()?;
    sources
        .iter()
        .filter_map(|s| {
            let url = s.get("url")?.as_str()?;
            if url.is_empty() {
                return None;
            }
            let width = s.get("width").and_then(Value::as_u64).unwrap_or(0);
            Some((width, url))
        })
        .max_by_key(|(w, _)| *w)
        .map(|(_, u)| u.to_owned())
}

/// Filters out YouTube Music edit-field placeholder prompts (`"Description"`,
/// `"Ajouter une description"`, `"Add a description"`, `"Aucune description"`, etc.)
/// and generic SEO microformat boilerplate so empty collections never show fake descriptions.
pub(crate) fn sanitize_header_description(raw: &str) -> String {
    let cleaned = sanitize_unicode_spaces(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed
        .to_lowercase()
        .replace(['é', 'è', 'ê'], "e")
        .replace('à', "a")
        .replace('’', "'");
    let stripped = lower.trim_matches(|c: char| matches!(c, '.' | '…' | ':' | '-' | ' '));
    const PLACEHOLDERS: &[&str] = &[
        "description",
        "ajouter une description",
        "ajoutez une description",
        "add a description",
        "add description",
        "aucune description",
        "no description",
        "pas de description",
        "saisissez une description",
        "saisir une description",
        "enter a description",
        "enter description",
        "modifier la description",
        "edit description",
        "cliquez pour ajouter une description",
        "click to add a description",
        "tapez une description",
        "type a description",
        "ecrire une description",
        "write a description",
        "description de la playlist",
        "playlist description",
        "ajouter une description a la playlist",
        "add a playlist description",
    ];
    if PLACEHOLDERS.contains(&stripped) {
        return String::new();
    }
    if lower.starts_with("with the youtube music app")
        || lower.starts_with("avec l'application youtube music")
        || lower.starts_with("profitez des videos et de la musique que vous aimez")
        || lower.starts_with("enjoy the videos and music you love")
        || lower.starts_with("partagez vos videos avec vos amis")
        || lower.starts_with("share your videos with friends")
        || (lower.starts_with("ecoutez ") && lower.contains(" sur youtube music"))
        || (lower.starts_with("listen to ") && lower.contains(" on youtube music"))
    {
        return String::new();
    }
    trimmed.to_owned()
}

fn header_subscriber_stats(h: &Value) -> String {
    if let Some(m) = h.get("monthlyListenerCount").map(text) {
        let trimmed = m.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Some(btn) = find_key(h, "subscribeButtonRenderer") {
        for key in ["longSubscriberCountText", "shortSubscriberCountText"] {
            if let Some(val) = btn.get(key).map(text) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_owned();
                }
            }
        }
    }
    String::new()
}

fn build_standard_header(h: &Value, root: &Value) -> Header {
    let sub = h.get("subtitle");
    let description = h
        .pointer("/description/musicDescriptionShelfRenderer/description")
        .or_else(|| h.get("description"))
        .or_else(|| {
            find_key(root, "musicDescriptionShelfRenderer").and_then(|s| s.get("description"))
        });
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
    let second_sub = h
        .get("secondSubtitle")
        .map(text)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let stats = if second_sub.is_empty() {
        header_subscriber_stats(h)
    } else {
        second_sub
    };
    Header {
        title: h
            .get("title")
            .map(text)
            .unwrap_or_default()
            .trim()
            .to_owned(),
        subtitle: sub.map(text).unwrap_or_default().trim().to_owned(),
        description: sanitize_header_description(&description.map(text).unwrap_or_default()),
        cover: h
            .get("thumbnail")
            .or_else(|| h.get("foregroundThumbnail"))
            .or_else(|| h.get("thumbnailRenderer"))
            .and_then(cover_or_sources),
        artist: who.artist,
        artist_id: who.artist_id,
        stats,
        order: playlist_order(root),
        audio_playlist_id: header_audio_playlist_id(h),
        in_library: header_in_library(h),
        subscribed: header_subscribed(h),
    }
}

fn first_non_empty_text(node: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        let t = node.get(*k).map(text)?;
        let trimmed = t.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    })
}

fn apply_edit_header_fallback(hdr: &mut Header, edit: &Value) {
    if hdr.title.is_empty() {
        if let Some(t) = first_non_empty_text(edit, &["title", "editTitle"]) {
            hdr.title = t;
        }
    }
    if hdr.description.is_empty() {
        if let Some(d) = first_non_empty_text(edit, &["description", "editDescription"]) {
            let cleaned = sanitize_header_description(&d);
            if !cleaned.is_empty() {
                hdr.description = cleaned;
            }
        }
    }
    if hdr.cover.is_none() {
        hdr.cover = edit
            .get("thumbnail")
            .or_else(|| edit.get("thumbnailRenderer"))
            .and_then(cover_or_sources);
    }
}

fn strip_youtube_music_suffix(raw: &str) -> &str {
    let trimmed_end = raw.trim_end();
    const SUFFIX: &str = "youtube music";
    if trimmed_end.len() >= SUFFIX.len() {
        let split = trimmed_end.len() - SUFFIX.len();
        if trimmed_end.is_char_boundary(split)
            && trimmed_end[split..].eq_ignore_ascii_case(SUFFIX)
        {
            let before = trimmed_end[..split].trim_end();
            if before.is_empty() {
                return "";
            }
            if let Some(prefix) = before
                .strip_suffix('-')
                .or_else(|| before.strip_suffix('\u{2013}'))
                .or_else(|| before.strip_suffix('\u{2014}'))
            {
                return prefix.trim();
            }
        }
    }
    trimmed_end.trim()
}

fn microformat_header(v: &Value) -> Option<Header> {
    let mf = v
        .pointer("/microformat/microformatDataRenderer")
        .or_else(|| find_key(v, "microformatDataRenderer"))?;
    let raw_title = mf.get("title").map(text).unwrap_or_default();
    let stripped = strip_youtube_music_suffix(&raw_title);
    let only_punct_or_dashes = stripped
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '-' | '\u{2013}' | '\u{2014}' | '|' | '•' | ':'));
    // Guard against `{"noindex": true}` stubs, generic site titles, and dash-only remnants.
    if stripped.is_empty()
        || only_punct_or_dashes
        || stripped.eq_ignore_ascii_case("YouTube Music")
    {
        return None;
    }
    Some(Header {
        title: stripped.to_owned(),
        description: sanitize_header_description(
            &mf.get("description").map(text).unwrap_or_default(),
        ),
        cover: mf.get("thumbnail").and_then(cover_or_sources),
        order: playlist_order(v),
        ..Header::default()
    })
}

fn backfill_from_microformat(hdr: &mut Header, root: &Value) {
    if !hdr.title.is_empty() && hdr.cover.is_some() {
        return;
    }
    if let Some(mf) = microformat_header(root) {
        if hdr.title.is_empty() {
            hdr.title = mf.title;
        }
        if hdr.cover.is_none() {
            hdr.cover = mf.cover;
        }
        if hdr.description.is_empty() {
            hdr.description = mf.description;
        }
    }
}

fn page_header_view_model(v: &Value) -> Option<Header> {
    let renderer = find_key(v, "pageHeaderRenderer");
    let vm = renderer
        .and_then(|r| r.pointer("/content/pageHeaderViewModel"))
        .or_else(|| find_key(v, "pageHeaderViewModel"))?;

    let title = vm
        .pointer("/title/dynamicTextViewModel/text/content")
        .and_then(Value::as_str)
        .map(sanitize_unicode_spaces)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            vm.get("title")
                .map(text)
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            renderer
                .and_then(|r| r.get("pageTitle"))
                .map(text)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_default();
    let title = title.trim().to_owned();
    if title.is_empty() {
        return None;
    }

    let raw_description = vm
        .pointer("/description/descriptionPreviewViewModel/description/content")
        .and_then(Value::as_str)
        .map(sanitize_unicode_spaces)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            vm.get("description")
                .map(text)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_default();
    let description = sanitize_header_description(&raw_description);

    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(rows) = vm
        .pointer("/metadata/contentMetadataViewModel/metadataRows")
        .and_then(Value::as_array)
    {
        for row in rows {
            if let Some(parts) = row.get("metadataParts").and_then(Value::as_array) {
                for part in parts {
                    if let Some(raw) = part.pointer("/text/content").and_then(Value::as_str) {
                        let cleaned = sanitize_unicode_spaces(raw);
                        let trimmed = cleaned.trim();
                        if !trimmed.is_empty() {
                            meta_parts.push(trimmed.to_owned());
                        }
                    }
                }
            }
        }
    }

    let cover = vm
        .get("heroImage")
        .or_else(|| vm.get("image"))
        .or_else(|| vm.get("thumbnail"))
        .and_then(cover_or_sources);

    Some(Header {
        title,
        subtitle: meta_parts.join(SEPARATOR),
        description,
        cover,
        order: playlist_order(v),
        audio_playlist_id: header_audio_playlist_id(vm),
        in_library: header_in_library(vm),
        subscribed: header_subscribed(vm),
        ..Header::default()
    })
}

pub(super) fn header(v: &Value) -> Option<Header> {
    if let Some(editable) = find_key(v, "musicEditablePlaylistDetailHeaderRenderer") {
        let edit_renderer = editable
            .pointer("/editHeader/musicPlaylistEditHeaderRenderer")
            .or_else(|| find_key(editable, "musicPlaylistEditHeaderRenderer"));
        let inner_root = editable.get("header").unwrap_or(editable);
        if let Some(h) = EDITABLE_INNER_HEADER_KEYS
            .iter()
            .find_map(|k| find_key(inner_root, k))
        {
            let mut hdr = build_standard_header(h, v);
            if let Some(edit) = edit_renderer {
                apply_edit_header_fallback(&mut hdr, edit);
            }
            if hdr.audio_playlist_id.is_none() {
                hdr.audio_playlist_id = header_audio_playlist_id(editable);
            }
            if hdr.in_library.is_none() {
                hdr.in_library = header_in_library(editable);
            }
            backfill_from_microformat(&mut hdr, v);
            return Some(hdr);
        }
        if let Some(edit) = edit_renderer {
            let mut hdr = Header {
                order: playlist_order(v),
                audio_playlist_id: header_audio_playlist_id(editable),
                in_library: header_in_library(editable),
                subscribed: header_subscribed(editable),
                ..Header::default()
            };
            apply_edit_header_fallback(&mut hdr, edit);
            backfill_from_microformat(&mut hdr, v);
            if !hdr.title.is_empty() {
                return Some(hdr);
            }
        }
    }

    if let Some(h) = STANDARD_HEADER_KEYS.iter().find_map(|k| find_key(v, k)) {
        let mut hdr = build_standard_header(h, v);
        backfill_from_microformat(&mut hdr, v);
        return Some(hdr);
    }

    if let Some(h) = v
        .pointer("/header/musicHeaderRenderer")
        .or_else(|| find_key(v, "musicHeaderRenderer"))
    {
        let mut hdr = build_standard_header(h, v);
        backfill_from_microformat(&mut hdr, v);
        if !hdr.title.is_empty() || hdr.cover.is_some() {
            return Some(hdr);
        }
    }

    if let Some(mut hdr) = page_header_view_model(v) {
        backfill_from_microformat(&mut hdr, v);
        return Some(hdr);
    }

    microformat_header(v)
}
