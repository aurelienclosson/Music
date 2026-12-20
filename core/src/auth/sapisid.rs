//! Cookie header validation, `SAPISID` extraction, `SAPISIDHASH` request signing,
//! and official Google / YouTube auth navigation allowlisting.
//!
//! Enforces strict security invariants:
//! - Rejects empty, oversized (`> 64 KiB`), or ASCII-control-bearing (`\r`, `\n`, `\0`, `\t`)
//!   `Cookie` headers before any whitespace trimming to prevent HTTP header injection.
//! - Computes deterministic `SAPISIDHASH {ts}_{sha1("{ts} {sapisid} {origin}")}` headers.
//! - Restricts auth navigation URLs strictly to HTTPS port 443 Google / YouTube origins with
//!   zero embedded credentials.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use sha1::{Digest, Sha1};
use url::Url;

/// Canonical YouTube Music origin used as the `SAPISIDHASH` signing domain.
pub const YOUTUBE_MUSIC_ORIGIN: &str = "https://music.youtube.com";

/// Maximum permitted length for raw HTTP `Cookie` headers (64 KiB).
pub const MAX_COOKIE_HEADER_BYTES: usize = 65_536;

/// Official Google sign-in entry URL for YouTube Music.
pub const GOOGLE_LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

/// Official Google account chooser URL for YouTube Music.
pub const GOOGLE_ACCOUNT_CHOOSER_URL: &str = "https://accounts.google.com/AccountChooser?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

/// Signed YouTube Music InnerTube request headers ready for attachment to HTTP/2 requests.
///
/// Redacts `cookie` and `authorization` in [`fmt::Debug`] so credentials are never leaked to logs.
#[derive(Clone, PartialEq, Eq)]
pub struct SignedAuthHeaders {
    pub cookie: String,
    pub authorization: String,
    pub authuser: String,
    pub page_id: Option<String>,
}

impl fmt::Debug for SignedAuthHeaders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedAuthHeaders")
            .field("cookie", &"[REDACTED]")
            .field("authorization", &"[REDACTED]")
            .field("authuser", &self.authuser)
            .field("page_id", &self.page_id)
            .finish()
    }
}

/// Extracted Google auth signing cookies from a semicolon-delimited HTTP `Cookie` header.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SapisidCookies {
    pub sapisid: Option<String>,
    pub secure_3papisid: Option<String>,
    pub secure_1papisid: Option<String>,
    pub apisid: Option<String>,
}

impl fmt::Debug for SapisidCookies {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SapisidCookies")
            .field("has_sapisid", &self.sapisid.is_some())
            .field("has_secure_3papisid", &self.secure_3papisid.is_some())
            .field("has_secure_1papisid", &self.secure_1papisid.is_some())
            .field("has_apisid", &self.apisid.is_some())
            .finish()
    }
}

impl SapisidCookies {
    /// Selects the highest-priority signing cookie (`SAPISID` > `__Secure-3PAPISID` >
    /// `__Secure-1PAPISID` > `APISID`), matching v1.0.x desktop and mobile auth behavior.
    pub fn primary(&self) -> Option<&str> {
        self.sapisid
            .as_deref()
            .or(self.secure_3papisid.as_deref())
            .or(self.secure_1papisid.as_deref())
            .or(self.apisid.as_deref())
    }
}

/// Validates that a raw `Cookie` header is non-empty (after spaces), bounded to
/// [`MAX_COOKIE_HEADER_BYTES`] (`64 KiB`), and contains zero ASCII control bytes (`\r`, `\n`,
/// `\0`, `\t`, DEL).
pub fn is_valid_cookie_header(cookie_header: &str) -> bool {
    !cookie_header.is_empty()
        && cookie_header.len() <= MAX_COOKIE_HEADER_BYTES
        && !cookie_header.bytes().any(|b| b.is_ascii_control())
        && !cookie_header.trim().is_empty()
}

/// Validates and trims a raw `Cookie` header, returning an error if empty, oversized, or
/// containing any ASCII control byte (CRLF/NUL injection check runs before trimming).
pub fn validate_cookie_header(cookie_header: &str) -> Result<String, &'static str> {
    if cookie_header.len() > MAX_COOKIE_HEADER_BYTES {
        return Err("cookie header exceeds 64 KiB limit");
    }
    if cookie_header.bytes().any(|b| b.is_ascii_control()) {
        return Err("cookie header contains control characters");
    }
    let trimmed = cookie_header.trim();
    if trimmed.is_empty() {
        return Err("cookie header is empty");
    }
    Ok(trimmed.to_owned())
}

/// Parses all recognized Google signing cookies (`SAPISID`, `__Secure-3PAPISID`,
/// `__Secure-1PAPISID`, `APISID`) from a semicolon-delimited HTTP `Cookie` header.
///
/// Returns an empty [`SapisidCookies`] if the header fails [`is_valid_cookie_header`].
pub fn parse_sapisid_cookies(cookie_header: &str) -> SapisidCookies {
    let mut out = SapisidCookies::default();
    if !is_valid_cookie_header(cookie_header) {
        return out;
    }
    for part in cookie_header.split(';') {
        if let Some((raw_key, raw_val)) = part.trim().split_once('=') {
            let key = raw_key.trim();
            let val = raw_val.trim();
            if val.is_empty() || val.bytes().any(|b| b.is_ascii_control()) {
                continue;
            }
            match key {
                "SAPISID" if out.sapisid.is_none() => out.sapisid = Some(val.to_owned()),
                "__Secure-3PAPISID" if out.secure_3papisid.is_none() => {
                    out.secure_3papisid = Some(val.to_owned());
                }
                "__Secure-1PAPISID" if out.secure_1papisid.is_none() => {
                    out.secure_1papisid = Some(val.to_owned());
                }
                "APISID" if out.apisid.is_none() => out.apisid = Some(val.to_owned()),
                _ => {}
            }
        }
    }
    out
}

/// Extracts the primary signing cookie (`SAPISID`, falling back to `__Secure-3PAPISID`,
/// `__Secure-1PAPISID`, or `APISID`) from a validated HTTP `Cookie` header.
pub fn extract_sapisid(cookie_header: &str) -> Option<String> {
    parse_sapisid_cookies(cookie_header)
        .primary()
        .map(str::to_owned)
}

/// Computes the lowercase 40-character hex SHA-1 digest of `"{timestamp_secs} {sapisid} {origin}"`.
pub fn sapisid_sha1_hex(timestamp_secs: u64, sapisid: &str, origin: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(timestamp_secs.to_string().as_bytes());
    hasher.update(b" ");
    hasher.update(sapisid.as_bytes());
    hasher.update(b" ");
    hasher.update(origin.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(40);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Builds the full `Authorization` header value:
/// `SAPISIDHASH {timestamp_secs}_{sha1(timestamp_secs + " " + sapisid + " " + origin)}`.
pub fn build_sapisidhash_header(timestamp_secs: u64, sapisid: &str, origin: &str) -> String {
    format!(
        "SAPISIDHASH {timestamp_secs}_{}",
        sapisid_sha1_hex(timestamp_secs, sapisid, origin)
    )
}

/// Builds a `SAPISIDHASH` header for [`YOUTUBE_MUSIC_ORIGIN`] stamped with the current Unix second.
pub fn build_sapisidhash_now(sapisid: &str) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    build_sapisidhash_header(ts, sapisid, YOUTUBE_MUSIC_ORIGIN)
}

fn is_google_country_domain(lower: &str) -> bool {
    let labels: Vec<&str> = lower.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let len = labels.len();
    if labels[len - 2] == "google"
        && labels[len - 1].len() == 2
        && labels[len - 1].bytes().all(|b| b.is_ascii_lowercase())
    {
        return true;
    }
    len >= 3
        && labels[len - 3] == "google"
        && matches!(labels[len - 2], "co" | "com")
        && labels[len - 1].len() == 2
        && labels[len - 1].bytes().all(|b| b.is_ascii_lowercase())
}

/// Returns `true` when `url` belongs strictly to official HTTPS Google / YouTube auth origins
/// (including localized Google country domains such as `accounts.google.fr`) or `about:blank`.
pub fn is_trusted_auth_navigation(url: &Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "google.com"
        || lower.ends_with(".google.com")
        || is_google_country_domain(&lower)
        || lower == "youtube.com"
        || lower.ends_with(".youtube.com")
        || lower == "gstatic.com"
        || lower.ends_with(".gstatic.com")
        || lower == "googleapis.com"
        || lower.ends_with(".googleapis.com")
        || lower == "googleusercontent.com"
        || lower.ends_with(".googleusercontent.com")
}

/// Extracts optional `(authuser, page_id)` hints from a trusted Google/YouTube auth URL.
pub fn extract_authuser_from_url(url: &Url) -> (Option<String>, Option<String>) {
    if !is_trusted_auth_navigation(url) {
        return (None, None);
    }
    let mut user = None;
    let mut page = None;
    if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "authuser") {
        let trimmed = v.trim();
        if !trimmed.is_empty() && !trimmed.bytes().any(|b| b.is_ascii_control()) {
            user = Some(trimmed.to_owned());
        }
    }
    if user.is_none() {
        let path = url.path();
        for prefix in ["/u/", "/b/"] {
            if let Some(rest) = path.strip_prefix(prefix) {
                let segment = rest.split('/').next().unwrap_or("");
                if !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit()) {
                    user = Some(segment.to_owned());
                    break;
                }
            }
        }
    }
    if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "pageId") {
        let trimmed = v.trim();
        if !trimmed.is_empty()
            && trimmed != "none"
            && !trimmed.bytes().any(|b| b.is_ascii_control())
        {
            page = Some(trimmed.to_owned());
        }
    }
    (user, page)
}

/// Overwrites every byte in `buf` via volatile writes so sensitive material is scrubbed from RAM.
pub(crate) fn zeroize_bytes(buf: &mut [u8]) {
    for byte in buf.iter_mut() {
        // SAFETY: `byte` is a valid, aligned, uniquely borrowed mutable reference into `buf`.
        unsafe {
            std::ptr::write_volatile(byte, 0);
        }
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

/// Scrubs and clears a `String`'s backing buffer before freeing it.
pub(crate) fn zeroize_string(text: &mut String) {
    // SAFETY: We immediately clear the string to length 0 after writing all zeroes (valid UTF-8).
    let bytes = unsafe { text.as_bytes_mut() };
    zeroize_bytes(bytes);
    text.clear();
}
