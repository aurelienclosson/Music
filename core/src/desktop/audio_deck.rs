//! Low-level Desktop playback deck abstraction (`DeckSlot`) wrapping either the pure-Rust
//! [`SymphoniaClient`] backend, an opt-in legacy [`MpvClient`], or a deterministic wall-clock
//! [`SimulatedDeck`] for headless CI and fallback.

use std::time::Instant;

use serde::Serialize;

use crate::audio::Audio;
use crate::error::CoreError;

use super::audio_symphonia::SymphoniaClient;
use super::crossfade::perceptual_mpv_volume;
use super::mpv_ffi::{MpvClient, MpvPolledEvent};

pub(crate) const DEFAULT_SIMULATED_DURATION_SECS: f64 = 210.0;
pub(crate) const DEFAULT_VOLUME: u8 = 78;

/// Validated playback target ready to load onto a desktop deck (either `seao://` or HTTPS URL).
#[derive(Debug, Clone)]
pub struct PreparedTrackSource {
    pub track_id: String,
    pub stream_url: String,
    pub user_agent: Option<String>,
    pub is_offline: bool,
    pub ping_url: Option<String>,
    pub duration_secs: Option<f64>,
}

/// Initialization receipt returned by `desktop_audio_init`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAudioInitResult {
    pub initialized: bool,
    pub simulated: bool,
    pub backend: &'static str,
    pub seao_registered: bool,
    pub filter_chain: String,
}

/// Crossfade initiation receipt returned by `desktop_audio_crossfade_to`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopCrossfadeResult {
    pub track_id: String,
    pub is_offline: bool,
    pub ping_url: Option<String>,
    pub crossfade_seconds: f64,
    pub active: bool,
}

/// Live audio telemetry snapshot returned by `desktop_audio_poll_state`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAudioPollState {
    pub initialized: bool,
    pub simulated: bool,
    pub backend: &'static str,
    pub track_id: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub playing: bool,
    pub loading: bool,
    pub buffering: bool,
    pub ended: bool,
    pub playback_error: Option<String>,
    pub playback_restarted: bool,
    pub crossfading: bool,
    pub volume: u8,
    pub muted: bool,
}

impl DesktopAudioPollState {
    /// Deterministic idle snapshot returned prior to `desktop_audio_init`.
    pub fn idle(volume: u8, muted: bool) -> Self {
        Self {
            initialized: false,
            simulated: false,
            backend: "simulated",
            track_id: None,
            position_secs: 0.0,
            duration_secs: 0.0,
            playing: false,
            loading: false,
            buffering: false,
            ended: false,
            playback_error: None,
            playback_restarted: false,
            crossfading: false,
            volume,
            muted,
        }
    }
}

#[derive(Debug)]
pub(crate) struct SimulatedDeck {
    pub position_secs: f64,
    pub duration_secs: f64,
    pub playing: bool,
    pub last_clock: Instant,
    pub simulated_volume: f64,
}

impl SimulatedDeck {
    pub fn new(now: Instant) -> Self {
        Self {
            position_secs: 0.0,
            duration_secs: 0.0,
            playing: false,
            last_clock: now,
            simulated_volume: perceptual_mpv_volume(DEFAULT_VOLUME, false),
        }
    }

    pub fn advance_to(&mut self, now: Instant) -> bool {
        if self.playing && self.duration_secs > 0.0 {
            let dt = now
                .duration_since(self.last_clock)
                .as_secs_f64()
                .clamp(0.0, 60.0);
            self.last_clock = now;
            self.position_secs += dt;
            if self.position_secs >= self.duration_secs {
                self.position_secs = self.duration_secs;
                self.playing = false;
                return true;
            }
        } else {
            self.last_clock = now;
        }
        false
    }
}

pub(crate) enum DeckBackend {
    Symphonia(SymphoniaClient),
    Mpv(MpvClient),
    Simulated,
}

pub(crate) struct DeckSlot {
    pub backend: DeckBackend,
    pub sim: SimulatedDeck,
    pub track_id: Option<String>,
    pub has_live_stream: bool,
    pub awaiting_start_file: bool,
    pub loaded: bool,
    pub loading: bool,
    pub buffering: bool,
    pub playing: bool,
    pub pending_ended: bool,
    pub pending_restarted: bool,
    pub playback_error: Option<CoreError>,
}

impl DeckSlot {
    pub fn new_simulated(now: Instant) -> Self {
        Self::with_backend(DeckBackend::Simulated, now)
    }

    pub fn new_symphonia(client: SymphoniaClient, now: Instant) -> Self {
        Self::with_backend(DeckBackend::Symphonia(client), now)
    }

    pub fn new_mpv(client: MpvClient, now: Instant) -> Self {
        Self::with_backend(DeckBackend::Mpv(client), now)
    }

    fn with_backend(backend: DeckBackend, now: Instant) -> Self {
        Self {
            backend,
            sim: SimulatedDeck::new(now),
            track_id: None,
            has_live_stream: false,
            awaiting_start_file: false,
            loaded: false,
            loading: false,
            buffering: false,
            playing: false,
            pending_ended: false,
            pending_restarted: false,
            playback_error: None,
        }
    }

    pub fn localized_error(&self, lang: &str) -> Option<String> {
        self.playback_error.as_ref().map(|e| e.user_message(lang))
    }

    pub fn load(
        &mut self,
        source: &PreparedTrackSource,
        auto_play: bool,
        start_seconds: Option<f64>,
        now: Instant,
    ) -> Result<f64, String> {
        let start = start_seconds
            .filter(|s| s.is_finite() && *s >= 0.0)
            .unwrap_or(0.0);
        let live_hint_duration = source
            .duration_secs
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or(0.0);
        let sim_hint_duration = source
            .duration_secs
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or(DEFAULT_SIMULATED_DURATION_SECS);
        self.track_id = Some(source.track_id.clone());
        self.pending_ended = false;
        self.playback_error = None;

        match &self.backend {
            DeckBackend::Symphonia(client) => {
                let _ = client.poll_events();
                client.load_url_with_options(
                    &source.stream_url,
                    source.user_agent.as_deref(),
                    (start > 0.0).then_some(start),
                    auto_play,
                )?;
                self.has_live_stream = true;
                self.awaiting_start_file = true;
                self.loaded = false;
                self.loading = true;
                self.buffering = auto_play;
                self.playing = auto_play;
                self.sim.duration_secs = live_hint_duration;
                self.sim.position_secs = if live_hint_duration > 0.0 {
                    start.min(live_hint_duration)
                } else {
                    start
                };
                self.sim.last_clock = now;
                Ok(live_hint_duration)
            }
            DeckBackend::Mpv(client) => {
                // Drain stale events queued for the previous track before queuing `loadfile ... replace`.
                let _ = client.poll_events();
                let _ = client.set_paused(!auto_play);
                client.load_url_with_options(
                    &source.stream_url,
                    source.user_agent.as_deref(),
                    (start > 0.0).then_some(start),
                )?;
                self.has_live_stream = true;
                self.awaiting_start_file = true;
                self.loaded = false;
                self.loading = true;
                self.buffering = auto_play;
                self.playing = auto_play;
                self.sim.duration_secs = live_hint_duration;
                self.sim.position_secs = if live_hint_duration > 0.0 {
                    start.min(live_hint_duration)
                } else {
                    start
                };
                self.sim.last_clock = now;
                Ok(live_hint_duration)
            }
            DeckBackend::Simulated => {
                self.sim.duration_secs = sim_hint_duration;
                self.sim.position_secs = start.min(sim_hint_duration);
                self.sim.playing = auto_play;
                self.sim.last_clock = now;
                self.has_live_stream = true;
                self.awaiting_start_file = false;
                self.loaded = true;
                self.loading = false;
                self.buffering = false;
                self.playing = auto_play;
                self.pending_restarted = true;
                Ok(sim_hint_duration)
            }
        }
    }

    pub fn set_playing(&mut self, playing: bool, now: Instant) {
        match &self.backend {
            DeckBackend::Symphonia(client) => client.set_paused(!playing),
            DeckBackend::Mpv(client) => {
                let _ = client.set_paused(!playing);
            }
            DeckBackend::Simulated => {
                let _ = self.sim.advance_to(now);
                self.sim.playing = playing && self.has_live_stream;
                self.sim.last_clock = now;
            }
        }
        self.playing = playing && self.has_live_stream;
        if playing {
            self.playback_error = None;
        }
    }

    pub fn seek(&mut self, position_secs: f64, now: Instant) -> f64 {
        let dur = self.duration_secs();
        let clamped = if position_secs.is_finite() {
            if dur > 0.0 {
                position_secs.clamp(0.0, dur)
            } else {
                position_secs.max(0.0)
            }
        } else {
            0.0
        };
        match &self.backend {
            DeckBackend::Symphonia(client) => client.seek_seconds(clamped),
            DeckBackend::Mpv(client) => {
                let _ = client.seek_seconds(clamped);
            }
            DeckBackend::Simulated => {}
        }
        self.sim.position_secs = clamped;
        self.sim.last_clock = now;
        self.pending_ended = false;
        clamped
    }

    pub fn set_volume_float(&mut self, mpv_vol: f64, muted: bool) {
        match &self.backend {
            DeckBackend::Symphonia(client) => client.set_volume_float(mpv_vol, muted),
            DeckBackend::Mpv(client) => {
                let _ = client.set_volume_float(mpv_vol, muted);
            }
            DeckBackend::Simulated => {
                self.sim.simulated_volume = if muted {
                    0.0
                } else {
                    mpv_vol.clamp(0.0, 100.0)
                };
            }
        }
    }

    pub fn set_audio_settings(&mut self, settings: &Audio, filter_chain: &str) {
        match &self.backend {
            DeckBackend::Symphonia(client) => client.set_audio_settings(settings.clone()),
            DeckBackend::Mpv(client) => {
                let _ = client.set_audio_filter(filter_chain);
            }
            DeckBackend::Simulated => {}
        }
    }

    pub fn stop(&mut self, now: Instant) {
        match &self.backend {
            DeckBackend::Symphonia(client) => {
                client.stop();
                let _ = client.poll_events();
            }
            DeckBackend::Mpv(client) => {
                let _ = client.stop();
                let _ = client.poll_events();
            }
            DeckBackend::Simulated => {}
        }
        self.track_id = None;
        self.has_live_stream = false;
        self.awaiting_start_file = false;
        self.loaded = false;
        self.loading = false;
        self.buffering = false;
        self.playing = false;
        self.pending_ended = false;
        self.pending_restarted = false;
        self.playback_error = None;
        self.sim.position_secs = 0.0;
        self.sim.duration_secs = 0.0;
        self.sim.playing = false;
        self.sim.last_clock = now;
    }

    pub fn position_secs(&self) -> f64 {
        if self.awaiting_start_file {
            return self.sim.position_secs;
        }
        match &self.backend {
            DeckBackend::Symphonia(client) => client
                .position_seconds()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(self.sim.position_secs),
            DeckBackend::Mpv(client) => client
                .position_seconds()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(self.sim.position_secs),
            DeckBackend::Simulated => self.sim.position_secs,
        }
    }

    pub fn duration_secs(&self) -> f64 {
        if self.awaiting_start_file {
            return self.sim.duration_secs;
        }
        match &self.backend {
            DeckBackend::Symphonia(client) => {
                client.duration_seconds().unwrap_or(self.sim.duration_secs)
            }
            DeckBackend::Mpv(client) => {
                client.duration_seconds().unwrap_or(self.sim.duration_secs)
            }
            DeckBackend::Simulated => self.sim.duration_secs,
        }
    }

    pub(crate) fn apply_mpv_event(&mut self, ev: MpvPolledEvent) {
        match ev {
            MpvPolledEvent::StartFile => {
                self.awaiting_start_file = false;
                self.loading = true;
                self.loaded = false;
                self.has_live_stream = true;
                self.playback_error = None;
            }
            MpvPolledEvent::FileLoaded | MpvPolledEvent::PlaybackRestart => {
                self.awaiting_start_file = false;
                self.loading = false;
                self.loaded = true;
                self.pending_restarted = true;
            }
            MpvPolledEvent::EndFileEof => {
                if self.awaiting_start_file {
                    return;
                }
                self.has_live_stream = false;
                self.loading = false;
                self.buffering = false;
                self.playing = false;
                self.pending_ended = true;
            }
            MpvPolledEvent::EndFileStop => {
                if self.awaiting_start_file {
                    return;
                }
                self.has_live_stream = false;
                self.loading = false;
                self.buffering = false;
                self.loaded = false;
            }
            MpvPolledEvent::EndFileError(_) => {
                self.awaiting_start_file = false;
                self.has_live_stream = false;
                self.loading = false;
                self.buffering = false;
                self.loaded = false;
                self.playing = false;
                self.playback_error = Some(CoreError::PlaybackUnavailable(
                    "This track is unavailable right now.".into(),
                ));
            }
        }
    }

    pub fn poll(&mut self, now: Instant) {
        let events = match &self.backend {
            DeckBackend::Symphonia(client) => Some(client.poll_events()),
            DeckBackend::Mpv(client) => Some(client.poll_events()),
            DeckBackend::Simulated => None,
        };
        if let Some(events) = events {
            for ev in events {
                self.apply_mpv_event(ev);
            }
            let (eof, paused_cache, dur, pos) = match &self.backend {
                DeckBackend::Symphonia(c) => (
                    c.is_eof_reached(),
                    c.is_paused_for_cache(),
                    c.duration_seconds(),
                    c.position_seconds(),
                ),
                DeckBackend::Mpv(c) => (
                    c.is_eof_reached(),
                    c.is_paused_for_cache(),
                    c.duration_seconds(),
                    c.position_seconds(),
                ),
                DeckBackend::Simulated => (false, false, None, None),
            };
            if self.has_live_stream && self.loaded && !self.awaiting_start_file && eof {
                self.has_live_stream = false;
                self.playing = false;
                self.buffering = false;
                self.pending_ended = true;
            }
            self.buffering = self.loading || (self.playing && paused_cache);
            if !self.awaiting_start_file {
                if let Some(d) = dur {
                    self.sim.duration_secs = d;
                }
                if let Some(p) = pos {
                    self.sim.position_secs = p.max(0.0);
                }
            }
        } else if self.sim.advance_to(now) {
            self.playing = false;
            self.has_live_stream = false;
            self.pending_ended = true;
        }
    }
}
