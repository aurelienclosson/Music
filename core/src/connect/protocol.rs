//! Seaow Connect multi-device JSON wire protocol (`wss://api.seaow.com/v1/connect/ws`), device
//! hostname sanitization, and remote transport command framing.
//!
//! Matches `services/api/connectHub.mjs`, `services/api/db.mjs`, and
//! `apps/desktop/web/src/lib/shared/connectProtocol.ts`, and re-exports [`ConnectSessionState`]
//! from [`super::session`].

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use super::session::{ActiveOutputTarget, ConnectFrameOutcome, ConnectSessionState};

/// Production Seaow Connect HTTPS/WSS API origin.
pub const CONNECT_API_ORIGIN: &str = "https://api.seaow.com";
/// Production Seaow Connect WebSocket endpoint.
pub const CONNECT_WS_URL: &str = "wss://api.seaow.com/v1/connect/ws";
/// Maximum permitted Unicode scalar length for sanitized device hostnames.
pub const MAX_DEVICE_NAME_CHARS: usize = 64;
/// Maximum permitted track metadata label length on the Connect wire.
pub const MAX_TRACK_LABEL_CHARS: usize = 140;
/// Maximum synced queue items per playback snapshot (`services/api/db.mjs`).
pub const MAX_SYNC_QUEUE_ITEMS: usize = 25;
/// Unambiguous 32-character pairing code alphabet (`services/api/db.mjs`).
pub const PAIR_CODE_ALPHABET: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Errors produced when validating or applying Seaow Connect wire frames and state transitions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectProtocolError {
    #[error("invalid device or group identifier: {0}")]
    InvalidIdentifier(String),
    #[error("device hostname empty after control-character sanitization")]
    EmptyDeviceName,
    #[error("unsupported or malformed remote command '{command}': {reason}")]
    InvalidCommand { command: String, reason: String },
    #[error("unknown peer device '{0}'")]
    UnknownPeer(String),
    #[error("peer device '{0}' is currently offline")]
    PeerOffline(String),
    #[error("JSON serialization failure: {0}")]
    Json(String),
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
}

/// Strips C0/DEL/C1 Unicode control characters and directional overrides, trims whitespace,
/// and truncates the resulting device hostname to at most [`MAX_DEVICE_NAME_CHARS`] (`64`) chars.
pub fn sanitize_device_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .collect();
    let bounded: String = cleaned.trim().chars().take(MAX_DEVICE_NAME_CHARS).collect();
    bounded.trim().to_owned()
}

fn sanitize_label(raw: &str, fallback: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .collect();
    let bounded: String = cleaned.trim().chars().take(max_chars).collect();
    let trimmed = bounded.trim();
    if trimmed.is_empty() {
        fallback.chars().take(max_chars).collect()
    } else {
        trimmed.to_owned()
    }
}

/// Validates a Seaow Connect `deviceId` or `groupId` (`^[A-Za-z0-9._-]{4,80}$` per `db.mjs`).
pub fn is_valid_connect_id(id: &str) -> bool {
    (4..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

/// Extracts and validates a 6-character pairing code from raw user input or a
/// `seaow://connect/pair?code=XXXXXX` QR deep-link URI.
pub fn extract_pair_code(raw: &str) -> Option<String> {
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
    (clean.len() == 6 && clean.chars().all(|c| PAIR_CODE_ALPHABET.contains(c))).then_some(clean)
}

/// Formats a 6-character pairing code as `XXX XXX` for display.
pub fn format_pair_code(raw: &str) -> Option<String> {
    let code = extract_pair_code(raw)?;
    Some(format!("{} {}", &code[..3], &code[3..]))
}

/// Client platform classification matching `services/api/db.mjs` (`VALID_PLATFORMS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DevicePlatform {
    Android,
    Windows,
    Linux,
    Macos,
    #[default]
    Web,
}

impl DevicePlatform {
    pub const fn default_label(self) -> &'static str {
        match self {
            Self::Android => "Android",
            Self::Windows => "Windows Desktop",
            Self::Linux => "Linux Desktop",
            Self::Macos => "Mac",
            Self::Web => "Seaow Web",
        }
    }
}

/// Queue shuffle mode synchronized across paired Connect devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectShuffleMode {
    #[default]
    Off,
    Shuffle,
    Smart,
}

/// Queue repeat mode synchronized across paired Connect devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectRepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// Compact track metadata carried in [`PlaybackSnapshot`] and [`RemoteTransportCommand::TransferHere`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectTrack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default)]
    pub duration: u32,
    #[serde(default)]
    pub hue: u16,
}

impl ConnectTrack {
    pub fn sanitized(self) -> Option<Self> {
        let id = sanitize_label(&self.id, "", 64);
        if id.is_empty() {
            return None;
        }
        let title = sanitize_label(&self.title, &id, MAX_TRACK_LABEL_CHARS);
        let artist = sanitize_label(&self.artist, "", MAX_TRACK_LABEL_CHARS);
        let album = sanitize_label(&self.album, "", MAX_TRACK_LABEL_CHARS);
        let cover = self
            .cover
            .map(|c| c.trim().to_owned())
            .filter(|c| c.starts_with("https://") && c.len() <= 512 && !c.chars().any(char::is_control));
        Some(Self {
            id,
            title,
            artist,
            album,
            cover,
            duration: self.duration,
            hue: self.hue.min(360),
        })
    }
}

fn default_volume() -> u8 {
    100
}

/// Real-time device playback snapshot matching `LinkedDevicePlayback` in `connectProtocol.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlaybackSnapshot {
    pub track_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub hue: u16,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    #[serde(default = "default_volume")]
    pub volume: u8,
    pub shuffle_mode: ConnectShuffleMode,
    pub repeat: ConnectRepeatMode,
    pub output_name: String,
    pub queue: Vec<ConnectTrack>,
    pub queue_index: usize,
    pub priority_count: usize,
    pub updated_at: u64,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            track_id: None,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            cover: None,
            hue: 0,
            playing: false,
            position: 0.0,
            duration: 0.0,
            volume: 100,
            shuffle_mode: ConnectShuffleMode::Off,
            repeat: ConnectRepeatMode::Off,
            output_name: String::new(),
            queue: Vec::new(),
            queue_index: 0,
            priority_count: 0,
            updated_at: 0,
        }
    }
}

impl PlaybackSnapshot {
    pub fn sanitized(self) -> Self {
        let queue: Vec<ConnectTrack> = self
            .queue
            .into_iter()
            .filter_map(ConnectTrack::sanitized)
            .take(MAX_SYNC_QUEUE_ITEMS)
            .collect();
        let queue_index = if queue.is_empty() {
            0
        } else {
            self.queue_index.min(queue.len() - 1)
        };
        let remaining = queue.len().saturating_sub(1 + queue_index);
        let track_id = self
            .track_id
            .map(|id| sanitize_label(&id, "", 64))
            .filter(|id| !id.is_empty());
        let cover = self
            .cover
            .map(|c| c.trim().to_owned())
            .filter(|c| c.starts_with("https://") && c.len() <= 512 && !c.chars().any(char::is_control));
        Self {
            track_id,
            title: sanitize_label(&self.title, "", MAX_TRACK_LABEL_CHARS),
            artist: sanitize_label(&self.artist, "", MAX_TRACK_LABEL_CHARS),
            album: sanitize_label(&self.album, "", MAX_TRACK_LABEL_CHARS),
            cover,
            hue: self.hue.min(360),
            playing: self.playing,
            position: if self.position.is_finite() { self.position.max(0.0) } else { 0.0 },
            duration: if self.duration.is_finite() { self.duration.max(0.0) } else { 0.0 },
            volume: self.volume.min(100),
            shuffle_mode: self.shuffle_mode,
            repeat: self.repeat,
            output_name: sanitize_label(&self.output_name, "", 80),
            queue,
            queue_index,
            priority_count: self.priority_count.min(remaining),
            updated_at: self.updated_at,
        }
    }
}

/// Paired device descriptor matching `LinkedDevice` in `connectProtocol.ts` and `connectHub.mjs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDescriptor {
    pub device_id: String,
    pub device_name: String,
    #[serde(default)]
    pub platform: DevicePlatform,
    #[serde(default)]
    pub online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback: Option<PlaybackSnapshot>,
}

impl DeviceDescriptor {
    pub fn sanitized(self) -> Result<Self, ConnectProtocolError> {
        let device_id = self.device_id.trim().to_owned();
        if !is_valid_connect_id(&device_id) {
            return Err(ConnectProtocolError::InvalidIdentifier(device_id));
        }
        let mut device_name = sanitize_device_name(&self.device_name);
        if device_name.is_empty() {
            device_name = self.platform.default_label().to_owned();
        }
        Ok(Self {
            device_id,
            device_name,
            platform: self.platform,
            online: self.online,
            created_at: self.created_at,
            last_seen_at: self.last_seen_at,
            playback: self.playback.map(PlaybackSnapshot::sanitized),
        })
    }
}

/// Remote transport and queue handoff commands exchanged over `api.seaow.com` Connect.
#[derive(Debug, Clone, PartialEq)]
pub enum RemoteTransportCommand {
    Play,
    Pause { superseded: bool },
    Toggle,
    Seek { position_seconds: f64 },
    SkipNext,
    SkipPrev,
    SetVolume { volume_percent: u8 },
    TransferHere {
        tracks: Vec<ConnectTrack>,
        index: usize,
        position_seconds: f64,
        playing: bool,
        repeat: Option<ConnectRepeatMode>,
    },
    SetShuffle { mode: ConnectShuffleMode },
    SetRepeat { repeat: ConnectRepeatMode },
    QueueClear,
    Activate,
}

pub type ConnectCommand = RemoteTransportCommand;

impl RemoteTransportCommand {
    pub const fn wire_name(&self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Pause { .. } => "pause",
            Self::Toggle => "toggle",
            Self::Seek { .. } => "seek",
            Self::SkipNext => "next",
            Self::SkipPrev => "prev",
            Self::SetVolume { .. } => "volume",
            Self::TransferHere { .. } => "transfer",
            Self::SetShuffle { .. } => "shuffle",
            Self::SetRepeat { .. } => "repeat",
            Self::QueueClear => "queue_clear",
            Self::Activate => "activate",
        }
    }

    pub fn to_wire_parts(&self) -> (&'static str, Value) {
        match self {
            Self::Play | Self::Toggle | Self::SkipNext | Self::SkipPrev | Self::QueueClear | Self::Activate => {
                (self.wire_name(), json!({}))
            }
            Self::Pause { superseded: true } => ("pause", json!({ "reason": "superseded" })),
            Self::Pause { superseded: false } => ("pause", json!({})),
            Self::Seek { position_seconds } => {
                let sec = if position_seconds.is_finite() { position_seconds.max(0.0) } else { 0.0 };
                ("seek", json!({ "seconds": sec }))
            }
            Self::SetVolume { volume_percent } => ("volume", json!({ "volume": (*volume_percent).min(100) })),
            Self::TransferHere { tracks, index, position_seconds, playing, repeat } => {
                let clean: Vec<ConnectTrack> = tracks
                    .iter()
                    .cloned()
                    .filter_map(ConnectTrack::sanitized)
                    .take(MAX_SYNC_QUEUE_ITEMS)
                    .collect();
                let idx = if clean.is_empty() { 0 } else { (*index).min(clean.len() - 1) };
                let pos = if position_seconds.is_finite() { position_seconds.max(0.0) } else { 0.0 };
                let mut map = serde_json::Map::new();
                map.insert("tracks".into(), serde_json::to_value(clean).unwrap_or_else(|_| json!([])));
                map.insert("index".into(), json!(idx));
                map.insert("position".into(), json!(pos));
                map.insert("playing".into(), json!(*playing));
                if let Some(rep) = repeat {
                    map.insert("repeat".into(), serde_json::to_value(rep).unwrap_or_else(|_| json!("off")));
                }
                ("transfer", Value::Object(map))
            }
            Self::SetShuffle { mode } => ("shuffle", json!({ "mode": mode })),
            Self::SetRepeat { repeat } => ("repeat", json!({ "repeat": repeat })),
        }
    }

    pub fn from_wire_parts(command: &str, payload: &Value) -> Result<Self, ConnectProtocolError> {
        let bad = |cmd: &str, msg: &str| ConnectProtocolError::InvalidCommand {
            command: cmd.to_owned(),
            reason: msg.to_owned(),
        };
        match command {
            "play" => Ok(Self::Play),
            "pause" => Ok(Self::Pause {
                superseded: payload.get("reason").and_then(Value::as_str) == Some("superseded"),
            }),
            "toggle" => Ok(Self::Toggle),
            "next" => Ok(Self::SkipNext),
            "prev" => Ok(Self::SkipPrev),
            "queue_clear" => Ok(Self::QueueClear),
            "activate" => Ok(Self::Activate),
            "seek" => {
                let sec = payload.get("seconds").and_then(Value::as_f64).ok_or_else(|| bad("seek", "missing 'seconds'"))?;
                if !sec.is_finite() || sec < 0.0 {
                    return Err(bad("seek", "'seconds' must be finite and >= 0"));
                }
                Ok(Self::Seek { position_seconds: sec })
            }
            "volume" => {
                let vol = payload.get("volume").and_then(Value::as_u64).ok_or_else(|| bad("volume", "missing 'volume'"))?;
                Ok(Self::SetVolume { volume_percent: u8::try_from(vol.min(100)).unwrap_or(100) })
            }
            "transfer" => {
                let mut tracks: Vec<ConnectTrack> = payload
                    .get("tracks")
                    .and_then(|v| serde_json::from_value::<Vec<ConnectTrack>>(v.clone()).ok())
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(ConnectTrack::sanitized)
                    .take(MAX_SYNC_QUEUE_ITEMS)
                    .collect();
                if tracks.is_empty() {
                    if let Some(single) = payload
                        .get("track")
                        .and_then(|v| serde_json::from_value::<ConnectTrack>(v.clone()).ok())
                        .and_then(ConnectTrack::sanitized)
                    {
                        tracks.push(single);
                    }
                }
                if tracks.is_empty() {
                    return Err(bad("transfer", "requires at least one valid track"));
                }
                let raw_idx = payload.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let position_seconds = payload
                    .get("position")
                    .and_then(Value::as_f64)
                    .filter(|p| p.is_finite() && *p >= 0.0)
                    .unwrap_or(0.0);
                let playing = payload.get("playing").and_then(Value::as_bool).unwrap_or(true);
                let repeat = payload
                    .get("repeat")
                    .and_then(|v| serde_json::from_value::<ConnectRepeatMode>(v.clone()).ok());
                Ok(Self::TransferHere {
                    index: raw_idx.min(tracks.len() - 1),
                    tracks,
                    position_seconds,
                    playing,
                    repeat,
                })
            }
            "shuffle" => Ok(Self::SetShuffle {
                mode: payload
                    .get("mode")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .ok_or_else(|| bad("shuffle", "invalid 'mode'"))?,
            }),
            "repeat" => Ok(Self::SetRepeat {
                repeat: payload
                    .get("repeat")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .ok_or_else(|| bad("repeat", "invalid 'repeat'"))?,
            }),
            other => Err(bad(other, "unsupported command verb")),
        }
    }
}

fn empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn clean_opt_name(name: Option<String>) -> Option<String> {
    name.map(|n| sanitize_device_name(&n)).filter(|n| !n.is_empty())
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WireClientFrame {
    #[serde(rename_all = "camelCase")]
    Auth { token: String, #[serde(default, skip_serializing_if = "Option::is_none")] device_name: Option<String> },
    Ping,
    #[serde(rename_all = "camelCase")]
    State {
        #[serde(default, skip_serializing_if = "Option::is_none")] playback: Option<PlaybackSnapshot>,
        #[serde(default, skip_serializing_if = "Option::is_none")] device_name: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")] claim_active: bool,
    },
    #[serde(rename_all = "camelCase")]
    Command { target_device_id: String, command: String, #[serde(default = "empty_object")] payload: Value },
}

/// Outbound client-to-server WebSocket JSON frame for `wss://api.seaow.com/v1/connect/ws`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "WireClientFrame", into = "WireClientFrame")]
pub enum ConnectClientFrame {
    Auth { token: String, device_name: Option<String> },
    Ping,
    State { playback: Option<PlaybackSnapshot>, device_name: Option<String>, claim_active: bool },
    Command { target_device_id: String, command: RemoteTransportCommand },
}

impl From<ConnectClientFrame> for WireClientFrame {
    fn from(frame: ConnectClientFrame) -> Self {
        match frame {
            ConnectClientFrame::Auth { token, device_name } => Self::Auth { token, device_name: clean_opt_name(device_name) },
            ConnectClientFrame::Ping => Self::Ping,
            ConnectClientFrame::State { playback, device_name, claim_active } => Self::State {
                playback: playback.map(PlaybackSnapshot::sanitized),
                device_name: clean_opt_name(device_name),
                claim_active,
            },
            ConnectClientFrame::Command { target_device_id, command } => {
                let (name, payload) = command.to_wire_parts();
                Self::Command { target_device_id, command: name.to_owned(), payload }
            }
        }
    }
}

impl TryFrom<WireClientFrame> for ConnectClientFrame {
    type Error = ConnectProtocolError;
    fn try_from(wire: WireClientFrame) -> Result<Self, Self::Error> {
        match wire {
            WireClientFrame::Auth { token, device_name } => Ok(Self::Auth { token, device_name: clean_opt_name(device_name) }),
            WireClientFrame::Ping => Ok(Self::Ping),
            WireClientFrame::State { playback, device_name, claim_active } => Ok(Self::State {
                playback: playback.map(PlaybackSnapshot::sanitized),
                device_name: clean_opt_name(device_name),
                claim_active,
            }),
            WireClientFrame::Command { target_device_id, command, payload } => {
                if !is_valid_connect_id(&target_device_id) {
                    return Err(ConnectProtocolError::InvalidIdentifier(target_device_id));
                }
                Ok(Self::Command { target_device_id, command: RemoteTransportCommand::from_wire_parts(&command, &payload)? })
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WireServerFrame {
    #[serde(rename_all = "camelCase")]
    Welcome {
        device_id: String,
        #[serde(default)] active_device_id: Option<String>,
        #[serde(default)] devices: Vec<DeviceDescriptor>,
        server_time: u64,
    },
    #[serde(rename_all = "camelCase")]
    DevicesUpdated {
        #[serde(default)] active_device_id: Option<String>,
        #[serde(default)] devices: Vec<DeviceDescriptor>,
        server_time: u64,
    },
    #[serde(rename_all = "camelCase")]
    Command { from_device_id: String, command: String, #[serde(default = "empty_object")] payload: Value, ts: u64 },
    #[serde(rename_all = "camelCase")]
    CommandAck { command: String, target_device_id: String, delivered: u32 },
    Pong { ts: u64 },
    Error { error: String },
}

/// Inbound server-to-client WebSocket JSON frame from `wss://api.seaow.com/v1/connect/ws`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "WireServerFrame", into = "WireServerFrame")]
pub enum ConnectServerFrame {
    Welcome { device_id: String, active_device_id: Option<String>, devices: Vec<DeviceDescriptor>, server_time: u64 },
    DevicesUpdated { active_device_id: Option<String>, devices: Vec<DeviceDescriptor>, server_time: u64 },
    Command { from_device_id: String, command: RemoteTransportCommand, ts: u64 },
    CommandAck { command: String, target_device_id: String, delivered: u32 },
    Pong { ts: u64 },
    Error { error: String },
}

impl From<ConnectServerFrame> for WireServerFrame {
    fn from(frame: ConnectServerFrame) -> Self {
        match frame {
            ConnectServerFrame::Welcome { device_id, active_device_id, devices, server_time } => {
                Self::Welcome { device_id, active_device_id, devices, server_time }
            }
            ConnectServerFrame::DevicesUpdated { active_device_id, devices, server_time } => {
                Self::DevicesUpdated { active_device_id, devices, server_time }
            }
            ConnectServerFrame::Command { from_device_id, command, ts } => {
                let (name, payload) = command.to_wire_parts();
                Self::Command { from_device_id, command: name.to_owned(), payload, ts }
            }
            ConnectServerFrame::CommandAck { command, target_device_id, delivered } => {
                Self::CommandAck { command, target_device_id, delivered }
            }
            ConnectServerFrame::Pong { ts } => Self::Pong { ts },
            ConnectServerFrame::Error { error } => Self::Error { error },
        }
    }
}

impl TryFrom<WireServerFrame> for ConnectServerFrame {
    type Error = ConnectProtocolError;
    fn try_from(wire: WireServerFrame) -> Result<Self, ConnectProtocolError> {
        let clean_devs = |devs: Vec<DeviceDescriptor>| devs.into_iter().filter_map(|d| d.sanitized().ok()).collect();
        match wire {
            WireServerFrame::Welcome { device_id, active_device_id, devices, server_time } => Ok(Self::Welcome {
                device_id,
                active_device_id: active_device_id.filter(|id| is_valid_connect_id(id)),
                devices: clean_devs(devices),
                server_time,
            }),
            WireServerFrame::DevicesUpdated { active_device_id, devices, server_time } => Ok(Self::DevicesUpdated {
                active_device_id: active_device_id.filter(|id| is_valid_connect_id(id)),
                devices: clean_devs(devices),
                server_time,
            }),
            WireServerFrame::Command { from_device_id, command, payload, ts } => {
                if !is_valid_connect_id(&from_device_id) {
                    return Err(ConnectProtocolError::InvalidIdentifier(from_device_id));
                }
                Ok(Self::Command { from_device_id, command: RemoteTransportCommand::from_wire_parts(&command, &payload)?, ts })
            }
            WireServerFrame::CommandAck { command, target_device_id, delivered } => {
                Ok(Self::CommandAck { command, target_device_id, delivered })
            }
            WireServerFrame::Pong { ts } => Ok(Self::Pong { ts }),
            WireServerFrame::Error { error } => Ok(Self::Error { error }),
        }
    }
}
