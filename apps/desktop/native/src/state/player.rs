//! Desktop playback, queue, synced karaoke lyrics, listening telemetry (`TasteEngine` Smart Flow,
//! 8-second watch-history ping, Last.fm scrobbling), density, and 2-tab panel state.
//!
//! Enforces the Desktop Player Rule: Desktop exposes strictly 2 player tabs (`Lyrics` and `Queue`)
//! — Focus mode and Sleep Timer never exist on Desktop.

use std::collections::{HashMap, VecDeque};

use engine::catalog::model::{ArtistRef, Entry, Kind, Lyrics};
use engine::taste::TasteTrackCandidate;
use engine::ytm::LikeStatus;
use serde::{Deserialize, Serialize};

use crate::theme::CoverPaletteSamples;
use crate::ui::i18n::UiStrings;

const MAX_RECENT_PLAYED_IDS: usize = 40;

/// Strictly 2-tab Desktop player mode (`Lyrics` and `Queue` only; zero Focus mode on PC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DesktopPlayerTab {
    #[default]
    Lyrics,
    Queue,
}

impl DesktopPlayerTab {
    pub const ALL: [Self; 2] = [Self::Lyrics, Self::Queue];

    #[cfg(test)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lyrics => "Lyrics",
            Self::Queue => "Queue",
        }
    }

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::Lyrics => tr.tab_lyrics,
            Self::Queue => tr.tab_queue,
        }
    }
}

/// Queue repeat cycle mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub const fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Desktop layout density (`Comfortable` vs `Compact`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DensityMode {
    #[default]
    Comfortable,
    Compact,
}

impl DensityMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compact" => Self::Compact,
            _ => Self::Comfortable,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::Comfortable => tr.density_comfortable,
            Self::Compact => tr.density_compact,
        }
    }

    pub const fn player_bar_height(self) -> f32 {
        match self {
            Self::Comfortable => 84.0,
            Self::Compact => 70.0,
        }
    }

    pub const fn track_row_padding_y(self) -> u16 {
        match self {
            Self::Comfortable => 8,
            Self::Compact => 5,
        }
    }
}

/// Rich playable track model bridged directly to `engine::catalog::model::{Entry, Lyrics}`.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackItem {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub artists: Vec<ArtistRef>,
    pub album: String,
    pub album_id: String,
    pub duration_secs: u32,
    pub hue: u16,
    pub cover_url: Option<String>,
    pub cover_override: Option<CoverPaletteSamples>,
    pub explicit: bool,
    pub has_video_clip: bool,
    pub set_video_id: Option<String>,
    pub like_status: LikeStatus,
    pub stream_url: Option<String>,
    pub lyrics: Lyrics,
    pub lyrics_loaded: bool,
}

impl TrackItem {
    pub fn cover_samples(&self) -> CoverPaletteSamples {
        self.cover_override
            .unwrap_or_else(|| CoverPaletteSamples::from_hue(self.hue))
    }

    pub fn to_catalog_entry(&self) -> Entry {
        let mut entry = Entry {
            kind: Kind::Track,
            id: self.id.clone(),
            title: self.title.clone(),
            subtitle: if self.album.is_empty() {
                self.artist.clone()
            } else {
                format!("{} \u{2022} {}", self.artist, self.album)
            },
            cover: self.cover_url.clone(),
            artist: self.artist.clone(),
            artist_id: (!self.artist_id.is_empty()).then(|| self.artist_id.clone()),
            artists: self.artists.clone(),
            album: self.album.clone(),
            album_id: (!self.album_id.is_empty()).then(|| self.album_id.clone()),
            duration: self.duration_secs,
            explicit: self.explicit,
            has_video_clip: self.has_video_clip,
            set_video_id: self.set_video_id.clone(),
        };
        entry.trim_metadata();
        entry
    }

    pub fn to_taste_candidate(&self) -> TasteTrackCandidate {
        TasteTrackCandidate {
            id: self.id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration_secs: self.duration_secs,
            cover_url: self.cover_url.clone(),
            has_video_clip: self.has_video_clip,
        }
    }
}

/// Formats seconds as `m:ss` (or `h:mm:ss` for tracks >= 1 hour).
pub fn format_duration(seconds: u32) -> String {
    if seconds >= 3600 {
        let h = seconds / 3600;
        let m = (seconds % 3600) / 60;
        let s = seconds % 60;
        format!("{h}:{m:02}:{s:02}")
    } else {
        let m = seconds / 60;
        let s = seconds % 60;
        format!("{m}:{s:02}")
    }
}

/// Reactive state for the Desktop PlayerBar, Docked 340px panel, and Expanded Sanctuary Player.
#[derive(Debug, Clone)]
pub struct PlayerState {
    pub queue: Vec<TrackItem>,
    pub unshuffled_queue: Vec<TrackItem>,
    pub current_index: usize,
    pub playing: bool,
    pub loading_stream: bool,
    pub position_secs: f64,
    pub wave_phase: f32,
    pub parallax_x: f32,
    pub parallax_y: f32,
    pub volume: u8,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub active_tab: DesktopPlayerTab,
    pub right_dock_open: bool,
    pub expanded_sanctuary: bool,
    /// Monotonic counter guarding against stale async `resolve_audio` responses.
    pub playback_request_epoch: u64,
    pub playback_retry_used: bool,
    /// Listening time accumulated on the active track for `TasteEngine`, watch-history ping, & Last.fm.
    pub accumulated_listen_secs: f64,
    pub track_start_unix_secs: u64,
    pub pending_ping_url: Option<String>,
    pub registered_ping_for_track: bool,
    pub scrobbled_current_track: bool,
    pub consecutive_fast_skips: u32,
    pub recent_played_ids: VecDeque<String>,
    /// Last lyric line the lyrics view auto-scrolled to (`track id`, `line index`).
    pub lyrics_follow: Option<(String, usize)>,
}

impl PlayerState {
    pub fn new(initial_queue: Vec<TrackItem>, volume: u8, muted: bool) -> Self {
        Self {
            queue: initial_queue,
            unshuffled_queue: Vec::new(),
            current_index: 0,
            playing: false,
            loading_stream: false,
            position_secs: 0.0,
            wave_phase: 0.0,
            parallax_x: 0.0,
            parallax_y: 0.0,
            volume: volume.min(100),
            muted,
            shuffle: false,
            repeat: RepeatMode::Off,
            active_tab: DesktopPlayerTab::Lyrics,
            right_dock_open: false,
            expanded_sanctuary: false,
            playback_request_epoch: 0,
            playback_retry_used: false,
            accumulated_listen_secs: 0.0,
            track_start_unix_secs: 0,
            pending_ping_url: None,
            registered_ping_for_track: false,
            scrobbled_current_track: false,
            consecutive_fast_skips: 0,
            recent_played_ids: VecDeque::with_capacity(MAX_RECENT_PLAYED_IDS),
            lyrics_follow: None,
        }
    }

    pub fn current_track(&self) -> Option<&TrackItem> {
        self.queue.get(self.current_index)
    }

    pub fn current_track_mut(&mut self) -> Option<&mut TrackItem> {
        self.queue.get_mut(self.current_index)
    }

    pub fn effective_volume(&self) -> u8 {
        if self.muted {
            0
        } else {
            self.volume
        }
    }

    pub fn bump_playback_epoch(&mut self, now_unix: u64) -> u64 {
        self.playback_request_epoch = self.playback_request_epoch.saturating_add(1);
        self.playback_retry_used = false;
        self.accumulated_listen_secs = 0.0;
        self.track_start_unix_secs = now_unix;
        self.pending_ping_url = None;
        self.registered_ping_for_track = false;
        self.scrobbled_current_track = false;
        self.loading_stream = true;
        if let Some(id) = self.current_track().map(|t| t.id.clone()) {
            self.push_recent_id(id);
        }
        self.playback_request_epoch
    }

    pub fn push_recent_id(&mut self, id: String) {
        if self.recent_played_ids.back().is_some_and(|last| last == &id) {
            return;
        }
        if self.recent_played_ids.len() >= MAX_RECENT_PLAYED_IDS {
            self.recent_played_ids.pop_front();
        }
        self.recent_played_ids.push_back(id);
    }

    pub fn recent_ids_vec(&self) -> Vec<String> {
        self.recent_played_ids.iter().cloned().collect()
    }

    /// Resolves the currently active synced lyric line index for `position_secs`.
    pub fn active_lyric_index(&self) -> Option<usize> {
        let track = self.current_track()?;
        if track.lyrics.lines.is_empty() {
            return None;
        }
        if !track.lyrics.synced {
            return Some(0);
        }
        let pos_ms = (self.position_secs.max(0.0) * 1000.0) as u64;
        let mut active = 0usize;
        for (idx, line) in track.lyrics.lines.iter().enumerate() {
            if let Some(start) = line.start_ms {
                if pos_ms >= start {
                    active = idx;
                } else {
                    break;
                }
            }
        }
        Some(active)
    }

    /// Opens or closes the docked `340px` right `Lyrics | Queue` panel.
    pub fn toggle_dock_tab(&mut self, tab: DesktopPlayerTab) {
        if self.expanded_sanctuary {
            self.active_tab = tab;
            return;
        }
        if self.right_dock_open && self.active_tab == tab {
            self.right_dock_open = false;
        } else {
            self.active_tab = tab;
            self.right_dock_open = true;
        }
    }

    pub fn play_track(&mut self, track: TrackItem) {
        if let Some(existing) = self.queue.iter().position(|t| t.id == track.id) {
            self.current_index = existing;
        } else {
            let insert_at = if self.queue.is_empty() {
                0
            } else {
                (self.current_index + 1).min(self.queue.len())
            };
            self.queue.insert(insert_at, track);
            self.current_index = insert_at;
        }
        self.position_secs = 0.0;
        self.playing = true;
    }

    pub fn insert_play_next(&mut self, track: TrackItem) {
        if self.queue.is_empty() {
            self.queue.push(track);
            self.current_index = 0;
            return;
        }
        let insert_at = (self.current_index + 1).min(self.queue.len());
        self.queue.insert(insert_at, track);
    }

    pub fn append_to_queue(&mut self, track: TrackItem) {
        self.queue.push(track);
    }

    pub fn replace_queue(&mut self, tracks: Vec<TrackItem>, start_index: usize) {
        if tracks.is_empty() {
            return;
        }
        let safe_start = start_index.min(tracks.len() - 1);
        if self.shuffle && tracks.len() > 1 {
            self.unshuffled_queue = tracks.clone();
            self.queue = fisher_yates_keep_anchor(tracks, safe_start, shuffle_seed());
            self.current_index = 0;
        } else {
            self.unshuffled_queue.clear();
            self.queue = tracks;
            self.current_index = safe_start;
        }
        self.position_secs = 0.0;
        self.playing = true;
    }

    /// Toggles Fisher-Yates shuffle immediately while keeping the active track uninterrupted.
    /// Turning shuffle OFF restores the exact original order around the current track.
    pub fn toggle_shuffle(&mut self) {
        self.toggle_shuffle_with_seed(shuffle_seed());
    }

    pub fn toggle_shuffle_with_seed(&mut self, seed: u64) {
        self.shuffle = !self.shuffle;
        if self.queue.len() <= 1 {
            if !self.shuffle {
                self.unshuffled_queue.clear();
            }
            return;
        }
        if self.shuffle {
            self.unshuffled_queue = self.queue.clone();
            let current = std::mem::take(&mut self.queue);
            self.queue = fisher_yates_keep_anchor(current, self.current_index, seed);
            self.current_index = 0;
        } else {
            let unshuffled = std::mem::take(&mut self.unshuffled_queue);
            let current = std::mem::take(&mut self.queue);
            let (restored, idx) = restore_unshuffled_order(unshuffled, current, self.current_index);
            self.queue = restored;
            self.current_index = idx;
        }
    }

    /// Reorders upcoming tracks (`queue[current_index + 1 ..]`) to match a Smart Flow ranking.
    pub fn reorder_upcoming_by_ids(&mut self, ranked_ids: &[String]) {
        let start = self.current_index.saturating_add(1);
        if start >= self.queue.len() || ranked_ids.is_empty() {
            return;
        }
        let tail = self.queue.split_off(start);
        let mut by_id: HashMap<String, VecDeque<TrackItem>> = HashMap::new();
        for item in tail {
            by_id.entry(item.id.clone()).or_default().push_back(item);
        }
        let mut reordered = Vec::new();
        for id in ranked_ids {
            if let Some(bucket) = by_id.get_mut(id) {
                if let Some(item) = bucket.pop_front() {
                    reordered.push(item);
                }
            }
        }
        for (_, mut remaining) in by_id {
            while let Some(item) = remaining.pop_front() {
                reordered.push(item);
            }
        }
        self.queue.extend(reordered);
    }

    pub fn advance_next(&mut self, auto_eof: bool) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        if auto_eof && self.repeat == RepeatMode::One {
            self.position_secs = 0.0;
            self.playing = true;
            return true;
        }
        if self.current_index + 1 < self.queue.len() {
            self.current_index += 1;
            self.position_secs = 0.0;
            self.playing = true;
            true
        } else if !auto_eof || self.repeat == RepeatMode::All {
            if auto_eof && self.repeat == RepeatMode::All && self.shuffle && self.queue.len() > 1 {
                let last_id = self.current_track().map(|t| t.id.clone());
                let cur = std::mem::take(&mut self.queue);
                self.queue = fisher_yates_all(cur, last_id.as_deref(), shuffle_seed());
            }
            self.current_index = 0;
            self.position_secs = 0.0;
            self.playing = true;
            true
        } else {
            self.playing = false;
            false
        }
    }

    pub fn advance_prev(&mut self) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        if self.position_secs > 3.5 {
            self.position_secs = 0.0;
            return true;
        }
        if self.current_index > 0 {
            self.current_index -= 1;
        } else {
            self.current_index = self.queue.len() - 1;
        }
        self.position_secs = 0.0;
        true
    }

    pub fn remove_queue_index(&mut self, index: usize) {
        if self.queue.len() <= 1 || index >= self.queue.len() {
            return;
        }
        self.queue.remove(index);
        if index < self.current_index
            || (index == self.current_index && self.current_index >= self.queue.len())
        {
            self.current_index = self.current_index.saturating_sub(1);
        }
    }

    pub fn clear_upcoming(&mut self) {
        if self.current_index + 1 < self.queue.len() {
            self.queue.truncate(self.current_index + 1);
        }
    }

    pub fn reset_for_sign_out(&mut self) {
        self.queue.clear();
        self.unshuffled_queue.clear();
        self.current_index = 0;
        self.playing = false;
        self.loading_stream = false;
        self.position_secs = 0.0;
        self.expanded_sanctuary = false;
        self.right_dock_open = false;
        self.pending_ping_url = None;
        self.accumulated_listen_secs = 0.0;
        self.consecutive_fast_skips = 0;
        self.recent_played_ids.clear();
    }
}

fn shuffle_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let ctr = COUNTER.fetch_add(0xBF58_476D_1CE4_E5B9, Ordering::Relaxed);
    (nanos ^ ctr).max(1)
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = (*state).max(1);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn fisher_yates_all(mut items: Vec<TrackItem>, avoid_first_id: Option<&str>, mut seed: u64) -> Vec<TrackItem> {
    if items.len() <= 1 {
        return items;
    }
    for i in (1..items.len()).rev() {
        let j = (next_u64(&mut seed) as usize) % (i + 1);
        items.swap(i, j);
    }
    if let Some(avoid) = avoid_first_id {
        if items.len() >= 2 && items[0].id == avoid {
            let swap_idx = 1 + ((next_u64(&mut seed) as usize) % (items.len() - 1));
            items.swap(0, swap_idx);
        }
    }
    items
}

fn fisher_yates_keep_anchor(mut items: Vec<TrackItem>, anchor_idx: usize, seed: u64) -> Vec<TrackItem> {
    if items.len() <= 1 {
        return items;
    }
    let safe_anchor = anchor_idx.min(items.len() - 1);
    let old_next_id = items.get(safe_anchor + 1).map(|t| t.id.clone());
    let anchor = items.remove(safe_anchor);
    let avoid = (items.len() >= 2).then_some(old_next_id).flatten();
    let mut out = Vec::with_capacity(items.len() + 1);
    out.push(anchor);
    out.extend(fisher_yates_all(items, avoid.as_deref(), seed));
    out
}

fn restore_unshuffled_order(
    unshuffled: Vec<TrackItem>,
    current_queue: Vec<TrackItem>,
    current_idx: usize,
) -> (Vec<TrackItem>, usize) {
    if current_queue.is_empty() {
        return (Vec::new(), 0);
    }
    let safe_cur = current_idx.min(current_queue.len() - 1);
    let active_id = current_queue[safe_cur].id.clone();
    if unshuffled.is_empty() {
        return (current_queue, safe_cur);
    }
    let mut remaining: HashMap<String, VecDeque<TrackItem>> = HashMap::new();
    for t in current_queue {
        remaining.entry(t.id.clone()).or_default().push_back(t);
    }
    let mut restored = Vec::new();
    for orig in unshuffled {
        if let Some(bucket) = remaining.get_mut(&orig.id) {
            if let Some(item) = bucket.pop_front() {
                restored.push(item);
            }
        }
    }
    for (_, mut rest) in remaining {
        while let Some(item) = rest.pop_front() {
            restored.push(item);
        }
    }
    let idx = restored.iter().position(|t| t.id == active_id).unwrap_or(0);
    (restored, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tracks(count: usize) -> Vec<TrackItem> {
        (0..count)
            .map(|i| TrackItem {
                id: format!("tr_{i}"),
                title: format!("Track {i}"),
                artist: format!("Artist {i}"),
                artist_id: String::new(),
                artists: Vec::new(),
                album: String::new(),
                album_id: String::new(),
                duration_secs: 180,
                hue: 28,
                cover_url: None,
                cover_override: None,
                explicit: false,
                has_video_clip: false,
                set_video_id: None,
                like_status: LikeStatus::RemoveLike,
                stream_url: None,
                lyrics: Lyrics::default(),
                lyrics_loaded: false,
            })
            .collect()
    }

    #[test]
    fn toggle_shuffle_reorders_immediately_and_unshuffle_restores_exact_order() {
        let orig = sample_tracks(8);
        let orig_ids: Vec<String> = orig.iter().map(|t| t.id.clone()).collect();
        let mut p = PlayerState::new(orig, 78, false);
        p.current_index = 2;
        assert_eq!(p.current_track().unwrap().id, "tr_2");

        p.toggle_shuffle_with_seed(0x1234_5678_9ABC_DEF0);
        assert!(p.shuffle);
        assert_eq!(p.current_index, 0);
        assert_eq!(p.current_track().unwrap().id, "tr_2");
        assert_ne!(p.queue[1].id, "tr_3", "must avoid keeping old sequential next at index 1");
        let mut shuf_sorted: Vec<String> = p.queue.iter().map(|t| t.id.clone()).collect();
        shuf_sorted.sort();
        let mut orig_sorted = orig_ids.clone();
        orig_sorted.sort();
        assert_eq!(shuf_sorted, orig_sorted);

        // Unshuffle restores exact original order and tracks current index cleanly.
        p.current_index = 4;
        let active_id = p.current_track().unwrap().id.clone();
        p.toggle_shuffle_with_seed(0x999);
        assert!(!p.shuffle);
        let restored_ids: Vec<String> = p.queue.iter().map(|t| t.id.clone()).collect();
        assert_eq!(restored_ids, orig_ids);
        assert_eq!(p.current_track().unwrap().id, active_id);
    }
}
