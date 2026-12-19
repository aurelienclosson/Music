//! Native in-process audio engine combining `libmpv` FFI with `seaowcore::audio` DSP filter chains
//! and a deterministic simulated playback deck fallback for headless CI environments.

pub mod mpv_ffi;

use std::path::Path;

use mpv_ffi::{MpvClient, MpvVideoSurfaceConfig};
use seaowcore::audio::Audio;

/// Active audio output runtime mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackendKind {
    /// Hardware audio output via in-process dynamically loaded `libmpv`.
    LibMpv,
    /// Deterministic headless timer playback when `libmpv` is absent (e.g., CI containers).
    Simulated,
}

impl AudioBackendKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LibMpv => "libmpv (In-Process)",
            Self::Simulated => "Simulated Deck (Headless)",
        }
    }
}

/// Snapshot emitted on each playback clock tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackTick {
    pub position_secs: f64,
    pub ended: bool,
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
    LibMpv {
        client: MpvClient,
        fallback_clock: SimulatedDeck,
        has_live_stream: bool,
    },
    Simulated(SimulatedDeck),
}

/// Single-process native audio controller driving `libmpv` or the headless fallback deck.
pub struct NativeAudioEngine {
    backend: BackendImpl,
    audio_settings: Audio,
    active_filter_chain: String,
    video_surface: MpvVideoSurfaceConfig,
}

impl NativeAudioEngine {
    /// Initializes the audio engine, probing `libmpv` dynamically and falling back cleanly to
    /// `Simulated` playback when `libmpv` is not installed on the system.
    pub fn new(confined_bin_dir: Option<&Path>, initial_settings: Audio) -> Self {
        let clean = initial_settings.sanitized();
        let filter_chain = clean.filter_chain();

        match MpvClient::try_load(confined_bin_dir) {
            Ok(client) => {
                if !filter_chain.is_empty() {
                    let _ = client.set_audio_filter(&filter_chain);
                }
                log::info!("Initialized in-process libmpv audio engine (config=no, ytdl=no)");
                Self {
                    backend: BackendImpl::LibMpv {
                        client,
                        fallback_clock: SimulatedDeck::default(),
                        has_live_stream: false,
                    },
                    audio_settings: clean,
                    active_filter_chain: filter_chain,
                    video_surface: MpvVideoSurfaceConfig::headless_audio(),
                }
            }
            Err(reason) => {
                log::info!(
                    "libmpv unavailable ({}); running headless simulated playback deck",
                    mpv_ffi::scrub_diagnostic(&reason)
                );
                Self::new_simulated(clean)
            }
        }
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

    pub const fn backend_kind(&self) -> AudioBackendKind {
        match self.backend {
            BackendImpl::LibMpv { .. } => AudioBackendKind::LibMpv,
            BackendImpl::Simulated(_) => AudioBackendKind::Simulated,
        }
    }

    pub fn active_filter_chain(&self) -> &str {
        &self.active_filter_chain
    }

    pub const fn video_surface(&self) -> MpvVideoSurfaceConfig {
        self.video_surface
    }

    /// Switches `libmpv` between `vo=null` (audio-only) and embedded `--wid` (`vo=gpu`) video rendering.
    pub fn apply_video_surface(&mut self, next: MpvVideoSurfaceConfig) {
        if self.video_surface == next {
            return;
        }
        if let BackendImpl::LibMpv { client, .. } = &self.backend {
            let _ = client.apply_video_surface(&next);
        }
        self.video_surface = next;
    }

    /// Applies updated 10-band EQ, EBU R128 loudness normalization, crossfade, and quality settings.
    pub fn apply_audio_settings(&mut self, next: Audio) {
        let clean = next.sanitized();
        let chain = clean.filter_chain();
        if let BackendImpl::LibMpv { client, .. } = &self.backend {
            let _ = client.set_audio_filter(&chain);
        }
        self.audio_settings = clean;
        self.active_filter_chain = chain;
    }

    /// Loads a new track stream (or resets the simulated playhead when `stream_url` is `None`).
    pub fn load_track(&mut self, stream_url: Option<&str>, duration_secs: f64) {
        let safe_duration = if duration_secs.is_finite() && duration_secs > 1.0 {
            duration_secs
        } else {
            180.0
        };
        match &mut self.backend {
            BackendImpl::LibMpv {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                fallback_clock.position_secs = 0.0;
                fallback_clock.duration_secs = safe_duration;
                if let Some(url) = stream_url.filter(|u| !u.is_empty()) {
                    *has_live_stream = client.load_url(url).is_ok();
                    if *has_live_stream && fallback_clock.playing {
                        let _ = client.set_paused(false);
                    }
                } else {
                    *has_live_stream = false;
                    let _ = client.stop();
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.position_secs = 0.0;
                deck.duration_secs = safe_duration;
            }
        }
    }

    /// Starts or pauses audio playback.
    pub fn set_playing(&mut self, playing: bool) {
        match &mut self.backend {
            BackendImpl::LibMpv {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                fallback_clock.playing = playing;
                if *has_live_stream {
                    let _ = client.set_paused(!playing);
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.playing = playing;
            }
        }
    }

    /// Seeks to an exact position in seconds (`0.001s` resolution).
    pub fn seek(&mut self, position_secs: f64) {
        match &mut self.backend {
            BackendImpl::LibMpv {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                let clamped = position_secs.clamp(0.0, fallback_clock.duration_secs);
                fallback_clock.position_secs = clamped;
                if *has_live_stream {
                    let _ = client.seek_seconds(clamped);
                }
            }
            BackendImpl::Simulated(deck) => {
                deck.position_secs = position_secs.clamp(0.0, deck.duration_secs);
            }
        }
    }

    /// Updates output volume (`0..=100`) and mute state.
    pub fn set_volume(&mut self, volume: u8, muted: bool) {
        let clamped = volume.min(100);
        match &mut self.backend {
            BackendImpl::LibMpv {
                client,
                fallback_clock,
                ..
            } => {
                fallback_clock.volume = clamped;
                fallback_clock.muted = muted;
                let _ = client.set_volume(clamped, muted);
            }
            BackendImpl::Simulated(deck) => {
                deck.volume = clamped;
                deck.muted = muted;
            }
        }
    }

    /// Advances playback time by `dt_secs` (or reads live `libmpv` `time-pos`) and reports EOF.
    pub fn tick(&mut self, dt_secs: f64) -> PlaybackTick {
        let step = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(0.5)
        } else {
            0.0
        };

        match &mut self.backend {
            BackendImpl::LibMpv {
                client,
                fallback_clock,
                has_live_stream,
            } => {
                if *has_live_stream {
                    if let Some(pos) = client.position_seconds() {
                        fallback_clock.position_secs =
                            pos.clamp(0.0, fallback_clock.duration_secs);
                        let ended = fallback_clock.duration_secs > 0.0
                            && fallback_clock.position_secs >= fallback_clock.duration_secs;
                        return PlaybackTick {
                            position_secs: fallback_clock.position_secs,
                            ended,
                        };
                    }
                }
                advance_deck(fallback_clock, step)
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
                ended: true,
            };
        }
    }
    PlaybackTick {
        position_secs: deck.position_secs,
        ended: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mpv_ffi::{candidate_library_paths, scrub_diagnostic, zero_leak_mpv_options};
    use seaowcore::audio::BANDS;

    #[test]
    fn mpv_options_enforce_zero_appdata_config_and_zero_ytdlp_spawning() {
        let opts = zero_leak_mpv_options();
        let find = |key: &str| opts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);

        assert_eq!(find("config"), Some("no"), "libmpv must never touch %APPDATA%\\mpv");
        assert_eq!(find("load-scripts"), Some("no"));
        assert_eq!(find("ytdl"), Some("no"), "libmpv must never spawn external yt-dlp");
        assert_eq!(find("vo"), Some("null"), "libmpv must never open a video window");
        assert_eq!(find("force-window"), Some("no"));
        assert_eq!(find("terminal"), Some("no"));
        assert_eq!(find("audio-client-name"), Some("Seaow Music"));
    }

    #[test]
    fn candidate_discovery_never_references_deno_or_ytdlp() {
        let candidates = candidate_library_paths(Some(Path::new("/tmp/Seaow/Music/bin")));
        assert!(!candidates.is_empty());
        for path in &candidates {
            let s = path.to_string_lossy().to_ascii_lowercase();
            assert!(!s.contains("deno"), "must never probe deno: {s}");
            assert!(!s.contains("yt-dlp"), "must never probe yt-dlp: {s}");
            assert!(s.contains("mpv"));
        }
    }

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
    fn equalizer_and_loudness_filter_chain_integrates_seaowcore_audio() {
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

        // Paused deck does not advance.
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
