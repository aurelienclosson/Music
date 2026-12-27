//! Pure-Rust in-process Discord Rich Presence IPC client (`discord-ipc-0..9`).
//!
//! Connects directly to `\\.\pipe\discord-ipc-0..9` on Windows or `$XDG_RUNTIME_DIR/discord-ipc-0..9`
//! on Unix using Discord's binary 8-byte `[opcode: u32 LE, len: u32 LE]` wire framing — zero C
//! library, zero external crate, and zero helper subprocess. Enforces `DiscordCardPreferences`,
//! strict `https://` artwork URL filtering, `music.youtube.com` button links, and silent
//! non-blocking degradation when Discord is closed.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Public Seaow Music Discord Application Snowflake ID (overridable via `SEAOW_DISCORD_APP_ID`).
pub const DEFAULT_DISCORD_APP_ID: &str = "1557817028159610880";
pub const MAX_IPC_FRAME_BYTES: usize = 64 * 1024;
const DISCORD_MAX_TEXT_CHARS: usize = 128;
const DISCORD_MAX_URL_BYTES: usize = 512;
const RECONNECT_COOLDOWN: Duration = Duration::from_secs(15);
const YTM_WATCH_PREFIX: &str = "https://music.youtube.com/watch?v=";

/// Discord local RPC binary framing opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum DiscordIpcOpcode {
    Handshake = 0,
    Frame = 1,
    Close = 2,
    Ping = 3,
    Pong = 4,
}

/// User-configurable Rich Presence card layout preferences (zero user API keys).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiscordCardPreferences {
    pub show_title: bool,
    pub show_artist: bool,
    pub show_album: bool,
    pub show_timestamps: bool,
    pub show_cover: bool,
    pub show_paused: bool,
    pub show_listen_button: bool,
}

impl Default for DiscordCardPreferences {
    fn default() -> Self {
        Self {
            show_title: true,
            show_artist: true,
            show_album: true,
            show_timestamps: true,
            show_cover: true,
            show_paused: false,
            show_listen_button: true,
        }
    }
}

/// Track state snapshot formatted into a Discord `SET_ACTIVITY` RPC command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordPresenceInput {
    pub track_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub position_secs: u32,
    pub duration_secs: u32,
    pub paused: bool,
    pub now_epoch_ms: i64,
}

/// Resolves a validated numeric Discord application ID without ever storing secrets in settings.
pub fn resolve_discord_app_id(env_override: Option<&str>) -> String {
    env_override
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_DISCORD_APP_ID.to_owned())
}

/// Encodes a Discord IPC frame with an 8-byte `[opcode: u32 LE, len: u32 LE]` header followed by UTF-8 JSON.
pub fn encode_ipc_frame(opcode: DiscordIpcOpcode, json_bytes: &[u8]) -> io::Result<Vec<u8>> {
    if json_bytes.len() > MAX_IPC_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Discord IPC payload exceeds 64 KiB frame ceiling",
        ));
    }
    let len = json_bytes.len() as u32;
    let mut frame = Vec::with_capacity(8 + json_bytes.len());
    frame.extend_from_slice(&(opcode as u32).to_le_bytes());
    frame.extend_from_slice(&len.to_le_bytes());
    frame.extend_from_slice(json_bytes);
    Ok(frame)
}

/// Decodes one binary 8-byte `[opcode: u32 LE, len: u32 LE]` Discord IPC frame from `reader`.
pub fn decode_ipc_frame<R: Read>(reader: &mut R) -> io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > MAX_IPC_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inbound Discord IPC frame exceeds 64 KiB limit",
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok((opcode, payload))
}

/// Truncates text to Discord's 128-character ceiling and pads 1-char strings to >= 2 chars.
pub fn sanitize_discord_text(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned();
    if cleaned.is_empty() {
        return None;
    }
    let count = cleaned.chars().count();
    let mut out: String = if count > DISCORD_MAX_TEXT_CHARS {
        cleaned
            .chars()
            .take(DISCORD_MAX_TEXT_CHARS - 1)
            .chain(std::iter::once('\u{2026}'))
            .collect()
    } else {
        cleaned
    };
    if out.chars().count() < 2 {
        out.push('\u{00a0}');
    }
    Some(out)
}

/// Strictly accepts `https://` artwork URLs (`<= 512` bytes, valid host, zero credentials/whitespace).
pub fn sanitize_https_cover_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty()
        || trimmed.len() > DISCORD_MAX_URL_BYTES
        || !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    Some(trimmed.to_owned())
}

fn sanitize_ytm_video_id(raw: Option<&str>) -> Option<&str> {
    let trimmed = raw?.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(trimmed)
}

/// Builds the Discord Handshake (`opcode = 0`) JSON payload.
pub fn build_handshake_payload(client_id: &str) -> Value {
    json!({
        "v": 1,
        "client_id": resolve_discord_app_id(Some(client_id)),
    })
}

/// Builds a sanitized `SET_ACTIVITY` JSON payload (or clear-activity when paused/stopped).
pub fn build_set_activity_payload(
    pid: u32,
    nonce: &str,
    input: Option<&DiscordPresenceInput>,
    prefs: &DiscordCardPreferences,
) -> Value {
    let Some(track) = input else {
        return build_clear_activity_payload(pid, nonce);
    };
    let Some(title) = sanitize_discord_text(&track.title) else {
        return build_clear_activity_payload(pid, nonce);
    };
    if track.paused && !prefs.show_paused {
        return build_clear_activity_payload(pid, nonce);
    }

    let mut activity = serde_json::Map::new();
    // Discord ActivityType::Listening == 2.
    activity.insert("type".into(), json!(2));

    if prefs.show_title {
        activity.insert("details".into(), json!(title));
    }
    if prefs.show_artist {
        if let Some(artist) = sanitize_discord_text(&track.artist) {
            activity.insert("state".into(), json!(artist));
        }
    }

    if prefs.show_timestamps && !track.paused {
        let clamped_pos = if track.duration_secs > 0 {
            track.position_secs.min(track.duration_secs)
        } else {
            track.position_secs
        };
        let start_ms = track.now_epoch_ms - i64::from(clamped_pos) * 1000;
        let mut ts = serde_json::Map::new();
        ts.insert("start".into(), json!(start_ms));
        if track.duration_secs > 0 {
            ts.insert(
                "end".into(),
                json!(start_ms + i64::from(track.duration_secs) * 1000),
            );
        }
        activity.insert("timestamps".into(), Value::Object(ts));
    }

    if prefs.show_cover {
        let mut assets = serde_json::Map::new();
        if let Some(https_cover) = sanitize_https_cover_url(track.cover_url.as_deref()) {
            assets.insert("large_image".into(), json!(https_cover));
        }
        if prefs.show_album {
            if let Some(album_txt) = track.album.as_deref().and_then(sanitize_discord_text) {
                assets.insert("large_text".into(), json!(album_txt));
            }
        }
        if !assets.is_empty() {
            activity.insert("assets".into(), Value::Object(assets));
        }
    }

    if prefs.show_listen_button {
        if let Some(vid) = sanitize_ytm_video_id(track.track_id.as_deref()) {
            activity.insert(
                "buttons".into(),
                json!([{
                    "label": "Listen",
                    "url": format!("{YTM_WATCH_PREFIX}{vid}")
                }]),
            );
        }
    }

    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": Value::Object(activity),
        },
        "nonce": nonce,
    })
}

/// Builds a Discord `SET_ACTIVITY` clear command (`"activity": null`).
pub fn build_clear_activity_payload(pid: u32, nonce: &str) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": Value::Null,
        },
        "nonce": nonce,
    })
}

/// Enumerates candidate OS Discord IPC socket / named-pipe endpoints (`0..=9`).
pub fn candidate_ipc_paths() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        (0..10)
            .map(|idx| PathBuf::from(format!(r"\\.\pipe\discord-ipc-{idx}")))
            .collect()
    }
    #[cfg(not(windows))]
    {
        let mut roots = Vec::new();
        for env_key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
            if let Some(val) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
                let base = PathBuf::from(val);
                roots.push(base.clone());
                roots.push(base.join("app").join("com.discordapp.Discord"));
                roots.push(base.join("snap.discord"));
            }
        }
        roots.push(PathBuf::from("/tmp"));

        let mut paths = Vec::new();
        for root in roots {
            for idx in 0..10 {
                paths.push(root.join(format!("discord-ipc-{idx}")));
            }
        }
        paths
    }
}

trait IpcTransport: Read + Write + Send {}
impl<T: Read + Write + Send> IpcTransport for T {}

/// Pure-Rust in-process Discord Rich Presence client with deduplication and silent offline fallback.
pub struct DiscordIpcClient {
    app_id: String,
    transport: Option<Box<dyn IpcTransport>>,
    last_activity_fingerprint: Option<String>,
    last_connect_attempt: Option<Instant>,
    nonce_counter: u64,
    headless_mode: bool,
}

impl DiscordIpcClient {
    pub fn new(headless_mode: bool) -> Self {
        let env_id = std::env::var("SEAOW_DISCORD_APP_ID")
            .ok()
            .or_else(|| std::env::var("SEAOW_DISCORD_CLIENT_ID").ok())
            .or_else(|| option_env!("SEAOW_DISCORD_APP_ID").map(str::to_owned));
        Self {
            app_id: resolve_discord_app_id(env_id.as_deref()),
            transport: None,
            last_activity_fingerprint: None,
            last_connect_attempt: None,
            nonce_counter: 0,
            headless_mode,
        }
    }

    /// Attaches an explicit duplex transport (used by unit tests to verify wire-level IPC frames).
    #[cfg(test)]
    pub fn with_transport<T: Read + Write + Send + 'static>(app_id: &str, transport: T) -> Self {
        Self {
            app_id: resolve_discord_app_id(Some(app_id)),
            transport: Some(Box::new(transport)),
            last_activity_fingerprint: None,
            last_connect_attempt: None,
            nonce_counter: 0,
            headless_mode: false,
        }
    }

    #[cfg(test)]
    pub fn last_activity_fingerprint(&self) -> Option<&str> {
        self.last_activity_fingerprint.as_deref()
    }

    fn next_nonce(&mut self) -> String {
        self.nonce_counter = self.nonce_counter.wrapping_add(1);
        format!("seaow-rpc-{}", self.nonce_counter)
    }

    fn try_connect_os_pipe(&mut self) -> bool {
        if self.headless_mode {
            return false;
        }
        if let Some(prev) = self.last_connect_attempt {
            if prev.elapsed() < RECONNECT_COOLDOWN {
                return false;
            }
        }
        self.last_connect_attempt = Some(Instant::now());

        #[cfg(unix)]
        {
            use std::os::unix::net::UnixStream;
            for candidate in candidate_ipc_paths() {
                if !candidate.exists() {
                    continue;
                }
                if let Ok(mut stream) = UnixStream::connect(&candidate) {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(220)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(220)));
                    if self.perform_handshake(&mut stream).is_ok() {
                        self.transport = Some(Box::new(stream));
                        return true;
                    }
                }
            }
        }

        #[cfg(windows)]
        {
            for candidate in candidate_ipc_paths() {
                if let Ok(mut pipe) = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&candidate)
                {
                    if self.perform_handshake(&mut pipe).is_ok() {
                        self.transport = Some(Box::new(pipe));
                        return true;
                    }
                }
            }
        }

        false
    }

    fn perform_handshake<T: Read + Write>(&self, stream: &mut T) -> io::Result<()> {
        let hs = build_handshake_payload(&self.app_id);
        let bytes = serde_json::to_vec(&hs)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let frame = encode_ipc_frame(DiscordIpcOpcode::Handshake, &bytes)?;
        stream.write_all(&frame)?;
        stream.flush()?;
        let (opcode, reply) = decode_ipc_frame(stream)?;
        if opcode == DiscordIpcOpcode::Ping as u32 {
            let pong = encode_ipc_frame(DiscordIpcOpcode::Pong, &reply)?;
            stream.write_all(&pong)?;
            stream.flush()?;
        }
        Ok(())
    }

    /// Synchronizes Rich Presence state, deduplicating unchanged activities and degrading silently
    /// when Discord is closed.
    pub fn sync_presence(
        &mut self,
        enabled: bool,
        track: Option<&DiscordPresenceInput>,
        prefs: &DiscordCardPreferences,
    ) {
        let effective_track = if enabled { track } else { None };
        let fingerprint = serde_json::to_string(
            &build_set_activity_payload(0, "fp", effective_track, prefs)["args"]["activity"],
        )
        .unwrap_or_default();

        if self.last_activity_fingerprint.as_deref() == Some(fingerprint.as_str()) {
            return;
        }
        self.last_activity_fingerprint = Some(fingerprint);

        if !enabled && self.transport.is_none() {
            return;
        }
        if self.transport.is_none() && !self.try_connect_os_pipe() {
            return;
        }

        let nonce = self.next_nonce();
        let payload = build_set_activity_payload(std::process::id(), &nonce, effective_track, prefs);
        let Ok(json_bytes) = serde_json::to_vec(&payload) else {
            return;
        };
        let Ok(frame) = encode_ipc_frame(DiscordIpcOpcode::Frame, &json_bytes) else {
            return;
        };

        let send_ok = if let Some(conn) = self.transport.as_mut() {
            conn.write_all(&frame).and_then(|()| conn.flush()).is_ok()
        } else {
            false
        };

        if !send_ok || !enabled {
            self.disconnect();
        }
    }

    /// Sends a graceful Close frame (if connected) and drops the pipe without panicking.
    pub fn disconnect(&mut self) {
        if let Some(mut conn) = self.transport.take() {
            if let Ok(close_frame) = encode_ipc_frame(DiscordIpcOpcode::Close, b"{}") {
                let _ = conn.write_all(&close_frame);
                let _ = conn.flush();
            }
        }
    }
}

/// Returns current Unix epoch time in milliseconds for Discord activity timestamps.
pub fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn binary_ipc_frame_encodes_little_endian_opcode_and_payload_length() {
        let payload = br#"{"v":1,"client_id":"1557817028159610880"}"#;
        let frame = encode_ipc_frame(DiscordIpcOpcode::Frame, payload).unwrap();

        assert_eq!(&frame[0..4], &1u32.to_le_bytes());
        assert_eq!(&frame[4..8], &(payload.len() as u32).to_le_bytes());
        assert_eq!(&frame[8..], payload);

        let mut cursor = Cursor::new(frame);
        let (decoded_op, decoded_body) = decode_ipc_frame(&mut cursor).unwrap();
        assert_eq!(decoded_op, 1);
        assert_eq!(decoded_body, payload);
    }

    #[test]
    fn activity_payload_sanitizes_strings_and_rejects_non_https_image_urls() {
        let prefs = DiscordCardPreferences::default();
        let bad_http_input = DiscordPresenceInput {
            track_id: Some("dQw4w9WgXcQ".into()),
            title: "x".repeat(200),
            artist: "A".into(),
            album: Some("Nocturne".into()),
            cover_url: Some("http://insecure.example/cover.png".into()),
            position_secs: 30,
            duration_secs: 180,
            paused: false,
            now_epoch_ms: 1_700_000_000_000,
        };

        let built = build_set_activity_payload(4242, "n1", Some(&bad_http_input), &prefs);
        let act = &built["args"]["activity"];
        assert_eq!(act["type"], 2);
        assert_eq!(act["details"].as_str().unwrap().chars().count(), 128);
        assert_eq!(act["state"].as_str().unwrap().chars().count(), 2);
        assert!(
            act["assets"]["large_image"].is_null(),
            "non-HTTPS cover URL must be stripped"
        );
        assert_eq!(act["assets"]["large_text"], "Nocturne");
        assert_eq!(
            act["buttons"][0]["url"],
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ"
        );

        let mut valid_https = bad_http_input.clone();
        valid_https.cover_url = Some("https://lh3.googleusercontent.com/art=w544".into());
        let built_https = build_set_activity_payload(4242, "n2", Some(&valid_https), &prefs);
        assert_eq!(
            built_https["args"]["activity"]["assets"]["large_image"],
            "https://lh3.googleusercontent.com/art=w544"
        );

        // Paused playback clears activity by default so Discord never displays a frozen/lying timer.
        let mut paused = valid_https;
        paused.paused = true;
        let cleared = build_set_activity_payload(4242, "n3", Some(&paused), &prefs);
        assert!(cleared["args"]["activity"].is_null());
    }

    #[cfg(unix)]
    #[test]
    fn client_writes_framed_set_activity_and_close_over_unix_socket_pair() {
        use std::os::unix::net::UnixStream;

        let (client_sock, mut server_sock) = UnixStream::pair().unwrap();
        let mut client = DiscordIpcClient::with_transport(DEFAULT_DISCORD_APP_ID, client_sock);

        let prefs = DiscordCardPreferences::default();
        let track = DiscordPresenceInput {
            track_id: Some("trk_01".into()),
            title: "Verre Solaire".into(),
            artist: "Nova".into(),
            album: Some("Sanctuaire".into()),
            cover_url: Some("https://i.ytimg.com/vi/trk_01/hqdefault.jpg".into()),
            position_secs: 12,
            duration_secs: 200,
            paused: false,
            now_epoch_ms: 1_700_000_000_000,
        };

        client.sync_presence(true, Some(&track), &prefs);
        let (op, payload) = decode_ipc_frame(&mut server_sock).unwrap();
        assert_eq!(op, DiscordIpcOpcode::Frame as u32);
        let parsed: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(parsed["cmd"], "SET_ACTIVITY");
        assert_eq!(parsed["args"]["activity"]["details"], "Verre Solaire");

        client.disconnect();
        let (close_op, _) = decode_ipc_frame(&mut server_sock).unwrap();
        assert_eq!(close_op, DiscordIpcOpcode::Close as u32);
    }
}
