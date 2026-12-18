//! libmpv event pump, bounded mid-track stream recovery, equal-power crossfade,
//! and official video clip resolution/playback.

use std::{
    ffi::{c_int, CStr},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex, Weak,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use super::mpv::{
    file_options, mpv_volume, scrub, with_start, Engine, MpvEndFile, MpvLogMessage, MpvProperty,
    END_EOF, END_ERROR, EVENT_END_FILE, EVENT_FILE_LOADED, EVENT_LOG_MESSAGE, EVENT_NONE,
    EVENT_PROPERTY_CHANGE, EVENT_SHUTDOWN, EVENT_START_FILE, FORMAT_DOUBLE, FORMAT_FLAG,
};
use super::web_report::clip_transition_web_event;
use super::{
    locked, remember, tools, Player, Snapshot, TrackMeta, EVENT, LISTENED_AFTER,
    MAX_MIDTRACK_RECOVERIES, WEB_ENGINE_EVENT,
};
use crate::auth::Auth;
use crate::resolve::Resolver;
use crate::video;
use crate::ytm::Ytm;

#[derive(Debug, PartialEq)]
pub(super) enum RecoveryDecision {
    Recover {
        id: String,
        title: Option<String>,
        request: u64,
        attempt: u8,
        resume_pos: Option<f64>,
    },
    EmitError {
        id: Option<String>,
    },
    IgnoreStale,
}

pub(super) fn decide_end_error_recovery(
    slot: usize,
    active_slot: usize,
    current_request: u64,
    is_fading: bool,
    position: f64,
    playing: &mut Option<String>,
    meta: &mut TrackMeta,
) -> RecoveryDecision {
    if active_slot != slot {
        return RecoveryDecision::IgnoreStale;
    }
    if meta.request != current_request {
        // Superseded by a newer player_load / player_stop / halt: discard stale track without emitting error.
        playing.take();
        return RecoveryDecision::IgnoreStale;
    }
    if !meta.started {
        // Queued END_ERROR from a replaced track arriving before EVENT_START_FILE of the new track:
        // keep `playing` (already pointing at the new track) and ignore cleanly.
        return RecoveryDecision::IgnoreStale;
    }
    if slot < 2 && !is_fading && !meta.offline && meta.retries < MAX_MIDTRACK_RECOVERIES {
        if let Some(id) = playing.clone() {
            meta.retries += 1;
            let resume_pos = if position.is_finite() && position > 0.5 {
                Some(position)
            } else {
                meta.recovery_pos
            };
            meta.recovery_pos = resume_pos;
            return RecoveryDecision::Recover {
                id,
                title: meta.title.clone(),
                request: meta.request,
                attempt: meta.retries,
                resume_pos,
            };
        }
    }
    RecoveryDecision::EmitError { id: playing.take() }
}

async fn recover_active_track(
    app: AppHandle,
    slot: usize,
    request: u64,
    id: String,
    title: Option<String>,
    resume_pos: Option<f64>,
) {
    let player = app.state::<Player>();
    if player.requests.load(Ordering::SeqCst) != request {
        return;
    }
    if player.slot() != slot {
        let _ = app.emit(EVENT, json!({"type": "buffering", "buffering": false}));
        return;
    }
    let auth = app.state::<Arc<Auth>>();
    let resolver = app.state::<Arc<Resolver>>();
    let fail_recovery = |why: &str| {
        if player.requests.load(Ordering::SeqCst) == request {
            if player.slot() == slot {
                if let Some(id) = locked(&player.playing[slot]).take() {
                    resolver.forget(&id);
                }
                remember(&player.snapshot[slot], |s| {
                    s.active = false;
                    s.loaded = false;
                });
                let _ = app.emit(EVENT, json!({"type": "buffering", "buffering": false}));
                let _ = app.emit(EVENT, json!({"type": "error", "message": why}));
            } else {
                let _ = app.emit(EVENT, json!({"type": "buffering", "buffering": false}));
            }
        }
    };
    let Ok(tools) = tools(&auth) else {
        fail_recovery("playback tools unavailable");
        return;
    };
    let stream = match resolver.resolve(&id, tools).await {
        Ok(s) => s,
        Err(e) => {
            log::warn!("mid-track recovery resolve failed: {e}");
            fail_recovery("resolve_failed");
            return;
        }
    };
    if player.requests.load(Ordering::SeqCst) != request
        || locked(&player.playing[slot]).as_deref() != Some(id.as_str())
    {
        return;
    }
    if player.slot() != slot {
        let _ = app.emit(EVENT, json!({"type": "buffering", "buffering": false}));
        return;
    }
    let Ok(engine) = player.engine_at(slot) else {
        fail_recovery("audio engine unavailable");
        return;
    };
    let was_paused = locked(&player.snapshot[slot]).paused;
    if let Err(e) = engine.set_property("pause", if was_paused { "yes" } else { "no" }) {
        fail_recovery(&e);
        return;
    }
    locked(&player.track_meta[slot]).started = false;
    let opts = with_start(
        file_options(stream.user_agent.as_deref(), title.as_deref()),
        resume_pos,
    );
    if let Err(e) = engine.command(&["loadfile", &stream.url, "replace", "-1", &opts]) {
        log::warn!("mid-track recovery loadfile failed: {e}");
        fail_recovery(&e);
    }
}

/// Reads mpv's events and forwards what the UI cares about. Runs until mpv shuts down or Player drops.
/// Holds a `Weak<Engine>` + `shutdown` flag so `Player::drop` can cleanly release `Engine` handles.
#[allow(clippy::too_many_arguments)]
pub(super) fn pump(
    engine: Weak<Engine>,
    shutdown: Arc<AtomicBool>,
    app: AppHandle,
    slot: usize,
    active: Arc<AtomicUsize>,
    requests: Arc<AtomicU64>,
    fading: Arc<AtomicBool>,
    playing: Arc<Mutex<Option<String>>>,
    ping: Arc<Mutex<Option<String>>>,
    snap: Arc<Mutex<Snapshot>>,
    meta: Arc<Mutex<TrackMeta>>,
) {
    let emit = |payload: Value| {
        if active.load(Ordering::SeqCst) == slot {
            let _ = app.emit(EVENT, payload);
        }
    };
    let (mut position, mut duration) = (0.0f64, 0.0f64);
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }
        let Some(engine) = engine.upgrade() else {
            break;
        };
        let event_ptr = unsafe { (engine.api.wait_event)(engine.handle, 0.25) };
        if event_ptr.is_null() {
            continue;
        }
        let event = unsafe { &*event_ptr };
        match event.id {
            EVENT_NONE => {}
            EVENT_SHUTDOWN => break,
            EVENT_START_FILE => {
                (position, duration) = (0.0, 0.0);
                {
                    let mut m = meta.lock().unwrap_or_else(|e| e.into_inner());
                    if m.request == requests.load(Ordering::SeqCst) {
                        m.started = true;
                    }
                }
                remember(&snap, |s| {
                    *s = Snapshot {
                        active: true,
                        loaded: false,
                        paused: s.paused,
                        ..Snapshot::default()
                    }
                });
                emit(json!({"type": "loading"}));
            }
            EVENT_FILE_LOADED => {
                remember(&snap, |s| s.loaded = true);
                emit(json!({"type": "buffering", "buffering": false}));
                emit(json!({"type": "loaded"}));
            }
            EVENT_END_FILE if !event.data.is_null() => {
                let end = unsafe { &*(event.data as *const MpvEndFile) };
                match end.reason {
                    END_EOF => {
                        remember(&snap, |s| {
                            s.active = false;
                            s.loaded = false;
                        });
                        emit(json!({"type": "ended"}));
                    }
                    END_ERROR => {
                        let message = engine.error(end.error);
                        let is_fading = fading.load(Ordering::SeqCst);
                        let decision = {
                            let mut playing_guard =
                                playing.lock().unwrap_or_else(|e| e.into_inner());
                            let mut meta_guard = meta.lock().unwrap_or_else(|e| e.into_inner());
                            decide_end_error_recovery(
                                slot,
                                active.load(Ordering::SeqCst),
                                requests.load(Ordering::SeqCst),
                                is_fading,
                                position,
                                &mut playing_guard,
                                &mut meta_guard,
                            )
                        };
                        match decision {
                            RecoveryDecision::Recover {
                                id,
                                title,
                                request,
                                attempt,
                                resume_pos,
                            } => {
                                remember(&snap, |s| {
                                    s.active = false;
                                    s.loaded = false;
                                });
                                log::warn!(
                                    "playback error on slot {slot} at {:.2}s (attempt {attempt}/{MAX_MIDTRACK_RECOVERIES}): {message}; recovering stream",
                                    resume_pos.unwrap_or(0.0)
                                );
                                app.state::<Arc<Resolver>>().invalidate_stream(&id);
                                emit(json!({"type": "buffering", "buffering": true}));
                                let app_clone = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    recover_active_track(
                                        app_clone, slot, request, id, title, resume_pos,
                                    )
                                    .await;
                                });
                            }
                            RecoveryDecision::EmitError { id } => {
                                log::warn!("playback failed: {message}");
                                if let Some(id) = id {
                                    app.state::<Arc<Resolver>>().invalidate_stream(&id);
                                }
                                emit(json!({"type": "buffering", "buffering": false}));
                                emit(json!({"type": "error", "message": message}));
                                // Clear snap.active after emitting so fade() rollback cannot race ahead and suppress the error event.
                                remember(&snap, |s| {
                                    s.active = false;
                                    s.loaded = false;
                                });
                            }
                            RecoveryDecision::IgnoreStale => {}
                        }
                    }
                    // Stopped or replaced by another track: the UI asked for it.
                    _ => {
                        remember(&snap, |s| {
                            s.active = false;
                            s.loaded = false;
                        });
                    }
                }
            }
            EVENT_LOG_MESSAGE if !event.data.is_null() => {
                let m = unsafe { &*(event.data as *const MpvLogMessage) };
                if !m.text.is_null() {
                    log::warn!(
                        target: "mpv",
                        "{}",
                        scrub(&unsafe { CStr::from_ptr(m.text) }.to_string_lossy())
                    );
                }
            }
            EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                let property = unsafe { &*(event.data as *const MpvProperty) };
                if property.name.is_null() || property.data.is_null() {
                    continue;
                }
                let name = unsafe { CStr::from_ptr(property.name) }.to_string_lossy();
                match (name.as_ref(), property.format) {
                    ("time-pos", FORMAT_DOUBLE) => {
                        position = unsafe { *(property.data as *const f64) };
                        remember(&snap, |s| s.position = position);
                        if position >= LISTENED_AFTER {
                            // Once per track: the play is registered in the account's history.
                            let due = ping.lock().unwrap_or_else(|e| e.into_inner()).take();
                            if let Some(url) = due {
                                let native = app.state::<Arc<Resolver>>().native().clone();
                                tauri::async_runtime::spawn(async move {
                                    native.register_playback(&url).await
                                });
                            }
                        }
                        if last_emit.elapsed() >= Duration::from_millis(250) {
                            last_emit = Instant::now();
                            emit(json!({"type": "position", "position": position, "duration": duration}));
                        }
                    }
                    ("duration", FORMAT_DOUBLE) => {
                        duration = unsafe { *(property.data as *const f64) };
                        remember(&snap, |s| s.duration = duration);
                        emit(json!({"type": "position", "position": position, "duration": duration}));
                    }
                    ("pause", FORMAT_FLAG) => {
                        let paused = unsafe { *(property.data as *const c_int) } != 0;
                        remember(&snap, |s| s.paused = paused);
                        emit(json!({"type": "paused", "paused": paused}));
                    }
                    ("paused-for-cache", FORMAT_FLAG) => emit(
                        json!({"type": "buffering", "buffering": unsafe { *(property.data as *const c_int) } != 0}),
                    ),
                    // The viewer asked for full screen (key `f`, double click, the controller's button, `ESC`).
                    ("fullscreen", FORMAT_FLAG) => {
                        let on = unsafe { *(property.data as *const c_int) } != 0;
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = video::fullscreen(app, on).await;
                        });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// How long a step of a crossfade lasts.
const FADE_STEP: Duration = Duration::from_millis(40);

/// Fades `old` out and `new` in over `seconds` (equal power: the loudness stays even), then stops `old`.
///
/// To prevent dead silence if the network buffers, the fade only begins once `new` is loaded.
/// If `new` fails to load, `old` is restored without interruption. Pausing during a fade pauses
/// the crossfade progress without dropping volume or killing `old`.
pub(super) fn fade(
    old: Arc<Engine>,
    new: Arc<Engine>,
    from: usize,
    to: usize,
    seconds: f64,
    player: &Player,
    generation: u64,
) {
    let (base, current, fading, step) = (
        player.base.clone(),
        player.fade.clone(),
        player.fading.clone(),
        player.fade_step.clone(),
    );
    let new_snap = player.snapshot[to].clone();
    let old_snap = player.snapshot[from].clone();

    // 1. Wait for `new` to finish buffering and report loaded before fading `old` out,
    // so the outgoing track does not fade into dead silence if the network takes time to buffer.
    let wait_start = Instant::now();
    let max_buffer_wait = Duration::from_secs(5);
    while !locked(&new_snap).loaded {
        if current.load(Ordering::SeqCst) != generation {
            return;
        }
        // If the new track failed to start or was aborted:
        if !locked(&new_snap).active && wait_start.elapsed() > Duration::from_millis(500) {
            let _step = locked(&step);
            if current.load(Ordering::SeqCst) == generation {
                fading.store(false, Ordering::SeqCst);
                player.active.store(from, Ordering::SeqCst);
                player.restore_volume();
            }
            return;
        }
        if wait_start.elapsed() >= max_buffer_wait {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    // 2. Perform the equal-power crossfade while tracking active playback time.
    let mut elapsed = 0.0f64;
    let mut last_tick = Instant::now();
    loop {
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f64();
        last_tick = now;

        {
            let _step = locked(&step);
            if current.load(Ordering::SeqCst) != generation {
                return;
            }

            // If the incoming track failed or stopped mid-fade:
            if !locked(&new_snap).active {
                fading.store(false, Ordering::SeqCst);
                player.active.store(from, Ordering::SeqCst);
                player.restore_volume();
                return;
            }

            // Only advance crossfade time when playback is not paused:
            let paused = locked(&new_snap).paused || locked(&old_snap).paused;
            if !paused {
                elapsed += dt;
            }

            let progress = (elapsed / seconds).min(1.0);
            let (volume, muted) = *locked(&base);
            let full = mpv_volume(volume, muted);
            let angle = progress * std::f64::consts::FRAC_PI_2;
            let _ = new.set_property("volume", &format!("{:.1}", full * angle.sin()));
            let _ = old.set_property("volume", &format!("{:.1}", full * angle.cos()));

            if progress >= 1.0 {
                let _ = old.command(&["stop"]);
                fading.store(false, Ordering::SeqCst);
                current.fetch_add(1, Ordering::SeqCst);
                drop(_step);
                player.restore_volume();
                return;
            }
        }
        std::thread::sleep(FADE_STEP);
    }
}

/// Why a track is not shown as a clip (the UI says so and plays the audio).
pub(super) fn not_shown(app: &AppHandle, reason: &str) {
    let _ = app.emit(
        "seaow://video",
        json!({"type": "showing", "on": false, "reason": reason}),
    );
}

/// Plays the clip of a track in the video engine. `Ok(false)`: no clip, or it failed (play the audio instead).
#[allow(clippy::too_many_arguments)]
pub(super) async fn play_clip(
    player: &Player,
    ytm: &Ytm,
    resolver: &Resolver,
    auth: &Auth,
    id: &str,
    title: Option<&str>,
    start: Option<f64>,
    request: u64,
) -> Result<bool, String> {
    let known = locked(&player.clips).get(id).cloned();
    if let Some(event) = clip_transition_web_event(player.web_mode(), id, known.as_ref(), start) {
        let _ = player.app.emit(WEB_ENGINE_EVENT, event);
    }
    if known.is_none() && start.is_none() {
        // A new track: the old libmpv engines stop while the clip is looked for.
        for engine in player.engines() {
            let _ = engine.command(&["stop"]);
        }
    }
    let clip = match known {
        Some(clip) => clip,
        None => {
            let found = ytm.video_of(id).await.map_err(|e| {
                log::warn!("clip lookup failed: {e}");
                "lookup_failed".to_owned()
            })?;
            let mut clips = locked(&player.clips);
            if clips.len() > 300 {
                clips.clear();
            }
            clips.insert(id.to_owned(), found.clone());
            found
        }
    };
    let Some(clip) = clip else {
        not_shown(&player.app, "none");
        return Ok(false);
    };
    let tools = tools(auth)?;
    let quality = locked(&player.video_quality).clone();
    let stream = resolver
        .native()
        .resolve_video(&clip, &tools, Some(&quality))
        .await
        .map_err(|e| {
            log::warn!("clip could not be resolved: {e}");
            "resolve_failed".to_owned()
        })?;
    if player.requests.load(Ordering::SeqCst) != request {
        return Ok(true);
    }
    let proxy = player
        .proxy
        .as_ref()
        .ok_or_else(|| "proxy_unavailable".to_owned())?;
    let video_url = proxy.register(
        &format!("{id}_v_{quality}"),
        stream.video.clone(),
        Some(stream.user_agent.clone()),
    );
    *locked(&player.video_url) = Some(video_url.clone());
    if let Some(t) = title {
        *locked(&player.video_title) = Some(t.to_owned());
    }
    let prev_slot = player.slot();
    let prev_snap = locked(&player.snapshot[prev_slot]).clone();
    let was_paused = start.is_some() && prev_snap.paused;
    if player.web_mode() {
        let audio_url = stream
            .audio
            .map(|a| proxy.register(&format!("{id}_a"), a, Some(stream.user_agent)));
        *locked(&player.playing[2]) = Some(id.to_owned());
        *locked(&player.ping[2]) = stream.ping.clone();
        remember(&player.snapshot[2], |s| {
            *s = Snapshot {
                active: true,
                loaded: false,
                paused: was_paused,
                position: start.unwrap_or(0.0),
                duration: prev_snap.duration.max(s.duration),
            }
        });
        player.active.store(2, Ordering::SeqCst);
        let (volume, muted) = *locked(&player.base);
        let audio_cfg = locked(&player.audio_state).clone();
        let _ = player.app.emit(
            WEB_ENGINE_EVENT,
            json!({
                "op": "load_clip",
                "id": id,
                "videoUrl": video_url,
                "audioUrl": audio_url,
                "start": start,
                "paused": was_paused,
                "volume": volume,
                "muted": muted,
                "title": title,
                "bands": audio_cfg.bands,
                "normalize": audio_cfg.normalize,
            }),
        );
        let _ = player.app.emit(
            "seaow://video",
            json!({"type": "showing", "on": true, "web": true, "videoUrl": video_url, "title": title}),
        );
        return Ok(true);
    }
    let engine = player.clip_engine()?;
    for other in [player.engine_at(0), player.engine_at(1)]
        .into_iter()
        .flatten()
    {
        let _ = other.command(&["stop"]);
    }
    *locked(&player.playing[2]) = Some(id.to_owned());
    *locked(&player.ping[2]) = stream.ping.clone();
    remember(&player.snapshot[2], |s| {
        *s = Snapshot {
            active: true,
            loaded: false,
            paused: was_paused,
            position: start.unwrap_or(0.0),
            duration: prev_snap.duration.max(s.duration),
        }
    });
    engine.set_property("pause", if was_paused { "yes" } else { "no" })?;
    player.active.store(2, Ordering::SeqCst);
    let audio_source = stream.audio.as_deref().unwrap_or(&stream.video);
    let opts = with_start(file_options(Some(&stream.user_agent), title), start);
    engine.command(&["loadfile", audio_source, "replace", "-1", &opts])?;
    let _ = player.app.emit(
        "seaow://video",
        json!({"type": "showing", "on": true, "videoUrl": video_url, "title": title}),
    );
    Ok(true)
}

pub(super) fn is_valid_video_quality(quality: &str) -> bool {
    matches!(quality, "auto" | "1080" | "720" | "480" | "360")
}
