//! Persistent on-device taste profile schema, LRU bounds, and owner-only atomic disk I/O.
//!
//! Stores learned listening affinities strictly inside `Seaow/Music/taste.json` using
//! [`crate::library::fs_secure::write_private_atomic`] (`0600` permissions, atomic rename).
//! Enforces:
//! - Hard LRU caps (`MAX_TRACKS = 2_000`, `MAX_ARTISTS = 2_000`, `MAX_TRANSITIONS_PER_TRACK = 16`,
//!   `MAX_RELATED_ARTISTS = 12`) so disk footprint and in-memory scoring stay bounded forever.
//! - Corruption and oversize resilience on load (starts clean instead of failing app startup).
//! - Complete file deletion on account switch or sign-out.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::library::fs_secure;

use super::TasteTrackCandidate;

/// Current serialized schema version of `taste.json`.
pub const TASTE_SCHEMA_VERSION: u32 = 1;

/// Maximum number of distinct tracks retained in `taste.json` (LRU evicted beyond this bound).
pub const MAX_TRACKS: usize = 2_000;

/// Maximum number of distinct normalized artists retained in `taste.json`.
pub const MAX_ARTISTS: usize = 2_000;

/// Maximum outgoing Markov transitions retained per track.
pub const MAX_TRANSITIONS_PER_TRACK: usize = 16;

/// Maximum outgoing related-artist transitions retained per artist.
pub const MAX_RELATED_ARTISTS: usize = 12;

/// Minimum total recorded signals required before populating the local "For You Now" shelf.
pub const MIN_SIGNALS_FOR_SHELF: u64 = 3;

/// Hard read ceiling (4 MiB) preventing malformed files from consuming unbounded memory on boot.
const MAX_PROFILE_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Directed Markov transition edge (`from -> to_id`) weighted by observed listening flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkovEdge {
    pub to_id: String,
    pub weight: f32,
    #[serde(default)]
    pub last_ts: u64,
}

/// Persistent affinity, context buckets, cached metadata, and outgoing Markov edges for one track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrackStats {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub album: String,
    #[serde(default)]
    pub duration_secs: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,

    /// Cumulative positive engagement score (`>= 0.0`).
    #[serde(default)]
    pub pos_score: f32,
    /// Cumulative negative engagement score (`>= 0.0`).
    #[serde(default)]
    pub neg_score: f32,

    #[serde(default)]
    pub completions: u32,
    #[serde(default)]
    pub replays: u32,
    #[serde(default)]
    pub likes: u32,
    #[serde(default)]
    pub manual_picks: u32,
    #[serde(default)]
    pub fast_skips: u32,
    #[serde(default)]
    pub late_skips: u32,

    /// Per-daypart positive accumulators: `[Morning, Day, Evening, Night]`.
    #[serde(default)]
    pub daypart_pos: [f32; 4],
    /// Per-daypart negative accumulators: `[Morning, Day, Evening, Night]`.
    #[serde(default)]
    pub daypart_neg: [f32; 4],
    /// Positive engagement recorded during car/Bluetooth listening.
    #[serde(default)]
    pub car_pos: f32,
    /// Negative engagement recorded during car/Bluetooth listening.
    #[serde(default)]
    pub car_neg: f32,

    #[serde(default)]
    pub last_event_ts: u64,
    #[serde(default)]
    pub last_event_seq: u64,
    #[serde(default)]
    pub last_completed_ts: u64,

    /// Outgoing Markov transitions (`this_track -> next_track`), capped at [`MAX_TRANSITIONS_PER_TRACK`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<MarkovEdge>,
}

impl TrackStats {
    /// Smoothed Beta(1, 1) Bayesian affinity in `(0.0, 1.0)`.
    pub fn bayesian_affinity(&self) -> f32 {
        (self.pos_score + 1.0) / (self.pos_score + self.neg_score + 2.0)
    }

    /// Returns `true` when this track has been fast-skipped chronically without any completion.
    pub const fn is_chronically_skipped(&self) -> bool {
        self.fast_skips >= 3 && self.completions == 0
    }

    /// Merges non-empty metadata fields from a fresh candidate without erasing cached fields.
    pub fn merge_metadata(&mut self, track: &TasteTrackCandidate) {
        if !track.title.trim().is_empty() {
            self.title = track.title.clone();
        }
        if !track.artist.trim().is_empty() {
            self.artist = track.artist.clone();
        }
        if !track.album.trim().is_empty() {
            self.album = track.album.clone();
        }
        if track.duration_secs > 0 {
            self.duration_secs = track.duration_secs;
        }
        if track
            .cover_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
        {
            self.cover_url = track.cover_url.clone();
        }
    }

    /// Builds a [`TasteTrackCandidate`] from cached local metadata.
    pub fn to_candidate(&self, id: &str) -> TasteTrackCandidate {
        TasteTrackCandidate {
            id: id.to_owned(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration_secs: self.duration_secs,
            cover_url: self.cover_url.clone(),
        }
    }

    /// Looks up the outgoing Markov transition weight toward `target_id`.
    pub fn transition_weight_to(&self, target_id: &str) -> f32 {
        self.transitions
            .iter()
            .find(|edge| edge.to_id == target_id)
            .map_or(0.0, |edge| edge.weight)
    }

    /// Reinforces an outgoing Markov edge `self -> target_id` and enforces the cap of 16 edges.
    pub fn reinforce_transition(&mut self, target_id: &str, delta: f32, now_ts: u64) {
        reinforce_edge_list(
            &mut self.transitions,
            target_id,
            delta,
            now_ts,
            MAX_TRANSITIONS_PER_TRACK,
        );
    }
}

/// Persistent affinity, context buckets, and related-artist graph for one normalized artist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistStats {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub pos_score: f32,
    #[serde(default)]
    pub neg_score: f32,
    #[serde(default)]
    pub completions: u32,
    #[serde(default)]
    pub fast_skips: u32,
    #[serde(default)]
    pub daypart_pos: [f32; 4],
    #[serde(default)]
    pub daypart_neg: [f32; 4],
    #[serde(default)]
    pub car_pos: f32,
    #[serde(default)]
    pub car_neg: f32,
    #[serde(default)]
    pub last_event_ts: u64,
    #[serde(default)]
    pub last_event_seq: u64,
    /// Outgoing artist-to-artist listening transitions, capped at [`MAX_RELATED_ARTISTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_artists: Vec<MarkovEdge>,
}

impl ArtistStats {
    /// Smoothed Beta(1, 1) Bayesian affinity in `(0.0, 1.0)`.
    pub fn bayesian_affinity(&self) -> f32 {
        (self.pos_score + 1.0) / (self.pos_score + self.neg_score + 2.0)
    }

    /// Looks up the artist-to-artist transition weight toward `target_artist_key`.
    pub fn related_weight_to(&self, target_artist_key: &str) -> f32 {
        self.related_artists
            .iter()
            .find(|edge| edge.to_id == target_artist_key)
            .map_or(0.0, |edge| edge.weight)
    }

    /// Reinforces an outgoing artist transition edge and enforces [`MAX_RELATED_ARTISTS`].
    pub fn reinforce_related(&mut self, target_artist_key: &str, delta: f32, now_ts: u64) {
        reinforce_edge_list(
            &mut self.related_artists,
            target_artist_key,
            delta,
            now_ts,
            MAX_RELATED_ARTISTS,
        );
    }
}

/// Complete serializable on-device taste profile stored in `taste.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteProfile {
    #[serde(default = "default_schema_version")]
    pub version: u32,
    #[serde(default)]
    pub total_signals: u64,
    #[serde(default)]
    pub event_seq: u64,
    #[serde(default)]
    pub tracks: HashMap<String, TrackStats>,
    #[serde(default)]
    pub artists: HashMap<String, ArtistStats>,
}

const fn default_schema_version() -> u32 {
    TASTE_SCHEMA_VERSION
}

impl Default for TasteProfile {
    fn default() -> Self {
        Self {
            version: TASTE_SCHEMA_VERSION,
            total_signals: 0,
            event_seq: 0,
            tracks: HashMap::new(),
            artists: HashMap::new(),
        }
    }
}

impl TasteProfile {
    /// Enforces LRU eviction ceilings across tracks, artists, and outgoing transition lists.
    pub fn enforce_limits(&mut self) {
        if self.tracks.len() > MAX_TRACKS {
            let overflow = self.tracks.len() - MAX_TRACKS;
            let mut order: Vec<(u64, u64, String)> = self
                .tracks
                .iter()
                .map(|(id, stats)| (stats.last_event_ts, stats.last_event_seq, id.clone()))
                .collect();
            order.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let evicted: HashSet<String> = order
                .into_iter()
                .take(overflow)
                .map(|(_, _, id)| id)
                .collect();
            for id in &evicted {
                self.tracks.remove(id);
            }
            // Prune dangling Markov edges pointing to evicted tracks.
            for stats in self.tracks.values_mut() {
                stats.transitions.retain(|edge| !evicted.contains(&edge.to_id));
            }
        }

        if self.artists.len() > MAX_ARTISTS {
            let overflow = self.artists.len() - MAX_ARTISTS;
            let mut order: Vec<(u64, u64, String)> = self
                .artists
                .iter()
                .map(|(key, stats)| (stats.last_event_ts, stats.last_event_seq, key.clone()))
                .collect();
            order.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let evicted: HashSet<String> = order
                .into_iter()
                .take(overflow)
                .map(|(_, _, key)| key)
                .collect();
            for key in &evicted {
                self.artists.remove(key);
            }
            for stats in self.artists.values_mut() {
                stats
                    .related_artists
                    .retain(|edge| !evicted.contains(&edge.to_id));
            }
        }

        for stats in self.tracks.values_mut() {
            truncate_edges(&mut stats.transitions, MAX_TRANSITIONS_PER_TRACK);
        }
        for stats in self.artists.values_mut() {
            truncate_edges(&mut stats.related_artists, MAX_RELATED_ARTISTS);
        }
    }
}

fn reinforce_edge_list(
    edges: &mut Vec<MarkovEdge>,
    target_id: &str,
    delta: f32,
    now_ts: u64,
    max_edges: usize,
) {
    if target_id.is_empty() || delta <= 0.0 {
        return;
    }
    if let Some(existing) = edges.iter_mut().find(|e| e.to_id == target_id) {
        existing.weight += delta;
        existing.last_ts = now_ts;
    } else {
        edges.push(MarkovEdge {
            to_id: target_id.to_owned(),
            weight: delta,
            last_ts: now_ts,
        });
    }
    truncate_edges(edges, max_edges);
}

fn truncate_edges(edges: &mut Vec<MarkovEdge>, max_edges: usize) {
    if edges.len() <= max_edges {
        return;
    }
    edges.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| b.last_ts.cmp(&a.last_ts))
            .then_with(|| a.to_id.cmp(&b.to_id))
    });
    edges.truncate(max_edges);
}

/// Loads a [`TasteProfile`] from disk, falling back cleanly to [`TasteProfile::default`] if the
/// file does not exist, exceeds the safety ceiling, or cannot be parsed.
pub fn load_profile(path: &Path) -> TasteProfile {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                log::warn!("taste profile metadata read failed: {err}");
            }
            return TasteProfile::default();
        }
    };
    if !meta.is_file() || meta.len() > MAX_PROFILE_FILE_BYTES {
        log::warn!(
            "ignoring invalid or oversized taste profile ({} bytes)",
            meta.len()
        );
        return TasteProfile::default();
    }
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            log::warn!("taste profile read failed: {err}");
            return TasteProfile::default();
        }
    };
    match serde_json::from_slice::<TasteProfile>(&bytes) {
        Ok(mut profile) => {
            if profile.version != TASTE_SCHEMA_VERSION {
                log::warn!(
                    "ignoring incompatible taste profile schema version {}",
                    profile.version
                );
                return TasteProfile::default();
            }
            profile.enforce_limits();
            profile
        }
        Err(err) => {
            log::warn!("corrupt taste profile ignored, resetting in memory: {err}");
            TasteProfile::default()
        }
    }
}

/// Serializes and atomically persists `profile` to `path` with `0600` owner-only permissions.
pub fn save_profile(path: &Path, profile: &TasteProfile) -> Result<(), String> {
    let bytes = serde_json::to_vec(profile)
        .map_err(|e| format!("taste profile serialization failed: {e}"))?;
    fs_secure::write_private_atomic(path, &bytes)
        .map_err(|e| format!("taste profile write failed: {e}"))
}

/// Permanently removes the persisted `taste.json` file if present.
pub fn delete_profile_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("taste profile removal failed: {err}")),
    }
}
