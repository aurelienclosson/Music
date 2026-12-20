//! Pure-Rust native YouTube Music stream resolver (`WEB_REMIX` + `ANDROID_VR` failover)
//! backed directly by the in-process `oxc_parser` + QuickJS-NG [`JsChallengeSolver`].
//!
//! Zero Tauri, zero WebView/WebWorker, and zero external `deno`/`yt-dlp` subprocesses:
//! - Bootstraps player configuration from `https://music.youtube.com/` (falling back to
//!   `https://www.youtube.com/iframe_api`), extracts `sts`, `player_path`, and `visitor_data`,
//!   and loads `base.js` into [`JsChallengeSolver`] under a 20-minute TTL and bounded timeout.
//! - Resolves audio (`resolve_audio`) and video (`resolve_video`) with 10-minute per-track
//!   `WEB_REMIX` <-> `ANDROID_VR` failover via [`choose_client_order`] and single stale-session
//!   reloads when YouTube returns `UNPLAYABLE` + `"reload"`.
//! - Sends watch-history tracking pings (`register_playback`) exclusively over an SSRF-validated,
//!   HTTPS-only, zero-redirect `reqwest::Client` pinned to `youtube.com` / `*.youtube.com`.
//! - Never logs track IDs, cookies, or signed media URLs.

use std::collections::HashMap;
use std::sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::{header, Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex as AsyncMutex;

use crate::audio::Quality;
use crate::auth::{AuthStore, SignedAuthHeaders, YTM_WEB_USER_AGENT};

use super::formats::{
    best_audio, best_video_with_ceiling, between, build_mobile_player_request, choose_client_order,
    format_playability_error, needs_session_reload, number_after, parse_config,
    parse_iframe_api_player_path, playability_issue, playback_ping_url, player_id, query_value,
    random_cpn, read_format, with_params, ClientTrackState, Format, PageConfig, StreamClient,
    CLIENT_PREFS_MAX, CLIENT_PREFS_TTL, MOBILE_CLIENT_VERSION, MOBILE_USER_AGENT,
};
use super::js_solver::{JsChallengeSolver, SolverError};

const ORIGIN: &str = "https://music.youtube.com";
const PLAYER_API: &str = "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";
const IFRAME_API_URL: &str = "https://www.youtube.com/iframe_api";
const SESSION_TTL: Duration = Duration::from_secs(20 * 60);
const SOLVER_TIMEOUT: Duration = Duration::from_secs(8);
const DEFAULT_STREAM_LIFETIME_SECS: u64 = 2 * 3600;
const FRESHNESS_MARGIN_SECS: u64 = 300;

/// Authentication header provider decoupled from concrete storage for testability and FFI wiring.
pub trait StreamAuthProvider: Send + Sync {
    /// Returns fresh `SAPISIDHASH`-signed credentials when signed in, or `None` when signed out.
    fn signed_auth_headers(&self) -> Option<SignedAuthHeaders>;
}

impl StreamAuthProvider for AuthStore {
    fn signed_auth_headers(&self) -> Option<SignedAuthHeaders> {
        self.request_headers()
    }
}

/// Resolved playable audio stream URL with browser User-Agent, Unix expiry timestamp, and optional
/// SSRF-validated watch-history tracking ping URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAudioStream {
    pub url: String,
    pub user_agent: String,
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ping_url: Option<String>,
}

impl ResolvedAudioStream {
    /// Returns `true` when the stream URL has at least 5 minutes remaining before expiry.
    pub fn is_fresh(&self) -> bool {
        self.expires_at > now_unix_secs().saturating_add(FRESHNESS_MARGIN_SECS)
    }
}

/// Resolved playable video clip streams (picture plus optional adaptive audio track),
/// paired User-Agent, and optional SSRF-validated watch-history tracking ping URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVideoStream {
    pub video_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_url: Option<String>,
    pub user_agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ping_url: Option<String>,
}

#[derive(Clone)]
struct PlayerSession {
    client_version: String,
    visitor_data: String,
    player_id: String,
    sts: u64,
    code: Arc<String>,
    at: Instant,
    epoch: u64,
}

/// Shared pure-Rust InnerTube stream resolver using `oxc_parser` + QuickJS-NG [`JsChallengeSolver`].
pub struct InnerTubeStreamResolver {
    http: Client,
    tracking_http: Option<Client>,
    auth: Arc<dyn StreamAuthProvider>,
    solver: Arc<JsChallengeSolver>,
    session: AsyncMutex<Option<PlayerSession>>,
    epoch: AtomicU64,
    client_prefs: Mutex<HashMap<String, ClientTrackState>>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Extracts the Unix expiry timestamp from a signed media stream URL's `expire` query parameter.
pub fn stream_expiry_unix(url: &str) -> Option<u64> {
    url::Url::parse(url).ok()?.query_pairs().find(|(k, _)| k == "expire")?.1.parse().ok()
}

fn is_valid_track_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_transient_network_err(err: &reqwest::Error) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    err.is_timeout() || err.is_connect() || lower.contains("connection reset")
        || lower.contains("connection closed") || lower.contains("broken pipe") || lower.contains("10054")
}

fn is_transient_http_status(status: StatusCode) -> bool {
    matches!(status, StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT | StatusCode::TOO_MANY_REQUESTS)
}

fn build_http_client() -> Client {
    Client::builder()
        .user_agent(YTM_WEB_USER_AGENT)
        .https_only(true)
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
        .unwrap_or_else(|_| Client::new())
}

fn build_tracking_http_client() -> Option<Client> {
    // History pings carry signed user cookies: fail closed and never follow redirects.
    Client::builder()
        .user_agent(YTM_WEB_USER_AGENT)
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(2)
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .build()
        .map_err(|e| log::warn!("history tracking client unavailable: {}", e.without_url()))
        .ok()
}

fn build_ping_url(response: &Value, client_name: &str, client_version: &str) -> Option<String> {
    response
        .pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl")
        .and_then(Value::as_str)
        .filter(|u| playback_ping_url(u).is_some())
        .map(|base| with_params(base, &[("ver", "2"), ("c", client_name), ("cver", client_version), ("cpn", &random_cpn())]))
}

fn compute_expires_at(response: &Value, resolved_url: &str) -> u64 {
    response
        .pointer("/streamingData/expiresInSeconds")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|secs| now_unix_secs().saturating_add(secs))
        .or_else(|| stream_expiry_unix(resolved_url))
        .unwrap_or_else(|| now_unix_secs().saturating_add(DEFAULT_STREAM_LIFETIME_SECS))
}

impl InnerTubeStreamResolver {
    /// Creates a stream resolver backed by [`AuthStore`] and a fresh warm [`JsChallengeSolver`].
    pub fn new(auth: Arc<AuthStore>) -> Self { Self::with_auth_provider(auth) }

    /// Creates a stream resolver using a custom [`StreamAuthProvider`].
    pub fn with_auth_provider(auth: Arc<dyn StreamAuthProvider>) -> Self {
        Self::with_components(auth, Arc::new(JsChallengeSolver::new()))
    }

    /// Creates a stream resolver sharing an externally managed [`JsChallengeSolver`].
    pub fn with_components(auth: Arc<dyn StreamAuthProvider>, solver: Arc<JsChallengeSolver>) -> Self {
        Self {
            http: build_http_client(),
            tracking_http: build_tracking_http_client(),
            auth,
            solver,
            session: AsyncMutex::new(None),
            epoch: AtomicU64::new(0),
            client_prefs: Mutex::new(HashMap::new()),
        }
    }

    pub fn solver(&self) -> &Arc<JsChallengeSolver> { &self.solver }

    fn signed_headers(&self) -> Result<SignedAuthHeaders, String> {
        self.auth.signed_auth_headers().ok_or_else(|| "signed out".to_owned())
    }

    /// Forgets cached sessions, solver workers, and per-track failover state on sign-out / switch.
    pub fn reset(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.solver.clear();
        if let Ok(mut slot) = self.session.try_lock() { *slot = None; }
        self.client_prefs.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Records a playback failure for `id`, flipping `WEB_REMIX` <-> `ANDROID_VR` for 10 minutes.
    pub fn note_playback_failure(&self, id: &str) {
        let mut prefs = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(entry) = prefs.get_mut(id) {
            entry.prefer_alternate = true;
            entry.updated_at = now;
        } else {
            Self::prune_client_prefs(&mut prefs, id);
            prefs.insert(id.to_owned(), ClientTrackState { last_used: StreamClient::WebRemix, prefer_alternate: true, updated_at: now });
        }
    }

    fn record_client_used(&self, id: &str, client: StreamClient) {
        let mut prefs = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_client_prefs(&mut prefs, id);
        prefs.insert(id.to_owned(), ClientTrackState { last_used: client, prefer_alternate: false, updated_at: Instant::now() });
    }

    fn prune_client_prefs(prefs: &mut HashMap<String, ClientTrackState>, incoming_id: &str) {
        if prefs.len() >= CLIENT_PREFS_MAX && !prefs.contains_key(incoming_id) {
            prefs.retain(|_, s| s.updated_at.elapsed() < CLIENT_PREFS_TTL);
            if prefs.len() >= CLIENT_PREFS_MAX {
                if let Some(oldest) = prefs.iter().min_by_key(|(_, s)| s.updated_at).map(|(k, _)| k.clone()) {
                    prefs.remove(&oldest);
                }
            }
        }
    }

    /// Pre-warms the `WEB_REMIX` session and QuickJS-NG player challenge solver before playback.
    pub async fn warm(&self) -> Result<(), String> {
        let started = Instant::now();
        self.ensure_session().await?;
        log::info!("native stream resolver ready in {} ms", started.elapsed().as_millis());
        Ok(())
    }

    async fn fetch_text_with_retries(&self, url: &str, cookie: Option<&str>, label: &str) -> Result<String, String> {
        for attempt in 0..3usize {
            let mut req = self.http.get(url);
            if let Some(c) = cookie { req = req.header(header::COOKIE, c); }
            match req.send().await {
                Ok(resp) if resp.status().is_success() => match resp.text().await {
                    Ok(text) => return Ok(text),
                    Err(_) if attempt + 1 < 3 => tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await,
                    Err(_) => return Err(format!("{label} body unreadable")),
                },
                Ok(resp) if is_transient_http_status(resp.status()) && attempt + 1 < 3 => {
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Ok(resp) => return Err(format!("{label} status {}", resp.status().as_u16())),
                Err(err) if is_transient_network_err(&err) && attempt + 1 < 3 => {
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Err(err) => return Err(format!("{label}: {}", err.without_url())),
            }
        }
        Err(format!("{label} fetch failed"))
    }

    async fn run_solver_bounded<T, F>(&self, op: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(Arc<JsChallengeSolver>) -> Result<T, SolverError> + Send + 'static,
    {
        if !JsChallengeSolver::is_available() {
            return Err("in-process JavaScript challenge solver unavailable".to_owned());
        }
        let solver = Arc::clone(&self.solver);
        match tokio::time::timeout(SOLVER_TIMEOUT, tokio::task::spawn_blocking(move || op(solver))).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(err))) => Err(err.to_string()),
            Ok(Err(join_err)) => Err(format!("solver task failed: {join_err}")),
            Err(_) => Err("in-process solver timed out".to_owned()),
        }
    }

    async fn load_player_bounded(&self, player_id: &str, code: &Arc<String>) -> Result<(), String> {
        let (owned_id, owned_code) = (player_id.to_owned(), Arc::clone(code));
        self.run_solver_bounded(move |solver| solver.load_player(&owned_id, &owned_code)).await
    }

    async fn solve_pair_bounded(&self, session: &PlayerSession, sig: Option<String>, n: Option<String>) -> Result<(Option<String>, Option<String>), String> {
        if sig.is_none() && n.is_none() { return Ok((None, None)); }
        let (pid, code) = (session.player_id.clone(), Arc::clone(&session.code));
        self.run_solver_bounded(move |solver| match solver.solve_pair(&pid, sig.as_deref(), n.as_deref()) {
            Ok(pair) => Ok(pair),
            Err(SolverError::UnknownPlayer(_)) => {
                solver.load_player(&pid, &code)?;
                solver.solve_pair(&pid, sig.as_deref(), n.as_deref())
            }
            Err(err) => Err(err),
        }).await
    }

    async fn make_session(&self, previous: Option<&PlayerSession>, epoch: u64) -> Result<PlayerSession, String> {
        let headers = self.signed_headers()?;
        if !JsChallengeSolver::is_available() {
            return Err("in-process JavaScript challenge solver unavailable".to_owned());
        }
        let page = self.fetch_text_with_retries(&format!("{ORIGIN}/"), Some(&headers.cookie), "page").await?;
        let (config, script_origin) = match parse_config(&page) {
            Some(cfg) => (cfg, ORIGIN),
            None => {
                log::warn!("music.youtube.com page config missing; falling back to youtube.com/iframe_api");
                let iframe_body = self.fetch_text_with_retries(IFRAME_API_URL, None, "iframe_api").await?;
                let player_path = parse_iframe_api_player_path(&iframe_body).ok_or("page not understood")?;
                let client_version = between(&page, "\"INNERTUBE_CONTEXT_CLIENT_VERSION\":\"", '"')
                    .filter(|s| !s.is_empty())
                    .unwrap_or("1.20261201.01.00")
                    .to_owned();
                let visitor_data = between(&page, "\"VISITOR_DATA\":\"", '"')
                    .map(|s| s.replace("\\u003d", "="))
                    .unwrap_or_default();
                (PageConfig { client_version, visitor_data, player_path }, "https://www.youtube.com")
            }
        };
        if !config.player_path.starts_with("/s/player/") {
            return Err("invalid player script path".to_owned());
        }
        let id = player_id(&config.player_path).ok_or("player script not found")?.to_owned();
        if let Some(old) = previous.filter(|s| s.player_id == id && self.solver.has_player(&id)) {
            return Ok(PlayerSession {
                client_version: config.client_version,
                visitor_data: config.visitor_data,
                at: Instant::now(),
                epoch,
                ..old.clone()
            });
        }
        let code = self.fetch_text_with_retries(&format!("{script_origin}{}", config.player_path), None, "player script").await?;
        let sts = number_after(&code, "signatureTimestamp")
            .or_else(|| number_after(&code, "sts"))
            .ok_or("signature timestamp not found")?;
        let code = Arc::new(code);
        self.load_player_bounded(&id, &code).await?;
        Ok(PlayerSession {
            client_version: config.client_version,
            visitor_data: config.visitor_data,
            player_id: id,
            sts,
            code,
            at: Instant::now(),
            epoch,
        })
    }

    async fn ensure_session(&self) -> Result<PlayerSession, String> {
        let mut slot = self.session.lock().await;
        let cur_epoch = self.epoch.load(Ordering::SeqCst);
        if let Some(session) = slot.as_ref().filter(|s| s.epoch == cur_epoch && s.at.elapsed() < SESSION_TTL) {
            return Ok(session.clone());
        }
        let fresh = self.make_session(slot.as_ref(), cur_epoch).await?;
        if self.epoch.load(Ordering::SeqCst) == cur_epoch {
            *slot = Some(fresh.clone());
        }
        Ok(fresh)
    }

    async fn invalidate_session(&self, epoch: u64) {
        let mut slot = self.session.lock().await;
        if slot.as_ref().is_some_and(|s| s.epoch == epoch) {
            *slot = None;
        }
    }

    async fn player_response(&self, id: &str, session: &PlayerSession) -> Result<Value, String> {
        let headers = self.signed_headers()?;
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": session.client_version,
            "hl": "en",
            "userAgent": YTM_WEB_USER_AGENT,
        });
        if !session.visitor_data.is_empty() {
            client["visitorData"] = json!(session.visitor_data);
        }
        let body = json!({
            "videoId": id,
            "context": { "client": client },
            "playbackContext": { "contentPlaybackContext": { "signatureTimestamp": session.sts } },
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        for attempt in 0..3usize {
            let mut req = self
                .http
                .post(PLAYER_API)
                .header(header::COOKIE, &headers.cookie)
                .header(header::AUTHORIZATION, &headers.authorization)
                .header(header::ORIGIN, ORIGIN)
                .header("X-Origin", ORIGIN)
                .header("X-Goog-AuthUser", &headers.authuser)
                .header("X-YouTube-Client-Name", "67")
                .header("X-YouTube-Client-Version", &session.client_version);
            if !session.visitor_data.is_empty() {
                req = req.header("X-Goog-Visitor-Id", &session.visitor_data);
            }
            if let Some(ref pid) = headers.page_id {
                req = req.header("X-Goog-PageId", pid);
            }
            let response = match req.json(&body).send().await {
                Ok(resp) => resp,
                Err(err) if is_transient_network_err(&err) && attempt + 1 < 3 => {
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                    continue;
                }
                Err(err) => return Err(format!("player request: {}", err.without_url())),
            };
            let status = response.status();
            if is_transient_http_status(status) && attempt + 1 < 3 {
                tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                continue;
            }
            if !status.is_success() {
                return Err(format!("player request answered {}", status.as_u16()));
            }
            match response.json::<Value>().await {
                Ok(val) => return Ok(val),
                Err(err) if is_transient_network_err(&err) && attempt + 1 < 3 => {
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Err(err) => return Err(format!("player answer: {}", err.without_url())),
            }
        }
        Err("player request failed".to_owned())
    }

    async fn fetch_web_player_with_reload(&self, id: &str, subject: &str) -> Result<(PlayerSession, Value), String> {
        let mut session = self.ensure_session().await?;
        let mut response = self.player_response(id, &session).await?;
        if let Some((status, reason)) = playability_issue(&response) {
            if needs_session_reload(status, reason.as_deref()) {
                self.invalidate_session(session.epoch).await;
                session = self.ensure_session().await?;
                response = self.player_response(id, &session).await?;
            }
        }
        if let Some((status, reason)) = playability_issue(&response) {
            return Err(format_playability_error(subject, status, reason.as_deref()));
        }
        Ok((session, response))
    }

    async fn mobile_player_response(&self, id: &str) -> Result<Value, String> {
        let _ = self.signed_headers()?;
        for attempt in 0..2usize {
            let resp = match build_mobile_player_request(&self.http, id).send().await {
                Ok(resp) => resp,
                Err(err) if is_transient_network_err(&err) && attempt == 0 => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                }
                Err(err) => return Err(format!("mobile player request: {}", err.without_url())),
            };
            let status = resp.status();
            if is_transient_http_status(status) && attempt == 0 {
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            }
            if !status.is_success() {
                return Err(format!("mobile player status {}", status.as_u16()));
            }
            return resp.json::<Value>().await.map_err(|e| format!("mobile player answer: {}", e.without_url()));
        }
        Err("mobile player request failed".to_owned())
    }

    async fn solve_format_url(&self, session: &PlayerSession, format: Format) -> Result<String, String> {
        let n = query_value(&format.url, "n");
        let (signature, solved_n) = self.solve_pair_bounded(session, format.signature.clone(), n).await?;
        let mut set: Vec<(&str, &str)> = Vec::new();
        if let Some(ref sig) = signature {
            set.push((&format.parameter, sig));
        }
        if let Some(ref solved) = solved_n {
            set.push(("n", solved));
        }
        Ok(with_params(&format.url, &set))
    }

    async fn resolve_web_remix_audio(&self, id: &str, quality: Quality) -> Result<ResolvedAudioStream, String> {
        let started = Instant::now();
        let (session, response) = self.fetch_web_player_with_reload(id, "track").await?;
        let format = best_audio(&response, quality).and_then(read_format).ok_or("no audio format")?;
        let url = self.solve_format_url(&session, format).await?;
        let expires_at = compute_expires_at(&response, &url);
        let ping_url = build_ping_url(&response, "WEB_REMIX", &session.client_version);
        log::info!("audio stream resolved in {} ms (WEB_REMIX)", started.elapsed().as_millis());
        Ok(ResolvedAudioStream { url, user_agent: YTM_WEB_USER_AGENT.to_owned(), expires_at, ping_url })
    }

    async fn resolve_mobile_audio(&self, id: &str, quality: Quality) -> Result<ResolvedAudioStream, String> {
        let started = Instant::now();
        let response = self.mobile_player_response(id).await?;
        if let Some((status, reason)) = playability_issue(&response) {
            return Err(format_playability_error("track", status, reason.as_deref()));
        }
        let format = best_audio(&response, quality).and_then(read_format).ok_or("no audio format")?;
        if format.signature.is_some() {
            return Err("mobile format requires signature cipher".to_owned());
        }
        let expires_at = compute_expires_at(&response, &format.url);
        let ping_url = build_ping_url(&response, "ANDROID_VR", MOBILE_CLIENT_VERSION);
        log::info!("audio stream resolved in {} ms (ANDROID_VR)", started.elapsed().as_millis());
        Ok(ResolvedAudioStream { url: format.url, user_agent: MOBILE_USER_AGENT.to_owned(), expires_at, ping_url })
    }

    /// Resolves the best audio stream for `id` honoring `quality` and 10-minute per-track
    /// `WEB_REMIX` <-> `ANDROID_VR` failover via [`choose_client_order`].
    pub async fn resolve_audio(&self, id: &str, quality: Quality) -> Result<ResolvedAudioStream, String> {
        if !is_valid_track_id(id) {
            return Err("invalid track id".to_owned());
        }
        let state = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner()).get(id).copied();
        let order = choose_client_order(JsChallengeSolver::is_available(), state);
        let mut errors = Vec::with_capacity(order.len());
        for client in order {
            let res = match client {
                StreamClient::WebRemix => self.resolve_web_remix_audio(id, quality).await,
                StreamClient::AndroidVr => self.resolve_mobile_audio(id, quality).await,
            };
            match res {
                Ok(stream) => {
                    self.record_client_used(id, client);
                    return Ok(stream);
                }
                Err(err) => {
                    log::warn!("stream lookup ({}) failed: {err}", client.log_name());
                    errors.push(format!("{}: {err}", client.log_name()));
                }
            }
        }
        Err(errors.join("; "))
    }

    /// Resolves video (and paired adaptive audio when not muxed) up to `max_height` (default 1080p),
    /// preferring `WEB_REMIX` with a single stale-session reload and falling back to `ANDROID_VR`.
    pub async fn resolve_video(&self, id: &str, max_height: Option<u64>) -> Result<ResolvedVideoStream, String> {
        if !is_valid_track_id(id) { return Err("invalid track id".to_owned()); }
        let web_res: Result<ResolvedVideoStream, String> = async {
            let (session, response) = self.fetch_web_player_with_reload(id, "clip").await?;
            let (picture, muxed) = best_video_with_ceiling(&response, max_height).ok_or("no video format")?;
            let video_url = self.solve_format_url(&session, read_format(picture).ok_or("video format unreadable")?).await?;
            let audio_url = if muxed { None } else {
                let af = best_audio(&response, Quality::High).and_then(read_format).ok_or("no audio format")?;
                Some(self.solve_format_url(&session, af).await?)
            };
            let ping_url = build_ping_url(&response, "WEB_REMIX", &session.client_version);
            Ok(ResolvedVideoStream { video_url, audio_url, user_agent: YTM_WEB_USER_AGENT.to_owned(), ping_url })
        }.await;
        if let Ok(stream) = web_res { return Ok(stream); }
        let web_err = web_res.unwrap_err();
        let response = self.mobile_player_response(id).await.map_err(|_| web_err.clone())?;
        if let Some((status, reason)) = playability_issue(&response) {
            return Err(format_playability_error("clip", status, reason.as_deref()));
        }
        let (picture, muxed) = best_video_with_ceiling(&response, max_height).ok_or("no video format")?;
        let vf = read_format(picture).ok_or("video format unreadable")?;
        if vf.signature.is_some() { return Err(web_err); }
        let audio_url = if muxed { None } else {
            let af = best_audio(&response, Quality::High).and_then(read_format).ok_or("no audio format")?;
            if af.signature.is_some() { return Err(web_err); }
            Some(af.url)
        };
        let ping_url = build_ping_url(&response, "ANDROID_VR", MOBILE_CLIENT_VERSION);
        Ok(ResolvedVideoStream { video_url: vf.url, audio_url, user_agent: MOBILE_USER_AGENT.to_owned(), ping_url })
    }

    /// Registers a play in the signed-in account's YouTube watch history via an SSRF-validated,
    /// HTTPS-only, zero-redirect request.
    pub async fn register_playback(&self, ping_url: &str) -> Result<(), String> {
        let valid_url = playback_ping_url(ping_url).ok_or_else(|| "history tracking destination rejected".to_owned())?;
        let http = self.tracking_http.as_ref().ok_or_else(|| "history tracking client unavailable".to_owned())?;
        let headers = self.signed_headers()?;
        for attempt in 0..2usize {
            let mut req = http.get(valid_url.clone())
                .header(header::COOKIE, &headers.cookie)
                .header(header::AUTHORIZATION, &headers.authorization)
                .header(header::ORIGIN, ORIGIN)
                .header(header::REFERER, format!("{ORIGIN}/"))
                .header("X-Goog-AuthUser", &headers.authuser)
                .timeout(Duration::from_secs(10));
            if let Some(ref pid) = headers.page_id { req = req.header("X-Goog-PageId", pid); }
            match req.send().await {
                Ok(r) if r.status().is_redirection() => return Err(format!("play history redirect refused (HTTP {})", r.status().as_u16())),
                Ok(r) if r.status().is_success() => return Ok(()),
                Ok(r) if matches!(r.status(), StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE) && attempt == 0 => {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                Err(err) if (err.is_connect() || err.is_timeout()) && attempt == 0 => tokio::time::sleep(Duration::from_millis(300)).await,
                Ok(r) => return Err(format!("play history status {}", r.status().as_u16())),
                Err(err) => return Err(format!("play history error: {}", err.without_url())),
            }
        }
        Err("play history registration failed".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockAuth(Option<SignedAuthHeaders>);
    impl StreamAuthProvider for MockAuth {
        fn signed_auth_headers(&self) -> Option<SignedAuthHeaders> { self.0.clone() }
    }

    fn signed_in_mock() -> Arc<dyn StreamAuthProvider> {
        Arc::new(MockAuth(Some(SignedAuthHeaders {
            cookie: "SAPISID=test; SID=ok".into(),
            authorization: "SAPISIDHASH 1_0000".into(),
            authuser: "0".into(),
            page_id: None,
        })))
    }

    #[test]
    fn stream_expiry_and_freshness_parse_url_expire_param() {
        assert_eq!(stream_expiry_unix("https://rr1.googlevideo.com/videoplayback?id=1&expire=1900000000&n=abc"), Some(1_900_000_000));
        assert_eq!(stream_expiry_unix("https://rr1.googlevideo.com/videoplayback?id=1"), None);
        let fresh = ResolvedAudioStream {
            url: "https://rr1.googlevideo.com/videoplayback".into(),
            user_agent: YTM_WEB_USER_AGENT.into(),
            expires_at: now_unix_secs() + 3600,
            ping_url: None,
        };
        assert!(fresh.is_fresh());
        assert!(!(ResolvedAudioStream { expires_at: now_unix_secs() + 60, ..fresh }).is_fresh());
    }

    #[test]
    fn playback_failure_flips_client_order_and_reset_clears_state() {
        let resolver = InnerTubeStreamResolver::with_auth_provider(signed_in_mock());
        resolver.record_client_used("dQw4w9WgXcQ", StreamClient::WebRemix);
        resolver.note_playback_failure("dQw4w9WgXcQ");
        let state = resolver.client_prefs.lock().unwrap().get("dQw4w9WgXcQ").copied();
        assert_eq!(choose_client_order(true, state), [StreamClient::AndroidVr, StreamClient::WebRemix]);
        let before = resolver.epoch.load(Ordering::SeqCst);
        resolver.reset();
        assert!(resolver.epoch.load(Ordering::SeqCst) > before);
        assert!(resolver.client_prefs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn register_playback_rejects_ssrf_and_non_youtube_ping_urls_before_network() {
        let resolver = InnerTubeStreamResolver::with_auth_provider(signed_in_mock());
        for bad in [
            "http://s.youtube.com/api/stats/playback",
            "https://127.0.0.1/api/stats/playback",
            "https://169.254.169.254/latest/meta-data/",
            "https://evil-youtube.com/api/stats/playback",
            "https://s.youtube.com:8443/api/stats/playback",
            "https://user:pass@s.youtube.com/api/stats/playback",
            "https://s.youtube.com/api\r\nX-Inject: 1",
        ] {
            assert_eq!(resolver.register_playback(bad).await.unwrap_err(), "history tracking destination rejected", "{bad}");
        }
    }

    #[tokio::test]
    async fn resolve_rejects_invalid_ids_and_signed_out_state() {
        let signed_out = InnerTubeStreamResolver::with_auth_provider(Arc::new(MockAuth(None)));
        assert_eq!(signed_out.resolve_audio("../etc/passwd", Quality::High).await.unwrap_err(), "invalid track id");
        assert_eq!(signed_out.resolve_video("bad id!", Some(720)).await.unwrap_err(), "invalid track id");
        assert!(signed_out.resolve_audio("dQw4w9WgXcQ", Quality::High).await.unwrap_err().contains("signed out"));
    }
}
