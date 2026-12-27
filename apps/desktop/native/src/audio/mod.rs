//! Native in-process pure-Rust audio engine backed directly by
//! `engine::desktop::audio_symphonia::SymphoniaClient` (`symphonia 0.6` + `symphonia-opus` +
//! `cpal`) with zero `libmpv` dependency, RAM-only `.seao` v2 offline decryption (`seao://`),
//! 10-band RBJ biquad EQ + adaptive loudness normalization, and a deterministic `Simulated` deck
//! fallback for headless CI environments.

pub mod mpv_ffi;

use std::path::Path;
use std::sync::Arc;

use engine::audio::Audio;
use engine::desktop::audio_symphonia::SymphoniaClient;
use engine::desktop::crossfade::perceptual_mpv_volume;
use engine::desktop::mpv_ffi::MpvPolledEvent;
use engine::desktop::seao_stream::format_seao_uri;
use engine::runtime::{ResolvedPlaybackSource, SeaowRuntime};
use mpv_ffi::{scrub_diagnostic, MpvVideoSurfaceConfig};

/// Active audio output runtime mode.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackendKind {
    /// Pure-Rust Symphonia + Opus + CPAL hardware audio output.
    Symphonia,
    /// Deterministic headless timer playback when no audio hardware exists (e.g., CI containers).
    Simulated,
}

/// Snapshot emitted on each playback clock tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackTick {
    pub position_secs: f64,
    pub duration_secs: Option<f64>,
    pub ended: bool,
    pub playback_error: Option<i32>,
    pub playback_restarted: bool,
}

#[derive(Debug, Clone)]
struct SimulatedDeck {
    position_secs: f64,
    duration_secs: f64,
    playing: bool,
    volume: u8,
    muted: bool,
}

impl Default for SimulatedDeck {
    fn default() -> Self {
        Self {
            position_secs: 0.0,
            duration_secs: 210.0,
            playing: false,
            volume: 78,
            muted: false,
        }
    }
}

enum BackendImpl {
    Symphonia {
        client: SymphoniaClient,
        fallback_clock: SimulatedDeck,
        has_live_stream: bool,
    },
    Simulated(SimulatedDeck),
}

/// Single-process native audio controller driving pure-Rust `SymphoniaClient` or `SimulatedDeck`.
pub struct NativeAudioEngine {
    backend: BackendImpl,
    audio_settings: Audio,
    active_filter_chain: String,
    video_surface: MpvVideoSurfaceConfig,
}

impl NativeAudioEngine {
    /// Initializes the pure-Rust Symphonia + CPAL audio engine when `runtime` and hardware audio
    /// output are available, degrading cleanly to `Simulated` on headless CI hosts.
    pub fn new(
        _confined_bin_dir: Option<&Path>,
        initial_settings: Audio,
        runtime: Option<Arc<SeaowRuntime>>,
    ) -> Self {
        let clean = initial_settings.sanitized();
        let filter_chain = clean.filter_chain();

        if let Some(rt) = runtime {
            match SymphoniaClient::try_open(rt) {
                Ok(client) => {
                    client.set_audio_settings(clean.clone());
                    let fallback = SimulatedDeck::default();
                    client.set_volume_float(
                        perceptual_mpv_volume(fallback.volume, fallback.muted),
                        fallback.muted,
                    );
                    log::info!(
                        "Initialized pure-Rust Symphonia + Opus + CPAL audio engine (zero libmpv)"
                    );
                    return Self {
                        backend: BackendImpl::Symphonia {
                            client,
                            fallback_clock: fallback,
                            has_live_stream: false,
                        },
                        audio_settings: clean,
                        active_filter_chain: filter_chain,
                        video_surface: MpvVideoSurfaceConfig::headless_audio(),
                    };
                }
                Err(reason) => {
                    log::info!(
                        "CPAL audio output unavailable ({}); running headless simulated playback deck",
                        scrub_diagnostic(&reason)
                    );
                }
            }
        }
        Self::new_simulated(clean)
    }

    /// Constructs a deterministic headless audio engine (used in CI and unit tests).
    pub fn new_simulated(initial_settings: Audio) -> Self {
        let clean = initial_settings.sanitized();
        let filter_chain = clean.filter_chain();
        Self {
            backend: BackendImpl::Simulated(SimulatedDeck::default()),
            audio_settings: clean,
            active_filter_chain: filter_chain,
            video_surface: MpvVideoSurfaceConfig::headless_audio(),
        }
    }

    #[cfg(test)]
    pub const fn backend_kind(&self) -> AudioBackendKind {
        match self.backend {
            BackendImpl::Symphonia { .. } => AudioBackendKind::Symphonia,
            BackendImpl::Simulated(_) => AudioBackendKind::Simulated,
        }
    }

    #[cfg(test)]
    pub fn active_filter_chain(&self) -> &str {
        &self.active_filter_chain
    }

    #[cfg(test)]
    pub const fn video_surface(&self) -> MpvVideoSurfaceConfig {
        self.video_surface
    }

    /// Records the active window video-surface descriptor for window-mode state coordination.
    pub fn apply_video_surface(&mut self, next: MpvVideoSurfaceConfig) {
        self.video_surface = next;
    }

    /// Applies updated 10-band EQ, loudness normalization, crossfade, and quality settings live.
    pub fn apply_audio_settings(&mut self, next: Audio) {
        let clean = next.sanitized();
        let chain = clean.filter_chain();
        if let BackendImpl::Symphonia { client, .. } = &self.backend {
            client.set_audio_settings(clean.clone());
        }
        self.audio_settings = clean;
        self.active_filter_chain = chain;
    }

    /// Loads a resolved playback source (`Offline` `.seao` v2 in-RAM `seao://` OR signed HTTPS stream).
    pub fn load_resolved_source(
        &mut self,
        source: &ResolvedPlaybackSource,
        duration_secs: f64,
    ) -> Result<(), String> {
        match source {
            ResolvedPlaybackSource::Offline { track_id, .. } => {
                let uri = format_seao_uri(track_id)
                    .ok_or_else(|| "invalid offline track identifier".to_owned())?;
                self.load_track_with_ua(Some(&uri), None, duration_secs)
            }
            ResolvedPlaybackSource::Stream {
                url, user_agent, ..
            } => self.load_track_with_ua(Some(url), Some(user_agent.as_str()), duration_secs),
        }
    }

    /// Loads a new track stream (or stops/resets when `stream_url` is `None`).
    pub fn load_track(&mut self, stream_url: Option<&str>, duration_secs: f64) {
        let _ = self.load_track_with_ua(stream_url, None, duration_secs);
    }

    /// Loads a URL (`seao://` or HTTPS) with optional per-stream HTTP `user-agent` into Symphonia.
    pub fn load_track_with_ua(
        &mut self,
        stream_url: Option<&str>,
        user_agent: Option<&str>,
        duration_secs: f64,
    ) -> Result<(), String> {
        let safe_duration = if duration_secs.is_finite() && duration_secs > 1.0 {
            duration_secs
        } else {
            180.0
        };
        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                fallback_clock.position_secs = 0.0;
                fallback_clock.duration_secs = safe_duration;
                if let Some(url) = stream_url.filter(|u| !u.is_empty()) {
                    let res = client.load_url_with_options(
                        url,
                        user_agent,
                        None,
                        fallback_clock.playing,
                    );
                    *has_live_stream = res.is_ok();
                    res
                } else {
                    *has_live_stream = false;
                    client.stop();
                    Ok(())
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.position_secs = 0.0;
                deck.duration_secs = safe_duration;
                Ok(())
            }
        }
    }

    /// Starts or pauses audio playback.
    pub fn set_playing(&mut self, playing: bool) {
        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                fallback_clock.playing = playing;
                if *has_live_stream {
                    client.set_paused(!playing);
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.playing = playing;
            }
        }
    }

    /// Stops playback and unloads any active stream cleanly.
    pub fn stop(&mut self) {
        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                fallback_clock.playing = false;
                fallback_clock.position_secs = 0.0;
                *has_live_stream = false;
                client.stop();
            }
            BackendImpl::Simulated(deck) => {
                deck.playing = false;
                deck.position_secs = 0.0;
            }
        }
    }

    /// Seeks to an exact position in seconds.
    pub fn seek(&mut self, position_secs: f64) {
        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                let clamped = position_secs.clamp(0.0, fallback_clock.duration_secs);
                fallback_clock.position_secs = clamped;
                if *has_live_stream {
                    client.seek_seconds(clamped);
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.position_secs = position_secs.clamp(0.0, deck.duration_secs);
            }
        }
    }

    /// Updates output volume (`0..=100`) and mute state using the canonical perceptual curve.
    pub fn set_volume(&mut self, volume: u8, muted: bool) {
        let clamped = volume.min(100);
        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                ..
            } => {
                fallback_clock.volume = clamped;
                fallback_clock.muted = muted;
                client.set_volume_float(perceptual_mpv_volume(clamped, muted), muted);
            }
            BackendImpl::Simulated(deck) => {
                deck.volume = clamped;
                deck.muted = muted;
            }
        }
    }

    /// Advances playback time by `dt_secs` (or drains live Symphonia events and played position).
    pub fn tick(&mut self, dt_secs: f64) -> PlaybackTick {
        let step = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(0.5)
        } else {
            0.0
        };

        match &mut self.backend {
            BackendImpl::Symphonia {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                let mut ended = false;
                let mut playback_error = None;
                let mut playback_restarted = false;
                for ev in client.poll_events() {
                    match ev {
                        MpvPolledEvent::EndFileEof => {
                            ended = true;
                            *has_live_stream = false;
                        }
                        MpvPolledEvent::EndFileError(code) => {
                            playback_error = Some(code);
                            *has_live_stream = false;
                        }
                        MpvPolledEvent::PlaybackRestart | MpvPolledEvent::FileLoaded => {
                            playback_restarted = true;
                        }
                        MpvPolledEvent::StartFile | MpvPolledEvent::EndFileStop => {}
                    }
                }

                if *has_live_stream && client.is_eof_reached() {
                    ended = true;
                    *has_live_stream = false;
                }

                let live_duration = if *has_live_stream {
                    client.duration_seconds()
                } else {
                    None
                };
                if let Some(d) = live_duration {
                    fallback_clock.duration_secs = d;
                }

                if *has_live_stream {
                    if let Some(pos) = client.position_seconds() {
                        fallback_clock.position_secs =
                            pos.clamp(0.0, fallback_clock.duration_secs.max(pos));
                    }
                    return PlaybackTick {
                        position_secs: fallback_clock.position_secs,
                        duration_secs: live_duration,
                        ended,
                        playback_error,
                        playback_restarted,
                    };
                }

                PlaybackTick {
                    position_secs: fallback_clock.position_secs,
                    duration_secs: live_duration,
                    ended,
                    playback_error,
                    playback_restarted,
                }
            }
            BackendImpl::Simulated(deck) => advance_deck(deck, step),
        }
    }
}

fn advance_deck(deck: &mut SimulatedDeck, step: f64) -> PlaybackTick {
    if deck.playing && deck.duration_secs > 0.0 {
        deck.position_secs = (deck.position_secs + step).min(deck.duration_secs);
        if deck.position_secs >= deck.duration_secs {
            deck.playing = false;
            return PlaybackTick {
                position_secs: deck.duration_secs,
                duration_secs: Some(deck.duration_secs),
                ended: true,
                playback_error: None,
                playback_restarted: false,
            };
        }
    }
    PlaybackTick {
        position_secs: deck.position_secs,
        duration_secs: Some(deck.duration_secs),
        ended: false,
        playback_error: None,
        playback_restarted: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::audio::BANDS;

    #[test]
    fn diagnostic_scrubber_redacts_googlevideo_urls_and_video_ids() {
        let raw = "stream failed https://rr3---sn-4g5e6n.googlevideo.com/videoplayback?ip=1.2.3.4&v=dQw4w9WgXcQ err";
        let clean = scrub_diagnostic(raw);
        assert!(!clean.contains("googlevideo.com"));
        assert!(!clean.contains("1.2.3.4"));
        assert!(!clean.contains("dQw4w9WgXcQ"));
        assert!(clean.contains("<redacted_stream>"));
    }

    #[test]
    fn equalizer_and_loudness_filter_chain_integrates_engine_audio() {
        let mut engine = NativeAudioEngine::new_simulated(Audio::default());
        assert_eq!(engine.backend_kind(), AudioBackendKind::Simulated);
        assert_eq!(engine.active_filter_chain(), "");

        let mut bands = vec![0.0; BANDS.len()];
        bands[0] = 3.5;
        bands[9] = -2.0;
        engine.apply_audio_settings(Audio {
            bands,
            crossfade: true,
            crossfade_seconds: 6,
            quality: "high".into(),
            normalize: true,
        });

        let chain = engine.active_filter_chain();
        assert!(chain.contains("equalizer=f=31:t=o:w=1:g=3.5"));
        assert!(chain.contains("equalizer=f=16000:t=o:w=1:g=-2.0"));
        assert!(chain.contains("alimiter=limit=0.95:level=0"));
        assert!(chain.contains("loudnorm=I=-14:TP=-1.5:LRA=11:linear=true"));
    }

    #[test]
    fn simulated_playback_fallback_advances_seeks_and_signals_eof() {
        let mut engine = NativeAudioEngine::new_simulated(Audio::default());
        engine.load_track(None, 10.0);
        engine.set_volume(65, false);

        assert_eq!(engine.tick(0.5).position_secs, 0.0);

        engine.set_playing(true);
        let t1 = engine.tick(0.5);
        assert!((t1.position_secs - 0.5).abs() < 1e-6);
        assert!(!t1.ended);

        engine.seek(9.75);
        let t2 = engine.tick(0.4);
        assert!((t2.position_secs - 10.0).abs() < 1e-6);
        assert!(t2.ended);
    }
}
