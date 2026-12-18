//! Tauri IPC transport controls (pause, seek, volume, stop, crossfade),
//! WebAudio telemetry ingestion, and live DSP audio settings commands.

use std::{
    sync::{atomic::Ordering, Arc},
    time::Instant,
};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use super::mpv::{file_options, valid_video_id};
use super::playback::fade;
use super::web_report::apply_web_report;
use super::{locked, remember, tools, Player, Snapshot, TrackMeta, EVENT, WEB_ENGINE_EVENT};
use crate::audio::Audio;
use crate::auth::Auth;
use crate::require_main_window;
use crate::resolve::Resolver;

#[tauri::command]
pub fn player_pause(
    window: WebviewWindow,
    player: State<'_, Player>,
    paused: bool,
) -> Result<(), String> {
    require_main_window(&window)?;
    if player.web_mode() {
        let slot = player.slot();
        remember(&player.snapshot[slot], |s| s.paused = paused);
        let _ = player
            .app
            .emit(WEB_ENGINE_EVENT, json!({"op": "pause", "paused": paused}));
        let _ = player
            .app
            .emit(EVENT, json!({"type": "paused", "paused": paused}));
        return Ok(());
    }
    let value = if paused { "yes" } else { "no" };
    player.engine()?.set_property("pause", value)?;
    // During a crossfade the other engine is still sounding: it pauses too.
    for engine in player.engines() {
        let _ = engine.set_property("pause", value);
    }
    Ok(())
}

#[tauri::command]
pub fn player_seek(
    window: WebviewWindow,
    player: State<'_, Player>,
    seconds: f64,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("invalid position".into());
    }
    player.cancel_fade();
    if player.web_mode() {
        let slot = player.slot();
        remember(&player.snapshot[slot], |s| s.position = seconds);
        let _ = player
            .app
            .emit(WEB_ENGINE_EVENT, json!({"op": "seek", "seconds": seconds}));
        return Ok(());
    }
    player
        .engine()?
        .command(&["seek", &format!("{seconds:.2}"), "absolute"])
}

#[tauri::command]
pub fn player_volume(
    window: WebviewWindow,
    player: State<'_, Player>,
    volume: f64,
    muted: bool,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !volume.is_finite() {
        return Err("invalid volume".into());
    }
    *locked(&player.base) = (volume, muted);
    let _ = player
        .app
        .emit("seaow://volume", json!({"volume": volume, "muted": muted}));
    if player.web_mode() {
        let _ = player.app.emit(
            WEB_ENGINE_EVENT,
            json!({"op": "volume", "volume": volume, "muted": muted}),
        );
        return Ok(());
    }
    player.engine()?;
    // A crossfade sets the volumes itself, from the value just kept.
    if !player.fading.load(Ordering::SeqCst) {
        player.restore_volume();
    }
    Ok(())
}

#[tauri::command]
pub fn player_stop(window: WebviewWindow, player: State<'_, Player>) -> Result<(), String> {
    require_main_window(&window)?;
    player.requests.fetch_add(1, Ordering::SeqCst);
    player.cancel_fade();
    player.leave_clips();
    for slot in 0..3 {
        *locked(&player.playing[slot]) = None;
        *locked(&player.track_meta[slot]) = TrackMeta::default();
    }
    if player.web_mode() {
        remember(&player.snapshot[0], |s| *s = Snapshot::default());
        let _ = player.app.emit(WEB_ENGINE_EVENT, json!({"op": "stop"}));
        return Ok(());
    }
    player.engine()?.command(&["stop"])?;
    for engine in player.engines() {
        let _ = engine.command(&["stop"]);
    }
    Ok(())
}

/// Starts the next track while the current one is ending: the current one fades out as the next fades in.
/// The UI calls it when the current track has `seconds` left; manual changes of track never use it.
#[tauri::command]
pub async fn player_crossfade(
    window: WebviewWindow,
    player: State<'_, Player>,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<Resolver>>,
    id: String,
    title: Option<String>,
    seconds: f64,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !valid_video_id(&id) {
        return Err("invalid track id".into());
    }
    auth.check_playback()?;
    if player.slot() == 2 || player.video.load(Ordering::SeqCst) {
        return Err("no crossfade with a picture".into());
    }
    let seconds = if seconds.is_finite() {
        seconds.clamp(1.0, 12.0)
    } else {
        5.0
    };
    let offline_source = player
        .app
        .try_state::<Arc<crate::offline::OfflineStore>>()
        .and_then(|store| store.get_encrypted_source(&id));

    if player.web_mode() {
        let request = player.requests.fetch_add(1, Ordering::SeqCst) + 1;
        let started = Instant::now();
        let proxy = player
            .proxy
            .as_ref()
            .ok_or_else(|| "proxy_unavailable".to_owned())?;
        let (proxied_url, ping_url) = if let Some(source) = offline_source {
            (proxy.register_offline(&id, source), None)
        } else {
            let stream = resolver.resolve(&id, tools(&auth)?).await.map_err(|e| {
                log::warn!("track could not be resolved: {e}");
                "resolve_failed".to_owned()
            })?;
            if player.requests.load(Ordering::SeqCst) != request {
                return Ok(());
            }
            (
                proxy.register(&id, stream.url, stream.user_agent),
                stream.ping,
            )
        };
        *locked(&player.playing[0]) = Some(id.clone());
        *locked(&player.ping[0]) = ping_url;
        remember(&player.snapshot[0], |s| {
            *s = Snapshot {
                active: true,
                loaded: false,
                paused: false,
                position: 0.0,
                duration: 0.0,
            }
        });
        let (volume, muted) = *locked(&player.base);
        let audio_cfg = locked(&player.audio_state).clone();
        let _ = player.app.emit(
            WEB_ENGINE_EVENT,
            json!({
                "op": "crossfade",
                "id": id,
                "url": proxied_url,
                "seconds": seconds,
                "volume": volume,
                "muted": muted,
                "title": title,
                "bands": audio_cfg.bands,
                "normalize": audio_cfg.normalize,
            }),
        );
        log::info!(
            "WebAudio crossfade started after {} ms ({} s)",
            started.elapsed().as_millis(),
            seconds
        );
        return Ok(());
    }
    let from = player.slot();
    let old = player.engine_at(from)?;
    let request = player.requests.fetch_add(1, Ordering::SeqCst) + 1;
    let started = Instant::now();
    let (target_url, target_ua, target_ping, is_offline) = if let Some(source) = offline_source {
        if let Some(proxy) = player.proxy.as_ref() {
            (proxy.register_offline(&id, source), None, None, true)
        } else {
            let stream = resolver.resolve(&id, tools(&auth)?).await.map_err(|e| {
                log::warn!("track could not be resolved: {e}");
                "resolve_failed".to_owned()
            })?;
            (stream.url, stream.user_agent, stream.ping, false)
        }
    } else {
        let stream = resolver.resolve(&id, tools(&auth)?).await.map_err(|e| {
            log::warn!("track could not be resolved: {e}");
            "resolve_failed".to_owned()
        })?;
        (stream.url, stream.user_agent, stream.ping, false)
    };
    if player.requests.load(Ordering::SeqCst) != request || player.slot() != from {
        return Ok(());
    }
    let to = 1 - from;
    let new = if to == 1 {
        player.second_engine()?
    } else {
        player.engine_at(0)?
    };
    // Whatever was still fading is over: the engine about to be used is free.
    player.cancel_fade();
    new.set_property("volume", "0")?;
    new.set_property("pause", "no")?;
    // Reset the incoming slot snapshot and switch active BEFORE loadfile so fade()
    // never observes stale loaded=true state or misses EVENT_START_FILE / EVENT_FILE_LOADED.
    remember(&player.snapshot[to], |s| {
        *s = Snapshot {
            active: true,
            loaded: false,
            paused: false,
            position: 0.0,
            duration: 0.0,
        };
    });
    *locked(&player.playing[to]) = Some(id);
    *locked(&player.ping[to]) = target_ping;
    *locked(&player.track_meta[to]) = TrackMeta {
        title: title.clone(),
        request,
        retries: 0,
        recovery_pos: None,
        offline: is_offline,
        started: false,
    };
    player.fading.store(true, Ordering::SeqCst);
    player.active.store(to, Ordering::SeqCst);
    if let Err(err) = new.command(&[
        "loadfile",
        &target_url,
        "replace",
        "-1",
        &file_options(target_ua.as_deref(), title.as_deref()),
    ]) {
        player.fading.store(false, Ordering::SeqCst);
        player.active.store(from, Ordering::SeqCst);
        remember(&player.snapshot[to], |s| *s = Snapshot::default());
        return Err(err);
    }
    let generation = player.fade.load(Ordering::SeqCst);
    log::info!(
        "crossfade started after {} ms ({} s)",
        started.elapsed().as_millis(),
        seconds
    );
    let app = player.app.clone();
    std::thread::Builder::new()
        .name("crossfade".into())
        .spawn(move || {
            let player = app.state::<Player>();
            fade(old, new, from, to, seconds, &player, generation);
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Receives playback telemetry from the WebAudio engine (when libmpv is not present) and emits
/// `seaow://playback` events, updates snapshots, and registers YouTube Music watch history after 8s.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn player_web_report(
    window: WebviewWindow,
    app: AppHandle,
    player: State<'_, Player>,
    resolver: State<'_, Arc<Resolver>>,
    kind: String,
    id: Option<String>,
    position: Option<f64>,
    duration: Option<f64>,
    paused: Option<bool>,
    buffering: Option<bool>,
    message: Option<String>,
    reason: Option<String>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !player.web_mode() {
        return Ok(());
    }
    let slot = player.slot();
    let effects = apply_web_report(
        &player.playing[slot],
        &player.ping[slot],
        &player.snapshot[slot],
        &kind,
        id.as_deref(),
        position,
        duration,
        paused,
        buffering,
        message,
        reason,
    );
    if let Some(track_id) = effects.invalidate_id {
        resolver.invalidate_stream(&track_id);
    }
    if let Some(url) = effects.ping_url {
        let native = resolver.native().clone();
        tauri::async_runtime::spawn(async move { native.register_playback(&url).await });
    }
    if let Some(warn_msg) = effects.log_warn {
        log::warn!("{warn_msg}");
    }
    if let Some(payload) = effects.event {
        let _ = app.emit(EVENT, payload);
    }
    Ok(())
}

/// Applies sound settings now (the equalizer sliders move while a track plays) without saving them:
/// the UI saves them once they settle (`settings_update`).
#[tauri::command]
pub fn audio_apply(
    window: WebviewWindow,
    player: State<'_, Player>,
    resolver: State<'_, Arc<Resolver>>,
    audio: Audio,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !audio.is_valid() {
        return Err("invalid sound settings".into());
    }
    player.apply_audio(&audio);
    resolver.set_quality(audio.quality_level());
    Ok(())
}
