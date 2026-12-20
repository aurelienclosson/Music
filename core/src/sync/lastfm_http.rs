//! Pure-Rust HTTPS Last.fm scrobbling client (`https://ws.audioscrobbler.com/2.0/`) with
//! built-in RFC 1321 MD5 `api_sig` signing and parameter allowlist enforcement.
//!
//! Enforces these security and reliability invariants:
//! - Production requests are pinned strictly to `https://ws.audioscrobbler.com/2.0/` over TLS 1.2+
//!   with redirects disabled (`reqwest::redirect::Policy::none()`).
//! - Every outbound form payload passes [`super::lastfm::validate_params`] (method allowlist,
//!   bounded key/value lengths, ASCII alphanumeric/underscore keys).
//! - Sensitive credentials (`api_secret`, `session_key`) are redacted from `Debug` output.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::lastfm;

/// Production Last.fm API 2.0 HTTPS endpoint.
pub const LASTFM_API_URL: &str = "https://ws.audioscrobbler.com/2.0/";
const LASTFM_USER_AGENT: &str = "SeaowMusic/1.1.0 (https://music.seaow.com)";
const MAX_FIELD_BYTES: usize = 512;

/// Last.fm credentials required for signed `track.updateNowPlaying` and `track.scrobble` calls.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LastFmCredentials {
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub api_secret: String,
    #[serde(default)]
    pub session_key: String,
}

impl fmt::Debug for LastFmCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LastFmCredentials")
            .field("api_key_set", &!self.api_key.trim().is_empty())
            .field("api_secret", &"[REDACTED]")
            .field("session_key", &"[REDACTED]")
            .finish()
    }
}

/// Track metadata submitted to Last.fm `track.updateNowPlaying` and `track.scrobble`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastFmTrack {
    pub artist: String,
    pub track: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u32>,
}

/// Authenticated Last.fm mobile session returned by `auth.getMobileSession`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastFmMobileSession {
    pub username: String,
    pub session_key: String,
}

impl fmt::Debug for LastFmMobileSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LastFmMobileSession")
            .field("username", &self.username)
            .field("session_key", &"[REDACTED]")
            .finish()
    }
}

/// Errors produced by [`LastFmHttpClient`] during signing, validation, or HTTPS transport.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LastFmError {
    #[error("Please check your Last.fm details and try again.")]
    InvalidParams(String),
    #[error("Last.fm connection is not configured.")]
    MissingCredentials(&'static str),
    #[error("Last.fm request could not be completed.")]
    Api {
        code: u32,
        message: String,
        transient: bool,
    },
    #[error("Last.fm is temporarily unavailable.")]
    HttpStatus(u16),
    #[error("Unable to reach Last.fm. Check your internet connection.")]
    Network(String),
    #[error("Unexpected response from Last.fm.")]
    InvalidResponse(String),
}

impl LastFmError {
    /// Returns `true` when the failure is transient and safe to queue for retry.
    pub const fn is_transient(&self) -> bool {
        match self {
            Self::Api { transient, .. } => *transient,
            Self::Network(_) => true,
            Self::HttpStatus(code) => matches!(code, 429 | 500 | 502 | 503 | 504),
            Self::InvalidParams(_) | Self::MissingCredentials(_) | Self::InvalidResponse(_) => false,
        }
    }
}

/// Pure-Rust RFC 1321 MD5 lowercase hex digest used strictly for Last.fm's protocol-mandated `api_sig`.
pub fn md5_hex(input: &[u8]) -> String {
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

    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) =
        (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (w, bytes) in m.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *w = u32::from_le_bytes(*bytes);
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
    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
        }
    }
    out
}

fn clamp_utf8_bytes(raw: &str, max_bytes: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= max_bytes {
        return trimmed.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_owned()
}

/// Validates `params` via [`super::lastfm::validate_params`] and computes Last.fm's `api_sig`
/// (`MD5(sorted(k + v excluding format/callback/api_sig) + api_secret)`).
pub fn compute_api_sig(
    params: &HashMap<String, String>,
    api_secret: &str,
) -> Result<String, LastFmError> {
    let secret = api_secret.trim();
    if secret.is_empty() {
        return Err(LastFmError::MissingCredentials("api_secret"));
    }
    lastfm::validate_params(params).map_err(LastFmError::InvalidParams)?;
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

/// Signs and validates a complete Last.fm form payload, attaching `api_sig` and `format=json`.
pub fn build_signed_form(
    mut params: HashMap<String, String>,
    api_secret: &str,
) -> Result<HashMap<String, String>, LastFmError> {
    let sig = compute_api_sig(&params, api_secret)?;
    params.insert("api_sig".into(), sig);
    params.insert("format".into(), "json".into());
    lastfm::validate_params(&params).map_err(LastFmError::InvalidParams)?;
    Ok(params)
}

fn parse_lastfm_json_response(raw: &str) -> Result<Value, LastFmError> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| LastFmError::InvalidResponse(e.to_string()))?;
    if let Some(code_val) = val.get("error") {
        let code = code_val.as_u64().unwrap_or(0) as u32;
        let message = val
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Last.fm error {code}"));
        let transient = matches!(code, 8 | 11 | 16 | 29);
        return Err(LastFmError::Api {
            code,
            message,
            transient,
        });
    }
    Ok(val)
}

/// Real HTTPS Last.fm API client pinned strictly to `https://ws.audioscrobbler.com/2.0/`.
#[derive(Clone)]
pub struct LastFmHttpClient {
    http: Client,
    endpoint: String,
}

impl Default for LastFmHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LastFmHttpClient {
    /// Creates a production client pinned strictly to `https://ws.audioscrobbler.com/2.0/`.
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(LASTFM_USER_AGENT)
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(5)
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            endpoint: LASTFM_API_URL.to_owned(),
        }
    }

    /// Creates a client bound to a custom loopback endpoint for deterministic integration tests.
    #[cfg(test)]
    pub(crate) fn with_endpoint(endpoint: impl Into<String>) -> Self {
        let http = Client::builder()
            .user_agent(LASTFM_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .tcp_nodelay(true)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            endpoint: endpoint.into(),
        }
    }

    fn base_track_params(
        method: &str,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
    ) -> Result<HashMap<String, String>, LastFmError> {
        if creds.api_key.trim().is_empty() {
            return Err(LastFmError::MissingCredentials("api_key"));
        }
        if creds.api_secret.trim().is_empty() {
            return Err(LastFmError::MissingCredentials("api_secret"));
        }
        if creds.session_key.trim().is_empty() {
            return Err(LastFmError::MissingCredentials("session_key"));
        }
        let artist = clamp_utf8_bytes(&track.artist, MAX_FIELD_BYTES);
        let title = clamp_utf8_bytes(&track.track, MAX_FIELD_BYTES);
        if artist.is_empty() || title.is_empty() {
            return Err(LastFmError::InvalidParams(
                "artist and track must be non-empty".into(),
            ));
        }
        let mut params = HashMap::with_capacity(8);
        params.insert("method".into(), method.to_owned());
        params.insert("api_key".into(), creds.api_key.trim().to_owned());
        params.insert("sk".into(), creds.session_key.trim().to_owned());
        params.insert("artist".into(), artist);
        params.insert("track".into(), title);
        if let Some(ref album) = track.album {
            let clean = clamp_utf8_bytes(album, MAX_FIELD_BYTES);
            if !clean.is_empty() {
                params.insert("album".into(), clean);
            }
        }
        if let Some(dur) = track.duration_secs.filter(|&d| d > 0) {
            params.insert("duration".into(), dur.to_string());
        }
        Ok(params)
    }

    /// Builds and signs a validated `track.updateNowPlaying` form payload.
    pub fn build_now_playing_form(
        creds: &LastFmCredentials,
        track: &LastFmTrack,
    ) -> Result<HashMap<String, String>, LastFmError> {
        let params = Self::base_track_params("track.updateNowPlaying", creds, track)?;
        build_signed_form(params, &creds.api_secret)
    }

    /// Builds and signs a validated `track.scrobble` form payload.
    pub fn build_scrobble_form(
        creds: &LastFmCredentials,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<HashMap<String, String>, LastFmError> {
        if timestamp_secs == 0 {
            return Err(LastFmError::InvalidParams(
                "scrobble timestamp must be > 0".into(),
            ));
        }
        let mut params = Self::base_track_params("track.scrobble", creds, track)?;
        params.insert("timestamp".into(), timestamp_secs.to_string());
        build_signed_form(params, &creds.api_secret)
    }

    async fn post_signed_form(
        &self,
        form: &HashMap<String, String>,
    ) -> Result<Value, LastFmError> {
        lastfm::validate_params(form).map_err(LastFmError::InvalidParams)?;
        for attempt in 0..3usize {
            let resp = match self.http.post(&self.endpoint).form(form).send().await {
                Ok(r) => r,
                Err(err) => {
                    let lower = err.to_string().to_ascii_lowercase();
                    let transient = err.is_timeout()
                        || err.is_connect()
                        || lower.contains("connection reset")
                        || lower.contains("connection closed")
                        || lower.contains("broken pipe");
                    if transient && attempt + 1 < 3 {
                        tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                        continue;
                    }
                    return Err(LastFmError::Network(err.without_url().to_string()));
                }
            };
            let status = resp.status();
            if matches!(
                status,
                StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
            ) && attempt + 1 < 3
            {
                tokio::time::sleep(Duration::from_millis(400 * (1 << attempt))).await;
                continue;
            }
            let text = resp
                .text()
                .await
                .map_err(|e| LastFmError::Network(e.without_url().to_string()))?;
            if let Ok(parsed) = parse_lastfm_json_response(&text) {
                return Ok(parsed);
            } else if !status.is_success() {
                if let Err(api_err @ LastFmError::Api { .. }) = parse_lastfm_json_response(&text) {
                    return Err(api_err);
                }
                return Err(LastFmError::HttpStatus(status.as_u16()));
            } else {
                return parse_lastfm_json_response(&text);
            }
        }
        Err(LastFmError::Network("request retries exhausted".into()))
    }

    /// Authenticates via `auth.getMobileSession` over HTTPS and returns the session key.
    pub async fn get_mobile_session(
        &self,
        api_key: &str,
        api_secret: &str,
        username: &str,
        password: &str,
    ) -> Result<LastFmMobileSession, LastFmError> {
        if api_key.trim().is_empty() {
            return Err(LastFmError::MissingCredentials("api_key"));
        }
        if api_secret.trim().is_empty() {
            return Err(LastFmError::MissingCredentials("api_secret"));
        }
        let user = username.trim();
        if user.is_empty() || password.is_empty() {
            return Err(LastFmError::InvalidParams(
                "username and password must be non-empty".into(),
            ));
        }
        let mut params = HashMap::with_capacity(6);
        params.insert("method".into(), "auth.getMobileSession".into());
        params.insert("api_key".into(), api_key.trim().to_owned());
        params.insert("username".into(), user.to_owned());
        params.insert("password".into(), password.to_owned());
        let signed = build_signed_form(params, api_secret)?;
        let resp = self.post_signed_form(&signed).await?;
        let key = resp
            .pointer("/session/key")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| LastFmError::InvalidResponse("missing session.key".into()))?
            .to_owned();
        let resolved_user = resp
            .pointer("/session/name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(user)
            .to_owned();
        Ok(LastFmMobileSession {
            username: resolved_user,
            session_key: key,
        })
    }

    /// Sends a signed `track.updateNowPlaying` notification to `https://ws.audioscrobbler.com/2.0/`.
    pub async fn update_now_playing(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
    ) -> Result<Value, LastFmError> {
        let form = Self::build_now_playing_form(creds, track)?;
        self.post_signed_form(&form).await
    }

    /// Sends a signed `track.scrobble` event to `https://ws.audioscrobbler.com/2.0/`.
    pub async fn scrobble(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<Value, LastFmError> {
        let form = Self::build_scrobble_form(creds, track, timestamp_secs)?;
        self.post_signed_form(&form).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc1321_md5_official_test_vectors_match_byte_for_byte() {
        let vectors = [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("a", "0cc175b9c0f1b6a831c399e269772661"),
            ("abc", "900150983cd24fb0d6963f7d28e17f72"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            ("abcdefghijklmnopqrstuvwxyz", "c3fcd3d76192e4007dfb496cca67e13b"),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ];
        for (input, expected) in vectors {
            assert_eq!(md5_hex(input.as_bytes()), expected, "MD5 mismatch for {input:?}");
        }
    }

    #[test]
    fn lastfm_api_sig_matches_ascii_and_utf8_vectors_and_validates_forms() {
        let creds = LastFmCredentials {
            api_key: "key123".into(),
            api_secret: "sec789".into(),
            session_key: "sess456".into(),
        };
        let np = LastFmHttpClient::build_now_playing_form(
            &creds,
            &LastFmTrack {
                artist: "Daft Punk".into(),
                track: "One More Time".into(),
                album: None,
                duration_secs: None,
            },
        )
        .unwrap();
        assert_eq!(
            np.get("api_sig").map(String::as_str),
            Some("ab18e28790ad34dd96aabadf07a842a4")
        );
        assert_eq!(np.get("format").map(String::as_str), Some("json"));

        let scrob = LastFmHttpClient::build_scrobble_form(
            &creds,
            &LastFmTrack {
                artist: "Aurélien".into(),
                track: "Nocturne".into(),
                album: None,
                duration_secs: None,
            },
            1_760_000_000,
        )
        .unwrap();
        assert_eq!(
            scrob.get("api_sig").map(String::as_str),
            Some("20d5ea60a1ee4c1b9629c22cf030a826")
        );

        // Zero timestamp or empty metadata must be rejected
        assert!(LastFmHttpClient::build_scrobble_form(
            &creds,
            &LastFmTrack {
                artist: "A".into(),
                track: "B".into(),
                album: None,
                duration_secs: None,
            },
            0
        )
        .is_err());

        // Disallowed method rejected before signing
        let mut forbidden = HashMap::new();
        forbidden.insert("method".into(), "user.deleteAccount".into());
        assert!(matches!(
            compute_api_sig(&forbidden, "sec"),
            Err(LastFmError::InvalidParams(_))
        ));
    }

    #[test]
    fn lastfm_response_parser_classifies_transient_vs_permanent_errors_and_utf8_clamp() {
        let long_utf8 = "é".repeat(400); // 800 bytes
        let clamped = clamp_utf8_bytes(&long_utf8, MAX_FIELD_BYTES);
        assert!(clamped.len() <= MAX_FIELD_BYTES);
        assert!(clamped.is_char_boundary(clamped.len()));

        let transient = parse_lastfm_json_response(r#"{"error":16,"message":"Try again"}"#).unwrap_err();
        assert!(transient.is_transient());

        let permanent = parse_lastfm_json_response(r#"{"error":9,"message":"Invalid session key"}"#).unwrap_err();
        assert!(!permanent.is_transient());
    }
}
