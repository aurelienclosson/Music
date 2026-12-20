//! Pure-Rust InnerTube client failover policy, HTML/iframe configuration extraction, playability
//! classification, SSRF-safe playback tracking validation, and audio/video stream format selection.
//!
//! Owns the platform-agnostic stream metadata helpers shared across single-process Desktop
//! (`apps/desktop/native`), transitional Desktop shell (`apps/desktop/shell`), and Android
//! (`apps/android`). Enforces these invariants:
//! - Stream and playback-tracking URLs must use `https://` (`playback_ping_url` restricts
//!   credentialed tracking requests strictly to port `443` of `youtube.com` / `*.youtube.com`
//!   with zero userinfo or control bytes).
//! - `ANDROID_VR` mobile player requests omit browser cookies and `SAPISIDHASH` headers.
//! - Audio selection excludes DRM-encumbered formats and unsupported multichannel surround codecs
//!   while honoring [`Quality`] bitrate ceilings.
//! - Nothing in this module logs track IDs or signed media URLs.

use std::time::{Duration, Instant};

use reqwest::{header, Client};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audio::Quality;

/// InnerTube `player` endpoint used for direct un-ciphered `ANDROID_VR` lookups.
pub const MOBILE_PLAYER_API: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";

/// `ANDROID_VR` User-Agent header and client context string.
pub const MOBILE_USER_AGENT: &str = "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/132.0.6808.3)";

/// `ANDROID_VR` client version paired with [`MOBILE_USER_AGENT`].
pub const MOBILE_CLIENT_VERSION: &str = "1.60.19";

/// Maximum per-track client preference entries retained before LRU pruning.
pub const CLIENT_PREFS_MAX: usize = 128;

/// Time-to-live for per-track client failover overrides (`WEB_REMIX` <-> `ANDROID_VR`).
pub const CLIENT_PREFS_TTL: Duration = Duration::from_secs(10 * 60);

/// Default maximum picture height selected for video clips unless a lower ceiling is requested.
pub const VIDEO_MAX_HEIGHT: u64 = 1080;

const PLAYABILITY_REASON_MAX: usize = 120;

/// InnerTube player client profile used to resolve stream formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamClient {
    /// Authenticated YouTube Music web client (supports 256 kbps Premium & private uploads;
    /// requires solving JS `sig` / `n` challenges).
    WebRemix,
    /// Direct mobile VR client returning un-ciphered `https://` format URLs without cookies.
    AndroidVr,
}

impl StreamClient {
    /// Stable diagnostic identifier (`"WEB_REMIX"` or `"ANDROID_VR"`).
    pub const fn log_name(self) -> &'static str {
        match self {
            Self::WebRemix => "WEB_REMIX",
            Self::AndroidVr => "ANDROID_VR",
        }
    }

    /// Returns the opposite InnerTube client used during playback failover.
    pub const fn alternate(self) -> Self {
        match self {
            Self::WebRemix => Self::AndroidVr,
            Self::AndroidVr => Self::WebRemix,
        }
    }
}

/// Per-track client failover memory recording which InnerTube profile last succeeded or stalled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientTrackState {
    pub last_used: StreamClient,
    pub prefer_alternate: bool,
    pub updated_at: Instant,
}

impl ClientTrackState {
    /// Creates a new state snapshot stamped with `Instant::now()`.
    pub fn new(last_used: StreamClient, prefer_alternate: bool) -> Self {
        Self {
            last_used,
            prefer_alternate,
            updated_at: Instant::now(),
        }
    }
}

/// Chooses the ordered pair of InnerTube clients to try for a track lookup.
///
/// Prioritizes `WEB_REMIX` whenever a JS challenge solver is available (preserving Premium
/// 256 kbps streams and private/age-gated tracks), flipping to the alternate client for
/// [`CLIENT_PREFS_TTL`] after a mid-stream failure.
pub fn choose_client_order(
    has_js_runtime: bool,
    state: Option<ClientTrackState>,
) -> [StreamClient; 2] {
    if let Some(s) =
        state.filter(|s| s.updated_at.elapsed() < CLIENT_PREFS_TTL && s.prefer_alternate)
    {
        return [s.last_used.alternate(), s.last_used];
    }
    if has_js_runtime {
        [StreamClient::WebRemix, StreamClient::AndroidVr]
    } else {
        [StreamClient::AndroidVr, StreamClient::WebRemix]
    }
}

fn sanitize_playability_reason(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut prev_space = true;
    for ch in raw.chars() {
        let normalized = if ch.is_control() || ch.is_whitespace() { ' ' } else { ch };
        if normalized == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(normalized);
            prev_space = false;
        }
        if out.chars().count() >= PLAYABILITY_REASON_MAX {
            break;
        }
    }
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Inspects an InnerTube `player` response and returns `(status, sanitized_reason)` whenever
/// `playabilityStatus.status` is anything other than `"OK"`.
pub fn playability_issue(response: &Value) -> Option<(&str, Option<String>)> {
    let status = response
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("?");
    if status == "OK" {
        return None;
    }
    let raw_reason = response
        .pointer("/playabilityStatus/reason")
        .and_then(Value::as_str)
        .or_else(|| {
            response
                .pointer(
                    "/playabilityStatus/errorScreen/playerErrorMessageRenderer/reason/simpleText",
                )
                .and_then(Value::as_str)
        });
    Some((status, raw_reason.and_then(sanitize_playability_reason)))
}

/// Formats a human-readable, track-ID-free playability error string.
pub fn format_playability_error(subject: &str, status: &str, reason: Option<&str>) -> String {
    match reason {
        Some(r) => format!("{subject} not playable ({status}: {r})"),
        None => format!("{subject} not playable ({status})"),
    }
}

/// Returns `true` when YouTube signals a stale player session (`UNPLAYABLE` + `"reload"`).
pub fn needs_session_reload(status: &str, reason: Option<&str>) -> bool {
    status == "UNPLAYABLE" && reason.is_some_and(|r| r.to_ascii_lowercase().contains("reload"))
}

/// Builds an unauthenticated `ANDROID_VR` InnerTube `player` request (`www.youtube.com`).
///
/// Browser cookies and `Authorization` headers are intentionally omitted because `ANDROID_VR`
/// rejects web session credentials with `HTTP 400`.
pub fn build_mobile_player_request(http: &Client, id: &str) -> reqwest::RequestBuilder {
    let body = json!({
        "videoId": id,
        "context": {
            "client": {
                "clientName": "ANDROID_VR",
                "clientVersion": MOBILE_CLIENT_VERSION,
                "androidSdkVersion": 32,
                "osName": "Android",
                "osVersion": "12",
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "hl": "en",
                "gl": "US",
                "userAgent": MOBILE_USER_AGENT
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    http.post(MOBILE_PLAYER_API)
        .header(header::USER_AGENT, MOBILE_USER_AGENT)
        .header("X-YouTube-Client-Name", "28")
        .header("X-YouTube-Client-Version", MOBILE_CLIENT_VERSION)
        .json(&body)
}

/// Bootstrap values extracted from the YouTube Music web shell HTML.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageConfig {
    pub client_version: String,
    pub visitor_data: String,
    /// Relative path of the player script, `/s/player/<id>/.../base.js`.
    pub player_path: String,
}

/// Extracts the substring immediately after `start` up to the next occurrence of `end`.
pub fn between<'a>(text: &'a str, start: &str, end: char) -> Option<&'a str> {
    let at = text.find(start)?;
    let rest = text.get(at + start.len()..)?;
    let end_pos = rest.find(end)?;
    rest.get(..end_pos)
}

/// Parses `INNERTUBE_CONTEXT_CLIENT_VERSION`, `VISITOR_DATA`, and `/s/player/.../base.js` from
/// the `music.youtube.com` HTML bootstrap document.
pub fn parse_config(page: &str) -> Option<PageConfig> {
    let client_version = between(page, "\"INNERTUBE_CONTEXT_CLIENT_VERSION\":\"", '"')?.to_owned();
    let visitor_data = between(page, "\"VISITOR_DATA\":\"", '"')?.replace("\\u003d", "=");
    let idx = page.find("/s/player/")?;
    let from = page.get(idx..)?;
    let end = from
        .find(['"', '\'', '\\', ' ', '<', '>', ')', '\n'])
        .unwrap_or(from.len());
    let player_path = from.get(..end)?.to_owned();
    (player_path.ends_with("base.js") && !client_version.is_empty()).then_some(PageConfig {
        client_version,
        visitor_data,
        player_path,
    })
}

/// Extracts `<id>` from `/s/player/<id>/...`.
pub fn player_id(path: &str) -> Option<&str> {
    path.strip_prefix("/s/player/")?
        .split('/')
        .next()
        .filter(|id| !id.is_empty())
}

/// Extracts a fallback `/s/player/<id>/player_ias.vflset/en_US/base.js` path from
/// `https://www.youtube.com/iframe_api` when `music.youtube.com/` omits the inline player tag.
pub fn parse_iframe_api_player_path(body: &str) -> Option<String> {
    let normalized = body.replace("\\/", "/");
    let idx = normalized.find("/s/player/")?;
    let id = normalized
        .get(idx..)?
        .strip_prefix("/s/player/")?
        .split('/')
        .next()?
        .trim();
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    Some(format!("/s/player/{id}/player_ias.vflset/en_US/base.js"))
}

/// Extracts a `>= 5`-digit integer following `key` and `:` / `=` (e.g. `signatureTimestamp:20732`).
pub fn number_after(text: &str, key: &str) -> Option<u64> {
    text.match_indices(key).find_map(|(at, _)| {
        let rest = text.get(at + key.len()..)?.trim_start_matches([':', '=', ' ']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (digits.len() >= 5).then(|| digits.parse().ok()).flatten()
    })
}

/// Form-URL-decodes `%XX` hex escapes and `+` spaces into UTF-8 text.
pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit() =>
            {
                let h1 = char::from(bytes[i + 1]).to_digit(16).unwrap_or(0) as u8;
                let h2 = char::from(bytes[i + 2]).to_digit(16).unwrap_or(0) as u8;
                out.push((h1 << 4) | h2);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// RFC 3986 unreserved percent-encoder (`A-Za-z0-9-_.~` left literal, all other bytes `%XX`).
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Parsed InnerTube media format containing an `https://` base URL and optional cipher challenge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub url: String,
    pub signature: Option<String>,
    /// Query parameter name receiving the solved signature (typically `"sig"` or `"signature"`).
    pub parameter: String,
}

/// Parses either a direct `url` format or a `signatureCipher` / `cipher` format object,
/// rejecting any non-`https://` address.
pub fn read_format(format: &Value) -> Option<Format> {
    if let Some(url) = format.get("url").and_then(Value::as_str) {
        if !url.starts_with("https://") {
            return None;
        }
        return Some(Format {
            url: url.to_owned(),
            signature: None,
            parameter: "sig".into(),
        });
    }
    let cipher = format
        .get("signatureCipher")
        .or_else(|| format.get("cipher"))?
        .as_str()?;
    let (mut url, mut signature, mut parameter) = (None, None, "signature".to_owned());
    for pair in cipher.split('&') {
        let (key, value) = pair.split_once('=')?;
        match key {
            "url" => url = Some(percent_decode(value)),
            "s" => signature = Some(percent_decode(value)),
            "sp" => parameter = percent_decode(value),
            _ => {}
        }
    }
    let url = url?;
    if !url.starts_with("https://") {
        return None;
    }
    Some(Format {
        url,
        signature,
        parameter,
    })
}

fn is_drm_format(format: &Value) -> bool {
    format
        .get("drmFamilies")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty())
}

fn is_stereo_playable_audio(format: &Value) -> bool {
    if format
        .get("audioChannels")
        .and_then(Value::as_u64)
        .is_some_and(|ch| ch > 2)
    {
        return false;
    }
    let mime = format
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("");
    let lower = mime.to_ascii_lowercase();
    !["ec-3", "ac-3", "dtse", "dtsx", "iamf"]
        .iter()
        .any(|codec| lower.contains(codec))
}

/// Selects the optimal non-DRM stereo audio format matching [`Quality`].
///
/// For [`Quality::High`], picks the highest available stereo bitrate (including lossless FLAC/ALAC
/// when offered and 256 kbps Premium streams).
/// For lower levels, picks the highest bitrate within `quality.ceiling()`, falling back to the
/// lightest available format if every stream exceeds the ceiling.
pub fn best_audio(response: &Value, quality: Quality) -> Option<&Value> {
    let bitrate = |f: &&Value| f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
    let all_audio: Vec<&Value> = response
        .pointer("/streamingData/adaptiveFormats")?
        .as_array()?
        .iter()
        .filter(|f| {
            !is_drm_format(f)
                && f.get("mimeType")
                    .and_then(Value::as_str)
                    .is_some_and(|m| m.starts_with("audio/"))
        })
        .collect();
    let playable: Vec<&Value> = all_audio
        .iter()
        .copied()
        .filter(|f| is_stereo_playable_audio(f))
        .collect();
    let audio = if playable.is_empty() { all_audio } else { playable };
    match quality.ceiling() {
        None => audio.into_iter().max_by_key(bitrate),
        Some(ceiling) => audio
            .iter()
            .copied()
            .filter(|f| bitrate(f) <= ceiling)
            .max_by_key(bitrate)
            .or_else(|| audio.iter().copied().min_by_key(bitrate)),
    }
}

/// Selects the best video stream up to [`VIDEO_MAX_HEIGHT`] (`1080p`), returning
/// `(format, is_muxed)`.
pub fn best_video(response: &Value) -> Option<(&Value, bool)> {
    best_video_with_ceiling(response, None)
}

/// Selects the tallest video stream fitting within `max_height` (default [`VIDEO_MAX_HEIGHT`]),
/// preferring adaptive H.264 MP4 and falling back to muxed `formats` only when no adaptive
/// video track exists.
pub fn best_video_with_ceiling(
    response: &Value,
    max_height: Option<u64>,
) -> Option<(&Value, bool)> {
    fn mime_of(f: &Value) -> &str {
        f.get("mimeType").and_then(Value::as_str).unwrap_or("")
    }
    let number = |f: &Value, key: &str| f.get(key).and_then(Value::as_u64).unwrap_or(0);
    let adaptive = response
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array);
    let pictures: Vec<&Value> = adaptive
        .into_iter()
        .flatten()
        .filter(|f| mime_of(f).starts_with("video/"))
        .collect();
    let ceiling = max_height.unwrap_or(VIDEO_MAX_HEIGHT);
    let fitting: Vec<&Value> = pictures
        .iter()
        .copied()
        .filter(|f| number(f, "height") <= ceiling)
        .collect();
    let pool = if fitting.is_empty() { pictures } else { fitting };
    if let Some(best) = pool.into_iter().max_by_key(|f| {
        let m = mime_of(f);
        (
            number(f, "height"),
            m.contains("avc1"),
            m.starts_with("video/mp4"),
            number(f, "bitrate"),
        )
    }) {
        return Some((best, false));
    }
    let muxed = response
        .pointer("/streamingData/formats")
        .and_then(Value::as_array)?;
    muxed
        .iter()
        .filter(|f| mime_of(f).starts_with("video/"))
        .max_by_key(|f| number(f, "height"))
        .map(|f| (f, true))
}

/// Reads and percent-decodes a single query parameter `key` from `url`.
pub fn query_value(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    query.split('&').find_map(|p| {
        p.split_once('=')
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| percent_decode(v))
    })
}

/// Validates a server-supplied watch-history tracking URL before any user credentials are attached.
///
/// Accepts strictly `https://` on port `443` with zero userinfo/control characters and a valid
/// `youtube.com` or `<label>.youtube.com` hostname.
pub fn playback_ping_url(ping: &str) -> Option<reqwest::Url> {
    if !ping.get(..8)?.eq_ignore_ascii_case("https://")
        || ping.bytes().any(|b| b.is_ascii_control())
    {
        return None;
    }
    let authority = ping[8..].split(['/', '\\', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let url = reqwest::Url::parse(ping).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
    {
        return None;
    }
    let host = url.host_str()?;
    let youtube_subdomain = host.strip_suffix(".youtube.com").is_some_and(|subdomain| {
        subdomain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                && label.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    });
    (host == "youtube.com" || youtube_subdomain).then_some(url)
}

/// Returns `url` with `set` query parameters replaced in-place or appended, leaving all other
/// signed YouTube query parameters untouched byte-for-byte.
pub fn with_params(url: &str, set: &[(&str, &str)]) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut done = vec![false; set.len()];
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let key = part.split('=').next().unwrap_or("");
            match set.iter().position(|(k, _)| *k == key) {
                Some(i) => {
                    done[i] = true;
                    format!("{key}={}", percent_encode(set[i].1))
                }
                None => part.to_owned(),
            }
        })
        .collect();
    for (i, (key, value)) in set.iter().enumerate() {
        if !done[i] {
            parts.push(format!("{key}={}", percent_encode(value)));
        }
    }
    format!("{base}?{}", parts.join("&"))
}

/// Generates a 16-character URL-safe Client Playback Nonce (`cpn`) using the OS CSPRNG.
pub fn random_cpn() -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes
        .iter()
        .map(|&b| ALPHABET[(b as usize) % 64] as char)
        .collect()
}

/// Generates a non-zero 53-bit request identifier safe for lossless JSON `Number` round-trips.
pub fn random_req_id() -> u64 {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    let val = u64::from_le_bytes(bytes) & ((1u64 << 53) - 1);
    if val == 0 { 1 } else { val }
}
