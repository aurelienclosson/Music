//! Audio playback with libmpv. The stream of a track is found by `resolve.rs` (directly, or with yt-dlp).
//!
//! libmpv is loaded at run time (`libmpv-2.dll`, next to the executable), not linked: Seaow Music starts
//! and shows a clear message when the library is missing, and no libmpv code is part of Seaow Music.
//! Only a handful of functions of mpv's public client API are used, declared in `mpv.rs`.
//!
//! The UI owns the queue. This module plays one item at a time (`player_load`) and reports what
//! happens through the `seaow://playback` event:
//!
//! - `{type: "loading"}` then `{type: "loaded"}` when a track starts
//! - `{type: "position", position, duration}` about four times a second
//! - `{type: "paused", paused}` and `{type: "buffering", buffering}`
//! - `{type: "ended"}` when a track finishes by itself (the UI starts the next one)
//! - `{type: "error", message}` when a track cannot be played
//! - `{type: "halted"}` when everything was stopped because the account changed or signed out
//!
//! In video mode a third engine plays the official clip of the track, with its picture drawn into the
//! window of `video.rs` (`{type: "showing", on}` on `seaow://video` says whether the picture is there).

mod commands;
mod controls;
mod mpv;
mod playback;
#[cfg(test)]
mod tests;
mod web_report;

pub use commands::*;
pub use controls::*;
pub(crate) use mpv::scrub;

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use self::mpv::{candidates, mpv_volume, Engine, DENO, YTDLP};
use self::playback::pump;
use crate::audio::Audio;
use crate::auth::Auth;
use crate::resolve::Tools;
use crate::stream_proxy::StreamProxy;
use crate::video;

const EVENT: &str = "seaow://playback";
const WEB_ENGINE_EVENT: &str = "seaow://web-engine";
/// A track counts as listened to (watch history) after this many seconds of playback.
const LISTENED_AFTER: f64 = 8.0;
const MAX_MIDTRACK_RECOVERIES: u8 = 2;

/// What the engine is doing right now, for a page of the UI that was reloaded while a track played.
#[derive(Default, Clone)]
struct Snapshot {
    active: bool,
    loaded: bool,
    position: f64,
    duration: f64,
    paused: bool,
}

fn remember(snap: &Mutex<Snapshot>, change: impl FnOnce(&mut Snapshot)) {
    change(&mut snap.lock().unwrap_or_else(|e| e.into_inner()));
}

#[derive(Default, Clone)]
struct TrackMeta {
    title: Option<String>,
    request: u64,
    retries: u8,
    recovery_pos: Option<f64>,
    offline: bool,
    started: bool,
}

/// The audio engines, managed by Tauri. If libmpv could not be loaded, `first` holds why.
///
/// There is one engine, and a second one that is made the first time a crossfade needs it: the end of a
/// track fades out on one while the start of the next fades in on the other.
pub struct Player {
    app: AppHandle,
    first: Result<Arc<Engine>, String>,
    second: Mutex<Option<Arc<Engine>>>,
    /// The engine that plays clips with a picture (slot 2), made the first time a clip is asked for.
    clip_engine: Mutex<Option<Arc<Engine>>>,
    /// Local loopback HTTP proxy that adds User-Agent and CORS headers for WebAudio when libmpv is absent (Android).
    proxy: Option<StreamProxy>,
    /// Video mode: tracks play as their clip, when they have one.
    video: AtomicBool,
    /// The clip found for each track (`None`: it has none), so that a track is looked up once.
    clips: Mutex<HashMap<String, Option<String>>>,
    /// The engine the UI hears and drives (0 and 1: audio, 2: clip).
    active: Arc<AtomicUsize>,
    /// Counts the requests to start a track, so that a slow one cannot replace a newer one.
    requests: Arc<AtomicU64>,
    /// The track each engine is playing (to forget its address if it fails).
    playing: [Arc<Mutex<Option<String>>>; 3],
    /// Address that registers the track of each engine in the watch history (until it has been called).
    ping: [Arc<Mutex<Option<String>>>; 3],
    snapshot: [Arc<Mutex<Snapshot>>; 3],
    track_meta: [Arc<Mutex<TrackMeta>>; 3],
    /// The volume the user chose (0 to 100) and whether it is muted: a fade works from it.
    base: Arc<Mutex<(f64, bool)>>,
    /// Goes up whenever a fade ends or is cancelled: a fade thread stops when its number is no longer current.
    fade: Arc<AtomicU64>,
    /// A crossfade is going on.
    fading: Arc<AtomicBool>,
    /// Held while a fade changes the volumes, so that cancelling it cannot be undone by its last step.
    fade_step: Arc<Mutex<()>>,
    /// The audio filters (equalizer, normalization) currently set on the engines.
    filter: Mutex<String>,
    /// Current audio settings (equalizer bands + loudness normalization) for WebAudio engine sync.
    audio_state: Mutex<Audio>,
    /// Preferred video quality ("auto", "1080", "720", "480", "360").
    video_quality: Mutex<String>,
    /// Active StreamProxy URL for the current video clip, consumed by WebView `<video>` in Docked, Fullscreen, and Floating windows.
    video_url: Mutex<Option<String>>,
    /// Title of the currently playing track/clip.
    video_title: Mutex<Option<String>>,
    /// Signals event pump threads to exit cleanly on shutdown.
    shutdown: Arc<AtomicBool>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.fade.fetch_add(1, Ordering::SeqCst);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Player {
    pub fn start(app: &AppHandle) -> Self {
        let player = Self {
            app: app.clone(),
            first: Engine::load(None).map(Arc::new),
            second: Mutex::new(None),
            clip_engine: Mutex::new(None),
            proxy: StreamProxy::start(),
            video: AtomicBool::new(false),
            clips: Mutex::new(HashMap::new()),
            active: Arc::new(AtomicUsize::new(0)),
            requests: Arc::new(AtomicU64::new(0)),
            playing: std::array::from_fn(|_| Arc::default()),
            ping: std::array::from_fn(|_| Arc::default()),
            snapshot: std::array::from_fn(|_| Arc::default()),
            track_meta: std::array::from_fn(|_| Arc::default()),
            // On Android, hardware STREAM_MUSIC owns master volume; keep software gain at 100% unity.
            base: Arc::new(Mutex::new((
                if cfg!(target_os = "android") {
                    100.0
                } else {
                    70.0
                },
                false,
            ))),
            fade: Arc::new(AtomicU64::new(0)),
            fading: Arc::new(AtomicBool::new(false)),
            fade_step: Arc::new(Mutex::new(())),
            filter: Mutex::new(String::new()),
            audio_state: Mutex::new(Audio::default()),
            video_quality: Mutex::new("auto".to_owned()),
            video_url: Mutex::new(None),
            video_title: Mutex::new(None),
            shutdown: Arc::new(AtomicBool::new(false)),
        };
        match &player.first {
            Ok(engine) => {
                player.spawn_pump(0, engine);
                log::info!("audio engine ready (libmpv)");
            }
            Err(e) => {
                if player.proxy.is_some() {
                    log::info!(
                        "libmpv not present ({e}); using WebAudio DSP engine via StreamProxy"
                    );
                } else {
                    log::error!("audio engine unavailable: {e}");
                }
            }
        }
        player
    }

    pub fn web_mode(&self) -> bool {
        self.first.is_err()
    }

    pub fn proxy(&self) -> Option<&StreamProxy> {
        self.proxy.as_ref()
    }

    fn spawn_pump(&self, slot: usize, engine: &Arc<Engine>) {
        let weak = Arc::downgrade(engine);
        let shutdown = self.shutdown.clone();
        let (app, active, requests, fading, playing, ping, snap, meta) = (
            self.app.clone(),
            self.active.clone(),
            self.requests.clone(),
            self.fading.clone(),
            self.playing[slot].clone(),
            self.ping[slot].clone(),
            self.snapshot[slot].clone(),
            self.track_meta[slot].clone(),
        );
        if let Err(err) = std::thread::Builder::new()
            .name(format!("mpv-events-{slot}"))
            .spawn(move || {
                pump(
                    weak, shutdown, app, slot, active, requests, fading, playing, ping, snap, meta,
                )
            })
        {
            log::error!("could not start the playback event thread: {err}");
        }
    }

    fn slot(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    fn engine_at(&self, slot: usize) -> Result<Arc<Engine>, String> {
        match slot {
            0 => self.first.as_ref().map(Arc::clone).map_err(Clone::clone),
            1 => locked(&self.second)
                .clone()
                .ok_or_else(|| "no second engine".to_owned()),
            _ => locked(&self.clip_engine)
                .clone()
                .ok_or_else(|| "no video engine".to_owned()),
        }
    }

    /// The engine that is playing, or would play, for the UI.
    fn engine(&self) -> Result<Arc<Engine>, String> {
        self.engine_at(self.slot())
    }

    /// The second engine, made now if it does not exist yet (with the filters the first one has).
    fn second_engine(&self) -> Result<Arc<Engine>, String> {
        let mut slot = locked(&self.second);
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.clone());
        }
        self.first.as_ref().map_err(Clone::clone)?;
        let engine = Arc::new(Engine::load(None)?);
        let chain = locked(&self.filter).clone();
        if !chain.is_empty() {
            let _ = engine.set_property("af", &chain);
        }
        self.spawn_pump(1, &engine);
        *slot = Some(engine.clone());
        log::info!("second audio engine ready (crossfade)");
        Ok(engine)
    }

    /// Every engine that exists.
    fn engines(&self) -> Vec<Arc<Engine>> {
        let mut all: Vec<Arc<Engine>> = self.first.as_ref().ok().cloned().into_iter().collect();
        all.extend(locked(&self.second).clone());
        all.extend(locked(&self.clip_engine).clone());
        all
    }

    /// The engine that plays the audio of clips (`vid=no`), while WebView's `<video>` renders the picture via `StreamProxy`.
    fn clip_engine(&self) -> Result<Arc<Engine>, String> {
        self.first.as_ref().map_err(Clone::clone)?;
        let mut slot = locked(&self.clip_engine);
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.clone());
        }
        let engine = Arc::new(Engine::load(None)?);
        let chain = locked(&self.filter).clone();
        if !chain.is_empty() {
            let _ = engine.set_property("af", &chain);
        }
        self.spawn_pump(2, &engine);
        *slot = Some(engine.clone());
        drop(slot);
        self.restore_volume();
        log::info!("video clip engine ready");
        Ok(engine)
    }

    /// Leaves the clip engine: audio tracks play on the first engine again, and the picture goes away.
    fn leave_clips(&self) {
        *locked(&self.video_url) = None;
        if self.slot() != 2 {
            return;
        }
        if let Ok(engine) = self.engine_at(2) {
            let _ = engine.command(&["stop"]);
        }
        self.active.store(0, Ordering::SeqCst);
        video::reset(&self.app);
        let _ = self
            .app
            .emit("seaow://video", json!({"type": "showing", "on": false}));
    }

    /// Sets the volume chosen by the user on every engine.
    fn restore_volume(&self) {
        let (volume, muted) = *locked(&self.base);
        let value = format!("{:.1}", mpv_volume(volume, muted));
        for engine in self.engines() {
            let _ = engine.set_property("volume", &value);
        }
    }

    /// Ends a crossfade in progress (a track was asked for, or playback stopped): the engine that was
    /// fading out stops, the other one is back at the chosen volume.
    fn cancel_fade(&self) {
        let _step = locked(&self.fade_step);
        self.fade.fetch_add(1, Ordering::SeqCst);
        if self.fading.swap(false, Ordering::SeqCst) {
            if let Ok(old) = self.engine_at(1 - self.slot().min(1)) {
                let _ = old.command(&["stop"]);
            }
            self.restore_volume();
        }
    }

    /// Sets the equalizer and the normalization on the engines, and keeps them for the second one.
    pub fn apply_audio(&self, audio: &Audio) {
        *locked(&self.audio_state) = audio.clone();
        let chain = audio.filter_chain();
        {
            let mut current = locked(&self.filter);
            if *current == chain && !self.web_mode() {
                return;
            }
            *current = chain.clone();
        }
        if self.web_mode() {
            let _ = self.app.emit(
                WEB_ENGINE_EVENT,
                json!({
                    "op": "audio",
                    "bands": audio.bands,
                    "normalize": audio.normalize,
                }),
            );
            return;
        }
        for engine in self.engines() {
            if let Err(e) = engine.set_property("af", &chain) {
                log::warn!("sound filters refused: {e}");
            }
        }
    }
}

/// Stops everything that plays, now: the account changed or signed out, so what was playing under the
/// old one must not go on. The UI is told (`{type: "halted"}`) and keeps its queue.
pub fn halt(app: &AppHandle) {
    let Some(player) = app.try_state::<Player>() else {
        return;
    };
    player.requests.fetch_add(1, Ordering::SeqCst);
    player.cancel_fade();
    player.leave_clips();
    for slot in 0..3 {
        *locked(&player.playing[slot]) = None;
        *locked(&player.track_meta[slot]) = TrackMeta::default();
    }
    if let Some(proxy) = &player.proxy {
        proxy.clear();
    }
    if player.web_mode() {
        remember(&player.snapshot[0], |s| *s = Snapshot::default());
        let _ = app.emit(WEB_ENGINE_EVENT, json!({"op": "stop"}));
    }
    for engine in player.engines() {
        let _ = engine.command(&["stop"]);
    }
    let _ = app.emit(EVENT, json!({"type": "halted"}));
}

/// Tells the video engine its window is (not) full screen, so that its keys and controller agree.
pub fn mirror_fullscreen(app: &AppHandle, on: bool) {
    if let Ok(engine) = app.state::<Player>().engine_at(2) {
        let _ = engine.set_property("fullscreen", if on { "yes" } else { "no" });
    }
}

/// Where yt-dlp and its helpers are, and the account's cookies when signed in.
fn tools(auth: &Auth) -> Result<Tools, String> {
    let ytdlp = candidates(YTDLP, "SEAOW_YTDLP")
        .into_iter()
        .find(|p| p.is_file() && std::fs::File::open(p).is_ok());
    let deno = candidates(DENO, "SEAOW_DENO")
        .into_iter()
        .find(|p| p.is_file() && std::fs::File::open(p).is_ok());
    Ok(Tools {
        ytdlp,
        deno,
        cookies: auth.cookie_file(),
    })
}

pub fn tools_for(auth: &Auth) -> Result<Tools, String> {
    tools(auth)
}
