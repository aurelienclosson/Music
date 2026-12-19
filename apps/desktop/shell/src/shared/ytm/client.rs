//! Core YouTube Music InnerTube HTTP client, retry transport, cooperative cancellation registry,
//! per-playlist async locks, and account/video counterpart helpers.
//!
//! Invariants:
//! - Credentials (`Cookie`, `SAPISIDHASH` `Authorization`, `X-Goog-AuthUser`, `X-Goog-PageId`)
//!   are attached exclusively in [`Ytm::send_with_retries`] and [`Ytm::send_raw_continuation`]
//!   when `authed` is enabled.
//! - Non-idempotent mutations use [`Ytm::call_once`] (`max_retries = 0`) so post-commit transient
//!   errors never duplicate server-side insertions.
//! - [`Ytm::playlist_lock`] and [`Ytm::playlist_fetch_lock`] always normalize away any leading
//!   `"VL"` prefix so prefixed and bare IDs contend on the same lock.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use reqwest::{header, Client};
use serde_json::{json, Value};

use crate::auth::Auth;

use super::cache::PageCacheEntry;
use super::parse;

pub(super) const API: &str = "https://music.youtube.com/youtubei/v1";
const ORIGIN: &str = "https://music.youtube.com";
pub(crate) const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0";
pub(super) const MAX_QUERY: usize = 200;
/// The search filter that keeps only videos.
const VIDEOS_ONLY: &str = "EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D";

/// Cooperative cancellation handle for asynchronous tasks.
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
    pub(super) notify: Arc<tokio::sync::Notify>,
}

impl Default for CancelHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelHandle {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    pub async fn cancelled(&self) {
        let notified = self.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }
}

/// RAII drop guard that unregisters cancellation keys from `Ytm` when an operation finishes.
pub struct CancelGuard<'a> {
    ytm: &'a Ytm,
    keys: Vec<String>,
}

impl<'a> Drop for CancelGuard<'a> {
    fn drop(&mut self) {
        if let Ok(mut map) = self.ytm.cancel_registry.lock() {
            for key in &self.keys {
                map.remove(key);
            }
        }
    }
}

pub struct Ytm {
    http: Client,
    /// The web client's version is a date (`1.20261005.01.00`); today's is accepted.
    version: String,
    /// Signed-in requests carry the account's cookies and a signature (see `auth.rs`).
    pub(super) auth: Arc<Auth>,
    /// In-memory cache for browsable pages (home, explore, charts, public playlists, albums, artists).
    pub(super) page_cache: Mutex<HashMap<String, PageCacheEntry>>,
    /// Invalidates strict snapshots when local edits or account changes clear cached pages.
    pub(super) playlist_snapshot_epoch: AtomicU64,
    /// Per-playlist async mutex locks to serialize concurrent mutations and prevent 500 race conditions.
    playlist_locks: tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Per-playlist async mutex locks to deduplicate concurrent full-playlist reads (`page`,
    /// `playlist_tracks`, `playlist_ids`).
    playlist_fetch_locks: tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Registry for active cancellation handles to interrupt long-running continuation chains.
    cancel_registry: Mutex<HashMap<String, Arc<CancelHandle>>>,
}

/// Interface language to (`hl`, `gl`): the language of the texts and the region of the content.
pub(super) fn locale(lang: &str) -> (&'static str, &'static str) {
    if lang == "fr" {
        ("fr", "FR")
    } else {
        ("en", "US")
    }
}

/// An id that goes into a request: letters, digits, `_` and `-` only.
pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(super) fn page_browse_id(kind: &str, normalized_id: &str) -> Result<String, String> {
    match kind {
        "album" | "artist" => Ok(normalized_id.to_owned()),
        "profile"
            if normalized_id.starts_with("UC")
                && normalized_id.len() == 24
                && valid_id(normalized_id) =>
        {
            Ok(normalized_id.to_owned())
        }
        "profile" => Err("invalid profile id".into()),
        "playlist" | "podcast" => Ok(if normalized_id.starts_with("MPSP") {
            normalized_id.to_owned()
        } else {
            format!("VL{normalized_id}")
        }),
        _ => Err("unknown page kind".into()),
    }
}

/// A continuation token is base64 or percent-encoded and goes into the address as it is.
pub(super) fn valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 4096
        && token.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'%' | b'_' | b'-' | b'=' | b'+' | b'/' | b'.' | b':')
        })
}

/// Returns jittered exponential backoff for retrying transient failures:
/// - attempt 0: ~200ms (200ms..250ms)
/// - attempt 1: ~400ms (400ms..500ms)
/// - attempt 2: ~800ms (800ms..1000ms)
fn retry_backoff(attempt: usize) -> Duration {
    let base_ms = match attempt {
        0 => 200,
        1 => 400,
        _ => 800,
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let jitter_ms = nanos % (base_ms / 4 + 1);
    Duration::from_millis(base_ms + jitter_ms)
}

/// Identifies transient HTTP status codes that should trigger an automatic exponential backoff
/// retry: 500, 503, 429, 502, 504.
fn is_transient_status(status: reqwest::StatusCode) -> bool {
    status == reqwest::StatusCode::INTERNAL_SERVER_ERROR
        || status == reqwest::StatusCode::SERVICE_UNAVAILABLE
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status == reqwest::StatusCode::BAD_GATEWAY
        || status == reqwest::StatusCode::GATEWAY_TIMEOUT
}

fn is_transient_network_error(e: &reqwest::Error) -> bool {
    let err_str = e.to_string().to_lowercase();
    e.is_timeout()
        || e.is_connect()
        || err_str.contains("connection reset")
        || err_str.contains("connection closed")
        || err_str.contains("broken pipe")
        || err_str.contains("wsarecv")
        || err_str.contains("10054")
}

fn map_status_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        500 | 502 | 503 | 504 => "service_unavailable".to_string(),
        429 => "rate_limited".to_string(),
        401 | 403 => "auth_required".to_string(),
        404 => "not_found".to_string(),
        code => format!("http {code}"),
    }
}

impl Ytm {
    pub fn new(auth: Arc<Auth>) -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            // Fast connect timeout: fail fast if IP is unreachable and retry
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            // TCP low-latency tuning: disable Nagle's algorithm and maintain active socket keepalives
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            // Connection pooling: retain hot connections to avoid repeated TCP+TLS handshakes
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(10)
            // HTTP/2 multiplexing & active keepalive PINGs: keeps Google Front End (GFE) connection alive
            .http2_adaptive_window(true)
            .http2_keep_alive_interval(Duration::from_secs(15))
            .http2_keep_alive_timeout(Duration::from_secs(5))
            .http2_keep_alive_while_idle(true)
            // Response compression: Google endpoints support gzip, br (Brotli), and zstd
            .gzip(true)
            .brotli(true)
            .zstd(true)
            // TLS configuration: enforce modern TLS 1.2+ for faster handshakes and session resumption
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .build()
            .unwrap_or_else(|e| {
                log::error!("the HTTP client could not be created with custom settings ({e}); falling back to default");
                Client::new()
            });
        let today = crate::diagnostics::utc_date_compact();
        Self {
            http,
            version: format!("1.{today}.01.00"),
            auth,
            page_cache: Mutex::new(HashMap::new()),
            playlist_snapshot_epoch: AtomicU64::new(0),
            playlist_locks: tokio::sync::Mutex::new(HashMap::new()),
            playlist_fetch_locks: tokio::sync::Mutex::new(HashMap::new()),
            cancel_registry: Mutex::new(HashMap::new()),
        }
    }

    /// Registers cancellation keys for a task. If previous tasks were running under any of these
    /// keys, they are signalled to cancel immediately to prevent duplicate concurrent continuation
    /// fetching.
    pub fn register_cancel(&self, keys: &[String]) -> (Arc<CancelHandle>, CancelGuard<'_>) {
        let handle = Arc::new(CancelHandle::new());
        if let Ok(mut map) = self.cancel_registry.lock() {
            for key in keys {
                if let Some(old) = map.insert(key.clone(), handle.clone()) {
                    old.cancel();
                }
            }
        }
        (
            handle,
            CancelGuard {
                ytm: self,
                keys: keys.to_vec(),
            },
        )
    }

    /// Signals cancellation for all operations registered under `key` (or matching playlist ID).
    pub fn cancel(&self, key: &str) -> bool {
        let bare = key.strip_prefix("VL").unwrap_or(key);
        let mut cancelled = false;
        if let Ok(mut map) = self.cancel_registry.lock() {
            if let Some(handle) = map.remove(key) {
                handle.cancel();
                cancelled = true;
            }
            if let Some(handle) = map.remove(bare) {
                handle.cancel();
                cancelled = true;
            }
            let playlist_key = format!("playlist:{bare}");
            if let Some(handle) = map.remove(&playlist_key) {
                handle.cancel();
                cancelled = true;
            }
        }
        cancelled
    }

    /// Acquires an async mutex lock for a specific playlist to serialize concurrent mutations
    /// and prevent race conditions or 500 backend collisions when rapid toggling occurs.
    pub async fn playlist_lock(&self, playlist_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let bare = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let mut locks = self.playlist_locks.lock().await;
        if locks.len() >= 128 {
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        locks
            .entry(bare.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// Acquires an async mutex lock for deduplicating concurrent full-playlist reads.
    pub async fn playlist_fetch_lock(&self, playlist_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let bare = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let mut locks = self.playlist_fetch_locks.lock().await;
        if locks.len() >= 128 {
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        locks
            .entry(bare.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    pub(super) async fn post(&self, url: String, body: Value, lang: &str) -> Result<Value, String> {
        let (hl, gl) = locale(lang);
        let client =
            json!({"clientName": "WEB_REMIX", "clientVersion": self.version, "hl": hl, "gl": gl});
        self.send_with_retries(url, body, client, None, true, 3)
            .await
    }

    /// Sends a single non-idempotent POST request without automatic retries so a transient
    /// post-commit HTTP 500 or socket drop can never duplicate playlist insertions or creations.
    async fn post_once(&self, url: String, body: Value, lang: &str) -> Result<Value, String> {
        let (hl, gl) = locale(lang);
        let client =
            json!({"clientName": "WEB_REMIX", "clientVersion": self.version, "hl": hl, "gl": gl});
        self.send_with_retries(url, body, client, None, true, 0)
            .await
    }

    /// Sends a request as the given client. `authed` adds the signed-in account's credentials.
    /// Automatically retries up to 3 times with 200ms, 400ms, 800ms jittered backoff on transient
    /// errors (HTTP 500, 503, 429, 502, 504, connection reset, timeouts).
    pub(super) async fn send(
        &self,
        url: String,
        body: Value,
        client: Value,
        agent: Option<&str>,
        authed: bool,
    ) -> Result<Value, String> {
        self.send_with_retries(url, body, client, agent, authed, 3)
            .await
    }

    async fn send_with_retries(
        &self,
        url: String,
        mut body: Value,
        client: Value,
        agent: Option<&str>,
        authed: bool,
        max_retries: usize,
    ) -> Result<Value, String> {
        body["context"] = json!({ "client": client });

        let mut last_error = "network".to_owned();

        for attempt in 0..=max_retries {
            let mut request = self
                .http
                .post(&url)
                .header(header::ORIGIN, ORIGIN)
                .header(header::REFERER, format!("{ORIGIN}/"))
                .json(&body);
            if let Some(agent) = agent {
                request = request.header(header::USER_AGENT, agent);
            }
            if let Some((cookie, authorization)) = self.auth.request_headers().filter(|_| authed) {
                request = request
                    .header(header::COOKIE, cookie)
                    .header(header::AUTHORIZATION, authorization)
                    .header("X-Goog-AuthUser", self.auth.authuser())
                    .header("X-Origin", ORIGIN);
                if let Some(pid) = self.auth.page_id() {
                    request = request.header("X-Goog-PageId", pid);
                }
            }

            let response = match request.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    let is_transient = is_transient_network_error(&e);
                    if is_transient && attempt < max_retries {
                        let delay = retry_backoff(attempt);
                        log::warn!(
                            "YouTube Music transient network error (attempt {}/{}): {}; retrying in {:?}...",
                            attempt + 1,
                            max_retries + 1,
                            e.without_url(),
                            delay
                        );
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!("YouTube Music request failed: {}", e.without_url());
                    return Err("network".to_owned());
                }
            };

            let status = response.status();
            if is_transient_status(status) && attempt < max_retries {
                let delay = retry_backoff(attempt);
                log::warn!(
                    "YouTube Music answered {status} (attempt {}/{}): retrying in {:?}...",
                    attempt + 1,
                    max_retries + 1,
                    delay
                );
                tokio::time::sleep(delay).await;
                continue;
            }

            if !status.is_success() {
                log::warn!("YouTube Music answered {status}");
                last_error = map_status_error(status);
                return Err(last_error);
            }

            match response.json::<Value>().await {
                Ok(val) => return Ok(val),
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    let is_transient = e.is_timeout()
                        || err_str.contains("connection reset")
                        || err_str.contains("connection closed")
                        || err_str.contains("broken pipe");
                    if is_transient && attempt < max_retries {
                        let delay = retry_backoff(attempt);
                        log::warn!(
                            "YouTube Music payload stream dropped (attempt {}/{}): {}; retrying in {:?}...",
                            attempt + 1,
                            max_retries + 1,
                            e.without_url(),
                            delay
                        );
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!("YouTube Music answer unreadable: {}", e.without_url());
                    return Err("unreadable".to_owned());
                }
            }
        }

        Err(last_error)
    }

    /// Pre-serializes the client context payload bytes for continuation requests once.
    pub fn continuation_body(&self, lang: &str) -> Bytes {
        let (hl, gl) = locale(lang);
        let client = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": self.version,
                    "hl": hl,
                    "gl": gl,
                }
            }
        });
        serde_json::to_vec(&client).unwrap_or_default().into()
    }

    /// Sends a continuation request reusing pre-serialized context body bytes and writing the
    /// response directly into a caller-provided reusable byte buffer. Retries up to 3 times with
    /// 200ms, 400ms, 800ms jittered backoff on transient errors.
    pub async fn send_raw_continuation(
        &self,
        url: &str,
        body: &Bytes,
        buf: &mut Vec<u8>,
    ) -> Result<(), String> {
        const MAX_RETRIES: usize = 3;
        let mut last_error = "network".to_owned();

        for attempt in 0..=MAX_RETRIES {
            let mut request = self
                .http
                .post(url)
                .header(header::ORIGIN, ORIGIN)
                .header(header::REFERER, "https://music.youtube.com/")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::CONNECTION, "keep-alive")
                .body(body.clone());

            if let Some((cookie, authorization)) = self.auth.request_headers() {
                request = request
                    .header(header::COOKIE, cookie)
                    .header(header::AUTHORIZATION, authorization)
                    .header("X-Goog-AuthUser", self.auth.authuser())
                    .header("X-Origin", ORIGIN);
                if let Some(pid) = self.auth.page_id() {
                    request = request.header("X-Goog-PageId", pid);
                }
            }

            let response = match request.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    let is_transient = is_transient_network_error(&e);
                    if is_transient && attempt < MAX_RETRIES {
                        let delay = retry_backoff(attempt);
                        log::warn!(
                            "YouTube Music raw continuation transient network error (attempt {}/{}): {}; retrying in {:?}...",
                            attempt + 1,
                            MAX_RETRIES + 1,
                            e.without_url(),
                            delay
                        );
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!(
                        "YouTube Music raw continuation request failed: {}",
                        e.without_url()
                    );
                    return Err("network".to_owned());
                }
            };

            let status = response.status();
            if is_transient_status(status) && attempt < MAX_RETRIES {
                let delay = retry_backoff(attempt);
                log::warn!(
                    "YouTube Music answered {status} on continuation (attempt {}/{}): retrying in {:?}...",
                    attempt + 1,
                    MAX_RETRIES + 1,
                    delay
                );
                tokio::time::sleep(delay).await;
                continue;
            }

            if !status.is_success() {
                log::warn!("YouTube Music answered {status} on continuation");
                last_error = map_status_error(status);
                return Err(last_error);
            }

            buf.clear();
            let mut stream = response;
            let mut stream_ok = true;
            loop {
                match stream.chunk().await {
                    Ok(Some(chunk)) => buf.extend_from_slice(&chunk),
                    Ok(None) => break,
                    Err(e) => {
                        log::warn!(
                            "YouTube Music continuation stream read failed: {}",
                            e.without_url()
                        );
                        stream_ok = false;
                        break;
                    }
                }
            }

            if !stream_ok {
                if attempt < MAX_RETRIES {
                    let delay = retry_backoff(attempt);
                    log::warn!(
                        "YouTube Music continuation stream read aborted (attempt {}/{}): retrying in {:?}...",
                        attempt + 1,
                        MAX_RETRIES + 1,
                        delay
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                return Err("unreadable".to_owned());
            }

            return Ok(());
        }

        Err(last_error)
    }

    /// The account menu of the signed-in user (name, picture, plan links).
    pub async fn account_menu(&self) -> Result<Value, String> {
        self.call("account/account_menu", json!({}), "en").await
    }

    /// The Google account identity switcher payload (`account/accounts_list`), which includes
    /// `googleAccountHeaderRenderer` carrying the user's Google Account full name (`Prénom Nom`).
    pub async fn accounts_list(&self) -> Result<Value, String> {
        self.call(
            "account/accounts_list",
            json!({ "callCircumstance": 2 }),
            "en",
        )
        .await
    }

    /// The id to play to see a track as a video: itself when it already is one, the clip YouTube
    /// Music links to it, or else the best match among the videos a search finds (the answer for a
    /// song does not always carry its clip). None when the song has no clip.
    pub async fn video_of(&self, id: &str) -> Result<Option<String>, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), "en")
            .await?;
        let Some(played) = parse::played(&next) else {
            return Ok(None);
        };
        if played.clip {
            return Ok(Some(played.id).filter(|v| valid_id(v)));
        }
        if let Some(clip) = played.counterpart.as_ref().filter(|v| valid_id(v)) {
            return Ok(Some(clip.clone()));
        }
        let query: String = format!("{} {}", played.title, played.artist)
            .chars()
            .take(MAX_QUERY)
            .collect();
        let found = self
            .call(
                "search",
                json!({"query": query.trim(), "params": VIDEOS_ONLY}),
                "en",
            )
            .await?;
        Ok(parse::pick_clip(&played, &parse::search(&found).entries).filter(|v| valid_id(v)))
    }

    /// Resolves the audio/video counterpart `videoId` if YouTube Music pairs this track with an
    /// alternate version (e.g. ATV audio-only track vs OMV music video).
    pub async fn counterpart_of(&self, id: &str) -> Result<Option<String>, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), "en")
            .await?;
        let Some(played) = parse::played(&next) else {
            return Ok(None);
        };
        if let Some(cp) = played.counterpart.filter(|v| valid_id(v) && v != id) {
            return Ok(Some(cp));
        }
        if played.id != id && valid_id(&played.id) {
            return Ok(Some(played.id));
        }
        Ok(None)
    }

    pub(super) async fn call(
        &self,
        endpoint: &str,
        body: Value,
        lang: &str,
    ) -> Result<Value, String> {
        self.post(format!("{API}/{endpoint}?prettyPrint=false"), body, lang)
            .await
    }

    pub(super) async fn call_once(
        &self,
        endpoint: &str,
        body: Value,
        lang: &str,
    ) -> Result<Value, String> {
        self.post_once(format!("{API}/{endpoint}?prettyPrint=false"), body, lang)
            .await
    }
}
