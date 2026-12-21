//! C-ABI dispatch for all 9 `desktop_audio_*` operations supporting both Rust-resolved
//! `{"trackId", "quality"?}` and pre-resolved Flutter `{"source": {...}}` payloads.

use std::sync::Arc;

use serde_json::{json, Map, Value};

use crate::ffi::audio::FfiAudioSettings;
use crate::ffi::c_api_helpers::{
    invalid_arg, opt_bool, opt_f64, opt_non_empty_str, parse_audio_settings_domain,
    parse_stream_quality, req_bool, req_str, to_value,
};
use crate::ffi::runtime::FfiSeaowRuntime;
use crate::ffi::runtime_types::{map_string_err, FfiCoreError};
use crate::offline::seao::{is_allowed_stream_url, is_safe_id};
use crate::runtime::ResolvedPlaybackSource;

use super::audio::{DesktopAudioController, DesktopAudioPollState, PreparedTrackSource};
use super::seao_stream::format_seao_uri;
use super::storage::validate_override_dir;

fn require_runtime(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
) -> Result<&Arc<FfiSeaowRuntime>, FfiCoreError> {
    runtime.ok_or_else(|| invalid_arg("Audio engine is not ready."))
}

fn resolve_audio_controller(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
) -> Option<Arc<DesktopAudioController>> {
    if let Some(rt) = runtime {
        Some(Arc::clone(rt.desktop_audio()))
    } else {
        super::audio::latest_active()
    }
}

fn resolve_via_runtime(
    rt: &Arc<FfiSeaowRuntime>,
    track_id: &str,
    args: &Map<String, Value>,
    duration_hint: Option<f64>,
) -> Result<PreparedTrackSource, FfiCoreError> {
    let quality = parse_stream_quality(args)?;
    let resolved = rt
        .tokio_rt()
        .block_on(rt.inner_runtime().resolve_audio(track_id, quality.to_domain()))
        .map_err(map_string_err)?;

    match resolved {
        ResolvedPlaybackSource::Offline { track_id, .. } => {
            let uri = format_seao_uri(&track_id)
                .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
            Ok(PreparedTrackSource {
                track_id,
                stream_url: uri,
                user_agent: None,
                is_offline: true,
                ping_url: None,
                duration_secs: duration_hint,
            })
        }
        ResolvedPlaybackSource::Stream {
            track_id,
            url,
            user_agent,
            ping_url,
            ..
        } => {
            if !is_allowed_stream_url(&url) {
                return Err(invalid_arg("Invalid request. Please try again."));
            }
            Ok(PreparedTrackSource {
                track_id,
                stream_url: url,
                user_agent: Some(user_agent),
                is_offline: false,
                ping_url,
                duration_secs: duration_hint,
            })
        }
    }
}

fn prepare_track_source(
    rt: &Arc<FfiSeaowRuntime>,
    args: &Map<String, Value>,
) -> Result<PreparedTrackSource, FfiCoreError> {
    let duration_hint = opt_f64(
        args,
        &[
            "trackDurationSecs",
            "track_duration_secs",
            "durationSecs",
            "duration_secs",
        ],
    )?
    .filter(|d| d.is_finite() && *d > 0.0);

    if let Some(source_val) = args.get("source") {
        let obj = source_val
            .as_object()
            .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
        let track_id = req_str(obj, &["trackId", "track_id", "id"])?.trim();
        if !is_safe_id(track_id) {
            return Err(invalid_arg("Invalid request. Please try again."));
        }
        let is_offline = opt_bool(obj, &["isOffline", "is_offline"])?.unwrap_or(false);
        if is_offline {
            let uri = format_seao_uri(track_id)
                .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
            if rt
                .inner_runtime()
                .offline
                .get_encrypted_source(track_id)
                .is_none()
            {
                return Err(FfiCoreError::Runtime {
                    reason:
                        "This downloaded track could not be opened. Please download it again."
                            .into(),
                });
            }
            return Ok(PreparedTrackSource {
                track_id: track_id.to_owned(),
                stream_url: uri,
                user_agent: None,
                is_offline: true,
                ping_url: None,
                duration_secs: duration_hint,
            });
        }
        if let Some(url) = opt_non_empty_str(obj, &["url"])? {
            if !is_allowed_stream_url(url) {
                return Err(invalid_arg("Invalid request. Please try again."));
            }
            let user_agent =
                opt_non_empty_str(obj, &["userAgent", "user_agent"])?.map(str::to_owned);
            let ping_url = opt_non_empty_str(obj, &["pingUrl", "ping_url"])?.map(str::to_owned);
            return Ok(PreparedTrackSource {
                track_id: track_id.to_owned(),
                stream_url: url.to_owned(),
                user_agent,
                is_offline: false,
                ping_url,
                duration_secs: duration_hint,
            });
        }
        return resolve_via_runtime(rt, track_id, args, duration_hint);
    }

    let track_id = req_str(args, &["trackId", "track_id", "videoId", "video_id", "id"])?.trim();
    if !is_safe_id(track_id) {
        return Err(invalid_arg("Invalid request. Please try again."));
    }
    resolve_via_runtime(rt, track_id, args, duration_hint)
}

/// Dispatches all 9 `desktop_audio_*` operations.
pub(crate) fn dispatch_audio_op(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    op: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, FfiCoreError>> {
    match op {
        "desktop_audio_init" => Some((|| {
            let rt = require_runtime(runtime)?;
            if let Some(lang) = opt_non_empty_str(args, &["lang", "language"])? {
                rt.desktop_audio().set_lang(lang);
            }
            let simulated = opt_bool(args, &["simulated"])?.unwrap_or(false);
            let confined_bin_dir = match opt_non_empty_str(
                args,
                &["confinedBinDir", "confined_bin_dir"],
            )? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => None,
            };
            let initial_settings = if args.contains_key("audio") || args.contains_key("settings") {
                Some(parse_audio_settings_domain(args)?)
            } else {
                None
            };
            let receipt = rt
                .desktop_audio()
                .init(confined_bin_dir, initial_settings, simulated);
            to_value(&receipt)
        })()),
        "desktop_audio_load_resolved" => Some((|| {
            let rt = require_runtime(runtime)?;
            let controller = rt.desktop_audio();
            if let Some(lang) = opt_non_empty_str(args, &["lang", "language"])? {
                controller.set_lang(lang);
            }
            let epoch = controller.next_load_epoch();
            let prepared = prepare_track_source(rt, args)?;
            let auto_play = opt_bool(args, &["autoPlay", "auto_play"])?.unwrap_or(true);
            let start_seconds = opt_f64(args, &["startSeconds", "start_seconds"])?;
            if let Some(s) = start_seconds {
                if !s.is_finite() || s < 0.0 {
                    return Err(invalid_arg("Invalid request. Please try again."));
                }
            }
            let (duration, simulated) = controller
                .load_prepared(epoch, &prepared, auto_play, start_seconds)
                .map_err(|_| FfiCoreError::Runtime {
                    reason: "This track is unavailable right now.".into(),
                })?;
            Ok(json!({
                "trackId": prepared.track_id,
                "isOffline": prepared.is_offline,
                "pingUrl": prepared.ping_url,
                "durationSecs": duration,
                "simulated": simulated,
            }))
        })()),
        "desktop_audio_crossfade_to" => Some((|| {
            let rt = require_runtime(runtime)?;
            let controller = rt.desktop_audio();
            if let Some(lang) = opt_non_empty_str(args, &["lang", "language"])? {
                controller.set_lang(lang);
            }
            let epoch = controller.next_load_epoch();
            let prepared = prepare_track_source(rt, args)?;
            let fade_override = opt_f64(
                args,
                &[
                    "crossfadeSeconds",
                    "crossfade_seconds",
                    "durationSeconds",
                    "duration_seconds",
                ],
            )?;
            if let Some(v) = fade_override {
                if !v.is_finite() || v < 0.0 {
                    return Err(invalid_arg("Invalid request. Please try again."));
                }
            }
            let auto_play_opt = opt_bool(args, &["autoPlay", "auto_play"])?;
            let receipt = controller
                .crossfade_to_prepared(epoch, &prepared, fade_override, auto_play_opt)
                .map_err(|_| FfiCoreError::Runtime {
                    reason: "This track is unavailable right now.".into(),
                })?;
            to_value(&receipt)
        })()),
        "desktop_audio_set_playing" => Some((|| {
            let playing = req_bool(args, &["playing"])?;
            let active =
                resolve_audio_controller(runtime).is_some_and(|ctrl| ctrl.set_playing(playing));
            Ok(json!({ "playing": active }))
        })()),
        "desktop_audio_seek" => Some((|| {
            let pos = opt_f64(
                args,
                &[
                    "positionSeconds",
                    "positionSecs",
                    "position_seconds",
                    "position_secs",
                    "position",
                ],
            )?
            .filter(|v| v.is_finite())
            .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
            let clamped = resolve_audio_controller(runtime).map_or(0.0, |ctrl| ctrl.seek(pos));
            Ok(json!({ "positionSecs": clamped, "positionSeconds": clamped }))
        })()),
        "desktop_audio_set_volume" => Some((|| {
            let vol_raw = opt_f64(args, &["volume"])?;
            let muted_opt = opt_bool(args, &["muted"])?;
            if vol_raw.is_none() && muted_opt.is_none() {
                return Err(invalid_arg("Invalid request. Please try again."));
            }
            let vol_u8 = match vol_raw {
                Some(v) if v.is_finite() => Some(v.clamp(0.0, 100.0).round() as u8),
                Some(_) => return Err(invalid_arg("Invalid request. Please try again.")),
                None => None,
            };
            let (volume, muted) = resolve_audio_controller(runtime).map_or(
                (vol_u8.unwrap_or(78), muted_opt.unwrap_or(false)),
                |ctrl| ctrl.set_volume(vol_u8, muted_opt),
            );
            Ok(json!({ "volume": volume, "muted": muted }))
        })()),
        "desktop_audio_apply_settings" => Some((|| {
            let domain = parse_audio_settings_domain(args)?;
            let (chain, clean) = match resolve_audio_controller(runtime) {
                Some(ctrl) => ctrl.apply_settings(domain),
                None => {
                    let clean = domain.sanitized();
                    (clean.filter_chain(), clean)
                }
            };
            Ok(json!({
                "filterChain": chain,
                "settings": FfiAudioSettings::from_domain(clean),
            }))
        })()),
        "desktop_audio_stop" => Some({
            if let Some(ctrl) = resolve_audio_controller(runtime) {
                ctrl.stop();
            }
            Ok(json!({ "stopped": true }))
        }),
        "desktop_audio_poll_state" => Some((|| {
            let lang = opt_non_empty_str(args, &["lang", "language"])?.unwrap_or("");
            let snap = resolve_audio_controller(runtime).map_or_else(
                || DesktopAudioPollState::idle(78, false),
                |ctrl| ctrl.poll_state(lang),
            );
            to_value(&snap)
        })()),
        _ => None,
    }
}
