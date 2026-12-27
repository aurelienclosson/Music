//! Pure-Rust Desktop audio controller backed by lazy dual-deck `symphonia` + `symphonia-opus` +
//! `cpal` (with RAM-only `seao://` decryption and 10-band EQ + loudness normalization), opt-in
//! legacy `libmpv` (`SEAOW_AUDIO_BACKEND=mpv`), and deterministic `SimulatedDeck` fallback.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Instant;

use crate::audio::{Audio, CROSSFADE_MAX};
use crate::runtime::SeaowRuntime;

pub use super::audio_deck::{
    DesktopAudioInitResult, DesktopAudioPollState, DesktopCrossfadeResult, PreparedTrackSource,
};
use super::audio_deck::{DeckSlot, DEFAULT_VOLUME};
use super::audio_symphonia::SymphoniaClient;
use super::crossfade::{perceptual_mpv_volume, CrossfadeState, CrossfadeTick, FADE_STEP};
use super::mpv_ffi::{scrub_diagnostic, MpvClient};

static ACTIVE_CONTROLLERS: OnceLock<Mutex<Vec<Weak<DesktopAudioController>>>> = OnceLock::new();
static LAST_ACTIVE_CONTROLLER: OnceLock<Mutex<Weak<DesktopAudioController>>> = OnceLock::new();

fn active_controllers() -> &'static Mutex<Vec<Weak<DesktopAudioController>>> {
    ACTIVE_CONTROLLERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn last_active_controller() -> &'static Mutex<Weak<DesktopAudioController>> {
    LAST_ACTIVE_CONTROLLER.get_or_init(|| Mutex::new(Weak::new()))
}

/// Stops every active `DesktopAudioController` in this process (used during updater shutdown).
pub fn stop_all_active() {
    let live: Vec<Arc<DesktopAudioController>> = {
        let mut list = active_controllers()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        list.retain(|w| w.strong_count() > 0);
        list.iter().filter_map(Weak::upgrade).collect()
    };
    for controller in live {
        controller.stop();
    }
}

/// Returns the most recently initialized live `DesktopAudioController` for handleless control calls.
pub fn latest_active() -> Option<Arc<DesktopAudioController>> {
    let slot = last_active_controller()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    slot.upgrade()
}

struct AudioInner {
    runtime: Arc<SeaowRuntime>,
    initialized: bool,
    simulated: bool,
    backend_name: &'static str,
    seao_registered: bool,
    confined_bin_dir: Option<PathBuf>,
    decks: [Option<DeckSlot>; 2],
    active_slot: usize,
    volume: u8,
    muted: bool,
    audio_settings: Audio,
    filter_chain: String,
    crossfade: Option<CrossfadeState>,
    last_lang: String,
}

impl AudioInner {
    fn backend_label(&self) -> &'static str {
        if self.initialized && !self.simulated {
            self.backend_name
        } else {
            "simulated"
        }
    }

    fn prefer_legacy_mpv() -> bool {
        std::env::var("SEAOW_AUDIO_BACKEND")
            .ok()
            .is_some_and(|v| v.eq_ignore_ascii_case("mpv"))
    }

    fn open_live_deck(&self, now: Instant, initial_vol: f64) -> Result<(DeckSlot, &'static str, bool), String> {
        if Self::prefer_legacy_mpv() {
            let mut client = MpvClient::try_load(self.confined_bin_dir.as_deref())?;
            let seao_ok = client.register_seao_protocol(Arc::clone(&self.runtime)).is_ok();
            let _ = client.set_audio_filter(&self.filter_chain);
            let _ = client.set_volume_float(initial_vol, self.muted);
            return Ok((DeckSlot::new_mpv(client, now), "libmpv", seao_ok));
        }
        let client = SymphoniaClient::try_open(Arc::clone(&self.runtime))?;
        client.set_audio_settings(self.audio_settings.clone());
        client.set_volume_float(initial_vol, self.muted);
        Ok((DeckSlot::new_symphonia(client, now), "symphonia", true))
    }

    fn ensure_initialized_simulated_locked(&mut self, now: Instant) {
        if !self.initialized {
            let mut deck = DeckSlot::new_simulated(now);
            deck.set_volume_float(perceptual_mpv_volume(self.volume, self.muted), self.muted);
            self.decks[0] = Some(deck);
            self.initialized = true;
            self.simulated = true;
            self.active_slot = 0;
        }
    }

    fn apply_volumes_locked(&mut self) {
        let full = perceptual_mpv_volume(self.volume, self.muted);
        if let Some(ref cf) = self.crossfade {
            let (out_slot, in_slot, out_vol, in_vol) = (
                cf.outgoing_slot,
                cf.incoming_slot,
                full * cf.out_gain,
                full * cf.in_gain,
            );
            if let Some(out_deck) = self.decks[out_slot].as_mut() {
                out_deck.set_volume_float(out_vol, self.muted);
            }
            if let Some(in_deck) = self.decks[in_slot].as_mut() {
                in_deck.set_volume_float(in_vol, self.muted);
            }
        } else {
            let active = self.active_slot;
            if let Some(deck) = self.decks[active].as_mut() {
                deck.set_volume_float(full, self.muted);
            }
        }
    }

    fn cancel_crossfade_locked(&mut self, fade_gen: &AtomicU64, now: Instant) {
        if let Some(cf) = self.crossfade.take() {
            fade_gen.fetch_add(1, Ordering::SeqCst);
            if let Some(out_deck) = self.decks[cf.outgoing_slot].as_mut() {
                out_deck.stop(now);
            }
            self.apply_volumes_locked();
        }
    }

    fn ensure_deck_locked(&mut self, slot: usize, now: Instant) -> bool {
        if self.decks[slot].is_some() {
            return true;
        }
        if self.simulated {
            let mut deck = DeckSlot::new_simulated(now);
            deck.set_volume_float(0.0, self.muted);
            self.decks[slot] = Some(deck);
            return true;
        }
        match self.open_live_deck(now, 0.0) {
            Ok((deck, _, _)) => {
                self.decks[slot] = Some(deck);
                true
            }
            Err(err) => {
                log::warn!(
                    "desktop audio secondary deck unavailable, using single-deck cut: {}",
                    scrub_diagnostic(&err)
                );
                false
            }
        }
    }

    fn advance_crossfade_locked(&mut self, now: Instant) -> bool {
        let Some(mut cf) = self.crossfade.take() else {
            return false;
        };
        if let Some(in_deck) = self.decks[cf.incoming_slot].as_mut() {
            in_deck.poll(now);
        }
        if let Some(out_deck) = self.decks[cf.outgoing_slot].as_mut() {
            out_deck.poll(now);
        }

        let (in_loaded, in_failed, in_active, in_paused, in_ended_naturally) =
            match self.decks[cf.incoming_slot].as_ref() {
                Some(d) => (
                    d.loaded,
                    d.playback_error.is_some(),
                    d.has_live_stream,
                    !d.playing,
                    d.pending_ended && d.playback_error.is_none(),
                ),
                None => (false, true, false, true, false),
            };
        // A naturally ended outgoing deck (`!has_live_stream`) is NOT user-paused; treating it as
        // paused would freeze the incoming ramp and trap the crossfade stepper thread forever.
        let out_paused = self.decks[cf.outgoing_slot]
            .as_ref()
            .is_some_and(|d| d.has_live_stream && !d.playing);
        let paused = in_paused || out_paused;

        let tick = if in_ended_naturally {
            CrossfadeTick::Complete
        } else {
            cf.step(now, in_loaded, in_failed, in_active, paused)
        };

        match tick {
            CrossfadeTick::Wait => {
                self.crossfade = Some(cf);
                true
            }
            CrossfadeTick::Apply { out_gain, in_gain } => {
                let full = perceptual_mpv_volume(self.volume, self.muted);
                if let Some(out_deck) = self.decks[cf.outgoing_slot].as_mut() {
                    out_deck.set_volume_float(full * out_gain, self.muted);
                }
                if let Some(in_deck) = self.decks[cf.incoming_slot].as_mut() {
                    in_deck.set_volume_float(full * in_gain, self.muted);
                }
                self.crossfade = Some(cf);
                true
            }
            CrossfadeTick::Complete => {
                if let Some(out_deck) = self.decks[cf.outgoing_slot].as_mut() {
                    out_deck.stop(now);
                }
                self.active_slot = cf.incoming_slot;
                self.apply_volumes_locked();
                false
            }
            CrossfadeTick::Rollback => {
                if let Some(in_deck) = self.decks[cf.incoming_slot].as_mut() {
                    in_deck.stop(now);
                }
                self.active_slot = cf.outgoing_slot;
                self.apply_volumes_locked();
                false
            }
        }
    }
}

/// Process-safe lazy dual-deck Desktop audio controller attached to `FfiSeaowRuntime`.
pub struct DesktopAudioController {
    inner: Arc<Mutex<AudioInner>>,
    load_epoch: Arc<AtomicU64>,
    fade_generation: Arc<AtomicU64>,
}

impl Drop for DesktopAudioController {
    fn drop(&mut self) {
        self.fade_generation.fetch_add(1, Ordering::SeqCst);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.crossfade = None;
        let now = Instant::now();
        for deck in &mut inner.decks {
            if let Some(d) = deck.as_mut() {
                d.stop(now);
            }
            *deck = None;
        }
    }
}

impl DesktopAudioController {
    /// Creates an uninitialized controller (zero I/O, zero `libmpv` loading, zero threads).
    pub fn new_uninitialized(runtime: Arc<SeaowRuntime>) -> Arc<Self> {
        let defaults = Audio::default().sanitized();
        let filter_chain = defaults.filter_chain();
        let controller = Arc::new(Self {
            inner: Arc::new(Mutex::new(AudioInner {
                runtime,
                initialized: false,
                simulated: false,
                backend_name: "simulated",
                seao_registered: false,
                confined_bin_dir: None,
                decks: [None, None],
                active_slot: 0,
                volume: DEFAULT_VOLUME,
                muted: false,
                audio_settings: defaults,
                filter_chain,
                crossfade: None,
                last_lang: "en".to_owned(),
            })),
            load_epoch: Arc::new(AtomicU64::new(0)),
            fade_generation: Arc::new(AtomicU64::new(0)),
        });
        let mut list = active_controllers()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        list.retain(|w| w.strong_count() > 0);
        list.push(Arc::downgrade(&controller));
        controller
    }

    /// Updates the remembered UI locale used when localizing background playback errors.
    pub fn set_lang(&self, lang: &str) {
        let trimmed = lang.trim();
        if !trimmed.is_empty() {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.last_lang = trimmed.to_owned();
        }
    }

    /// Bumps the lock-free load epoch prior to async network stream resolution.
    pub fn next_load_epoch(&self) -> u64 {
        self.load_epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Initializes the primary audio deck (`libmpv` with `seao://` protocol or `SimulatedDeck`).
    pub fn init(
        self: &Arc<Self>,
        confined_bin_dir: Option<PathBuf>,
        initial_settings: Option<Audio>,
        force_simulated: bool,
    ) -> DesktopAudioInitResult {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.cancel_crossfade_locked(&self.fade_generation, now);
        for deck in &mut inner.decks {
            if let Some(d) = deck.as_mut() {
                d.stop(now);
            }
            *deck = None;
        }

        if let Some(settings) = initial_settings {
            let clean = settings.sanitized();
            inner.filter_chain = clean.filter_chain();
            inner.audio_settings = clean;
        }
        inner.confined_bin_dir = confined_bin_dir;

        let init_vol = perceptual_mpv_volume(inner.volume, inner.muted);
        if force_simulated {
            let mut deck = DeckSlot::new_simulated(now);
            deck.set_volume_float(init_vol, inner.muted);
            inner.decks[0] = Some(deck);
            inner.simulated = true;
            inner.backend_name = "simulated";
            inner.seao_registered = false;
        } else {
            match inner.open_live_deck(now, init_vol) {
                Ok((deck, label, seao_ok)) => {
                    inner.decks[0] = Some(deck);
                    inner.simulated = false;
                    inner.backend_name = label;
                    inner.seao_registered = seao_ok;
                }
                Err(err) => {
                    log::warn!(
                        "desktop audio hardware output unavailable, degrading to simulated deck: {}",
                        scrub_diagnostic(&err)
                    );
                    let mut deck = DeckSlot::new_simulated(now);
                    deck.set_volume_float(init_vol, inner.muted);
                    inner.decks[0] = Some(deck);
                    inner.simulated = true;
                    inner.backend_name = "simulated";
                    inner.seao_registered = false;
                }
            }
        }

        inner.active_slot = 0;
        inner.initialized = true;
        *last_active_controller()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(self);

        DesktopAudioInitResult {
            initialized: true,
            simulated: inner.simulated,
            backend: inner.backend_label(),
            seao_registered: inner.seao_registered,
            filter_chain: inner.filter_chain.clone(),
        }
    }

    /// Loads a validated playback source onto the active deck, aborting any active crossfade.
    pub fn load_prepared(
        self: &Arc<Self>,
        epoch: u64,
        source: &PreparedTrackSource,
        auto_play: bool,
        start_seconds: Option<f64>,
    ) -> Result<(f64, bool), String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if self.load_epoch.load(Ordering::SeqCst) != epoch {
            return Ok((
                source.duration_secs.unwrap_or(0.0),
                inner.simulated || !inner.initialized,
            ));
        }
        inner.ensure_initialized_simulated_locked(now);
        inner.cancel_crossfade_locked(&self.fade_generation, now);
        let active_slot = inner.active_slot;
        let audio_settings = inner.audio_settings.clone();
        let filter_chain = inner.filter_chain.clone();
        let full_vol = perceptual_mpv_volume(inner.volume, inner.muted);
        let muted = inner.muted;
        let Some(deck) = inner.decks[active_slot].as_mut() else {
            return Err("Audio engine is not ready.".into());
        };
        deck.set_audio_settings(&audio_settings, &filter_chain);
        deck.set_volume_float(full_vol, muted);
        let duration = deck.load(source, auto_play, start_seconds, now)?;
        *last_active_controller()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(self);
        Ok((duration, inner.simulated))
    }

    /// Initiates a lazy dual-deck equal-power crossfade (or instant cut when paused / zero fade).
    pub fn crossfade_to_prepared(
        self: &Arc<Self>,
        epoch: u64,
        source: &PreparedTrackSource,
        fade_secs_override: Option<f64>,
        auto_play_opt: Option<bool>,
    ) -> Result<DesktopCrossfadeResult, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if self.load_epoch.load(Ordering::SeqCst) != epoch {
            return Ok(DesktopCrossfadeResult {
                track_id: source.track_id.clone(),
                is_offline: source.is_offline,
                ping_url: source.ping_url.clone(),
                crossfade_seconds: 0.0,
                active: false,
            });
        }
        inner.ensure_initialized_simulated_locked(now);

        let effective_fade = match fade_secs_override {
            Some(v) if v.is_finite() => v.clamp(0.0, f64::from(CROSSFADE_MAX)),
            Some(_) => 0.0,
            None if inner.audio_settings.crossfade => {
                f64::from(inner.audio_settings.crossfade_seconds)
            }
            None => 0.0,
        };

        let active_slot = inner.active_slot;
        let (currently_playing, has_active_track) = inner.decks[active_slot]
            .as_ref()
            .map_or((false, false), |d| (d.playing, d.has_live_stream));
        let should_ramp = effective_fade > 0.0
            && currently_playing
            && has_active_track
            && auto_play_opt.unwrap_or(true);

        inner.cancel_crossfade_locked(&self.fade_generation, now);
        let outgoing_slot = inner.active_slot;
        let incoming_slot = 1 - outgoing_slot;

        if !should_ramp || !inner.ensure_deck_locked(incoming_slot, now) {
            let audio_settings = inner.audio_settings.clone();
            let filter_chain = inner.filter_chain.clone();
            let full_vol = perceptual_mpv_volume(inner.volume, inner.muted);
            let muted = inner.muted;
            let play = auto_play_opt.unwrap_or(currently_playing);
            if let Some(deck) = inner.decks[outgoing_slot].as_mut() {
                deck.set_audio_settings(&audio_settings, &filter_chain);
                deck.set_volume_float(full_vol, muted);
                deck.load(source, play, None, now)?;
            }
            return Ok(DesktopCrossfadeResult {
                track_id: source.track_id.clone(),
                is_offline: source.is_offline,
                ping_url: source.ping_url.clone(),
                crossfade_seconds: 0.0,
                active: false,
            });
        }

        let audio_settings = inner.audio_settings.clone();
        let filter_chain = inner.filter_chain.clone();
        let muted = inner.muted;
        if let Some(in_deck) = inner.decks[incoming_slot].as_mut() {
            in_deck.set_audio_settings(&audio_settings, &filter_chain);
            in_deck.set_volume_float(0.0, muted);
            in_deck.load(source, true, None, now)?;
        }

        let generation = self.fade_generation.fetch_add(1, Ordering::SeqCst) + 1;
        inner.active_slot = incoming_slot;
        inner.crossfade = Some(CrossfadeState::new(
            generation,
            outgoing_slot,
            incoming_slot,
            effective_fade,
            now,
        ));
        inner.advance_crossfade_locked(now);

        let weak_inner = Arc::downgrade(&self.inner);
        let gen_counter = Arc::clone(&self.fade_generation);
        let _ = std::thread::Builder::new()
            .name("seaow-crossfade".into())
            .spawn(move || loop {
                std::thread::sleep(FADE_STEP);
                if gen_counter.load(Ordering::SeqCst) != generation {
                    break;
                }
                let Some(arc_inner) = weak_inner.upgrade() else {
                    break;
                };
                let mut guard = arc_inner.lock().unwrap_or_else(|e| e.into_inner());
                let still_same = guard
                    .crossfade
                    .as_ref()
                    .is_some_and(|cf| cf.generation == generation);
                if !still_same || !guard.advance_crossfade_locked(Instant::now()) {
                    break;
                }
            });

        Ok(DesktopCrossfadeResult {
            track_id: source.track_id.clone(),
            is_offline: source.is_offline,
            ping_url: source.ping_url.clone(),
            crossfade_seconds: effective_fade,
            active: true,
        })
    }

    /// Toggles playback on the active deck (and freezes/resumes both decks during a crossfade).
    pub fn set_playing(&self, playing: bool) -> bool {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active_slot = inner.active_slot;
        if let Some(ref cf) = inner.crossfade {
            let (out_slot, in_slot) = (cf.outgoing_slot, cf.incoming_slot);
            if let Some(d) = inner.decks[out_slot].as_mut() {
                d.set_playing(playing, now);
            }
            if let Some(d) = inner.decks[in_slot].as_mut() {
                d.set_playing(playing, now);
            }
        } else if let Some(d) = inner.decks[active_slot].as_mut() {
            d.set_playing(playing, now);
        }
        inner.decks[active_slot]
            .as_ref()
            .is_some_and(|d| d.playing)
    }

    /// Seeks the active deck cleanly (cancelling any active crossfade first).
    pub fn seek(&self, position_secs: f64) -> f64 {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.cancel_crossfade_locked(&self.fade_generation, now);
        let active_slot = inner.active_slot;
        inner.decks[active_slot]
            .as_mut()
            .map_or(0.0, |d| d.seek(position_secs, now))
    }

    /// Updates canonical `0..=100` volume and/or mute state, rescaling active crossfade decks live.
    pub fn set_volume(&self, volume: Option<u8>, muted: Option<bool>) -> (u8, bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = volume {
            inner.volume = v.min(100);
        }
        if let Some(m) = muted {
            inner.muted = m;
        }
        inner.apply_volumes_locked();
        (inner.volume, inner.muted)
    }

    /// Sanitizes and applies 10-band EQ + loudness normalization to BOTH allocated decks.
    pub fn apply_settings(&self, settings: Audio) -> (String, Audio) {
        let clean = settings.sanitized();
        let chain = clean.filter_chain();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.audio_settings = clean.clone();
        inner.filter_chain = chain.clone();
        for deck in inner.decks.iter_mut().flatten() {
            deck.set_audio_settings(&clean, &chain);
        }
        (chain, clean)
    }

    /// Idempotently stops playback on both decks and aborts any active crossfade.
    pub fn stop(&self) {
        let now = Instant::now();
        self.load_epoch.fetch_add(1, Ordering::SeqCst);
        self.fade_generation.fetch_add(1, Ordering::SeqCst);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.crossfade = None;
        for deck in inner.decks.iter_mut().flatten() {
            deck.stop(now);
        }
    }

    /// Polls live audio telemetry and drains one-shot edge-triggered `ended` / `playbackRestarted`.
    pub fn poll_state(&self, lang: &str) -> DesktopAudioPollState {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let trimmed_lang = lang.trim();
        if !trimmed_lang.is_empty() {
            inner.last_lang = trimmed_lang.to_owned();
        }
        let effective_lang = if trimmed_lang.is_empty() {
            inner.last_lang.clone()
        } else {
            trimmed_lang.to_owned()
        };
        if !inner.initialized {
            return DesktopAudioPollState::idle(inner.volume, inner.muted);
        }
        if inner.crossfade.is_some() {
            inner.advance_crossfade_locked(now);
        }
        let active_slot = inner.active_slot;
        let crossfading = inner.crossfade.is_some();
        let backend = inner.backend_label();
        let simulated = inner.simulated;
        let volume = inner.volume;
        let muted = inner.muted;

        let Some(deck) = inner.decks[active_slot].as_mut() else {
            return DesktopAudioPollState::idle(volume, muted);
        };
        if !crossfading {
            deck.poll(now);
        }
        let ended = std::mem::take(&mut deck.pending_ended);
        let playback_restarted = std::mem::take(&mut deck.pending_restarted);
        let playback_error = deck.localized_error(&effective_lang);

        DesktopAudioPollState {
            initialized: true,
            simulated,
            backend,
            track_id: deck.track_id.clone(),
            position_secs: deck.position_secs(),
            duration_secs: deck.duration_secs(),
            playing: deck.playing,
            loading: deck.loading,
            buffering: deck.buffering,
            ended,
            playback_error,
            playback_restarted,
            crossfading,
            volume,
            muted,
        }
    }

    #[cfg(test)]
    pub(crate) fn debug_crossfade_gains(&self) -> Option<(f64, f64)> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.crossfade.as_ref().map(|cf| (cf.out_gain, cf.in_gain))
    }

    #[cfg(test)]
    pub(crate) fn debug_simulated_deck_volumes(&self) -> (Option<f64>, Option<f64>) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (
            inner.decks[0].as_ref().map(|d| d.sim.simulated_volume),
            inner.decks[1].as_ref().map(|d| d.sim.simulated_volume),
        )
    }

    #[cfg(test)]
    pub(crate) fn debug_active_simulated_volume(&self) -> Option<f64> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.decks[inner.active_slot]
            .as_ref()
            .map(|d| d.sim.simulated_volume)
    }

    #[cfg(test)]
    pub(crate) fn debug_stepper_weak_count(&self) -> usize {
        Arc::weak_count(&self.inner)
    }

    #[cfg(test)]
    pub(crate) fn debug_set_crossfade_waiting(&self, waiting: bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref mut cf) = inner.crossfade {
            let in_slot = cf.incoming_slot;
            if waiting {
                cf.phase = super::crossfade::CrossfadePhase::WaitingForIncoming;
                cf.elapsed_secs = 0.0;
                cf.out_gain = 1.0;
                cf.in_gain = 0.0;
            }
            if let Some(d) = inner.decks[in_slot].as_mut() {
                d.loaded = !waiting;
            }
        }
    }
}
