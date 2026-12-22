//! Pure-Rust HTTP/2 YouTube Music InnerTube transport, decoupled authentication trait,
//! transient retry policy, cooperative cancellation registry, and per-playlist async locks.
//!
//! Invariants:
//! - Authentication is injected via [`YtmAuthProvider`] so `ytm` has zero circular dependency on
//!   `auth` or `offline`.
//! - Credentials (`Cookie`, `Authorization`, `X-Goog-AuthUser`, `X-Goog-PageId`) are attached only
//!   when `authed` is enabled; unauthenticated `IOS_MUSIC` requests never receive session cookies.
//! - Non-idempotent mutations (`playlist/create`, `ACTION_ADD_VIDEO`) use [`YtmClient::call_once`]
//!   with `0` retries so post-commit network drops cannot create duplicates.
//! - [`YtmClient::playlist_lock`] and [`YtmClient::playlist_fetch_lock`] strip any leading `"VL"`
//!   prefix so prefixed and bare playlist IDs contend on the same lock.

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{header, Client};
use serde_json::{json, Value};

use super::cache::PageCacheState;
pub use super::cancel::{CancelGuard, CancelHandle};

pub const DEFAULT_API_BASE: &str = "https://music.youtube.com/youtubei/v1";
pub const ORIGIN: &str = "https://music.youtube.com";
pub const WEB_REMIX_CLIENT_NAME_HEADER: &str = "67";
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0";
pub(super) const DEFAULT_LRCLIB_BASE: &str = "https://lrclib.net";
pub(super) const MAX_QUERY: usize = 200;

/// Signed YouTube Music session headers attached to authenticated `WEB_REMIX` InnerTube calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YtmAuthHeaders {
    pub cookie: String,
    pub authorization: String,
    pub authuser: String,
    pub page_id: Option<String>,
}

/// Decoupled session provider implemented by `auth::AuthStore` without circular dependencies.
pub trait YtmAuthProvider: Send + Sync {
    fn auth_headers(&self) -> Option<YtmAuthHeaders>;
    fn account_epoch(&self) -> u64;
}

/// Default anonymous auth provider yielding unauthenticated requests and constant epoch `0`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AnonymousAuthProvider;

impl YtmAuthProvider for AnonymousAuthProvider {
    fn auth_headers(&self) -> Option<YtmAuthHeaders> {
        None
    }

    fn account_epoch(&self) -> u64 {
        0
    }
}

/// Shared pure-Rust HTTP/2 YouTube Music InnerTube client with bounded LRU+TTL caching,
/// per-playlist mutation/fetch serialization, and synced lyrics cascade support.
pub struct YtmClient {
    pub(super) http: Client,
    pub(super) api_base: String,
    pub(super) origin_base: String,
    pub(super) lrclib_base: String,
    /// Web client version string (`1.YYYYMMDD.01.00`).
    pub(super) version: String,
    /// Decoupled auth header + account epoch provider.
    pub(super) auth: Arc<dyn YtmAuthProvider>,
    /// Bounded LRU+TTL in-memory page cache paired with the observed account epoch.
    pub(super) page_cache: Mutex<PageCacheState>,
    /// Monotonic epoch incremented on playlist edits, cache clears, and account switches.
    pub(super) playlist_snapshot_epoch: AtomicU64,
    /// Per-playlist async mutex locks serializing concurrent mutations.
    playlist_locks: tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Per-playlist async mutex locks deduplicating concurrent full-playlist reads.
    playlist_fetch_locks: tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Registry of active cancellation handles for interruptible continuation chains.
    pub(super) cancel_registry: Mutex<HashMap<String, Arc<CancelHandle>>>,
    /// Captured YouTube Music `FEmusic_home` mood chip `browseEndpoint.params` tokens.
    pub(super) mood_chip_params: Mutex<HashMap<String, String>>,
}

/// Maps UI language code to InnerTube `(hl, gl)`.
pub fn locale(lang: &str) -> (&'static str, &'static str) {
    if lang == "fr" {
        ("fr", "FR")
    } else {
        ("en", "US")
    }
}

/// Validates a YouTube/InnerTube identifier (`[A-Za-z0-9_-]{1,128}`).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Strips repeated leading `"VL"` prefixes from a playlist or browse identifier.
pub fn strip_vl_prefix(mut id: &str) -> &str {
    while let Some(rest) = id.strip_prefix("VL") {
        id = rest;
    }
    id
}

/// Returns `true` when `bare_id` (already stripped of `"VL"`) is a playlist-backed YouTube ID
/// that InnerTube `browse` requires to be prefixed with `"VL"`.
pub fn is_playlist_backed_id(bare_id: &str) -> bool {
    bare_id.starts_with("PL")
        || bare_id.starts_with("OLAK")
        || bare_id.starts_with("RD")
        || bare_id.starts_with("UU")
        || bare_id.starts_with("LL")
        || matches!(bare_id, "LM" | "SE" | "WL")
}

fn is_direct_browse_id(bare_id: &str) -> bool {
    bare_id.starts_with("MPREb_")
        || bare_id.starts_with("MPSP")
        || bare_id.starts_with("FEmusic_")
        || bare_id.starts_with("UC")
}

/// Resolves the canonical InnerTube `browseId` for a page kind and normalized ID.
pub fn page_browse_id(kind: &str, normalized_id: &str) -> Result<String, String> {
    match kind {
        "profile"
            if normalized_id.starts_with("UC")
                && normalized_id.len() == 24
                && valid_id(normalized_id) =>
        {
            Ok(normalized_id.to_owned())
        }
        "profile" => Err("invalid profile id".into()),
        "artist" => {
            if !valid_id(normalized_id) {
                return Err("invalid id".into());
            }
            Ok(normalized_id.to_owned())
        }
        "album" | "playlist" | "podcast" => {
            let bare = strip_vl_prefix(normalized_id);
            if !valid_id(bare) {
                return Err("invalid id".into());
            }
            if is_direct_browse_id(bare) {
                Ok(bare.to_owned())
            } else if kind == "album" {
                if is_playlist_backed_id(bare) {
                    Ok(format!("VL{bare}"))
                } else {
                    Ok(bare.to_owned())
                }
            } else {
                Ok(format!("VL{bare}"))
            }
        }
        _ => Err("unknown page kind".into()),
    }
}

/// Validates a base64 / percent-encoded InnerTube continuation token.
pub fn valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 4096
        && token.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'%' | b'_' | b'-' | b'=' | b'+' | b'/' | b'.' | b':')
        })
}

/// Formats a UTC timestamp (`seconds` since Unix epoch) as compact `YYYYMMDD`.
pub(super) fn utc_date_compact_from_secs(unix_secs: u64) -> String {
    // Howard Hinnant's civil-from-days algorithm (exact Gregorian calendar conversion).
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}{m:02}{d:02}")
}

fn utc_date_compact() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_date_compact_from_secs(secs)
}

/// Returns jittered exponential backoff for retrying transient failures:
/// - attempt 0: 200ms..=250ms
/// - attempt 1: 400ms..=500ms
/// - attempt 2+: 800ms..=1000ms
pub(super) fn retry_backoff(attempt: usize) -> Duration {
    let base_ms = match attempt {
        0 => 200,
        1 => 400,
        _ => 800,
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let jitter_ms = nanos % (base_ms / 4 + 1);
    Duration::from_millis(base_ms + jitter_ms)
}

/// Identifies transient HTTP status codes eligible for automatic backoff retry.
pub(super) fn is_transient_status(status: reqwest::StatusCode) -> bool {
    matches!(
        status,
        reqwest::StatusCode::INTERNAL_SERVER_ERROR
            | reqwest::StatusCode::SERVICE_UNAVAILABLE
            | reqwest::StatusCode::TOO_MANY_REQUESTS
            | reqwest::StatusCode::BAD_GATEWAY
            | reqwest::StatusCode::GATEWAY_TIMEOUT
    )
}

fn is_transient_network_error(e: &reqwest::Error) -> bool {
    let err_str = e.to_string().to_ascii_lowercase();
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
        500 | 502 | 503 | 504 => "service_unavailable".to_owned(),
        429 => "rate_limited".to_owned(),
        401 | 403 => "auth_required".to_owned(),
        404 => "not_found".to_owned(),
        code => format!("http {code}"),
    }
}

fn build_http_client() -> Client {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(60))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(10)
        .http2_adaptive_window(true)
        .http2_keep_alive_interval(Duration::from_secs(15))
        .http2_keep_alive_timeout(Duration::from_secs(5))
        .http2_keep_alive_while_idle(true)
        .gzip(true)
        .brotli(true)
        .zstd(true)
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .build()
        .unwrap_or_else(|e| {
            log::error!(
                "YtmClient HTTP builder failed ({e}); falling back to default reqwest::Client"
            );
            Client::new()
        })
}

impl YtmClient {
    /// Creates a new HTTP/2 YouTube Music InnerTube client backed by `auth`.
    pub fn new(auth: Arc<dyn YtmAuthProvider>) -> Self {
        Self::with_endpoints(auth, DEFAULT_API_BASE, ORIGIN, DEFAULT_LRCLIB_BASE)
    }

    /// Creates an anonymous (unauthenticated) client for public browsing and search.
    pub fn anonymous() -> Self {
        Self::new(Arc::new(AnonymousAuthProvider))
    }

    /// Creates a client targeting custom base URLs (used for integration tests and mocks).
    pub(crate) fn with_endpoints(
        auth: Arc<dyn YtmAuthProvider>,
        api_base: impl Into<String>,
        origin_base: impl Into<String>,
        lrclib_base: impl Into<String>,
    ) -> Self {
        let initial_epoch = auth.account_epoch();
        let today = utc_date_compact();
        Self {
            http: build_http_client(),
            api_base: api_base.into().trim_end_matches('/').to_owned(),
            origin_base: origin_base.into().trim_end_matches('/').to_owned(),
            lrclib_base: lrclib_base.into().trim_end_matches('/').to_owned(),
            version: format!("1.{today}.01.00"),
            auth,
            page_cache: Mutex::new(PageCacheState::new(initial_epoch)),
            playlist_snapshot_epoch: AtomicU64::new(0),
            playlist_locks: tokio::sync::Mutex::new(HashMap::new()),
            playlist_fetch_locks: tokio::sync::Mutex::new(HashMap::new()),
            cancel_registry: Mutex::new(HashMap::new()),
            mood_chip_params: Mutex::new(HashMap::new()),
        }
    }

    /// Registers cancellation keys for a task, cancelling any prior task under the same key.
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
            handle.clone(),
            CancelGuard {
                ytm: self,
                handle,
                keys: keys.to_vec(),
            },
        )
    }

    /// Signals cancellation for all operations registered under `key` (including `VL`-normalized variants).
    pub fn cancel(&self, key: &str) -> bool {
        let bare = strip_vl_prefix(key);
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

    /// Acquires the per-playlist async lock serializing concurrent mutations.
    pub async fn playlist_lock(&self, playlist_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let bare = strip_vl_prefix(playlist_id);
        let mut locks = self.playlist_locks.lock().await;
        if locks.len() >= 128 {
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        locks
            .entry(bare.to_owned())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// Acquires the per-playlist async lock deduplicating concurrent full-playlist reads.
    pub async fn playlist_fetch_lock(&self, playlist_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let bare = strip_vl_prefix(playlist_id);
        let mut locks = self.playlist_fetch_locks.lock().await;
        if locks.len() >= 128 {
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        locks
            .entry(bare.to_owned())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    pub(super) fn attach_web_remix_headers(
        &self,
        mut request: reqwest::RequestBuilder,
        authed: bool,
    ) -> reqwest::RequestBuilder {
        request = request
            .header("X-Origin", ORIGIN)
            .header("X-YouTube-Client-Name", WEB_REMIX_CLIENT_NAME_HEADER)
            .header("X-YouTube-Client-Version", &self.version);
        if authed {
            if let Some(h) = self.auth.auth_headers() {
                request = request
                    .header(header::COOKIE, h.cookie)
                    .header(header::AUTHORIZATION, h.authorization)
                    .header("X-Goog-AuthUser", h.authuser);
                if let Some(pid) = h.page_id.filter(|s| !s.is_empty()) {
                    request = request.header("X-Goog-PageId", pid);
                }
            }
        }
        request
    }

    pub(super) async fn post(&self, url: String, body: Value, lang: &str) -> Result<Value, String> {
        let (hl, gl) = locale(lang);
        let client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": self.version,
            "hl": hl,
            "gl": gl
        });
        self.send_with_retries(url, body, client, None, true, 3)
            .await
    }

    /// Sends a single non-idempotent POST request (`0` retries) so a transient post-commit
    /// error can never duplicate playlist creations or track insertions.
    async fn post_once(&self, url: String, body: Value, lang: &str) -> Result<Value, String> {
        let (hl, gl) = locale(lang);
        let client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": self.version,
            "hl": hl,
            "gl": gl
        });
        self.send_with_retries(url, body, client, None, true, 0)
            .await
    }

    /// Sends a request impersonating `client` with up to 3 transient retries.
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
        let is_web_remix = client.get("clientName").and_then(Value::as_str) == Some("WEB_REMIX");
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
            if is_web_remix {
                request = self.attach_web_remix_headers(request, authed);
            } else if authed {
                if let Some(h) = self.auth.auth_headers() {
                    request = request
                        .header(header::COOKIE, h.cookie)
                        .header(header::AUTHORIZATION, h.authorization)
                        .header("X-Goog-AuthUser", h.authuser)
                        .header("X-Origin", ORIGIN);
                    if let Some(pid) = h.page_id.filter(|s| !s.is_empty()) {
                        request = request.header("X-Goog-PageId", pid);
                    }
                }
            }

            let response = match request.send().await {
                Ok(resp) => resp,
                Err(e) => {
                    if is_transient_network_error(&e) && attempt < max_retries {
                        let delay = retry_backoff(attempt);
                        log::warn!("YTM network error ({}/{}): {}; retry in {delay:?}", attempt + 1, max_retries + 1, e.without_url());
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!("YTM request failed: {}", e.without_url());
                    return Err("network".to_owned());
                }
            };

            let status = response.status();
            if is_transient_status(status) && attempt < max_retries {
                let delay = retry_backoff(attempt);
                log::warn!("YTM HTTP {status} ({}/{}); retry in {delay:?}", attempt + 1, max_retries + 1);
                tokio::time::sleep(delay).await;
                continue;
            }
            if !status.is_success() {
                log::warn!("YTM answered {status}");
                last_error = map_status_error(status);
                return Err(last_error);
            }

            match response.json::<Value>().await {
                Ok(val) => return Ok(val),
                Err(e) => {
                    if is_transient_network_error(&e) && attempt < max_retries {
                        let delay = retry_backoff(attempt);
                        log::warn!("YTM body stream error ({}/{}): {}; retry in {delay:?}", attempt + 1, max_retries + 1, e.without_url());
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!("YTM answer unreadable: {}", e.without_url());
                    return Err("unreadable".to_owned());
                }
            }
        }
        Err(last_error)
    }

    /// Pre-serializes the `WEB_REMIX` context body bytes once for paginated continuation chains.
    pub fn continuation_body(&self, lang: &str) -> Vec<u8> {
        let (hl, gl) = locale(lang);
        let client = json!({
            "context": {
                "client": { "clientName": "WEB_REMIX", "clientVersion": self.version, "hl": hl, "gl": gl }
            }
        });
        serde_json::to_vec(&client).unwrap_or_default()
    }

    /// Sends a continuation request reusing pre-serialized context bytes and a caller buffer.
    pub async fn send_raw_continuation(
        &self,
        url: &str,
        body: &[u8],
        buf: &mut Vec<u8>,
    ) -> Result<(), String> {
        const MAX_RETRIES: usize = 3;
        let mut last_error = "network".to_owned();

        for attempt in 0..=MAX_RETRIES {
            let base = self
                .http
                .post(url)
                .header(header::ORIGIN, ORIGIN)
                .header(header::REFERER, format!("{ORIGIN}/"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::CONNECTION, "keep-alive")
                .body(body.to_vec());
            let response = match self.attach_web_remix_headers(base, true).send().await {
                Ok(resp) => resp,
                Err(e) => {
                    if is_transient_network_error(&e) && attempt < MAX_RETRIES {
                        let delay = retry_backoff(attempt);
                        log::warn!("YTM continuation error ({}/{}): {}; retry in {delay:?}", attempt + 1, MAX_RETRIES + 1, e.without_url());
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    log::warn!("YTM continuation failed: {}", e.without_url());
                    return Err("network".to_owned());
                }
            };

            let status = response.status();
            if is_transient_status(status) && attempt < MAX_RETRIES {
                let delay = retry_backoff(attempt);
                log::warn!("YTM continuation HTTP {status} ({}/{}); retry in {delay:?}", attempt + 1, MAX_RETRIES + 1);
                tokio::time::sleep(delay).await;
                continue;
            }
            if !status.is_success() {
                log::warn!("YTM continuation answered {status}");
                last_error = map_status_error(status);
                return Err(last_error);
            }

            buf.clear();
            let mut stream = response;
            let mut stream_ok = true;
            while let Some(chunk_res) = match stream.chunk().await {
                Ok(Some(chunk)) => Some(Ok(chunk)),
                Ok(None) => None,
                Err(e) => Some(Err(e)),
            } {
                match chunk_res {
                    Ok(chunk) => buf.extend_from_slice(&chunk),
                    Err(e) => {
                        log::warn!("YTM continuation stream failed: {}", e.without_url());
                        stream_ok = false;
                        break;
                    }
                }
            }
            if !stream_ok {
                if attempt < MAX_RETRIES {
                    tokio::time::sleep(retry_backoff(attempt)).await;
                    continue;
                }
                return Err("unreadable".to_owned());
            }
            return Ok(());
        }
        Err(last_error)
    }

    /// Calls an InnerTube endpoint with transient retries (up to 3 retries).
    pub async fn call(&self, endpoint: &str, body: Value, lang: &str) -> Result<Value, String> {
        self.post(
            format!("{}/{endpoint}?prettyPrint=false", self.api_base),
            body,
            lang,
        )
        .await
    }

    /// Calls a non-idempotent InnerTube endpoint strictly once (`0` retries).
    pub async fn call_once(
        &self,
        endpoint: &str,
        body: Value,
        lang: &str,
    ) -> Result<Value, String> {
        self.post_once(
            format!("{}/{endpoint}?prettyPrint=false", self.api_base),
            body,
            lang,
        )
        .await
    }

    /// Fetches the signed-in user's account menu (`account/account_menu`).
    pub async fn account_menu(&self) -> Result<Value, String> {
        self.call("account/account_menu", json!({}), "en").await
    }

    /// Fetches the Google account identity switcher payload (`account/accounts_list`).
    pub async fn accounts_list(&self) -> Result<Value, String> {
        self.call(
            "account/accounts_list",
            json!({ "callCircumstance": 2 }),
            "en",
        )
        .await
    }
}
