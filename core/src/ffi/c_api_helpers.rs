//! Typed JSON argument extractors and shared pure-helper dispatch (`handle == 0` safe)
//! for the panic-guarded C-ABI JSON bridge.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::audio::Audio;

use super::audio::{
    ffi_calculate_loudness_gain, ffi_clamp_eq_bands, ffi_equal_power_crossfade_curve,
    ffi_eq_preset_gains, ffi_eq_presets, FfiAudioSettings, FfiEqPresetId, FfiStreamQuality,
};
use super::connect::ffi_connect_sanitize_device_name;
use super::offline::{ffi_is_allowed_media_url, ffi_normalize_cover_url, FfiMediaUrlKind};
use super::platform::ffi_extract_connect_pair_code;
use super::runtime_types::FfiCoreError;

pub(crate) fn invalid_arg(reason: impl Into<String>) -> FfiCoreError {
    FfiCoreError::InvalidArgument {
        reason: reason.into(),
    }
}

pub(crate) fn invalid_data() -> FfiCoreError {
    FfiCoreError::InvalidJson {
        reason: "Unable to read the requested data.".into(),
    }
}

pub(crate) fn to_value<T: Serialize>(value: &T) -> Result<Value, FfiCoreError> {
    serde_json::to_value(value).map_err(|_| FfiCoreError::InvalidJson {
        reason: "Unable to prepare the requested data.".into(),
    })
}

pub(crate) fn lookup_key<'a>(args: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| args.get(*k))
}

pub(crate) fn opt_str<'a>(
    args: &'a Map<String, Value>,
    keys: &[&str],
) -> Result<Option<&'a str>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn req_str<'a>(
    args: &'a Map<String, Value>,
    keys: &[&str],
) -> Result<&'a str, FfiCoreError> {
    opt_str(args, keys)?.ok_or_else(|| invalid_arg("Invalid request. Please try again."))
}

pub(crate) fn opt_non_empty_str<'a>(
    args: &'a Map<String, Value>,
    keys: &[&str],
) -> Result<Option<&'a str>, FfiCoreError> {
    Ok(opt_str(args, keys)?.filter(|s| !s.trim().is_empty()))
}

pub(crate) fn opt_lang(args: &Map<String, Value>) -> String {
    args.get("lang")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("en")
        .to_owned()
}

pub(crate) fn opt_bool(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Option<bool>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn req_bool(args: &Map<String, Value>, keys: &[&str]) -> Result<bool, FfiCoreError> {
    opt_bool(args, keys)?.ok_or_else(|| invalid_arg("Invalid request. Please try again."))
}

pub(crate) fn opt_u64(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Option<u64>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .map(Some)
            .ok_or_else(|| invalid_arg("Invalid request. Please try again.")),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn req_u64(args: &Map<String, Value>, keys: &[&str]) -> Result<u64, FfiCoreError> {
    opt_u64(args, keys)?.ok_or_else(|| invalid_arg("Invalid request. Please try again."))
}

pub(crate) fn opt_u32(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Option<u32>, FfiCoreError> {
    match opt_u64(args, keys)? {
        None => Ok(None),
        Some(v) => u32::try_from(v)
            .map(Some)
            .map_err(|_| invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn opt_f64(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Option<f64>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_f64()
            .map(Some)
            .ok_or_else(|| invalid_arg("Invalid request. Please try again.")),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn opt_isize(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Option<isize>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                isize::try_from(i)
                    .map(Some)
                    .map_err(|_| invalid_arg("Invalid request. Please try again."))
            } else if let Some(u) = n.as_u64() {
                if usize::BITS >= 64 {
                    Ok(Some(u as isize))
                } else {
                    isize::try_from(u)
                        .map(Some)
                        .map_err(|_| invalid_arg("Invalid request. Please try again."))
                }
            } else {
                Err(invalid_arg("Invalid request. Please try again."))
            }
        }
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn req_isize(args: &Map<String, Value>, keys: &[&str]) -> Result<isize, FfiCoreError> {
    opt_isize(args, keys)?.ok_or_else(|| invalid_arg("Invalid request. Please try again."))
}

pub(crate) fn opt_string_vec(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Vec<String>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid_arg("Invalid request. Please try again."))
            })
            .collect(),
        Some(Value::String(raw)) => serde_json::from_str(raw).map_err(|_| invalid_data()),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn opt_f64_vec(
    args: &Map<String, Value>,
    keys: &[&str],
) -> Result<Vec<f64>, FfiCoreError> {
    match lookup_key(args, keys) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| match v {
                Value::Null => Ok(0.0),
                Value::Number(n) => n.as_f64().ok_or_else(invalid_data),
                _ => Err(invalid_arg("Invalid request. Please try again.")),
            })
            .collect(),
        Some(_) => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

/// Parses a structured argument that may be supplied either as a native JSON value or as a
/// stringified JSON payload under one of `keys`, or (if `allow_top_level`) from `args` itself.
pub(crate) fn parse_value_or_json_str<T: DeserializeOwned>(
    args: &Map<String, Value>,
    keys: &[&str],
    allow_top_level: bool,
) -> Result<T, FfiCoreError> {
    if let Some(val) = lookup_key(args, keys) {
        return match val {
            Value::String(raw) => serde_json::from_str(raw).map_err(|_| invalid_data()),
            other => serde_json::from_value(other.clone()).map_err(|_| invalid_data()),
        };
    }
    if allow_top_level {
        return serde_json::from_value(Value::Object(args.clone())).map_err(|_| invalid_data());
    }
    Err(invalid_arg("Invalid request. Please try again."))
}

pub(crate) fn parse_stream_quality(
    args: &Map<String, Value>,
) -> Result<FfiStreamQuality, FfiCoreError> {
    match opt_str(args, &["quality"])? {
        None => Ok(FfiStreamQuality::High),
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "" | "high" => Ok(FfiStreamQuality::High),
            "normal" | "medium" => Ok(FfiStreamQuality::Normal),
            "low" => Ok(FfiStreamQuality::Low),
            _ => Err(invalid_arg("Invalid request. Please try again.")),
        },
    }
}

pub(crate) fn parse_eq_preset_id(raw: &str) -> Result<FfiEqPresetId, FfiCoreError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "flat" => Ok(FfiEqPresetId::Flat),
        "bass" => Ok(FfiEqPresetId::Bass),
        "treble" => Ok(FfiEqPresetId::Treble),
        "vocal" => Ok(FfiEqPresetId::Vocal),
        _ => Err(invalid_arg("Invalid request. Please try again.")),
    }
}

pub(crate) fn parse_media_url_kind(
    args: &Map<String, Value>,
) -> Result<FfiMediaUrlKind, FfiCoreError> {
    match opt_str(args, &["kind"])? {
        None => Ok(FfiMediaUrlKind::AnyMedia),
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "" | "any" | "any_media" | "anymedia" => Ok(FfiMediaUrlKind::AnyMedia),
            "stream" => Ok(FfiMediaUrlKind::Stream),
            "cover" => Ok(FfiMediaUrlKind::Cover),
            _ => Err(invalid_arg("Invalid request. Please try again.")),
        },
    }
}

pub(crate) fn parse_audio_settings_domain(args: &Map<String, Value>) -> Result<Audio, FfiCoreError> {
    let owned_map: Map<String, Value>;
    let map = match args.get("settings").or_else(|| args.get("audio")) {
        Some(Value::Object(obj)) => obj,
        Some(Value::String(raw)) => {
            owned_map = serde_json::from_str::<Map<String, Value>>(raw).map_err(|_| invalid_data())?;
            &owned_map
        }
        Some(Value::Null) | None => args,
        Some(_) => return Err(invalid_arg("Invalid request. Please try again.")),
    };

    let defaults = Audio::default();
    let bands = opt_f64_vec(map, &["bandsDb", "bands_db", "bands", "eqBands", "eq_bands"])?;
    let crossfade = opt_bool(map, &["crossfade", "crossfadeEnabled", "crossfade_enabled"])?
        .unwrap_or(defaults.crossfade);
    let crossfade_seconds = match lookup_key(map, &["crossfadeSeconds", "crossfade_seconds"]) {
        None | Some(Value::Null) => defaults.crossfade_seconds,
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                u.min(u64::from(u32::MAX)) as u32
            } else if let Some(i) = n.as_i64() {
                i.clamp(0, i64::from(u32::MAX)) as u32
            } else if let Some(f) = n.as_f64() {
                if f.is_finite() {
                    f.round().clamp(0.0, f64::from(u32::MAX)) as u32
                } else {
                    defaults.crossfade_seconds
                }
            } else {
                return Err(invalid_arg("Invalid request. Please try again."));
            }
        }
        Some(_) => return Err(invalid_arg("Invalid request. Please try again.")),
    };
    let quality = opt_str(map, &["quality"])?
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or(defaults.quality);
    let normalize = opt_bool(
        map,
        &["normalize", "loudnessNormalization", "loudness_normalization"],
    )?
    .unwrap_or(defaults.normalize);

    Ok(Audio {
        bands,
        crossfade,
        crossfade_seconds,
        quality,
        normalize,
    })
}

pub(crate) fn current_utc_hour() -> u8 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ((secs / 3600) % 24) as u8
}

pub(crate) fn parse_hour_of_day(args: &Map<String, Value>) -> Result<u8, FfiCoreError> {
    match opt_u64(args, &["hourOfDay", "hour_of_day", "localHour", "local_hour"])? {
        Some(h) => Ok((h % 24) as u8),
        None => Ok(current_utc_hour()),
    }
}

pub(crate) fn parse_json_event_list(raw_events: Vec<String>) -> Result<Value, FfiCoreError> {
    let mut out = Vec::with_capacity(raw_events.len());
    for raw in raw_events {
        let parsed: Value = serde_json::from_str(&raw).map_err(|_| invalid_data())?;
        out.push(parsed);
    }
    Ok(Value::Array(out))
}

/// Dispatches the 11 stateless pure helper operations that may be invoked with `handle == 0`.
pub(crate) fn try_dispatch_pure_helper(
    op: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, FfiCoreError>> {
    match op {
        "audio_filter_chain" => Some((|| {
            let domain = parse_audio_settings_domain(args)?;
            Ok(Value::String(domain.sanitized().filter_chain()))
        })()),
        "eq_presets" => Some(to_value(&ffi_eq_presets())),
        "eq_preset_gains" => Some((|| {
            let raw = req_str(args, &["preset", "id", "presetId", "preset_id"])?;
            let preset = parse_eq_preset_id(raw)?;
            to_value(&ffi_eq_preset_gains(preset))
        })()),
        "clamp_eq_bands" => Some((|| {
            let gains = opt_f64_vec(
                args,
                &["gainsDb", "gains_db", "bandsDb", "bands_db", "bands", "eqBands"],
            )?;
            to_value(&ffi_clamp_eq_bands(gains))
        })()),
        "sanitize_audio_settings" => Some((|| {
            let sanitized = parse_audio_settings_domain(args)?.sanitized();
            to_value(&FfiAudioSettings::from_domain(sanitized))
        })()),
        "calculate_loudness_gain" => Some((|| {
            let lufs = opt_f64(args, &["integratedLufs", "integrated_lufs"])?;
            let tp = opt_f64(args, &["truePeakDb", "true_peak_db"])?;
            let bands = opt_f64_vec(args, &["bandsDb", "bands_db", "bands", "eqBands"])?;
            let normalize = opt_bool(
                args,
                &["normalize", "loudnessNormalization", "loudness_normalization"],
            )?
            .unwrap_or(false);
            to_value(&ffi_calculate_loudness_gain(lufs, tp, bands, normalize))
        })()),
        "equal_power_crossfade_curve" => Some((|| {
            let duration = opt_u32(args, &["durationSeconds", "duration_seconds", "duration"])?
                .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
            let steps = opt_u32(args, &["steps"])?.unwrap_or(25);
            to_value(&ffi_equal_power_crossfade_curve(duration, steps))
        })()),
        "is_allowed_media_url" => Some((|| {
            let url = req_str(args, &["url"])?;
            let kind = parse_media_url_kind(args)?;
            Ok(Value::Bool(ffi_is_allowed_media_url(url.to_owned(), kind)))
        })()),
        "normalize_cover_url" => Some((|| {
            let url = req_str(args, &["url"])?;
            to_value(&ffi_normalize_cover_url(url.to_owned()))
        })()),
        "extract_connect_pair_code" => Some((|| {
            let raw = req_str(args, &["raw", "input", "code", "uri", "url"])?;
            to_value(&ffi_extract_connect_pair_code(raw.to_owned()))
        })()),
        "sanitize_device_name" => Some((|| {
            let raw = req_str(args, &["rawName", "raw_name", "name", "raw"])?;
            Ok(Value::String(ffi_connect_sanitize_device_name(
                raw.to_owned(),
            )))
        })()),
        _ => None,
    }
}
