//! Pure helpers for InnerTube client selection, playability classification, HTML/iframe config
//! parsing, URL parameter encoding, playback-tracking validation, and audio/video format picking.

use std::time::{Duration, Instant};

use reqwest::{header, Client};
use serde_json::{json, Value};

use crate::audio::Quality;

pub(super) const MOBILE_PLAYER_API: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
pub(super) const MOBILE_USER_AGENT: &str = "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/132.0.6808.3)";
pub(super) const MOBILE_CLIENT_VERSION: &str = "1.60.19";
pub(super) const CLIENT_PREFS_MAX: usize = 128;
pub(super) const CLIENT_PREFS_TTL: Duration = Duration::from_secs(10 * 60);
const PLAYABILITY_REASON_MAX: usize = 120;
/// Tallest picture looked up by default: higher costs bandwidth and decoding for a small window.
const VIDEO_MAX_HEIGHT: u64 = 1080;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamClient {
    WebRemix,
    AndroidVr,
}

impl StreamClient {
    pub(super) fn log_name(self) -> &'static str {
        match self {
            Self::WebRemix => "WEB_REMIX",
            Self::AndroidVr => "ANDROID_VR",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ClientTrackState {
    pub(super) last_used: StreamClient,
    pub(super) prefer_alternate: bool,
    pub(super) updated_at: Instant,
}

pub(super) fn choose_client_order(has_js_runtime: bool, state: Option<ClientTrackState>) -> [StreamClient; 2] {
    if let Some(s) = state.filter(|s| s.updated_at.elapsed() < CLIENT_PREFS_TTL && s.prefer_alternate) {
        return match s.last_used {
            StreamClient::WebRemix => [StreamClient::AndroidVr, StreamClient::WebRemix],
            StreamClient::AndroidVr => [StreamClient::WebRemix, StreamClient::AndroidVr],
        };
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

pub(super) fn playability_issue(response: &Value) -> Option<(&str, Option<String>)> {
    let status = response.pointer("/playabilityStatus/status").and_then(Value::as_str).unwrap_or("?");
    if status == "OK" {
        return None;
    }
    let raw_reason = response
        .pointer("/playabilityStatus/reason")
        .and_then(Value::as_str)
        .or_else(|| {
            response
                .pointer("/playabilityStatus/errorScreen/playerErrorMessageRenderer/reason/simpleText")
                .and_then(Value::as_str)
        });
    Some((status, raw_reason.and_then(sanitize_playability_reason)))
}

pub(super) fn format_playability_error(subject: &str, status: &str, reason: Option<&str>) -> String {
    match reason {
        Some(r) => format!("{subject} not playable ({status}: {r})"),
        None => format!("{subject} not playable ({status})"),
    }
}

pub(super) fn needs_session_reload(status: &str, reason: Option<&str>) -> bool {
    status == "UNPLAYABLE"
        && reason.is_some_and(|r| r.to_ascii_lowercase().contains("reload"))
}

pub(super) fn build_mobile_player_request(http: &Client, id: &str) -> reqwest::RequestBuilder {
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
    // ANDROID_VR rejects browser Cookie + SAPISIDHASH authorization with HTTP 400.
    // Query www.youtube.com with native VR headers only (caller still enforces signed-in gate).
    http.post(MOBILE_PLAYER_API)
        .header(header::USER_AGENT, MOBILE_USER_AGENT)
        .header("X-YouTube-Client-Name", "28")
        .header("X-YouTube-Client-Version", MOBILE_CLIENT_VERSION)
        .json(&body)
}

/// What the home page of YouTube Music gives that the `player` request needs.
#[derive(Debug, PartialEq)]
pub(super) struct PageConfig {
    pub(super) client_version: String,
    pub(super) visitor_data: String,
    /// Path of the player script, `/s/player/<id>/…/base.js`.
    pub(super) player_path: String,
}

pub(super) fn between<'a>(text: &'a str, start: &str, end: char) -> Option<&'a str> {
    let at = text.find(start)?;
    let rest = text.get(at + start.len()..)?;
    let end_pos = rest.find(end)?;
    rest.get(..end_pos)
}

pub(super) fn parse_config(page: &str) -> Option<PageConfig> {
    let client_version = between(page, "\"INNERTUBE_CONTEXT_CLIENT_VERSION\":\"", '"')?.to_owned();
    let visitor_data = between(page, "\"VISITOR_DATA\":\"", '"')?.replace("\\u003d", "=");
    let idx = page.find("/s/player/")?;
    let from = page.get(idx..)?;
    let end = from.find(['"', '\'', '\\', ' ', '<', '>', ')', '\n']).unwrap_or(from.len());
    let player_path = from.get(..end)?.to_owned();
    (player_path.ends_with("base.js") && !client_version.is_empty()).then_some(PageConfig { client_version, visitor_data, player_path })
}

/// `/s/player/<id>/…` to `<id>`.
pub(super) fn player_id(path: &str) -> Option<&str> {
    path.strip_prefix("/s/player/")?.split('/').next().filter(|id| !id.is_empty())
}

/// Fallback player script path extracted from `https://www.youtube.com/iframe_api` when
/// `music.youtube.com/` returns a consent gate or omits the inline `<script src="/s/player/...">`.
pub(super) fn parse_iframe_api_player_path(body: &str) -> Option<String> {
    let normalized = body.replace("\\/", "/");
    let idx = normalized.find("/s/player/")?;
    let id = normalized.get(idx..)?.strip_prefix("/s/player/")?.split('/').next()?.trim();
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return None;
    }
    Some(format!("/s/player/{id}/player_ias.vflset/en_US/base.js"))
}

/// The number that follows `key` and a `:` or `=` (`signatureTimestamp:20732`).
pub(super) fn number_after(text: &str, key: &str) -> Option<u64> {
    text.match_indices(key).find_map(|(at, _)| {
        let rest = text.get(at + key.len()..)?.trim_start_matches([':', '=', ' ']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (digits.len() >= 5).then(|| digits.parse().ok()).flatten()
    })
}

pub(super) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() && bytes[i + 1].is_ascii_hexdigit() && bytes[i + 2].is_ascii_hexdigit() => {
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

pub(super) fn percent_encode(text: &str) -> String {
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

/// An audio/video format: its address and optional signature cipher challenge.
#[derive(Debug, PartialEq)]
pub(super) struct Format {
    pub(super) url: String,
    pub(super) signature: Option<String>,
    /// Name of the parameter that receives the solved signature.
    pub(super) parameter: String,
}

pub(super) fn read_format(format: &Value) -> Option<Format> {
    if let Some(url) = format.get("url").and_then(Value::as_str) {
        if !url.starts_with("https://") {
            return None;
        }
        return Some(Format { url: url.to_owned(), signature: None, parameter: "sig".into() });
    }
    let cipher = format.get("signatureCipher").or_else(|| format.get("cipher"))?.as_str()?;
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
    Some(Format { url, signature, parameter })
}

fn is_drm_format(format: &Value) -> bool {
    format.get("drmFamilies").and_then(Value::as_array).is_some_and(|arr| !arr.is_empty())
}

fn is_stereo_webview_audio(format: &Value) -> bool {
    if format.get("audioChannels").and_then(Value::as_u64).is_some_and(|ch| ch > 2) {
        return false;
    }
    let mime = format.get("mimeType").and_then(Value::as_str).unwrap_or("");
    let lower = mime.to_ascii_lowercase();
    !["ec-3", "ac-3", "dtse", "dtsx", "iamf", "flac", "alac"]
        .iter()
        .any(|codec| lower.contains(codec))
}

/// The audio format that fits the quality: with the highest level, the one with the highest bitrate (the
/// account's Premium quality when it has it); with a lower one, the best that stays under its ceiling, or
/// the lightest there is when none does.
pub(super) fn best_audio(response: &Value, quality: Quality) -> Option<&Value> {
    let bitrate = |f: &&Value| f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
    let all_audio: Vec<&Value> = response
        .pointer("/streamingData/adaptiveFormats")?
        .as_array()?
        .iter()
        .filter(|f| {
            !is_drm_format(f)
                && f.get("mimeType").and_then(Value::as_str).is_some_and(|m| m.starts_with("audio/"))
        })
        .collect();
    let playable: Vec<&Value> = all_audio.iter().copied().filter(|f| is_stereo_webview_audio(f)).collect();
    let audio = if playable.is_empty() { all_audio } else { playable };
    match quality.ceiling() {
        None => audio.into_iter().max_by_key(bitrate),
        Some(ceiling) => audio.iter().copied().filter(|f| bitrate(f) <= ceiling).max_by_key(bitrate).or_else(|| audio.iter().copied().min_by_key(bitrate)),
    }
}

pub(super) fn query_value(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    query.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| percent_decode(v)))
}

/// Playback tracking carries Google credentials: a server-supplied address must stay on
/// YouTube's HTTPS origin family before any credentials are obtained or attached.
pub(super) fn playback_ping_url(ping: &str) -> Option<reqwest::Url> {
    if !ping.get(..8)?.eq_ignore_ascii_case("https://") || ping.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    // Url normalizes empty userinfo away, so reject its raw marker too.
    let authority = ping[8..].split(['/', '\\', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let url = reqwest::Url::parse(ping).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port_or_known_default() != Some(443) {
        return None;
    }
    let host = url.host_str()?;
    let youtube_subdomain = host.strip_suffix(".youtube.com").is_some_and(|subdomain| {
        subdomain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes().first().is_some_and(|b| b.is_ascii_alphanumeric())
                && label.as_bytes().last().is_some_and(|b| b.is_ascii_alphanumeric())
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    });
    (host == "youtube.com" || youtube_subdomain).then_some(url)
}

/// The address with these parameters set (replaced where present, added otherwise); the other
/// parameters stay exactly as YouTube wrote them.
pub(super) fn with_params(url: &str, set: &[(&str, &str)]) -> String {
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

/// A client playback nonce: 16 characters of the URL-safe alphabet, generated from OS CSPRNG.
pub(super) fn random_cpn() -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|&b| ALPHABET[(b as usize) % 64] as char).collect()
}

pub(super) fn random_req_id() -> u64 {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    // Keep within JS Number.MAX_SAFE_INTEGER (53 bits) so JSON round-trips losslessly.
    let val = u64::from_le_bytes(bytes) & ((1u64 << 53) - 1);
    if val == 0 { 1 } else { val }
}

#[allow(dead_code)]
pub(super) fn best_video(response: &Value) -> Option<(&Value, bool)> {
    best_video_with_ceiling(response, None)
}

pub(super) fn best_video_with_ceiling(response: &Value, max_height: Option<u64>) -> Option<(&Value, bool)> {
    let number = |f: &Value, key: &str| f.get(key).and_then(Value::as_u64).unwrap_or(0);
    let mime = |f: &Value| f.get("mimeType").and_then(Value::as_str).unwrap_or("").to_owned();
    let adaptive = response.pointer("/streamingData/adaptiveFormats").and_then(Value::as_array);
    let pictures: Vec<&Value> = adaptive.into_iter().flatten().filter(|f| mime(f).starts_with("video/")).collect();
    let ceiling = max_height.unwrap_or(VIDEO_MAX_HEIGHT);
    let fitting: Vec<&Value> = pictures.iter().copied().filter(|f| number(f, "height") <= ceiling).collect();
    let pool = if fitting.is_empty() { pictures } else { fitting };
    if let Some(best) = pool.into_iter().max_by_key(|f| {
        let m = mime(f);
        (number(f, "height"), m.contains("avc1"), m.starts_with("video/mp4"), number(f, "bitrate"))
    }) {
        return Some((best, false));
    }
    let muxed = response.pointer("/streamingData/formats").and_then(Value::as_array)?;
    muxed.iter().filter(|f| mime(f).starts_with("video/")).max_by_key(|f| number(f, "height")).map(|f| (f, true))
}
