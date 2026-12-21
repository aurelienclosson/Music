//! Lyrics extraction (timed iOS cues & plain web lyrics) and video clip counterpart matching from
//! InnerTube `next` and `browse` responses.
//!
//! Invariants:
//! - [`pick_clip`] rejects lyric videos, live versions, covers, remixes, slowed/nightcore edits,
//!   and mismatched durations unless the song's own title contains the excluded keyword.

use serde_json::Value;

use crate::catalog::model::{Entry, Kind, LyricLine, Lyrics};

use super::navigation::{
    find_all, find_key, is_genuine_music_video_type, parse_duration, sanitize_unicode_spaces, text,
};

/// The browse id of the lyrics tab of a `next` answer (`MPLYt_…`), when the song has lyrics.
pub fn lyrics_browse_id(next: &Value) -> Option<String> {
    let mut ids = Vec::new();
    find_all(next, "browseId", &mut ids);
    ids.into_iter()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with("MPLYt"))
        .map(str::to_owned)
}

/// What the first entry of a `next` answer says about the track that is played.
pub struct Played {
    pub id: String,
    pub title: String,
    /// The first credited artist.
    pub artist: String,
    pub seconds: u32,
    /// The entry already is a video (a clip, an upload), not an audio-only song.
    pub clip: bool,
    /// The clip that YouTube Music links to an audio-only song, when the answer carries it.
    pub counterpart: Option<String>,
}

pub fn played(next: &Value) -> Option<Played> {
    let first = find_key(next, "playlistPanelRenderer")?
        .get("contents")?
        .as_array()?
        .first()?;
    let (primary, counterpart) = match first.get("playlistPanelVideoWrapperRenderer") {
        Some(wrapper) => (
            wrapper.pointer("/primaryRenderer/playlistPanelVideoRenderer")?,
            wrapper.pointer("/counterpart/0/counterpartRenderer/playlistPanelVideoRenderer"),
        ),
        None => (first.get("playlistPanelVideoRenderer")?, None),
    };
    let text_at = |renderer: &Value, path: &str| {
        renderer
            .pointer(path)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let kind = find_key(primary, "musicVideoType")
        .and_then(Value::as_str)
        .unwrap_or("");
    Some(Played {
        id: text_at(primary, "/videoId")?,
        title: text_at(primary, "/title/runs/0/text")
            .map(|s| sanitize_unicode_spaces(&s))
            .unwrap_or_default(),
        artist: text_at(primary, "/longBylineText/runs/0/text")
            .map(|s| sanitize_unicode_spaces(&s))
            .unwrap_or_default(),
        seconds: text_at(primary, "/lengthText/runs/0/text")
            .map(|s| sanitize_unicode_spaces(&s))
            .and_then(|s| parse_duration(&s))
            .unwrap_or(0),
        clip: is_genuine_music_video_type(kind),
        counterpart: counterpart.and_then(|c| text_at(c, "/videoId")),
    })
}

/// The id to play to see a track: itself when it already is a video, the clip that YouTube Music
/// links to it when it is an audio-only song, none otherwise.
#[cfg(test)]
pub fn video_counterpart(next: &Value) -> Option<String> {
    let played = played(next)?;
    if played.clip {
        Some(played.id)
    } else {
        played.counterpart
    }
}

/// Lower case, letters and digits only, single spaces.
fn plain(s: &str) -> String {
    let spaced: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title without what is in brackets and without a trailing " - Radio Edit" kind of remark.
fn base_title(s: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0u32);
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    plain(out.split(" - ").next().unwrap_or(""))
}

/// Words that make a video something other than the clip of the song, unless the song's own title
/// has them.
const NOT_A_CLIP: [&str; 14] = [
    "lyric",
    "audio",
    "live",
    "cover",
    "karaoke",
    "instrumental",
    "remix",
    "reaction",
    "slowed",
    "sped up",
    "nightcore",
    "8d",
    "tutorial",
    "visualizer",
];

/// How far (seconds) the length of a clip may be from the song's: clips have intros, outros or
/// shorter cuts.
const CLIP_LENGTH_GAP: u32 = 150;

/// Which of the videos found by a search is the clip of this song: same title, same artist, a
/// length that is not too far, and not a lyric video, a live version, a cover. The "official" ones
/// come first. None when none fits.
pub fn pick_clip(song: &Played, candidates: &[Entry]) -> Option<String> {
    let title = base_title(&song.title);
    if title.is_empty() {
        return None;
    }
    let artist = plain(&song.artist);
    let full = plain(&song.title);
    let mut best: Option<(i32, &str)> = None;
    for e in candidates
        .iter()
        .filter(|e| e.kind == Kind::Track && e.id != song.id)
    {
        let t = plain(&e.title);
        let by = plain(&e.artist);
        let fits = t.contains(&title)
            && (artist.is_empty()
                || by.is_empty()
                || by.contains(&artist)
                || artist.contains(&by))
            && !NOT_A_CLIP
                .iter()
                .any(|w| t.contains(w) && !full.contains(w))
            && (song.seconds == 0
                || e.duration == 0
                || song.seconds.abs_diff(e.duration) <= CLIP_LENGTH_GAP);
        if !fits {
            continue;
        }
        // The official ones first, then the closest in length (a clip often has an intro or an
        // outro, or is a shorter cut).
        let gap = if song.seconds == 0 || e.duration == 0 {
            0
        } else {
            song.seconds.abs_diff(e.duration)
        };
        let score = 100 * i32::from(t.contains("official"))
            + 50 * i32::from(t.contains("video") || t.contains("clip"))
            - i32::try_from(gap).unwrap_or(0);
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, &e.id));
        }
    }
    best.map(|(_, id)| id.to_owned())
}

/// Timed lyrics, from the answer the iOS music client gets: one line per cue, with its start time.
pub fn lyrics_timed(v: &Value) -> Option<Lyrics> {
    let data = find_key(v, "timedLyricsData")?.as_array()?;
    let lines: Vec<LyricLine> = data
        .iter()
        .filter_map(|line| {
            let start = line.get("cueRange")?.get("startTimeMilliseconds")?;
            let start_ms = start
                .as_str()
                .and_then(|s| s.parse().ok())
                .or_else(|| start.as_u64())?;
            Some(LyricLine {
                text: sanitize_unicode_spaces(line.get("lyricLine")?.as_str()?)
                    .trim()
                    .to_owned(),
                start_ms: Some(start_ms),
            })
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let source = find_key(v, "sourceMessage")
        .and_then(Value::as_str)
        .map(sanitize_unicode_spaces);
    Some(Lyrics {
        lines,
        synced: true,
        source,
    })
}

/// Plain lyrics, from the web client's answer.
pub fn lyrics_plain(v: &Value) -> Option<Lyrics> {
    let shelf = find_key(v, "musicDescriptionShelfRenderer")?;
    let body = text(shelf.get("description")?);
    let lines: Vec<LyricLine> = body
        .replace("\r\n", "\n")
        .lines()
        .map(|l| LyricLine {
            text: l.trim_end().to_owned(),
            start_ms: None,
        })
        .collect();
    if lines.iter().all(|l| l.text.is_empty()) {
        return None;
    }
    let source = shelf.get("footer").map(text).filter(|s| !s.is_empty());
    Some(Lyrics {
        lines,
        synced: false,
        source,
    })
}
