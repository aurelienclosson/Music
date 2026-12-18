//! UniFFI platform helpers for `Seaow/Music` storage path resolution, Seaow Connect playback
//! snapshot & command JSON serialization, and Last.fm parameter allowlist & RFC 1321 signing.
//!
//! Delegates directory resolution to [`crate::library::paths`] and Last.fm method/parameter checks
//! to [`crate::sync::lastfm::validate_params`].

use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{library::paths, sync::lastfm};

use super::FfiError;

const ALLOWED_CONNECT_COMMANDS: [&str; 17] = [
    "play",
    "pause",
    "toggle",
    "next",
    "prev",
    "seek",
    "volume",
    "transfer",
    "play_tracks",
    "play_next",
    "enqueue",
    "queue_jump",
    "queue_remove",
    "queue_clear",
    "shuffle",
    "repeat",
    "activate",
];

/// Canonical `Seaow/Music` Scoped Storage layout on Android matching `AndroidStoragePaths.kt`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAndroidStorageLayout {
    pub app_root: String,
    pub offline_dir: String,
    pub logs_dir: String,
    pub ui_bundles_dir: String,
    pub updates_cache_dir: String,
    pub pictures_dir: Option<String>,
}

/// Track item carried inside Seaow Connect playback snapshots and remote queue commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiConnectTrack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(rename = "duration", default)]
    pub duration_seconds: u32,
    #[serde(default)]
    pub hue: u32,
}

/// Seaow Connect device playback snapshot matching `LinkedDevicePlayback` wire JSON.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiConnectPlaybackSnapshot {
    pub track_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<String>,
    pub playing: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub volume_percent: u32,
    pub shuffle_mode: String,
    pub repeat_mode: String,
    pub output_name: String,
    pub queue: Vec<FfiConnectTrack>,
    pub queue_index: u32,
    pub priority_count: u32,
    pub updated_at_ms: u64,
}

/// Seaow Connect remote command envelope serialized across `api.seaow.com` WebSocket/REST frames.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiConnectCommandEnvelope {
    pub target_device_id: String,
    pub command: String,
    pub seek_seconds: Option<f64>,
    pub volume_percent: Option<u32>,
    pub shuffle_mode: Option<String>,
    pub repeat_mode: Option<String>,
    pub tracks: Vec<FfiConnectTrack>,
    pub queue_index: Option<u32>,
    pub track_id: Option<String>,
    pub playing: Option<bool>,
    pub position_seconds: Option<f64>,
}

fn path_to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

fn validate_safe_relative_subpath(subpath: &str) -> Result<PathBuf, FfiError> {
    let p = Path::new(subpath);
    if p.is_absolute() {
        return Err(FfiError::InvalidArgument {
            reason: "subpath must be relative".into(),
        });
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(FfiError::InvalidArgument {
                    reason: "subpath must not contain parent traversal or root prefixes".into(),
                });
            }
        }
    }
    Ok(clean)
}

/// Resolves the canonical `Seaow/Music` Android Scoped Storage directory layout.
#[uniffi::export]
pub fn ffi_resolve_android_storage_paths(
    files_dir: String,
    cache_dir: String,
    external_files_dir: Option<String>,
) -> Result<FfiAndroidStorageLayout, FfiError> {
    let files_trimmed = files_dir.trim();
    let cache_trimmed = cache_dir.trim();
    if files_trimmed.is_empty() || cache_trimmed.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "files_dir and cache_dir must not be empty".into(),
        });
    }
    let files_path = Path::new(files_trimmed);
    let cache_path = Path::new(cache_trimmed);
    let app_root = paths::resolve_android_scoped_dir(files_path);
    let cache_root = paths::resolve_android_scoped_dir(cache_path);
    let pictures_dir = external_files_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|ext| path_to_string(paths::resolve_android_scoped_dir(Path::new(ext)).join("Pictures")));

    Ok(FfiAndroidStorageLayout {
        offline_dir: path_to_string(app_root.join("offline")),
        logs_dir: path_to_string(app_root.join("logs")),
        ui_bundles_dir: path_to_string(paths::android_ui_bundles_dir(files_path)),
        updates_cache_dir: path_to_string(cache_root.join("updates")),
        app_root: path_to_string(app_root),
        pictures_dir,
    })
}

/// Resolves the channel-isolated folder name (`"Music"`, `"Music PTB"`, or `"Music Canary"`).
#[uniffi::export]
pub fn ffi_resolve_channel_folder(product_or_identifier: String) -> String {
    paths::channel_folder_name(&product_or_identifier).to_owned()
}

/// Resolves `<base_dir>/Seaow/<channel>[/<subpath>]` while rejecting path traversal (`..`).
#[uniffi::export]
pub fn ffi_resolve_seaow_subpath(
    base_dir: String,
    channel_or_identifier: String,
    subpath: Option<String>,
) -> Result<String, FfiError> {
    let base_trimmed = base_dir.trim();
    if base_trimmed.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "base_dir must not be empty".into(),
        });
    }
    let channel = paths::channel_folder_name(&channel_or_identifier);
    let mut resolved = paths::seaow_app_path(Path::new(base_trimmed), channel);
    if let Some(sub) = subpath.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let rel = validate_safe_relative_subpath(sub)?;
        resolved.push(rel);
    }
    Ok(path_to_string(resolved))
}

fn connect_hash_hue(seed: &str) -> u32 {
    let mut h: u32 = 0;
    for ch in seed.encode_utf16() {
        h = (h.wrapping_mul(31).wrapping_add(u32::from(ch))) % 360;
    }
    h
}

fn normalize_shuffle_mode(mode: &str) -> &'static str {
    match mode {
        "shuffle" => "shuffle",
        "smart" => "smart",
        _ => "off",
    }
}

fn normalize_repeat_mode(mode: &str) -> &'static str {
    match mode {
        "all" => "all",
        "one" => "one",
        _ => "off",
    }
}

fn sanitize_connect_track(mut track: FfiConnectTrack) -> Option<FfiConnectTrack> {
    let id: String = track.id.trim().chars().take(64).collect();
    if id.is_empty() {
        return None;
    }
    let title_trimmed = track.title.trim();
    track.title = if title_trimmed.is_empty() {
        id.clone()
    } else {
        title_trimmed.chars().take(140).collect()
    };
    track.id = id;
    track.artist = track.artist.trim().chars().take(140).collect();
    track.album = track.album.trim().chars().take(140).collect();
    track.cover = track
        .cover
        .map(|c| c.trim().to_owned())
        .filter(|c| c.starts_with("https://"));
    if track.hue >= 360 {
        track.hue = connect_hash_hue(&track.id);
    }
    Some(track)
}

/// Extracts a normalized 6-character alphanumeric Seaow Connect pairing code from raw text or a
/// `seaow://connect/pair?code=XXXXXX` QR deep-link URI.
#[uniffi::export]
pub fn ffi_extract_connect_pair_code(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = trimmed
        .find("?code=")
        .or_else(|| trimmed.find("&code="))
        .map(|idx| {
            let after = &trimmed[idx + 6..];
            after.split(['&', '#']).next().unwrap_or(after)
        })
        .unwrap_or(trimmed);
    let clean: String = candidate
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (clean.len() == 6).then_some(clean)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireConnectSnapshot {
    track_id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default)]
    playing: bool,
    #[serde(default)]
    position: f64,
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    volume: u32,
    #[serde(default)]
    shuffle_mode: String,
    #[serde(default)]
    repeat: String,
    #[serde(default)]
    output_name: String,
    #[serde(default)]
    queue: Vec<FfiConnectTrack>,
    #[serde(default)]
    queue_index: u32,
    #[serde(default)]
    priority_count: u32,
    #[serde(default)]
    updated_at: u64,
}

/// Serializes a [`FfiConnectPlaybackSnapshot`] into the Seaow Connect `LinkedDevicePlayback` JSON wire format.
#[uniffi::export]
pub fn ffi_serialize_connect_snapshot_json(
    snapshot: FfiConnectPlaybackSnapshot,
) -> Result<String, FfiError> {
    let queue: Vec<FfiConnectTrack> = snapshot
        .queue
        .into_iter()
        .filter_map(sanitize_connect_track)
        .collect();
    let max_idx = queue.len().saturating_sub(1) as u32;
    let queue_index = if queue.is_empty() {
        0
    } else {
        snapshot.queue_index.min(max_idx)
    };
    let wire = WireConnectSnapshot {
        track_id: snapshot.track_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        title: snapshot.title.trim().to_owned(),
        artist: snapshot.artist.trim().to_owned(),
        album: snapshot.album.trim().to_owned(),
        cover: snapshot
            .cover
            .map(|c| c.trim().to_owned())
            .filter(|c| c.starts_with("https://")),
        playing: snapshot.playing,
        position: if snapshot.position_seconds.is_finite() {
            snapshot.position_seconds.max(0.0)
        } else {
            0.0
        },
        duration: if snapshot.duration_seconds.is_finite() {
            snapshot.duration_seconds.max(0.0)
        } else {
            0.0
        },
        volume: snapshot.volume_percent.min(100),
        shuffle_mode: normalize_shuffle_mode(&snapshot.shuffle_mode).to_owned(),
        repeat: normalize_repeat_mode(&snapshot.repeat_mode).to_owned(),
        output_name: snapshot.output_name.trim().to_owned(),
        queue,
        queue_index,
        priority_count: snapshot.priority_count,
        updated_at: snapshot.updated_at_ms,
    };
    serde_json::to_string(&wire).map_err(|e| FfiError::InvalidJson {
        reason: e.to_string(),
    })
}

/// Parses and normalizes a Seaow Connect `LinkedDevicePlayback` JSON payload.
#[uniffi::export]
pub fn ffi_parse_connect_snapshot_json(
    raw_json: String,
) -> Result<FfiConnectPlaybackSnapshot, FfiError> {
    let wire: WireConnectSnapshot =
        serde_json::from_str(&raw_json).map_err(|e| FfiError::InvalidJson {
            reason: e.to_string(),
        })?;
    let queue: Vec<FfiConnectTrack> = wire
        .queue
        .into_iter()
        .filter_map(sanitize_connect_track)
        .collect();
    let max_idx = queue.len().saturating_sub(1) as u32;
    let queue_index = if queue.is_empty() {
        0
    } else {
        wire.queue_index.min(max_idx)
    };
    Ok(FfiConnectPlaybackSnapshot {
        track_id: wire.track_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        title: wire.title.trim().to_owned(),
        artist: wire.artist.trim().to_owned(),
        album: wire.album.trim().to_owned(),
        cover: wire.cover.filter(|c| c.starts_with("https://")),
        playing: wire.playing,
        position_seconds: if wire.position.is_finite() {
            wire.position.max(0.0)
        } else {
            0.0
        },
        duration_seconds: if wire.duration.is_finite() {
            wire.duration.max(0.0)
        } else {
            0.0
        },
        volume_percent: wire.volume.min(100),
        shuffle_mode: normalize_shuffle_mode(&wire.shuffle_mode).to_owned(),
        repeat_mode: normalize_repeat_mode(&wire.repeat).to_owned(),
        output_name: wire.output_name.trim().to_owned(),
        queue,
        queue_index,
        priority_count: wire.priority_count,
        updated_at_ms: wire.updated_at,
    })
}

/// Validates and serializes a [`FfiConnectCommandEnvelope`] into a Seaow Connect wire JSON command frame.
#[uniffi::export]
pub fn ffi_serialize_connect_command_json(
    envelope: FfiConnectCommandEnvelope,
) -> Result<String, FfiError> {
    let target = envelope.target_device_id.trim();
    if target.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "target_device_id must not be empty".into(),
        });
    }
    let cmd = envelope.command.trim();
    if !ALLOWED_CONNECT_COMMANDS.contains(&cmd) {
        return Err(FfiError::InvalidArgument {
            reason: format!("unsupported_connect_command: {cmd}"),
        });
    }
    let mut payload = serde_json::Map::new();
    if let Some(sec) = envelope.seek_seconds.filter(|v| v.is_finite()) {
        payload.insert("seconds".into(), json!(sec.max(0.0)));
    }
    if let Some(vol) = envelope.volume_percent {
        payload.insert("volume".into(), json!(vol.min(100)));
    }
    if let Some(mode) = envelope.shuffle_mode.as_deref() {
        payload.insert("mode".into(), json!(normalize_shuffle_mode(mode)));
    }
    if let Some(rep) = envelope.repeat_mode.as_deref() {
        payload.insert("repeat".into(), json!(normalize_repeat_mode(rep)));
    }
    let tracks: Vec<FfiConnectTrack> = envelope
        .tracks
        .into_iter()
        .filter_map(sanitize_connect_track)
        .collect();
    if !tracks.is_empty() {
        payload.insert("tracks".into(), serde_json::to_value(&tracks).unwrap_or(Value::Null));
    }
    if let Some(idx) = envelope.queue_index {
        payload.insert("index".into(), json!(idx));
    }
    if let Some(tid) = envelope.track_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        payload.insert("trackId".into(), json!(tid));
    }
    if let Some(playing) = envelope.playing {
        payload.insert("playing".into(), json!(playing));
    }
    if let Some(pos) = envelope.position_seconds.filter(|v| v.is_finite()) {
        payload.insert("position".into(), json!(pos.max(0.0)));
    }

    let frame = json!({
        "targetDeviceId": target,
        "command": cmd,
        "payload": Value::Object(payload),
    });
    serde_json::to_string(&frame).map_err(|e| FfiError::InvalidJson {
        reason: e.to_string(),
    })
}

/// Parses and validates an incoming Seaow Connect command JSON frame.
#[uniffi::export]
pub fn ffi_parse_connect_command_json(
    raw_json: String,
) -> Result<FfiConnectCommandEnvelope, FfiError> {
    let val: Value = serde_json::from_str(&raw_json).map_err(|e| FfiError::InvalidJson {
        reason: e.to_string(),
    })?;
    let target_device_id = val
        .get("targetDeviceId")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let command = val
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    if !ALLOWED_CONNECT_COMMANDS.contains(&command.as_str()) {
        return Err(FfiError::InvalidArgument {
            reason: format!("unsupported_connect_command: {command}"),
        });
    }
    let payload = val.get("payload");
    let tracks: Vec<FfiConnectTrack> = payload
        .and_then(|p| p.get("tracks"))
        .and_then(|t| serde_json::from_value::<Vec<FfiConnectTrack>>(t.clone()).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(sanitize_connect_track)
        .collect();

    Ok(FfiConnectCommandEnvelope {
        target_device_id,
        command,
        seek_seconds: payload.and_then(|p| p.get("seconds")).and_then(Value::as_f64),
        volume_percent: payload
            .and_then(|p| p.get("volume"))
            .and_then(Value::as_u64)
            .map(|v| (v.min(100)) as u32),
        shuffle_mode: payload
            .and_then(|p| p.get("mode"))
            .and_then(Value::as_str)
            .map(|m| normalize_shuffle_mode(m).to_owned()),
        repeat_mode: payload
            .and_then(|p| p.get("repeat"))
            .and_then(Value::as_str)
            .map(|r| normalize_repeat_mode(r).to_owned()),
        tracks,
        queue_index: payload
            .and_then(|p| p.get("index"))
            .and_then(Value::as_u64)
            .and_then(|i| u32::try_from(i).ok()),
        track_id: payload
            .and_then(|p| p.get("trackId"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        playing: payload.and_then(|p| p.get("playing")).and_then(Value::as_bool),
        position_seconds: payload.and_then(|p| p.get("position")).and_then(Value::as_f64),
    })
}

/// RFC 1321 MD5 digest used strictly for Last.fm's protocol-mandated `api_sig` calculation.
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity((input.len() + 72) & !63);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (word, bytes) in m.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Validates Last.fm API parameters and method allowlist via [`crate::sync::lastfm::validate_params`].
#[uniffi::export]
pub fn ffi_lastfm_validate_params(params: HashMap<String, String>) -> Result<(), FfiError> {
    lastfm::validate_params(&params).map_err(|reason| FfiError::InvalidArgument { reason })
}

/// Computes Last.fm's `api_sig` MD5 hex signature (`sorted(k + v)` excluding `format`, `callback`,
/// `api_sig`, suffixed with `api_secret`) after enforcing [`crate::sync::lastfm::validate_params`].
#[uniffi::export]
pub fn ffi_lastfm_sign_params(
    params: HashMap<String, String>,
    api_secret: String,
) -> Result<String, FfiError> {
    let secret = api_secret.trim();
    if secret.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "api_secret must not be empty".into(),
        });
    }
    lastfm::validate_params(&params).map_err(|reason| FfiError::InvalidArgument { reason })?;

    let mut keys: Vec<&str> = params
        .keys()
        .map(String::as_str)
        .filter(|&k| k != "format" && k != "callback" && k != "api_sig")
        .collect();
    keys.sort_unstable();

    let mut payload = String::new();
    for k in keys {
        payload.push_str(k);
        if let Some(v) = params.get(k) {
            payload.push_str(v);
        }
    }
    payload.push_str(secret);
    Ok(md5_hex(payload.as_bytes()))
}

/// Validates Last.fm parameters, attaches `api_sig` and `format = "json"`, and re-validates the
/// final form payload against [`crate::sync::lastfm::validate_params`].
#[uniffi::export]
pub fn ffi_lastfm_build_signed_form(
    mut params: HashMap<String, String>,
    api_secret: String,
) -> Result<HashMap<String, String>, FfiError> {
    let sig = ffi_lastfm_sign_params(params.clone(), api_secret)?;
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());
    lastfm::validate_params(&params).map_err(|reason| FfiError::InvalidArgument { reason })?;
    Ok(params)
}
