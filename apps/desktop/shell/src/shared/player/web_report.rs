//! WebAudio playback event formatting and telemetry state transitions
//! when libmpv is absent (e.g., Android).

use std::sync::Mutex;

use serde_json::{json, Value};

use super::{locked, remember, Snapshot, LISTENED_AFTER};

pub(super) fn web_engine_loading_event(id: &str) -> Value {
    json!({"op": "loading", "id": id})
}

pub(super) fn web_playback_event(mut payload: Value, active_id: Option<&str>) -> Value {
    if let (Some(id), Some(obj)) = (active_id, payload.as_object_mut()) {
        obj.insert("id".to_owned(), Value::String(id.to_owned()));
    }
    payload
}

pub(super) fn clip_transition_web_event(
    web_mode: bool,
    id: &str,
    known: Option<&Option<String>>,
    start: Option<f64>,
) -> Option<Value> {
    if !web_mode || start.is_some() || matches!(known, Some(None)) {
        return None;
    }
    Some(web_engine_loading_event(id))
}

pub(super) fn player_load_web_pre_resolve_events(id: &str) -> (Value, Value) {
    (
        web_engine_loading_event(id),
        web_playback_event(json!({"type": "loading"}), Some(id)),
    )
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct WebReportEffects {
    pub(super) event: Option<Value>,
    pub(super) invalidate_id: Option<String>,
    pub(super) ping_url: Option<String>,
    pub(super) log_warn: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_web_report(
    playing: &Mutex<Option<String>>,
    ping: &Mutex<Option<String>>,
    snapshot: &Mutex<Snapshot>,
    kind: &str,
    id: Option<&str>,
    position: Option<f64>,
    duration: Option<f64>,
    paused: Option<bool>,
    buffering: Option<bool>,
    message: Option<String>,
    reason: Option<String>,
) -> WebReportEffects {
    let active_id = locked(playing).clone();
    if let Some(reported_id) = id {
        if active_id.as_deref() != Some(reported_id) {
            return WebReportEffects::default();
        }
    }

    let mut effects = WebReportEffects::default();
    match kind {
        "loading" => {
            remember(snapshot, |s| {
                *s = Snapshot {
                    active: true,
                    loaded: false,
                    paused: s.paused,
                    ..Snapshot::default()
                }
            });
            effects.event = Some(web_playback_event(
                json!({"type": "loading"}),
                active_id.as_deref(),
            ));
        }
        "loaded" => {
            remember(snapshot, |s| {
                s.active = true;
                s.loaded = true;
                if let Some(d) = duration.filter(|d| d.is_finite() && *d > 0.0) {
                    s.duration = d;
                }
            });
            effects.event = Some(web_playback_event(
                json!({"type": "loaded"}),
                active_id.as_deref(),
            ));
        }
        "position" => {
            let pos = position.filter(|p| p.is_finite()).unwrap_or(0.0).max(0.0);
            let dur = duration.filter(|d| d.is_finite()).unwrap_or(0.0).max(0.0);
            remember(snapshot, |s| {
                s.position = pos;
                if dur > 0.0 {
                    s.duration = dur;
                }
            });
            if pos >= LISTENED_AFTER {
                effects.ping_url = locked(ping).take();
            }
            effects.event = Some(web_playback_event(
                json!({"type": "position", "position": pos, "duration": dur}),
                active_id.as_deref(),
            ));
        }
        "paused" => {
            let p = paused.unwrap_or(false);
            remember(snapshot, |s| s.paused = p);
            effects.event = Some(json!({"type": "paused", "paused": p}));
        }
        "buffering" => {
            let b = buffering.unwrap_or(false);
            if b && matches!(
                reason.as_deref(),
                Some("stalled" | "stall" | "truncated" | "watchdog" | "timeout")
            ) {
                effects.invalidate_id = active_id;
            }
            effects.event = Some(json!({"type": "buffering", "buffering": b}));
        }
        "stalled" | "stall" | "truncated" => {
            effects.invalidate_id = active_id;
            let msg = message.or(reason).unwrap_or_else(|| kind.to_owned());
            effects.log_warn = Some(format!(
                "WebAudio stream {kind}: {msg}; invalidated cached URL for retry"
            ));
            effects.event = Some(json!({"type": "buffering", "buffering": true}));
        }
        "ended" => {
            remember(snapshot, |s| {
                s.active = false;
                s.loaded = false;
            });
            effects.event = Some(web_playback_event(
                json!({"type": "ended"}),
                active_id.as_deref(),
            ));
        }
        "error" => {
            remember(snapshot, |s| {
                s.active = false;
                s.loaded = false;
            });
            effects.invalidate_id = locked(playing).take();
            let msg = message
                .or(reason)
                .unwrap_or_else(|| "WebAudio playback error".to_owned());
            effects.log_warn = Some(format!("WebAudio playback error: {msg}"));
            effects.event = Some(web_playback_event(
                json!({"type": "error", "message": msg}),
                active_id.as_deref(),
            ));
        }
        _ => {}
    }
    effects
}
