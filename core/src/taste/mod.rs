//! On-device private music taste and Smart Flow scoring engine (`seaowcore::taste`).
//!
//! Learns solely from implicit local listening behavior (completions, replays, likes, manual
//! search picks, fast skips, and late skips) with zero network requests, zero external models,
//! and strict owner-only atomic persistence in `Seaow/Music/taste.json`. Enforces:
//! - Sub-millisecond in-memory contextual scoring across track/artist Bayesian affinity,
//!   Markov transitions, time-of-day and car/Bluetooth context, recency cooldowns, and
//!   deterministic exploration jitter.
//! - Immediate Anti-15-Skips Session Pivot activation once two consecutive fast skips occur,
//!   heavily steering away from skipped artists/clusters toward contrasting daypart favorites.
//! - Non-destructive search re-ranking that preserves 100% of catalog results while keeping
//!   exact text matches at the top.

pub mod engine;
mod scoring;
pub mod storage;

#[cfg(test)]
mod tests;

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::catalog::model::{Entry, Kind};

pub use engine::TasteEngine;
pub use storage::{
    ArtistStats, MarkovEdge, TasteProfile, TrackStats, MAX_ARTISTS, MAX_RELATED_ARTISTS,
    MAX_TRACKS, MAX_TRANSITIONS_PER_TRACK, MIN_SIGNALS_FOR_SHELF,
};

/// Four coarse daily listening windows used to separate contextual taste patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Daypart {
    /// Local hours `05:00..=11:59`.
    Morning = 0,
    /// Local hours `12:00..=17:59`.
    #[default]
    Day = 1,
    /// Local hours `18:00..=22:59`.
    Evening = 2,
    /// Local hours `23:00..=04:59`.
    Night = 3,
}

impl Daypart {
    /// Maps a 24-hour clock value (`0..=23`, modulo 24) to its [`Daypart`] bucket.
    pub const fn from_hour(hour_of_day: u8) -> Self {
        match hour_of_day % 24 {
            5..=11 => Self::Morning,
            12..=17 => Self::Day,
            18..=22 => Self::Evening,
            _ => Self::Night,
        }
    }

    /// Array index (`0..4`) into fixed-size daypart affinity buckets.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Active playback environment supplied when recording signals or ranking candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListeningContext {
    /// Local clock hour (`0..=23`). Values above `23` are wrapped modulo `24`.
    #[serde(default, alias = "hour_of_day")]
    pub hour_of_day: u8,
    /// Whether playback is routed through car audio or a Bluetooth output device.
    #[serde(
        default,
        alias = "car_or_bluetooth",
        alias = "carMode",
        alias = "car_mode"
    )]
    pub car_or_bluetooth: bool,
}

impl ListeningContext {
    /// Constructs a normalized [`ListeningContext`].
    pub const fn new(hour_of_day: u8, car_or_bluetooth: bool) -> Self {
        Self {
            hour_of_day: hour_of_day % 24,
            car_or_bluetooth,
        }
    }

    /// Derives the coarse [`Daypart`] bucket for this context.
    pub const fn daypart(self) -> Daypart {
        Daypart::from_hour(self.hour_of_day)
    }

    /// Builds a context from a Unix timestamp (UTC hour) when no local OS hour is supplied.
    pub const fn from_unix_secs(unix_secs: u64, car_or_bluetooth: bool) -> Self {
        let hour = ((unix_secs / 3600) % 24) as u8;
        Self::new(hour, car_or_bluetooth)
    }

    /// Current UTC wall-clock context with `car_or_bluetooth = false`.
    pub fn now_utc() -> Self {
        Self::from_unix_secs(now_unix_secs(), false)
    }
}

/// Implicit user interaction recorded by the playback and search layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TasteSignalKind {
    /// Listened to `>= 80%` of the track or `>= 180` seconds.
    #[serde(alias = "completed")]
    Completed,
    /// Explicitly replayed or restarted the track from near the end.
    #[serde(alias = "replayed")]
    Replayed,
    /// Marked the track as liked.
    #[serde(alias = "liked")]
    Liked,
    /// Manually searched and picked the track, anchoring the live session vibe.
    #[serde(alias = "manual_search_pick")]
    ManualSearchPick,
    /// Skipped in `< 12` seconds or `< 15%` of track duration.
    #[serde(alias = "fast_skip")]
    FastSkip,
    /// Skipped after listening to `>= 60%` of the track (positive reception, ready for next).
    #[serde(alias = "late_skip")]
    LateSkip,
}

/// Minimal track metadata exchanged with the taste engine and stored for local shelves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TasteTrackCandidate {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub album: String,
    #[serde(default, alias = "duration_secs", alias = "duration")]
    pub duration_secs: u32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        alias = "cover_url",
        alias = "cover"
    )]
    pub cover_url: Option<String>,
}

impl TasteTrackCandidate {
    /// Converts this local taste candidate back into a catalog [`Entry`].
    pub fn to_entry(&self) -> Entry {
        Entry {
            kind: Kind::Track,
            id: self.id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration: self.duration_secs,
            cover: self.cover_url.clone(),
            ..Default::default()
        }
    }
}

impl From<&Entry> for TasteTrackCandidate {
    fn from(entry: &Entry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title.clone(),
            artist: entry.artist.clone(),
            album: entry.album.clone(),
            duration_secs: entry.duration,
            cover_url: entry.cover.clone(),
        }
    }
}

/// Single implicit listening signal submitted to [`TasteEngine::record_signal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteSignal {
    pub kind: TasteSignalKind,
    pub track: TasteTrackCandidate,
    #[serde(default)]
    pub context: ListeningContext,
    /// Optional listened duration in seconds for telemetry and validation.
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "listened_secs")]
    pub listened_secs: Option<u32>,
    /// Optional explicit Unix timestamp in seconds (defaults to wall-clock time when omitted).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        alias = "timestamp_secs"
    )]
    pub timestamp_secs: Option<u64>,
}

/// Track candidate paired with its computed contextual Smart Flow score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoredTrack {
    pub track: TasteTrackCandidate,
    pub score: f32,
    pub pivot_active: bool,
}

/// Lightweight read-only summary of live session and profile counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TasteSummary {
    pub total_signals: u64,
    pub tracked_songs: usize,
    pub tracked_artists: usize,
    pub consecutive_fast_skips: u32,
    pub session_pivot_active: bool,
}

/// Classifies a playback end or skip event into an implicit [`TasteSignalKind`].
///
/// Rules:
/// - `Completed`: finished naturally, listened `>= 180s`, or listened `>= 80%` of duration.
/// - `FastSkip`: listened `< 12s` or `< 15%` of duration (checked after `Completed` so very
///   short interludes that finish naturally count as completed).
/// - `LateSkip`: listened `>= 60%` of duration.
/// - `None`: neutral mid-track skip (neither punished nor rewarded).
pub fn classify_listen_event(
    listened_secs: u32,
    duration_secs: u32,
    completed_naturally: bool,
) -> Option<TasteSignalKind> {
    let ratio = if duration_secs > 0 {
        f64::from(listened_secs) / f64::from(duration_secs)
    } else {
        0.0
    };
    if completed_naturally || listened_secs >= 180 || (duration_secs > 0 && ratio >= 0.80) {
        Some(TasteSignalKind::Completed)
    } else if listened_secs < 12 || (duration_secs > 0 && ratio < 0.15) {
        Some(TasteSignalKind::FastSkip)
    } else if duration_secs > 0 && ratio >= 0.60 {
        Some(TasteSignalKind::LateSkip)
    } else {
        None
    }
}

/// Returns current Unix epoch time in seconds.
pub(crate) fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Normalizes a free-text label (artist, album, or title) into a canonical lowercase lookup key
/// with collapsed single ASCII spaces.
pub(crate) fn normalize_key(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            prev_space = false;
            if ch.is_ascii() {
                out.push(ch.to_ascii_lowercase());
            } else {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Extracts normalized artist keys from a credit string such as `"Daft Punk, Pharrell Williams"`
/// or `"Justice feat. Tame Impala"`.
///
/// The first returned key is always the primary artist key; comma/featuring splits are included
/// so multi-artist collaborations still inherit session avoidance and affinity accurately without
/// breaking single bands that contain `&` (such as `"Above & Beyond"`).
pub(crate) fn extract_artist_keys(artist: &str) -> Vec<String> {
    let full = normalize_key(artist);
    if full.is_empty() {
        return Vec::new();
    }
    let mut keys = Vec::with_capacity(2);
    for comma_part in full.split(',') {
        let mut cursor = comma_part.trim();
        for sep in [" feat. ", " ft. ", " featuring "] {
            if let Some((head, tail)) = cursor.split_once(sep) {
                let head_trim = head.trim();
                if !head_trim.is_empty() && !keys.iter().any(|k| k == head_trim) {
                    keys.push(head_trim.to_owned());
                }
                cursor = tail.trim();
            }
        }
        if !cursor.is_empty() && !keys.iter().any(|k| k == cursor) {
            keys.push(cursor.to_owned());
        }
    }
    if keys.is_empty() {
        keys.push(full);
    }
    keys
}

/// Returns the primary normalized artist key for fast lookups.
pub(crate) fn primary_artist_key(artist: &str) -> String {
    let trimmed = artist.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Fast path when there are no multi-artist comma/feat separators.
    let head = trimmed.split(',').next().unwrap_or(trimmed);
    let norm = normalize_key(head);
    for sep in [" feat. ", " ft. ", " featuring "] {
        if let Some((first, _)) = norm.split_once(sep) {
            let clean = first.trim();
            if !clean.is_empty() {
                return clean.to_owned();
            }
        }
    }
    norm
}
