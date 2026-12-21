//! Connect, Listen Together, Last.fm, and TasteEngine C-ABI operation dispatchers.
//!
//! Serializes domain responses directly to [`serde_json::Value`] (zero double-encoding) and parses
//! bounded WebSocket JSON event strings into JSON objects.

use serde_json::{Map, Value};

use crate::catalog::model::SearchResults;
use crate::connect::{ConnectClientFrame, ConnectCredentials, TogetherMessagePayload};
use crate::sync::lastfm_http::{LastFmCredentials, LastFmTrack};
use crate::taste::{ListeningContext, TasteSignal, TasteTrackCandidate};

use super::c_api_helpers::{
    invalid_data, lookup_key, opt_str, opt_string_vec, opt_u32, parse_hour_of_day,
    parse_json_event_list, parse_value_or_json_str, req_str, req_u64, to_value,
};
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::{
    map_connect_err, map_lastfm_err, map_string_err, parse_device_platform, FfiCoreError,
};
use super::runtime_ws::{
    send_connect_frame, send_together_payload, ConnectWsSlot, TogetherWsSlot, TogetherWsStartConfig,
};

fn parse_optional_lastfm_creds(args: &Map<String, Value>) -> Result<LastFmCredentials, FfiCoreError> {
    match lookup_key(args, &["creds", "credsJson", "creds_json"]) {
        None | Some(Value::Null) => Ok(LastFmCredentials::default()),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed == "{}" {
                Ok(LastFmCredentials::default())
            } else {
                serde_json::from_str(trimmed).map_err(|_| invalid_data())
            }
        }
        Some(other) => serde_json::from_value(other.clone()).map_err(|_| invalid_data()),
    }
}

/// Dispatches Connect (8), Listen Together (6), Last.fm (5), and TasteEngine (6) operations.
pub(crate) fn try_dispatch_social_or_taste(
    rt: &FfiSeaowRuntime,
    op: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, FfiCoreError>> {
    match op {
        // --- Seaow Connect (8 ops) ---
        "connect_pair_create" => Some((|| {
            let device_id = req_str(args, &["deviceId", "device_id"])?;
            let device_name = req_str(args, &["deviceName", "device_name"])?;
            let kind = req_str(args, &["kind", "platform"])?;
            let platform = parse_device_platform(kind)?;
            let res = rt
                .tokio_rt()
                .block_on(
                    rt.inner_runtime()
                        .connect_pair_create(device_id, device_name, platform),
                )
                .map_err(map_connect_err)?;
            to_value(&res)
        })()),
        "connect_pair_claim" => Some((|| {
            let code = req_str(args, &["code"])?;
            let device_id = req_str(args, &["deviceId", "device_id"])?;
            let device_name = req_str(args, &["deviceName", "device_name"])?;
            let kind = req_str(args, &["kind", "platform"])?;
            let platform = parse_device_platform(kind)?;
            let res = rt
                .tokio_rt()
                .block_on(
                    rt.inner_runtime()
                        .connect_pair_claim(code, device_id, device_name, platform),
                )
                .map_err(map_connect_err)?;
            to_value(&res)
        })()),
        "connect_devices" => Some((|| {
            let creds: ConnectCredentials =
                parse_value_or_json_str(args, &["creds", "credsJson", "creds_json"], true)?;
            let res = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().connect_devices(&creds))
                .map_err(map_connect_err)?;
            to_value(&res)
        })()),
        "connect_unlink_device" => Some((|| {
            let creds: ConnectCredentials =
                parse_value_or_json_str(args, &["creds", "credsJson", "creds_json"], false)?;
            let target = req_str(args, &["targetDeviceId", "target_device_id"])?;
            let res = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().connect_unlink_device(&creds, target))
                .map_err(map_connect_err)?;
            to_value(&res)
        })()),
        "connect_ws_start" => Some((|| {
            let creds: ConnectCredentials =
                parse_value_or_json_str(args, &["creds", "credsJson", "creds_json"], true)?;
            rt.connect_ws_stop();
            let slot = ConnectWsSlot::start(
                rt.tokio_rt(),
                rt.inner_runtime().connect_client(),
                creds,
            )?;
            let prev = rt
                .connect_ws_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .replace(slot);
            if let Some(prev) = prev {
                prev.stop();
            }
            Ok(Value::Null)
        })()),
        "connect_ws_send" => Some((|| {
            let frame: ConnectClientFrame = parse_value_or_json_str(
                args,
                &["message", "frame", "messageJson", "message_json"],
                true,
            )?;
            let sender = {
                let guard = rt
                    .connect_ws_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .map(ConnectWsSlot::sender)
                    .ok_or_else(|| FfiCoreError::Runtime {
                        reason: "Device sync is not active.".into(),
                    })?
            };
            send_connect_frame(rt.tokio_rt(), sender, frame)?;
            Ok(Value::Null)
        })()),
        "connect_ws_poll_events" => Some(parse_json_event_list(rt.connect_ws_poll_events())),
        "connect_ws_stop" => {
            rt.connect_ws_stop();
            Some(Ok(Value::Null))
        }

        // --- Listen Together (6 ops) ---
        "generate_together_short_code" => {
            Some(rt.generate_together_short_code().map(Value::String))
        }
        "derive_together_short_code" => Some((|| {
            let raw_code = req_str(args, &["rawCode", "raw_code", "code"])?;
            let derived = rt.derive_together_short_code(raw_code.to_owned())?;
            to_value(&derived)
        })()),
        "together_ws_start" => Some((|| {
            let cfg: TogetherWsStartConfig = parse_value_or_json_str(
                args,
                &[
                    "roomSession",
                    "room_session",
                    "roomSessionJson",
                    "room_session_json",
                ],
                true,
            )?;
            rt.together_ws_stop();
            let slot = TogetherWsSlot::start(rt.tokio_rt(), cfg)?;
            let prev = rt
                .together_ws_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .replace(slot);
            if let Some(prev) = prev {
                prev.stop();
            }
            Ok(Value::Null)
        })()),
        "together_ws_send" => Some((|| {
            let payload: TogetherMessagePayload = parse_value_or_json_str(
                args,
                &["payload", "payloadJson", "payload_json", "message"],
                true,
            )?;
            let sender = {
                let guard = rt
                    .together_ws_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .map(TogetherWsSlot::sender)
                    .ok_or_else(|| FfiCoreError::Runtime {
                        reason: "Listen Together is not active.".into(),
                    })?
            };
            send_together_payload(rt.tokio_rt(), sender, payload)?;
            Ok(Value::Null)
        })()),
        "together_ws_poll_events" => Some(parse_json_event_list(rt.together_ws_poll_events())),
        "together_ws_stop" => {
            rt.together_ws_stop();
            Some(Ok(Value::Null))
        }

        // --- Last.fm (5 ops) ---
        "lastfm_login" => Some((|| {
            let username = req_str(args, &["username"])?;
            let password = req_str(args, &["password"])?;
            let connected = rt.lastfm_login(username.to_owned(), password.to_owned())?;
            Ok(Value::String(connected))
        })()),
        "lastfm_logout" => Some(rt.lastfm_logout().map(|()| Value::Null)),
        "lastfm_status" => Some(to_value(&rt.inner_runtime().lastfm_status())),
        "lastfm_update_now_playing" => Some((|| {
            let creds = parse_optional_lastfm_creds(args)?;
            let track: LastFmTrack =
                parse_value_or_json_str(args, &["track", "trackJson", "track_json"], false)?;
            rt.tokio_rt()
                .block_on(rt.inner_runtime().lastfm_update_now_playing(&creds, &track))
                .map(|_| Value::Null)
                .map_err(map_lastfm_err)
        })()),
        "lastfm_scrobble" => Some((|| {
            let creds = parse_optional_lastfm_creds(args)?;
            let track: LastFmTrack =
                parse_value_or_json_str(args, &["track", "trackJson", "track_json"], false)?;
            let timestamp_secs = req_u64(args, &["timestampSecs", "timestamp_secs", "timestamp"])?;
            rt.tokio_rt()
                .block_on(
                    rt.inner_runtime()
                        .lastfm_scrobble(&creds, &track, timestamp_secs),
                )
                .map(|_| Value::Null)
                .map_err(map_lastfm_err)
        })()),

        // --- TasteEngine (6 ops) ---
        "taste_record_signal" => Some((|| {
            let signal: TasteSignal =
                parse_value_or_json_str(args, &["signal", "signalJson", "signal_json"], true)?;
            rt.inner_runtime()
                .taste_record_signal(signal)
                .map(|()| Value::Null)
                .map_err(map_string_err)
        })()),
        "taste_rank_queue" => Some((|| {
            let candidates: Vec<TasteTrackCandidate> = parse_value_or_json_str(
                args,
                &["candidates", "candidatesJson", "candidates_json"],
                false,
            )?;
            let current_track_id = opt_str(args, &["currentTrackId", "current_track_id"])?;
            let recent_ids = opt_string_vec(args, &["recentIds", "recent_ids"])?;
            let ctx = ListeningContext::new(parse_hour_of_day(args)?);
            let ranked = rt.inner_runtime().taste_rank_queue(
                &candidates,
                current_track_id,
                &recent_ids,
                ctx,
            );
            to_value(&ranked)
        })()),
        "taste_rerank_search" => Some((|| {
            let results: SearchResults = parse_value_or_json_str(
                args,
                &[
                    "results",
                    "search",
                    "searchResults",
                    "searchJson",
                    "search_json",
                ],
                false,
            )?;
            let ctx = ListeningContext::new(parse_hour_of_day(args)?);
            let reranked = rt.inner_runtime().taste_rerank_search(results, ctx);
            to_value(&reranked)
        })()),
        "taste_for_you_now" => Some((|| {
            let limit = opt_u32(args, &["limit"])?.unwrap_or(12) as usize;
            let ctx = ListeningContext::new(parse_hour_of_day(args)?);
            let tracks = rt.inner_runtime().taste_for_you_now(limit, ctx);
            to_value(&tracks)
        })()),
        "taste_pick_next" => Some((|| {
            let candidates: Vec<TasteTrackCandidate> = parse_value_or_json_str(
                args,
                &["candidates", "candidatesJson", "candidates_json"],
                false,
            )?;
            let current_track_id = opt_str(args, &["currentTrackId", "current_track_id"])?;
            let recent_ids = opt_string_vec(args, &["recentIds", "recent_ids"])?;
            let ctx = ListeningContext::new(parse_hour_of_day(args)?);
            let picked = rt.inner_runtime().taste_pick_next(
                &candidates,
                current_track_id,
                &recent_ids,
                ctx,
            );
            to_value(&picked)
        })()),
        "taste_reset" => Some(rt.taste_reset().map(|()| Value::Null)),

        _ => None,
    }
}
