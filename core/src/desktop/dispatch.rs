//! Complete 27-operation Desktop C-ABI dispatcher (`#[cfg(any(target_os = "windows", target_os = "linux"))]`).
//!
//! Routes all 9 Audio (via [`super::dispatch_audio`]), 2 Auth, 13 Platform, and 3 Updater
//! operations from `PROJECT.md § Interface Contracts #1`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::ffi::c_api_helpers::{
    invalid_arg, invalid_data, opt_bool, opt_f64, opt_lang, opt_non_empty_str, opt_str, opt_u64,
    req_bool, req_isize, to_value,
};
use crate::ffi::runtime::FfiSeaowRuntime;
use crate::ffi::runtime_types::FfiCoreError;

use super::autostart::sync_os_autostart_with_overrides;
use super::browser_auth::{cancel_active_google_auth, start_google_auth};
use super::discord_ipc::{
    current_epoch_ms, submit_discord_disconnect, submit_discord_sync, DiscordCardPreferences,
    DiscordPresenceInput,
};
use super::dispatch_audio::dispatch_audio_op;
use super::instance::{
    acquire_and_register, release_instance_guard_for, take_wakeup_request,
    wait_for_previous_instance,
};
use super::media_transport::{global_media_bridge, MediaBackendKind, MediaMetadataInput};
use super::storage::{
    load_settings_from_dir, save_settings_to_dir, validate_override_dir, DesktopSettings,
    ReleaseChannel, StorageBanner,
};
use super::updater::{check_and_stage, install_and_restart, status_snapshot};

fn require_runtime(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
) -> Result<&Arc<FfiSeaowRuntime>, FfiCoreError> {
    runtime.ok_or_else(|| invalid_arg("Audio engine is not ready."))
}

fn parse_channel_opt(args: &Map<String, Value>) -> Result<Option<ReleaseChannel>, FfiCoreError> {
    Ok(opt_non_empty_str(args, &["channel"])?.map(ReleaseChannel::from_identifier))
}

fn resolve_banner(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    args: &Map<String, Value>,
    prefer_channel_over_runtime: bool,
) -> Result<StorageBanner, FfiCoreError> {
    let channel_arg = opt_non_empty_str(args, &["channel"])?;
    let cfg_arg = opt_non_empty_str(args, &["configDir", "config_dir"])?;
    let loc_arg = opt_non_empty_str(args, &["localDir", "local_dir"])?;

    if cfg_arg.is_some() || loc_arg.is_some() {
        return StorageBanner::resolve_with_overrides(channel_arg, cfg_arg, loc_arg)
            .map_err(|_| invalid_arg("Invalid request. Please try again."));
    }
    if prefer_channel_over_runtime && channel_arg.is_some() {
        let ch = ReleaseChannel::from_identifier(channel_arg.unwrap_or_default());
        return StorageBanner::resolve(ch).map_err(|_| FfiCoreError::Runtime {
            reason: "Unable to access saved files on this device.".into(),
        });
    }
    if let Some(rt) = runtime {
        let ch = channel_arg
            .map(ReleaseChannel::from_identifier)
            .unwrap_or_else(ReleaseChannel::detect);
        return Ok(StorageBanner {
            channel: ch,
            config_dir: rt.inner_runtime().config_dir.clone(),
            local_dir: rt.inner_runtime().local_dir.clone(),
        });
    }
    let ch = channel_arg
        .map(ReleaseChannel::from_identifier)
        .unwrap_or_else(ReleaseChannel::detect);
    StorageBanner::resolve(ch).map_err(|_| FfiCoreError::Runtime {
        reason: "Unable to access saved files on this device.".into(),
    })
}

fn resolve_local_dir(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    args: &Map<String, Value>,
) -> Result<PathBuf, FfiCoreError> {
    if let Some(raw) = opt_non_empty_str(args, &["localDir", "local_dir"])? {
        return validate_override_dir(raw)
            .map_err(|_| invalid_arg("Invalid request. Please try again."));
    }
    Ok(resolve_banner(runtime, args, false)?.local_dir)
}

fn resolve_config_dir(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    args: &Map<String, Value>,
) -> Result<PathBuf, FfiCoreError> {
    if let Some(raw) = opt_non_empty_str(args, &["configDir", "config_dir"])? {
        return validate_override_dir(raw)
            .map_err(|_| invalid_arg("Invalid request. Please try again."));
    }
    Ok(resolve_banner(runtime, args, false)?.config_dir)
}

fn dispatch_platform_and_auth_op(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    op: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, FfiCoreError>> {
    match op {
        "desktop_google_auth_start" => Some((|| {
            let rt = require_runtime(runtime)?;
            let cache_override = match opt_non_empty_str(args, &["cacheDir", "cache_dir"])? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => None,
            };
            let snap = start_google_auth(rt, cache_override)?;
            to_value(&snap)
        })()),
        "desktop_google_auth_cancel" => Some(Ok(json!({
            "cancelled": cancel_active_google_auth(),
        }))),
        "desktop_storage_paths" => Some((|| {
            let banner = resolve_banner(runtime, args, true)?;
            let ensure_dirs = opt_bool(args, &["ensureDirs", "ensure_dirs"])?.unwrap_or(true);
            if ensure_dirs {
                banner
                    .ensure_directories()
                    .map_err(|_| FfiCoreError::Runtime {
                        reason: "Unable to access saved files on this device.".into(),
                    })?;
            }
            Ok(banner.to_paths_json())
        })()),
        "desktop_settings_load" => Some((|| {
            let config_dir = resolve_config_dir(runtime, args)?;
            to_value(&load_settings_from_dir(&config_dir))
        })()),
        "desktop_settings_save" => Some((|| {
            let config_dir = resolve_config_dir(runtime, args)?;
            let raw_val = match args.get("settings") {
                Some(Value::String(s)) => {
                    serde_json::from_str::<Value>(s).map_err(|_| invalid_data())?
                }
                Some(Value::Object(obj)) => Value::Object(obj.clone()),
                Some(_) => return Err(invalid_data()),
                None => {
                    let mut top = args.clone();
                    for meta in [
                        "configDir",
                        "config_dir",
                        "localDir",
                        "local_dir",
                        "channel",
                        "lang",
                    ] {
                        top.remove(meta);
                    }
                    Value::Object(top)
                }
            };
            let parsed = DesktopSettings::from_json_value(raw_val).map_err(|_| invalid_data())?;
            let saved = save_settings_to_dir(&config_dir, &parsed).map_err(|_| {
                FfiCoreError::Runtime {
                    reason: "Unable to access saved files on this device.".into(),
                }
            })?;
            to_value(&saved)
        })()),
        "desktop_instance_acquire" => Some((|| {
            let local_dir = resolve_local_dir(runtime, args)?;
            let is_restart = match opt_bool(args, &["isUpdateRestart", "is_update_restart"])? {
                Some(v) => v,
                None => wait_for_previous_instance(),
            };
            let patience_ms = opt_u64(args, &["patienceMs", "patience_ms"])?
                .unwrap_or(if is_restart { 10_000 } else { 600 })
                .min(30_000);
            let (acquired, lock_path) =
                acquire_and_register(&local_dir, Duration::from_millis(patience_ms));
            Ok(json!({
                "acquired": acquired,
                "isPrimary": acquired,
                "wakeupSignaled": !acquired,
                "lockPath": lock_path.to_string_lossy(),
            }))
        })()),
        "desktop_instance_poll_wakeup" => Some((|| {
            let local_dir = resolve_local_dir(runtime, args)?;
            Ok(json!({ "wakeup": take_wakeup_request(&local_dir) }))
        })()),
        "desktop_instance_release" => Some((|| {
            let local_override = match opt_non_empty_str(args, &["localDir", "local_dir"])? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => None,
            };
            let released = release_instance_guard_for(local_override.as_deref());
            Ok(json!({ "released": released }))
        })()),
        "desktop_media_bind_hwnd" => Some((|| {
            let hwnd = req_isize(args, &["hwnd", "nativeHandle", "native_handle", "wid"])?;
            let channel = parse_channel_opt(args)?;
            let force_headless = opt_bool(args, &["forceHeadless", "force_headless"])?;
            let mut bridge = global_media_bridge()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let backend = bridge.bind_hwnd(hwnd, channel, force_headless);
            Ok(json!({
                "bound": backend == MediaBackendKind::NativeOs,
                "hwnd": hwnd,
                "backend": backend.as_wire_str(),
            }))
        })()),
        "desktop_media_publish" => Some((|| {
            let input = MediaMetadataInput {
                title: opt_str(args, &["title"])?.unwrap_or_default().to_owned(),
                artist: opt_str(args, &["artist"])?.unwrap_or_default().to_owned(),
                album: opt_str(args, &["album"])?.unwrap_or_default().to_owned(),
                cover_url: opt_non_empty_str(args, &["coverUrl", "cover_url"])?.map(str::to_owned),
                position_secs: opt_f64(args, &["positionSecs", "position_secs"])?.unwrap_or(0.0),
                duration_secs: opt_f64(args, &["durationSecs", "duration_secs"])?.unwrap_or(0.0),
                playing: opt_bool(args, &["playing"])?.unwrap_or(false),
            };
            let mut bridge = global_media_bridge()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let (status, backend) = bridge.publish(&input);
            Ok(json!({
                "status": status.as_wire_str(),
                "backend": backend.as_wire_str(),
            }))
        })()),
        "desktop_media_poll_commands" => Some({
            let bridge = global_media_bridge()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let cmds: Vec<Value> = bridge
                .drain_commands()
                .into_iter()
                .map(super::media_transport::MediaTransportCommand::to_json)
                .collect();
            Ok(Value::Array(cmds))
        }),
        "desktop_media_stop" => Some({
            let mut bridge = global_media_bridge()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            bridge.stop();
            Ok(json!({ "status": "stopped" }))
        }),
        "desktop_discord_sync" => Some((|| {
            let enabled = req_bool(args, &["enabled"])?;
            let prefs: DiscordCardPreferences = match args
                .get("card")
                .or_else(|| args.get("prefs"))
                .or_else(|| args.get("discordCard"))
                .or_else(|| args.get("discord_card"))
            {
                None | Some(Value::Null) => DiscordCardPreferences::default(),
                Some(val) => serde_json::from_value(val.clone()).map_err(|_| invalid_data())?,
            };
            let title = opt_str(args, &["title"])?
                .unwrap_or_default()
                .trim()
                .to_owned();
            let track = if title.is_empty() {
                None
            } else {
                let pos_f = opt_f64(args, &["positionSecs", "position_secs"])?.unwrap_or(0.0);
                let dur_f = opt_f64(args, &["durationSecs", "duration_secs"])?.unwrap_or(0.0);
                let to_u32 = |v: f64| {
                    if v.is_finite() && v > 0.0 {
                        v.min(f64::from(u32::MAX)).round() as u32
                    } else {
                        0
                    }
                };
                Some(DiscordPresenceInput {
                    track_id: opt_non_empty_str(args, &["trackId", "track_id"])?.map(str::to_owned),
                    title,
                    artist: opt_str(args, &["artist"])?.unwrap_or_default().to_owned(),
                    album: opt_non_empty_str(args, &["album"])?.map(str::to_owned),
                    cover_url: opt_non_empty_str(args, &["coverUrl", "cover_url"])?
                        .map(str::to_owned),
                    position_secs: to_u32(pos_f),
                    duration_secs: to_u32(dur_f),
                    paused: opt_bool(args, &["paused"])?.unwrap_or(false),
                    now_epoch_ms: current_epoch_ms(),
                })
            };
            submit_discord_sync(enabled, track, prefs);
            Ok(json!({ "queued": true, "enabled": enabled }))
        })()),
        "desktop_discord_disconnect" => Some({
            submit_discord_disconnect();
            Ok(json!({ "queued": true }))
        }),
        "desktop_autostart_sync" => Some((|| {
            let enabled = req_bool(args, &["enabled"])?;
            let channel = parse_channel_opt(args)?.unwrap_or_else(ReleaseChannel::detect);
            let launch_minimized =
                opt_bool(args, &["launchMinimized", "launch_minimized"])?.unwrap_or(true);
            let autostart_dir = match opt_non_empty_str(args, &["autostartDir", "autostart_dir"])? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => None,
            };
            let exe_path = match opt_non_empty_str(args, &["exePath", "exe_path"])? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => None,
            };
            let env_headless = std::env::var_os("SEAOW_HEADLESS").is_some_and(|v| !v.is_empty());
            let dry_run = opt_bool(args, &["headlessDryRun", "headless_dry_run"])?
                .unwrap_or(env_headless && autostart_dir.is_none());
            let path = sync_os_autostart_with_overrides(
                channel,
                enabled,
                launch_minimized,
                autostart_dir.as_deref(),
                exe_path.as_deref(),
                dry_run,
            )
            .map_err(|_| FfiCoreError::Runtime {
                reason: "Unable to access saved files on this device.".into(),
            })?;
            Ok(json!({
                "enabled": enabled,
                "channel": channel.slug(),
                "path": path,
            }))
        })()),
        _ => None,
    }
}

/// Dispatches all 27 canonical `desktop_*` operations from `seaow_c_invoke`.
pub(crate) fn dispatch_desktop_op(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    op: &str,
    args: &Map<String, Value>,
) -> Result<Value, FfiCoreError> {
    if let Some(res) = dispatch_audio_op(runtime, op, args) {
        return res;
    }
    if let Some(res) = dispatch_platform_and_auth_op(runtime, op, args) {
        return res;
    }

    match op {
        "desktop_update_check_and_stage" => {
            let installed_channel = opt_non_empty_str(args, &["installedChannel", "installed_channel"])?
                .map(ReleaseChannel::from_identifier)
                .unwrap_or_else(ReleaseChannel::detect);
            let channel = parse_channel_opt(args)?.unwrap_or(installed_channel);
            let current_version = opt_non_empty_str(args, &["currentVersion", "current_version"])?
                .unwrap_or(env!("CARGO_PKG_VERSION"))
                .to_owned();
            let local_dir = resolve_local_dir(runtime, args)?;
            let lang = opt_lang(args);
            let status = check_and_stage(
                runtime,
                channel,
                installed_channel,
                current_version,
                local_dir,
                lang,
            );
            to_value(&status)
        }
        "desktop_update_status" => to_value(&status_snapshot()),
        "desktop_update_install_and_restart" => {
            let lang = opt_lang(args);
            let local_override = match opt_non_empty_str(args, &["localDir", "local_dir"])? {
                Some(raw) => Some(
                    validate_override_dir(raw)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))?,
                ),
                None => runtime.map(|rt| rt.inner_runtime().local_dir.clone()),
            };
            let cur_ver = opt_non_empty_str(args, &["currentVersion", "current_version"])?
                .map(str::to_owned);
            install_and_restart(local_override, cur_ver, &lang)
        }
        _ => Err(invalid_arg("Invalid request. Please try again.")),
    }
}
