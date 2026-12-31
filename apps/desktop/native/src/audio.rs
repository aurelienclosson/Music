//! Pure-Rust audio playback & queue controller backed by `engine::desktop::audio::DesktopAudioController`
//! (dual-deck `Symphonia` + `CPAL`, equal-power crossfade, 10-band EQ, loudness normalization,
//! RAM-only `.seao` v2 decryption, and deterministic `SimulatedDeck` fallback).
//!
//! Preserves exact playback position (`pending_resume_secs`) across mid-track stream URL refresh
//! retries so playback never jumps back to `0:00`.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use engine::audio::Audio;
use engine::catalog::model::Lyrics;
use engine::desktop::audio::{DesktopAudioController, PreparedTrackSource};
use engine::desktop::seao_stream::format_seao_uri;
use engine::runtime::{ResolvedPlaybackSource, SeaowRuntime};

use crate::model::{RepeatMode, Track};

/// Polled status emitted from [`AudioController::poll_tick`].
#[derive(Debug, Clone, Default)]
pub struct AudioPollStatus {
    pub ended: bool,
    pub failed: bool,
    pub scrobble_ready: Option<Track>,
}

/// Manages queue ordering, Fisher-Yates shuffle, crossfade, 10-band EQ, lyrics, Last.fm scrobble
/// eligibility, and exact mid-track resume across URL refresh retries.
pub struct AudioController {
    deck: Option<Arc<DesktopAudioController>>,
    deck_initialized: bool,
    pub queue: Vec<Track>,
    original_queue: Vec<Track>,
    pub current_index: usize,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: u8,
    pub muted: bool,
    pub audio_settings: Audio,
    pub wave_phase: f32,
    pub playback_epoch: u64,
    pub resolving: bool,
    pub retry_count: u8,
    last_retry_pos_secs: Option<f64>,
    pub pending_resume_secs: Option<f64>,
    stall_elapsed_secs: f32,
    resolving_elapsed_secs: f32,
    last_observed_pos_secs: f64,
    pub active_lyrics: Lyrics,
    pub ping_sent: bool,
    pub pending_ping_url: Option<String>,
    pub scrobbled_current: bool,
    pub crossfade_triggered_for_epoch: u64,
    shuffle_seed: u64,
    #[cfg(test)]
    pub(crate) injected_error: bool,
    #[cfg(test)]
    pub(crate) last_applied_start_secs: Option<f64>,
}

impl AudioController {
    /// Creates the audio controller with lazy WASAPI/CPAL initialization so idle startup never
    /// allocates hardware audio threads or COM sessions until the first track plays.
    pub fn open(
        runtime: Option<Arc<SeaowRuntime>>,
        initial_volume: u8,
        initial_muted: bool,
        initial_settings: Audio,
    ) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64);
        let clean_settings = initial_settings.sanitized();
        let vol = initial_volume.min(100);
        let deck = runtime.map(|rt| {
            let ctrl = DesktopAudioController::new_uninitialized(rt);
            let _ = ctrl.set_volume(Some(vol), Some(initial_muted));
            ctrl
        });
        Self {
            deck,
            deck_initialized: false,
            queue: Vec::new(),
            original_queue: Vec::new(),
            current_index: 0,
            playing: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: vol,
            muted: initial_muted,
            audio_settings: clean_settings,
            wave_phase: 0.0,
            playback_epoch: 0,
            resolving: false,
            retry_count: 0,
            last_retry_pos_secs: None,
            pending_resume_secs: None,
            stall_elapsed_secs: 0.0,
            resolving_elapsed_secs: 0.0,
            last_observed_pos_secs: 0.0,
            active_lyrics: Lyrics::default(),
            ping_sent: false,
            pending_ping_url: None,
            scrobbled_current: false,
            crossfade_triggered_for_epoch: 0,
            shuffle_seed: seed | 1,
            #[cfg(test)]
            injected_error: false,
            #[cfg(test)]
            last_applied_start_secs: None,
        }
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.queue.get(self.current_index)
    }

    pub fn progress_ratio(&self) -> f32 {
        if self.duration_secs <= 0.1 {
            0.0
        } else {
            (self.position_secs / self.duration_secs).clamp(0.0, 1.0) as f32
        }
    }

    pub fn effective_volume(&self) -> u8 {
        if self.muted { 0 } else { self.volume }
    }

    /// Replaces the active queue starting at `start_index` and increments `playback_epoch`.
    pub fn play_queue(
        &mut self,
        tracks: Vec<Track>,
        start_index: usize,
        force_shuffle: bool,
    ) -> Option<(u64, Track)> {
        if tracks.is_empty() {
            return None;
        }
        let clamped_idx = start_index.min(tracks.len() - 1);
        self.original_queue = tracks.clone();
        if force_shuffle {
            self.shuffle = true;
            let mut shuffled = tracks;
            self.fisher_yates(&mut shuffled);
            self.queue = shuffled;
            self.current_index = 0;
        } else if self.shuffle {
            let chosen = tracks[clamped_idx].clone();
            let mut rest: Vec<Track> = tracks
                .into_iter()
                .enumerate()
                .filter_map(|(i, t)| (i != clamped_idx).then_some(t))
                .collect();
            self.fisher_yates(&mut rest);
            let mut shuffled = Vec::with_capacity(rest.len() + 1);
            shuffled.push(chosen);
            shuffled.extend(rest);
            self.queue = shuffled;
            self.current_index = 0;
        } else {
            self.queue = tracks;
            self.current_index = clamped_idx;
        }
        self.begin_current_track()
    }

    /// Inserts `track` immediately after the currently playing track (or starts playing if empty).
    pub fn play_next(&mut self, track: Track) -> Option<(u64, Track)> {
        if self.queue.is_empty() {
            return self.play_queue(vec![track], 0, false);
        }
        let insert_at = (self.current_index + 1).min(self.queue.len());
        self.queue.insert(insert_at, track.clone());
        self.original_queue.push(track);
        None
    }

    /// Appends `track` to the end of the active queue (or starts playing if empty).
    pub fn add_to_queue(&mut self, track: Track) -> Option<(u64, Track)> {
        if self.queue.is_empty() {
            return self.play_queue(vec![track], 0, false);
        }
        self.queue.push(track.clone());
        self.original_queue.push(track);
        None
    }

    /// Removes all upcoming tracks after the active track (or clears completely if stopped).
    pub fn clear_queue(&mut self) {
        if let Some(cur) = self.current_track().cloned() {
            self.queue = vec![cur.clone()];
            self.original_queue = vec![cur];
            self.current_index = 0;
        } else {
            self.queue.clear();
            self.original_queue.clear();
            self.current_index = 0;
        }
    }

    /// Initiates up to 2 URL-refresh retries preserving exact `position_secs` (never restarts at `0:00`).
    pub fn prepare_mid_track_retry(&mut self) -> Option<(u64, Track)> {
        if self.retry_count >= 2 {
            return None;
        }
        let track = self.current_track()?.clone();
        self.retry_count = self.retry_count.saturating_add(1);
        self.last_retry_pos_secs = Some(self.position_secs);
        self.resolving = true;
        self.stall_elapsed_secs = 0.0;
        self.resolving_elapsed_secs = 0.0;
        let resume_at = if self.position_secs > 1.5 {
            Some(self.position_secs)
        } else {
            None
        };
        self.pending_resume_secs = resume_at;
        self.playback_epoch = self.next_epoch();
        Some((self.playback_epoch, track))
    }

    /// Loads a resolved stream or offline `.seao` v2 source onto the deck, resuming at
    /// `pending_resume_secs` when recovering from a mid-track network/URL interruption.
    pub fn apply_resolved_source(
        &mut self,
        epoch: u64,
        source: &ResolvedPlaybackSource,
        as_crossfade: bool,
    ) -> Result<(), String> {
        if epoch != self.playback_epoch {
            return Ok(());
        }
        self.resolving = false;
        self.stall_elapsed_secs = 0.0;
        self.resolving_elapsed_secs = 0.0;
        self.last_observed_pos_secs = self.position_secs;
        let start_secs = self.pending_resume_secs.take();
        #[cfg(test)]
        {
            self.last_applied_start_secs = start_secs;
        }
        self.pending_ping_url = match source {
            ResolvedPlaybackSource::Stream { ping_url, .. } => ping_url.clone(),
            ResolvedPlaybackSource::Offline { .. } => None,
        };
        let prepared = Self::to_prepared(source, self.duration_secs)?;
        if !self.deck_initialized {
            if let Some(ref deck) = self.deck {
                let _ = deck.set_volume(Some(self.volume), Some(self.muted));
                let _ = deck.init(None, Some(self.audio_settings.clone()), false);
                self.deck_initialized = true;
            }
        }
        let Some(ref deck) = self.deck else {
            if let Some(pos) = start_secs {
                self.position_secs = pos;
            }
            return Ok(());
        };
        if as_crossfade && start_secs.is_none() && self.audio_settings.crossfade {
            let fade_secs = f64::from(self.audio_settings.crossfade_seconds);
            deck.crossfade_to_prepared(epoch, &prepared, Some(fade_secs), Some(self.playing))
                .map(|_| ())
        } else {
            deck.load_prepared(epoch, &prepared, self.playing, start_secs)
                .map(|_| ())
        }
    }

    fn to_prepared(
        source: &ResolvedPlaybackSource,
        fallback_duration: f64,
    ) -> Result<PreparedTrackSource, String> {
        match source {
            ResolvedPlaybackSource::Offline { track_id, .. } => {
                let uri = format_seao_uri(track_id)
                    .ok_or_else(|| "invalid offline track id".to_owned())?;
                Ok(PreparedTrackSource {
                    track_id: track_id.clone(),
                    stream_url: uri,
                    user_agent: None,
                    is_offline: true,
                    ping_url: None,
                    duration_secs: (fallback_duration > 0.0).then_some(fallback_duration),
                })
            }
            ResolvedPlaybackSource::Stream {
                track_id,
                url,
                user_agent,
                ping_url,
                ..
            } => Ok(PreparedTrackSource {
                track_id: track_id.clone(),
                stream_url: url.clone(),
                user_agent: Some(user_agent.clone()),
                is_offline: false,
                ping_url: ping_url.clone(),
                duration_secs: (fallback_duration > 0.0).then_some(fallback_duration),
            }),
        }
    }

    pub fn toggle_play_pause(&mut self) -> Option<(u64, Track)> {
        self.current_track()?;
        let next_playing = !self.playing;
        if next_playing && !self.resolving {
            if let Some(ref deck) = self.deck {
                let st = deck.poll_state("fr");
                if st.track_id.is_none() {
                    return self.begin_current_track();
                }
            } else if self.duration_secs > 0.0 && self.position_secs >= self.duration_secs - 0.1 {
                return self.begin_current_track();
            }
        }
        self.playing = next_playing;
        if let Some(ref deck) = self.deck {
            deck.set_playing(self.playing);
        }
        None
    }

    pub fn set_playing(&mut self, playing: bool) -> Option<(u64, Track)> {
        if self.playing == playing {
            return None;
        }
        self.toggle_play_pause()
    }

    pub fn preview_seek_ratio(&mut self, ratio: f32) {
        if self.duration_secs <= 0.0 {
            return;
        }
        self.position_secs =
            (f64::from(ratio.clamp(0.0, 1.0)) * self.duration_secs).clamp(0.0, self.duration_secs);
    }

    pub fn commit_seek(&mut self) {
        self.seek_seconds(self.position_secs);
    }

    pub fn seek_seconds(&mut self, target_secs: f64) {
        let clamped = target_secs.clamp(0.0, self.duration_secs.max(0.0));
        self.position_secs = clamped;
        if let Some(ref deck) = self.deck {
            let _ = deck.seek(clamped);
        }
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(100);
        if self.volume > 0 && self.muted {
            self.muted = false;
        }
        if let Some(ref deck) = self.deck {
            let _ = deck.set_volume(Some(self.volume), Some(self.muted));
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(ref deck) = self.deck {
            let _ = deck.set_volume(Some(self.volume), Some(self.muted));
        }
    }

    /// Applies updated 10-band EQ, loudness normalization, quality, and crossfade live to both decks.
    pub fn apply_audio_settings(&mut self, settings: Audio) {
        let clean = settings.sanitized();
        self.audio_settings = clean.clone();
        if let Some(ref deck) = self.deck {
            let _ = deck.apply_settings(clean);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        let Some(active) = self.current_track().cloned() else {
            return;
        };
        if self.shuffle {
            let mut rest: Vec<Track> = self
                .original_queue
                .iter()
                .filter(|t| t.id != active.id)
                .cloned()
                .collect();
            self.fisher_yates(&mut rest);
            let mut shuffled = Vec::with_capacity(rest.len() + 1);
            shuffled.push(active);
            shuffled.extend(rest);
            self.queue = shuffled;
            self.current_index = 0;
        } else if !self.original_queue.is_empty() {
            let idx = self
                .original_queue
                .iter()
                .position(|t| t.id == active.id)
                .unwrap_or(0);
            self.queue = self.original_queue.clone();
            self.current_index = idx;
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = self.repeat.next();
    }

    pub fn select_queue_index(&mut self, index: usize) -> Option<(u64, Track)> {
        if index >= self.queue.len() {
            return None;
        }
        self.current_index = index;
        self.begin_current_track()
    }

    pub fn next_track(&mut self) -> Option<(u64, Track)> {
        if self.queue.is_empty() {
            return None;
        }
        if self.current_index + 1 < self.queue.len() {
            self.current_index += 1;
            self.begin_current_track()
        } else if self.repeat == RepeatMode::All {
            self.current_index = 0;
            self.begin_current_track()
        } else {
            self.playing = false;
            None
        }
    }

    pub fn prev_track(&mut self) -> Option<(u64, Track)> {
        if self.queue.is_empty() {
            return None;
        }
        if self.position_secs > 3.0 {
            self.seek_seconds(0.0);
            return None;
        }
        if self.current_index > 0 {
            self.current_index -= 1;
        } else if self.repeat == RepeatMode::All {
            self.current_index = self.queue.len() - 1;
        }
        self.begin_current_track()
    }

    pub fn on_track_ended(&mut self) -> Option<(u64, Track)> {
        if self.repeat == RepeatMode::One {
            return self.begin_current_track();
        }
        self.next_track()
    }

    /// Returns `Some((epoch, next_track))` once per epoch when crossfade should pre-start the next track.
    pub fn check_crossfade_trigger(&mut self) -> Option<(u64, Track)> {
        if !self.audio_settings.crossfade {
            return None;
        }
        let fade = f64::from(self.audio_settings.crossfade_seconds);
        if fade <= 0.5
            || !self.playing
            || self.resolving
            || self.repeat == RepeatMode::One
            || self.crossfade_triggered_for_epoch == self.playback_epoch
            || self.duration_secs <= fade + 2.0
        {
            return None;
        }
        let remaining = self.duration_secs - self.position_secs;
        if remaining > fade || remaining < 0.25 {
            return None;
        }
        let next_idx = if self.current_index + 1 < self.queue.len() {
            self.current_index + 1
        } else if self.repeat == RepeatMode::All && !self.queue.is_empty() {
            0
        } else {
            return None;
        };
        self.crossfade_triggered_for_epoch = self.playback_epoch;
        self.current_index = next_idx;
        let track = self.queue[next_idx].clone();
        self.position_secs = 0.0;
        self.duration_secs = f64::from(track.duration_secs);
        self.resolving = true;
        self.retry_count = 0;
        self.last_retry_pos_secs = None;
        self.pending_resume_secs = None;
        self.stall_elapsed_secs = 0.0;
        self.resolving_elapsed_secs = 0.0;
        self.last_observed_pos_secs = 0.0;
        self.active_lyrics = Lyrics::default();
        self.ping_sent = false;
        self.pending_ping_url = None;
        self.scrobbled_current = false;
        self.playback_epoch = self.next_epoch();
        Some((self.playback_epoch, track))
    }

    /// Stops playback cleanly before exiting.
    pub fn shutdown(&mut self) {
        self.playing = false;
        if let Some(ref deck) = self.deck {
            deck.stop();
        }
    }

    /// Advances playback animation phase and polls hardware deck telemetry.
    pub fn poll_tick(&mut self, dt_secs: f32, scrubber_dragging: bool) -> AudioPollStatus {
        let mut status = AudioPollStatus::default();
        if self.playing {
            self.wave_phase = (self.wave_phase + dt_secs * 2.4) % std::f32::consts::TAU;
        }

        #[cfg(test)]
        if self.injected_error {
            self.injected_error = false;
            status.failed = true;
            return status;
        }

        if let Some(ref deck) = self.deck {
            if !self.deck_initialized {
                return status;
            }
            let polled = deck.poll_state("fr");
            if self.resolving {
                if self.playing {
                    self.resolving_elapsed_secs += dt_secs.clamp(0.0, 0.25);
                    if self.resolving_elapsed_secs >= 18.0 {
                        self.resolving = false;
                        self.resolving_elapsed_secs = 0.0;
                        status.failed = true;
                    }
                }
            } else {
                self.resolving_elapsed_secs = 0.0;
                if polled.duration_secs > 0.5 {
                    self.duration_secs = polled.duration_secs;
                }
                if !scrubber_dragging && polled.track_id.is_some() {
                    self.position_secs = polled.position_secs;
                    // Re-arm URL-refresh retries after >=20s of stable playback (for long mixes/podcasts).
                    if self.retry_count > 0
                        && self
                            .last_retry_pos_secs
                            .is_some_and(|prev| self.position_secs >= prev + 20.0)
                    {
                        self.retry_count = 0;
                        self.last_retry_pos_secs = None;
                    }
                }
                if self.playing && !scrubber_dragging && !polled.ended && polled.playback_error.is_none() {
                    if (self.position_secs - self.last_observed_pos_secs).abs() >= 0.05 {
                        self.last_observed_pos_secs = self.position_secs;
                        self.stall_elapsed_secs = 0.0;
                    } else {
                        self.stall_elapsed_secs += dt_secs.clamp(0.0, 0.25);
                        if self.stall_elapsed_secs >= 7.0 {
                            log::warn!(
                                "playback stalled at {:.1}s for >=7s; triggering automatic stream recovery",
                                self.position_secs
                            );
                            self.stall_elapsed_secs = 0.0;
                            status.failed = true;
                        }
                    }
                } else {
                    self.stall_elapsed_secs = 0.0;
                }
                if polled.ended {
                    status.ended = true;
                }
                if polled.playback_error.is_some() {
                    status.failed = true;
                }
            }
        } else if self.playing && !scrubber_dragging && !self.resolving {
            self.position_secs += f64::from(dt_secs);
            if self.duration_secs > 0.5 && self.position_secs >= self.duration_secs {
                self.position_secs = self.duration_secs;
                status.ended = true;
            }
        }

        // Last.fm scrobble rule: played >= 50% of track OR >= 240 seconds (and duration >= 30s).
        if self.playing && !self.scrobbled_current && self.duration_secs >= 30.0 {
            let threshold = (self.duration_secs * 0.5).min(240.0);
            if self.position_secs >= threshold {
                self.scrobbled_current = true;
                status.scrobble_ready = self.current_track().cloned();
            }
        }

        status
    }

    fn next_epoch(&self) -> u64 {
        if let Some(ref deck) = self.deck {
            deck.next_load_epoch()
        } else {
            self.playback_epoch.wrapping_add(1)
        }
    }

    fn begin_current_track(&mut self) -> Option<(u64, Track)> {
        let track = self.current_track()?.clone();
        self.playing = true;
        self.position_secs = 0.0;
        self.duration_secs = f64::from(track.duration_secs);
        self.resolving = true;
        self.retry_count = 0;
        self.last_retry_pos_secs = None;
        self.pending_resume_secs = None;
        self.stall_elapsed_secs = 0.0;
        self.resolving_elapsed_secs = 0.0;
        self.last_observed_pos_secs = 0.0;
        self.active_lyrics = Lyrics::default();
        self.ping_sent = false;
        self.pending_ping_url = None;
        self.scrobbled_current = false;
        self.playback_epoch = self.next_epoch();
        Some((self.playback_epoch, track))
    }

    fn fisher_yates<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            items.swap(i, j);
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.shuffle_seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.shuffle_seed = x;
        x
    }
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
