//! Low-level InnerTube JSON AST traversal, endpoint navigation classification, duration and play
//! count parsing, and artist/album credit extraction.
//!
//! Invariants:
//! - Item classification derives strictly from endpoint targets (`browseEndpoint`, `watchEndpoint`,
//!   `watchPlaylistEndpoint`) and never from localized text labels.
//! - Numeric artist names (e.g. `"50 Cent"`, `"2 Chainz"`, `"100 gecs"`, `"1991"`) are preserved
//!   by requiring a recognized scale or metric token in [`is_stat`].

use serde_json::Value;

use crate::catalog::model::{ArtistRef, Entry, Kind};

pub(super) const SEPARATOR: &str = " \u{2022} ";
pub(super) const EXPLICIT: &str = "MUSIC_EXPLICIT_BADGE";

pub(super) fn runs(text: &Value) -> &[Value] {
    text.get("runs")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub(super) fn run_text(run: &Value) -> &str {
    run.get("text").and_then(Value::as_str).unwrap_or("")
}

pub(super) fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Normalizes Unicode narrow/non-breaking/thin/figure spaces into ASCII `' '` and strips
/// zero-width spaces / BOM so bundled static fonts never render missing-glyph boxes.
pub fn sanitize_unicode_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{202F}' | '\u{00A0}' | '\u{2009}' | '\u{200A}' | '\u{2007}' | '\u{2008}' => {
                out.push(' ');
            }
            '\u{200B}' | '\u{FEFF}' => {}
            _ => out.push(c),
        }
    }
    out
}

pub(super) fn text(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return sanitize_unicode_spaces(s);
    }
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        return sanitize_unicode_spaces(s);
    }
    let joined: String = runs(v).iter().map(run_text).collect();
    sanitize_unicode_spaces(&joined)
}

pub(super) fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|child| find_key(child, key))),
        Value::Array(items) => items.iter().find_map(|child| find_key(child, key)),
        _ => None,
    }
}

/// Every value stored under `key`, in document order. It does not look inside what it finds.
pub fn find_all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == key {
                    out.push(child);
                } else {
                    find_all(child, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|child| find_all(child, key, out)),
        _ => {}
    }
}

pub(super) fn contains_str(v: &Value, needle: &str) -> bool {
    match v {
        Value::String(s) => s == needle,
        Value::Object(map) => map.values().any(|c| contains_str(c, needle)),
        Value::Array(items) => items.iter().any(|c| contains_str(c, needle)),
        _ => false,
    }
}

/// The largest picture found in `v`.
pub(super) fn cover(v: &Value) -> Option<String> {
    let thumbs = find_key(v, "thumbnails")?.as_array()?;
    thumbs
        .iter()
        .filter_map(|t| {
            Some((
                t.get("width").and_then(Value::as_u64).unwrap_or(0),
                t.get("url")?.as_str()?,
            ))
        })
        .max_by_key(|(width, _)| *width)
        .map(|(_, url)| url.to_owned())
}

pub(super) enum Nav<'a> {
    Browse { id: &'a str, page: &'a str },
    Watch { video: &'a str, music_video_type: &'a str },
    Playlist(&'a str),
    None,
}

fn s(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("")
}

pub(super) fn nav(endpoint: &Value) -> Nav<'_> {
    if let Some(b) = endpoint.get("browseEndpoint") {
        let page = b.pointer(
            "/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType",
        );
        return Nav::Browse {
            id: s(b.get("browseId")),
            page: s(page),
        };
    }
    if let Some(w) = endpoint.get("watchEndpoint") {
        let video = s(w.get("videoId"));
        if video.is_empty() {
            return Nav::Playlist(s(w.get("playlistId")));
        }
        let kind = w.pointer(
            "/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType",
        );
        return Nav::Watch {
            video,
            music_video_type: s(kind),
        };
    }
    if let Some(p) = endpoint.get("watchPlaylistEndpoint") {
        let video = s(p.get("videoId"));
        if !video.is_empty() {
            let kind = p.pointer(
                "/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType",
            );
            return Nav::Watch {
                video,
                music_video_type: s(kind),
            };
        }
        return Nav::Playlist(s(p.get("playlistId")));
    }
    if let Some(video) = endpoint
        .get("videoId")
        .and_then(Value::as_str)
        .filter(|v| is_valid_id(v))
    {
        let kind = endpoint.pointer(
            "/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType",
        );
        return Nav::Watch {
            video,
            music_video_type: s(kind),
        };
    }
    Nav::None
}

/// Returns `true` strictly when `music_video_type` represents a genuine video clip
/// (`OMV`, `UGC`, or `OFFICIAL_SOURCE_MUSIC`), never an audio-only Art Track (`ATV`),
/// user-uploaded locker track (`PRIVATELY_OWNED_TRACK`), or podcast/non-music audio.
pub(crate) fn is_genuine_music_video_type(music_video_type: &str) -> bool {
    matches!(
        music_video_type.trim(),
        "MUSIC_VIDEO_TYPE_OMV"
            | "MUSIC_VIDEO_TYPE_UGC"
            | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC"
    )
}

/// Checks whether a renderer explicitly carries a linked counterpart `videoId`.
pub(super) fn item_has_counterpart_clip(item: &Value) -> bool {
    item.pointer("/counterpart/0/counterpartRenderer/playlistPanelVideoRenderer/videoId")
        .or_else(|| {
            find_key(item, "counterpartRenderer")
                .and_then(|c| c.pointer("/playlistPanelVideoRenderer/videoId"))
        })
        .and_then(Value::as_str)
        .is_some_and(is_valid_id)
}

/// What an endpoint opens or plays, with which id, and whether the endpoint itself is a video clip.
fn classify_with_clip(n: Nav<'_>) -> Option<(Kind, String, bool)> {
    match n {
        Nav::Browse { id, page } if !id.is_empty() => {
            if (page.contains("NON_MUSIC_AUDIO") || id.starts_with("MPED"))
                && id
                    .strip_prefix("MPED")
                    .is_some_and(|v| !v.is_empty() && is_valid_id(v))
            {
                return Some((
                    Kind::Episode,
                    id.strip_prefix("MPED").unwrap_or(id).to_owned(),
                    false,
                ));
            }
            let had_vl = id.starts_with("VL");
            let bare = crate::ytm::strip_vl_prefix(id);
            if bare.is_empty() {
                return None;
            }
            let kind = if page.ends_with("_ALBUM") || bare.starts_with("MPREb_") {
                Kind::Album
            } else if page.ends_with("ARTIST") {
                Kind::Artist
            } else if page.ends_with("USER_CHANNEL") {
                Kind::Profile
            } else if page.contains("PODCAST_SHOW") || bare.starts_with("MPSP") {
                Kind::Podcast
            } else if page.ends_with("_PLAYLIST")
                || page.contains("PLAYLIST")
                || had_vl
                || bare.starts_with("PL")
                || bare.starts_with("OLAK")
                || bare.starts_with("RD")
                || matches!(bare, "LM" | "SE")
            {
                Kind::Playlist
            } else {
                Kind::Other
            };
            let resolved_id = if matches!(kind, Kind::Album | Kind::Playlist | Kind::Podcast) {
                bare.to_owned()
            } else {
                id.to_owned()
            };
            Some((kind, resolved_id, false))
        }
        Nav::Watch {
            video,
            music_video_type,
        } if !video.is_empty() => {
            let kind = if music_video_type.contains("PODCAST_EPISODE")
                || music_video_type.contains("NON_MUSIC_AUDIO")
            {
                Kind::Episode
            } else {
                Kind::Track
            };
            let is_clip = kind == Kind::Track && is_genuine_music_video_type(music_video_type);
            Some((kind, video.to_owned(), is_clip))
        }
        Nav::Playlist(id) if !id.is_empty() => {
            let bare = crate::ytm::strip_vl_prefix(id);
            (!bare.is_empty()).then(|| (Kind::Playlist, bare.to_owned(), false))
        }
        _ => None,
    }
}

fn target_with_clip(endpoint: &Value) -> Option<(Kind, String, bool)> {
    classify_with_clip(nav(endpoint))
}

/// Where an item leads, along with whether InnerTube metadata marks it as having a video clip.
pub(super) fn main_target_with_clip(
    item: &Value,
    title_runs: &[Value],
) -> Option<(Kind, String, bool)> {
    let title_t = title_runs
        .iter()
        .find_map(|r| r.get("navigationEndpoint").and_then(target_with_clip))
        .or_else(|| item.get("navigationEndpoint").and_then(target_with_clip));

    let play_t = || {
        item.get("onTap")
            .and_then(target_with_clip)
            .or_else(|| find_key(item, "playNavigationEndpoint").and_then(target_with_clip))
            .or_else(|| find_key(item, "watchEndpoint").and_then(target_with_clip))
            .or_else(|| find_key(item, "command").and_then(target_with_clip))
            .or_else(|| {
                item.pointer("/playlistItemData/videoId")
                    .and_then(Value::as_str)
                    .filter(|v| is_valid_id(v))
                    .map(|v| (Kind::Track, v.to_owned(), false))
            })
            .or_else(|| {
                find_key(item, "playlistItemData")
                    .and_then(|p| p.get("videoId"))
                    .and_then(Value::as_str)
                    .filter(|v| is_valid_id(v))
                    .map(|v| (Kind::Track, v.to_owned(), false))
            })
            .or_else(|| {
                find_key(item, "videoId")
                    .and_then(Value::as_str)
                    .filter(|v| is_valid_id(v))
                    .map(|v| (Kind::Track, v.to_owned(), false))
            })
    };

    let resolved = match title_t {
        Some((Kind::Other, _, _)) => play_t().or(title_t),
        Some((Kind::Episode, ref ep_id, _)) => {
            if let Some((_, vid, _)) =
                play_t().filter(|(k, _, _)| matches!(k, Kind::Track | Kind::Episode))
            {
                Some((Kind::Episode, vid, false))
            } else {
                Some((Kind::Episode, ep_id.clone(), false))
            }
        }
        Some((Kind::Track, vid, clip)) => {
            let play_clip = play_t()
                .filter(|(k, id, _)| *k == Kind::Track && id == &vid)
                .is_some_and(|(_, _, c)| c);
            Some((Kind::Track, vid, clip || play_clip))
        }
        Some(valid) => Some(valid),
        None => play_t(),
    }?;

    let has_clip =
        resolved.0 == Kind::Track && (resolved.2 || item_has_counterpart_clip(item));
    Some((resolved.0, resolved.1, has_clip))
}

/// Where an item leads: its title, then the item itself, then its play button, command, or video ID.
pub(super) fn main_target(item: &Value, title_runs: &[Value]) -> Option<(Kind, String)> {
    main_target_with_clip(item, title_runs).map(|(k, id, _)| (k, id))
}

pub fn fix_comma_spacing(s: &str) -> String {
    if !s.contains(',') {
        return s.to_owned();
    }
    let mut res = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    let mut prev_digit = false;
    while let Some(c) = chars.next() {
        res.push(c);
        if c == ',' {
            if let Some(&next) = chars.peek() {
                if !next.is_whitespace() && !(prev_digit && next.is_ascii_digit()) {
                    res.push(' ');
                }
            }
        }
        prev_digit = c.is_ascii_digit();
    }
    res
}

/// Fills in the artist(s) and the album from the links among `runs`.
pub(super) fn credits<'a>(runs: impl IntoIterator<Item = &'a Value>, e: &mut Entry) {
    let mut names: Vec<String> = Vec::new();
    let mut podcast_show: Option<(String, &str)> = None;
    for run in runs {
        let Some(Nav::Browse { id, page }) = run.get("navigationEndpoint").map(nav) else {
            continue;
        };
        if page.ends_with("ARTIST") || page.ends_with("USER_CHANNEL") || id.starts_with("UC") {
            e.artist_id.get_or_insert_with(|| id.to_owned());
            if !e.artists.iter().any(|a| a.id == id) {
                let sanitized = sanitize_unicode_spaces(run_text(run));
                let trimmed = sanitized.trim();
                if !trimmed.is_empty() {
                    names.push(trimmed.to_owned());
                    e.artists.push(ArtistRef {
                        name: fix_comma_spacing(trimmed),
                        id: id.to_owned(),
                    });
                }
            }
        } else if page.ends_with("_ALBUM") && e.album.is_empty() {
            e.album = sanitize_unicode_spaces(run_text(run)).trim().to_owned();
            e.album_id = Some(id.to_owned());
        } else if page.contains("PODCAST_SHOW") || id.starts_with("MPSP") {
            let show_name = sanitize_unicode_spaces(run_text(run)).trim().to_owned();
            if !show_name.is_empty() {
                if e.album.is_empty() {
                    e.album = show_name.clone();
                    e.album_id = Some(id.to_owned());
                }
                podcast_show.get_or_insert((show_name, id));
            }
        }
    }
    if !names.is_empty() {
        e.artist = fix_comma_spacing(&names.join(", "));
    } else if e.artist.is_empty() {
        if let Some((show_name, _)) = podcast_show {
            e.artist = fix_comma_spacing(&show_name);
        }
    }
}

/// `4:02` or `1:02:03` in seconds.
pub(super) fn parse_duration(s: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut parts = 0;
    for part in s.trim().split(':') {
        if part.is_empty()
            || part.len() > 2
            || !part.bytes().all(|b| b.is_ascii_digit())
            || parts == 3
        {
            return None;
        }
        let value = part.parse::<u32>().ok()?;
        if parts > 0 && value >= 60 {
            return None;
        }
        total = total * 60 + value;
        parts += 1;
    }
    (parts >= 2).then_some(total)
}

/// Parses podcast episode durations formatted as `"48 min"`, `"1 h 12 min"`, `"1 hr 20 min"`,
/// `"45m"`, or `mm:ss`.
pub(super) fn parse_episode_duration(s: &str) -> Option<u32> {
    if let Some(d) = parse_duration(s) {
        return Some(d);
    }
    let cleaned = s.trim().to_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    let mut tokens = Vec::new();
    let mut cur_num = String::new();
    let mut cur_unit = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() {
            if !cur_unit.is_empty() {
                tokens.push((cur_num.clone(), cur_unit.clone()));
                cur_num.clear();
                cur_unit.clear();
            }
            cur_num.push(ch);
        } else if ch.is_alphabetic() {
            if cur_num.is_empty() {
                return None;
            }
            cur_unit.push(ch);
        } else if ch.is_whitespace() || ch == '\u{a0}' || ch == '\u{202f}' {
            if !cur_num.is_empty() && !cur_unit.is_empty() {
                tokens.push((cur_num.clone(), cur_unit.clone()));
                cur_num.clear();
                cur_unit.clear();
            }
        } else {
            return None;
        }
    }
    if !cur_num.is_empty() && !cur_unit.is_empty() {
        tokens.push((cur_num, cur_unit));
    } else if !cur_num.is_empty() || !cur_unit.is_empty() {
        return None;
    }
    if tokens.is_empty() {
        return None;
    }
    let mut total = 0u32;
    for (num_s, unit) in tokens {
        let val = num_s.parse::<u32>().ok()?;
        match unit.as_str() {
            "h" | "hr" | "hrs" | "heure" | "heures" | "hour" | "hours" => total += val * 3600,
            "m" | "min" | "mins" | "minute" | "minutes" => total += val * 60,
            "s" | "sec" | "secs" | "seconde" | "secondes" | "second" | "seconds" => total += val,
            _ => return None,
        }
    }
    (total > 0).then_some(total)
}

/// Search results start their second line with a label ("Album", "Song"...) and a separator, in the
/// user's language. It is dropped: what the entry is comes from its target.
pub(super) fn strip_label(rs: &[Value]) -> &[Value] {
    let mut start = 0;
    if rs
        .first()
        .is_some_and(|r| r.get("navigationEndpoint").is_none())
    {
        start = 1;
        if rs.get(1).is_some_and(|r| run_text(r).trim() == "\u{2022}") {
            start = 2;
        }
    }
    &rs[start..]
}

pub(super) fn join_runs(rs: &[Value]) -> String {
    let joined: String = rs.iter().map(run_text).collect();
    let cleaned = sanitize_unicode_spaces(&joined);
    fix_comma_spacing(cleaned.trim())
}

/// Plain credits can occur without browse endpoints (notably in Quick picks). Only the first
/// metadata segment can be a credit: later segments contain counts, album titles and durations.
pub(super) fn plain_credit(metadata: &str, entry: &Entry) -> Option<String> {
    let first = metadata.split('\u{2022}').next()?.trim();
    // An album tile with a bare four-digit subtitle gives its release year. In a track's
    // credit position, however, "1991" may be an artist, as may a name matching title/album.
    let year = entry.kind == Kind::Album
        && metadata.trim() == first
        && first.len() == 4
        && first.bytes().all(|b| b.is_ascii_digit());
    if first.is_empty() || year || is_stat(first) || parse_duration(first).is_some() {
        return None;
    }
    Some(fix_comma_spacing(first))
}

pub(super) fn metadata_duration(metadata: &str, kind: Kind) -> Option<u32> {
    metadata.split('\u{2022}').find_map(|part| {
        if kind == Kind::Episode {
            parse_episode_duration(part.trim())
        } else {
            parse_duration(part.trim())
        }
    })
}

/// A play, view, stream, listener or subscriber count written in place of a credit:
/// `"1.8M plays"`, `"25K plays"`, `"<1K plays"`, `"259 k lectures"`, `"1,2 M de vues"`,
/// `"850 plays"`, `"1 play"`. A known numeric scale or metric is required so numeric artist names
/// such as `"50 Cent"`, `"2 Chainz"`, `"100 gecs"`, `"1K Phew"`, or `"1991"` stay intact.
pub fn is_stat(part: &str) -> bool {
    let p = part.trim();
    if p.is_empty() {
        return false;
    }
    let raw_words: Vec<&str> = p.split_whitespace().collect();
    if raw_words.len() < 2 {
        return false;
    }
    let words = if raw_words[0] == "<" {
        if raw_words.len() < 3 {
            return false;
        }
        &raw_words[1..]
    } else {
        &raw_words[..]
    };

    let numeric = |word: &str| {
        let w = word.trim_start_matches('<').trim_end_matches('+');
        !w.is_empty()
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '.'))
    };
    let is_scale = |token: &str| {
        matches!(
            token.trim_end_matches('.').to_ascii_lowercase().as_str(),
            "k" | "m" | "b" | "t" | "mn" | "md" | "mio" | "mrd" | "mil"
        )
    };
    let compact_num_scale = |word: &str| {
        let w = word.trim_start_matches('<').trim_end_matches('+');
        let Some(split) = w
            .char_indices()
            .find(|&(_, c)| !(c.is_ascii_digit() || matches!(c, ',' | '.')))
            .map(|(idx, _)| idx)
        else {
            return false;
        };
        let (num_part, scale_part) = w.split_at(split);
        !num_part.is_empty()
            && num_part.chars().any(|c| c.is_ascii_digit())
            && is_scale(scale_part)
    };
    let is_metric = |word: &str| {
        let lower = word.to_lowercase();
        let bare = lower
            .strip_prefix("d'")
            .or_else(|| lower.strip_prefix("d\u{2019}"))
            .unwrap_or(&lower);
        matches!(
            bare,
            "play"
                | "plays"
                | "view"
                | "views"
                | "stream"
                | "streams"
                | "lecture"
                | "lectures"
                | "vue"
                | "vues"
                | "abonné"
                | "abonnés"
                | "subscriber"
                | "subscribers"
                | "listener"
                | "listeners"
                | "auditeur"
                | "auditeurs"
                | "audience"
                | "reproducción"
                | "reproducciones"
                | "visualización"
                | "visualizaciones"
                | "visualização"
                | "visualizações"
                | "aufruf"
                | "aufrufe"
                | "wiedergabe"
                | "wiedergaben"
                | "visualizzazione"
                | "visualizzazioni"
                | "riproduzione"
                | "riproduzioni"
        )
    };

    // Compact "<num><scale> <metric>" (e.g. "1.8M plays", "25K plays", "<1K plays",
    // "1,8M de lectures", "1.5M monthly listeners").
    if compact_num_scale(words[0]) {
        return words[1..].iter().any(|word| is_metric(word));
    }

    // Space-separated "<num> <scale> ..." (e.g. "9 M", "259 k lectures", "1,2 M views",
    // "1,8 M de lectures", "1,5 M d'abonnés").
    // A scale is a metadata token, not an arbitrary word after a number: "50 Cent" and "2 Chainz"
    // stay intact.
    if numeric(words[0]) && is_scale(words[1]) {
        return true;
    }

    // Plain integer (possibly space-grouped: "850 plays", "1 play", "1 200 lectures") + metric.
    words[..words.len() - 1].iter().all(|word| numeric(word)) && is_metric(words[words.len() - 1])
}
