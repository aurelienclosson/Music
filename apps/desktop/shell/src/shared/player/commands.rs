//! Tauri IPC command handlers for playback status, video clip mode,
//! track loading, solver warm-up, and queue prefetching.

use std::{
    sync::{atomic::Ordering, Arc},
    time::Instant,
};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use super::mpv::{file_options, valid_video_id, with_start};
use super::playback::{is_valid_video_quality, not_shown, play_clip};
use super::web_report::player_load_web_pre_resolve_events;
use super::{locked, remember, tools, Player, Snapshot, TrackMeta, EVENT, WEB_ENGINE_EVENT};
use crate::auth::Auth;
use crate::require_main_window;
use crate::resolve::Resolver;
use crate::ytm::Ytm;

#[tauri::command]
pub fn player_status(player: State<'_, Player>) -> Result<(), String> {
    if player.web_mode() {
        if player.proxy.is_some() {
            return Ok(());
        }
        return Err("WebAudio stream proxy unavailable".into());
    }
    player.engine().map(|_| ())
}

/// What the engine plays right now: the UI asks once when it starts, because it may have been
/// reloaded (a refresh of the window) while a track kept playing. Nothing private leaves the app.
#[tauri::command]
pub fn player_snapshot(player: State<'_, Player>) -> Value {
    let slot = player.slot();
    let video_on = slot == 2 || player.video.load(Ordering::SeqCst);
    let s = locked(&player.snapshot[slot]).clone();
    let id = locked(&player.playing[slot]).clone();
    let video_url = if video_on {
        locked(&player.video_url).clone()
    } else {
        None
    };
    let title = locked(&player.video_title).clone();
    let (volume, muted) = *locked(&player.base);
    let quality = locked(&player.video_quality).clone();
    json!({
        "active": s.active,
        "id": id,
        "title": title,
        "position": s.position,
        "duration": s.duration,
        "paused": s.paused,
        "video": video_on,
        "videoUrl": video_url,
        "videoQuality": quality,
        "volume": volume,
        "muted": muted
    })
}

/// Switches video mode (the track playing is reloaded by the UI, from where it is).
#[tauri::command]
pub fn player_video_mode(
    window: WebviewWindow,
    player: State<'_, Player>,
    on: bool,
) -> Result<(), String> {
    require_main_window(&window)?;
    player.video.store(on, Ordering::SeqCst);
    Ok(())
}

/// Sets the preferred video quality ("auto", "1080", "720", "480", "360").
/// If a clip is currently playing, re-resolves only the video stream and updates the WebView `<video>` source
/// without restarting or interrupting the audio stream.
#[tauri::command]
pub async fn player_video_quality(
    window: WebviewWindow,
    app: AppHandle,
    player: State<'_, Player>,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<Resolver>>,
    ytm: State<'_, Ytm>,
    quality: String,
) -> Result<(), String> {
    if !matches!(window.label(), "main" | "video") {
        return Err("unauthorized_window".into());
    }
    if !is_valid_video_quality(&quality) {
        return Err("invalid video quality".into());
    }
    *locked(&player.video_quality) = quality.clone();
    let _ = app.emit("seaow://video-quality", json!({"quality": quality}));
    if player.active.load(Ordering::SeqCst) == 2 {
        let id = locked(&player.playing[2]).clone();
        if let Some(id) = id {
            let request = player.requests.load(Ordering::SeqCst);
            let known = locked(&player.clips).get(&id).cloned().flatten();
            let clip = match known {
                Some(c) => Some(c),
                None => ytm.video_of(&id).await.ok().flatten(),
            };
            if let Some(clip) = clip {
                let tools = tools(&auth)?;
                if let Ok(stream) = resolver
                    .native()
                    .resolve_video(&clip, &tools, Some(&quality))
                    .await
                {
                    if player.requests.load(Ordering::SeqCst) == request
                        && player.active.load(Ordering::SeqCst) == 2
                    {
                        if let Some(proxy) = player.proxy.as_ref() {
                            let video_url = proxy.register(
                                &format!("{id}_v_{quality}"),
                                stream.video,
                                Some(stream.user_agent),
                            );
                            *locked(&player.video_url) = Some(video_url.clone());
                            let title = locked(&player.video_title).clone();
                            let _ = app.emit(
                                "seaow://video",
                                json!({
                                    "type": "showing",
                                    "on": true,
                                    "videoUrl": video_url,
                                    "title": title
                                }),
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn player_get_video_quality(player: State<'_, Player>) -> String {
    locked(&player.video_quality).clone()
}

/// Checks whether a track has an available video clip.
#[tauri::command]
pub async fn player_has_clip(
    window: WebviewWindow,
    player: State<'_, Player>,
    ytm: State<'_, Ytm>,
    id: String,
) -> Result<bool, String> {
    require_main_window(&window)?;
    if !valid_video_id(&id) {
        return Ok(false);
    }
    let known = locked(&player.clips).get(&id).cloned();
    match known {
        Some(clip) => Ok(clip.is_some()),
        None => {
            let Ok(found) = ytm.video_of(&id).await else {
                return Ok(false);
            };
            let mut clips = locked(&player.clips);
            if clips.len() > 300 {
                clips.clear();
            }
            clips.insert(id, found.clone());
            Ok(found.is_some())
        }
    }
}

/// Starts a track, replacing the one playing. The stream address is usually already known (see
/// resolve.rs) and the track starts at once; otherwise this waits for yt-dlp, a few seconds.
/// `start` resumes the track at that second (when switching between audio and video).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn player_load(
    window: WebviewWindow,
    app: AppHandle,
    player: State<'_, Player>,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<Resolver>>,
    ytm: State<'_, Ytm>,
    id: String,
    title: Option<String>,
    start: Option<f64>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if !valid_video_id(&id) {
        return Err("invalid track id".into());
    }
    // Playback is for signed-in Premium accounts (auth.rs); the UI explains the refusal.
    auth.check_playback()?;
    player.cancel_fade();
    let request = player.requests.fetch_add(1, Ordering::SeqCst) + 1;
    if player.video.load(Ordering::SeqCst) {
        match play_clip(
            &player,
            &ytm,
            &resolver,
            &auth,
            &id,
            title.as_deref(),
            start,
            request,
        )
        .await
        {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) => {
                log::warn!("clip not shown: {e}");
                not_shown(&app, "failed");
            }
        }
        if player.requests.load(Ordering::SeqCst) != request {
            return Ok(());
        }
    }
    player.leave_clips();
    let offline_source = app
        .try_state::<Arc<crate::offline::OfflineStore>>()
        .and_then(|store| store.get_encrypted_source(&id));

    if player.web_mode() {
        let started = Instant::now();
        let (web_engine_ev, playback_ev) = player_load_web_pre_resolve_events(&id);
        let _ = app.emit(WEB_ENGINE_EVENT, web_engine_ev);
        let _ = app.emit(EVENT, playback_ev);
        let proxy = player
            .proxy
            .as_ref()
            .ok_or_else(|| "proxy_unavailable".to_owned())?;
        let (proxied_url, ping_url, mode_label) = if let Some(source) = offline_source {
            let url = proxy.register_offline(&id, source);
            (url, None, "encrypted offline .seao")
        } else {
            let ready = resolver.is_ready(&id);
            let in_flight = resolver.is_in_flight(&id);
            let stream = resolver.resolve(&id, tools(&auth)?).await.map_err(|e| {
                log::warn!("track could not be resolved: {e}");
                "resolve_failed".to_owned()
            })?;
            if player.requests.load(Ordering::SeqCst) != request {
                return Ok(());
            }
            let url = proxy.register(&id, stream.url, stream.user_agent);
            let label = if ready {
                "address known"
            } else if in_flight {
                "address in flight"
            } else {
                "address looked up"
            };
            (url, stream.ping, label)
        };
        *locked(&player.playing[0]) = Some(id.clone());
        *locked(&player.ping[0]) = ping_url;
        remember(&player.snapshot[0], |s| {
            *s = Snapshot {
                active: true,
                loaded: false,
                paused: false,
                position: start.unwrap_or(0.0),
                duration: 0.0,
            }
        });
        player.active.store(0, Ordering::SeqCst);
        let (volume, muted) = *locked(&player.base);
        let audio_cfg = locked(&player.audio_state).clone();
        let _ = app.emit(
            WEB_ENGINE_EVENT,
            json!({
                "op": "load",
                "id": id,
                "url": proxied_url,
                "start": start,
                "volume": volume,
                "muted": muted,
                "title": title,
                "bands": audio_cfg.bands,
                "normalize": audio_cfg.normalize,
            }),
        );
        log::info!(
            "track handed to the WebAudio engine after {} ms ({mode_label})",
            started.elapsed().as_millis()
        );
        return Ok(());
    }
    let engine = player.engine()?;
    let slot = player.slot();
    let started = Instant::now();
    if let Some(source) = offline_source {
        if let Some(proxy) = player.proxy.as_ref() {
            let proxied_url = proxy.register_offline(&id, source);
            *locked(&player.playing[slot]) = Some(id);
            *locked(&player.ping[slot]) = None;
            *locked(&player.track_meta[slot]) = TrackMeta {
                title: title.clone(),
                request,
                retries: 0,
                recovery_pos: start.filter(|s| s.is_finite() && *s > 0.5),
                offline: true,
                started: false,
            };
            engine.set_property("pause", "no")?;
            engine.command(&[
                "loadfile",
                &proxied_url,
                "replace",
                "-1",
                &with_start(file_options(None, title.as_deref()), start),
            ])?;
            log::info!(
                "track handed to the audio engine after {} ms (encrypted offline .seao)",
                started.elapsed().as_millis()
            );
            return Ok(());
        }
    }
    let ready = resolver.is_ready(&id);
    let in_flight = resolver.is_in_flight(&id);
    if !ready && !in_flight {
        // Only stop if the track is completely cold (may need 4-5s yt-dlp).
        // If cached (ready) or already finishing in-flight (< 100ms), let mpv replace smoothly.
        let _ = engine.command(&["stop"]);
    }
    let stream = resolver.resolve(&id, tools(&auth)?).await.map_err(|e| {
        log::warn!("track could not be resolved: {e}");
        "resolve_failed".to_owned()
    })?;
    // The user asked for another track meanwhile: this one is no longer wanted.
    if player.requests.load(Ordering::SeqCst) != request {
        return Ok(());
    }
    // A crossfade may have changed the engine while the address was looked up.
    if player.slot() != slot {
        return Ok(());
    }
    *locked(&player.playing[slot]) = Some(id);
    *locked(&player.ping[slot]) = stream.ping.clone();
    *locked(&player.track_meta[slot]) = TrackMeta {
        title: title.clone(),
        request,
        retries: 0,
        recovery_pos: start.filter(|s| s.is_finite() && *s > 0.5),
        offline: false,
        started: false,
    };
    engine.set_property("pause", "no")?;
    engine.command(&[
        "loadfile",
        &stream.url,
        "replace",
        "-1",
        &with_start(
            file_options(stream.user_agent.as_deref(), title.as_deref()),
            start,
        ),
    ])?;
    log::info!(
        "track handed to the audio engine after {} ms ({})",
        started.elapsed().as_millis(),
        if ready {
            "address known"
        } else if in_flight {
            "address in flight"
        } else {
            "address looked up"
        }
    );
    Ok(())
}

/// Gets the direct stream lookup ready (page, player script, solver) before the first track is asked for.
#[tauri::command]
pub fn player_warm(
    window: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<Resolver>>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if auth.check_playback().is_err() {
        return Ok(());
    }
    let Ok(tools) = tools(&auth) else {
        return Ok(());
    };
    let native = resolver.native().clone();
    tauri::async_runtime::spawn(async move { native.warm(&tools).await });
    Ok(())
}

/// Looks up the addresses of tracks that are likely to be played soon, in the background.
#[tauri::command]
pub fn player_prefetch(
    window: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<Resolver>>,
    ids: Vec<String>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if auth.check_playback().is_err() {
        return Ok(());
    }
    let Ok(tools) = tools(&auth) else {
        return Ok(());
    };
    let valid_ids: Vec<String> = ids
        .into_iter()
        .filter(|i| valid_video_id(i))
        .take(6)
        .collect();
    resolver.prefetch_many(valid_ids, tools);
    Ok(())
}
