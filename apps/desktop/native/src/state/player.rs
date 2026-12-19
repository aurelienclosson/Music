//! Desktop playback, queue, synced karaoke lyrics, density, and 2-tab panel state.
//!
//! Enforces the Desktop Player Rule: Desktop exposes strictly 2 player tabs (`Lyrics` and `Queue`)
//! — Focus mode and Sleep Timer never exist on Desktop.

use seaowcore::catalog::model::{Entry, Kind, LyricLine, Lyrics};
use serde::{Deserialize, Serialize};

use crate::theme::CoverPaletteSamples;

/// Strictly 2-tab Desktop player mode (`Lyrics` and `Queue` only; zero Focus mode on PC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DesktopPlayerTab {
    #[default]
    Lyrics,
    Queue,
}

impl DesktopPlayerTab {
    pub const ALL: [Self; 2] = [Self::Lyrics, Self::Queue];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Lyrics => "Lyrics",
            Self::Queue => "Queue",
        }
    }
}

/// Top centered `Titre | Clip` media mode toggle inside the Expanded Sanctuary Player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SanctuaryMediaMode {
    #[default]
    Song,
    VideoClip,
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

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Off => "\u{21bb}",
            Self::All => "\u{21bb}",
            Self::One => "\u{21bb}1",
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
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

/// Rich playable track model bridged with `seaowcore::catalog::model::{Entry, Lyrics}`.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackItem {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub album: String,
    pub album_id: String,
    pub duration_secs: u32,
    pub hue: u16,
    pub cover_override: Option<CoverPaletteSamples>,
    pub explicit: bool,
    pub has_video_clip: bool,
    pub stream_url: Option<String>,
    pub lyrics: Lyrics,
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
            subtitle: format!("{} \u{2022} {}", self.artist, self.album),
            cover: None,
            artist: self.artist.clone(),
            artist_id: Some(self.artist_id.clone()),
            artists: Vec::new(),
            album: self.album.clone(),
            album_id: Some(self.album_id.clone()),
            duration: self.duration_secs,
            explicit: self.explicit,
            set_video_id: None,
        };
        entry.trim_metadata();
        entry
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

/// Creates timed karaoke lyrics lines across a track's duration.
pub fn build_synced_lyrics(lines: &[&str], duration_secs: u32) -> Lyrics {
    if lines.is_empty() {
        return Lyrics::default();
    }
    let total_ms = u64::from(duration_secs.max(30)) * 1000;
    let step_ms = (total_ms / (lines.len() as u64 + 1)).max(3200);
    let timed = lines
        .iter()
        .enumerate()
        .map(|(idx, text)| LyricLine {
            text: (*text).to_owned(),
            start_ms: Some((idx as u64) * step_ms + 1500),
        })
        .collect();
    Lyrics {
        lines: timed,
        synced: true,
        source: Some("Synced Lyrics".into()),
    }
}

/// Reactive state for the Desktop PlayerBar, Docked 340px panel, and Expanded Sanctuary Player.
#[derive(Debug, Clone)]
pub struct PlayerState {
    pub queue: Vec<TrackItem>,
    pub current_index: usize,
    pub playing: bool,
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
    pub media_mode: SanctuaryMediaMode,
}

impl PlayerState {
    pub fn new(initial_queue: Vec<TrackItem>, volume: u8, muted: bool) -> Self {
        Self {
            queue: initial_queue,
            current_index: 0,
            playing: false,
            position_secs: 42.0,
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
            media_mode: SanctuaryMediaMode::Song,
        }
    }

    pub fn current_track(&self) -> Option<&TrackItem> {
        self.queue.get(self.current_index)
    }

    pub fn effective_volume(&self) -> u8 {
        if self.muted {
            0
        } else {
            self.volume
        }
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
            let insert_at = (self.current_index + 1).min(self.queue.len());
            self.queue.insert(insert_at, track);
            self.current_index = insert_at;
        }
        self.position_secs = 0.0;
        self.playing = true;
        if !self
            .current_track()
            .map(|t| t.has_video_clip)
            .unwrap_or(false)
        {
            self.media_mode = SanctuaryMediaMode::Song;
        }
    }

    pub fn replace_queue(&mut self, tracks: Vec<TrackItem>, start_index: usize) {
        if tracks.is_empty() {
            return;
        }
        self.current_index = start_index.min(tracks.len() - 1);
        self.queue = tracks;
        self.position_secs = 0.0;
        self.playing = true;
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
        if self.shuffle && self.queue.len() > 1 {
            let step = 1 + ((self.wave_phase.abs() as usize) % (self.queue.len() - 1));
            self.current_index = (self.current_index + step) % self.queue.len();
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
}
