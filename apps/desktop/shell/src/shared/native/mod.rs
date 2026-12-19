//! Direct YouTube Music stream resolution and JS challenge solver orchestration.
//!
//! Resolves audio and video streams directly against InnerTube (`WEB_REMIX` and `ANDROID_VR`)
//! in a fraction of a second while keeping `resolve.rs` able to fall back to `yt-dlp`:
//! - [`solver`]: Primary isolated in-app WebView WebWorker JIT bundle (zero `deno` subprocesses,
//!   zero disk cache), confined zero-permission Deno fallback worker, and timeout-bounded
//!   in-process `seaowcore::resolver::JsChallengeSolver` (`boa_engine`) strictly for headless
//!   zero-WebView zero-Deno contexts.
//! - [`formats`]: Client selection policy, playability error sanitization, HTML/iframe config
//!   extraction, URL helpers, and audio/video format selection.
//! - [`innertube`]: `Native` session lifecycle, InnerTube HTTP calls, challenge solving, stream
//!   resolution, and best-effort watch-history tracking.
//!
//! Nothing in this module logs track IDs or signed stream addresses.

mod formats;
mod innertube;
mod solver;
#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use reqwest::Client;
use seaowcore::resolver::JsChallengeSolver;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, WebviewWindow};
use tokio::sync::Mutex as AsyncMutex;

use crate::auth::Auth;
use crate::require_main_window;
use crate::ytm::USER_AGENT;

pub use solver::web_solver_bundle;

use formats::{random_req_id, ClientTrackState, StreamClient, CLIENT_PREFS_MAX, CLIENT_PREFS_TTL};
use solver::Solver;

const WEB_SOLVER_TIMEOUT: Duration = Duration::from_secs(12);

/// Streams that play a clip: picture (up to 1080p or requested quality), paired audio when not
/// muxed, browser user agent, and optional playback-tracking URL.
#[derive(Debug)]
pub struct VideoStream {
    pub video: String,
    pub audio: Option<String>,
    pub user_agent: String,
    pub ping: Option<String>,
}

#[derive(Clone)]
struct Session {
    client_version: String,
    visitor_data: String,
    player_id: String,
    sts: u64,
    /// Player script retained to re-load if the solver cache evicts or resets.
    code: Arc<String>,
    at: Instant,
    epoch: u64,
}

pub struct Native {
    http: Client,
    tracking_http: Option<Client>,
    auth: Arc<Auth>,
    inprocess_solver: Arc<JsChallengeSolver>,
    solver: Arc<Solver>,
    session: AsyncMutex<Option<Session>>,
    epoch: AtomicU64,
    app: Mutex<Option<AppHandle>>,
    web_pending: Arc<Mutex<HashMap<u64, tokio::sync::oneshot::Sender<Value>>>>,
    client_prefs: Mutex<HashMap<String, ClientTrackState>>,
}

impl Native {
    pub fn new(auth: Arc<Auth>, dir: PathBuf) -> Self {
        let http = Client::builder()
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
                log::error!("native HTTP client could not be created ({e}); falling back to default");
                Client::new()
            });
        // Tracking must never forward its authenticated headers through a redirect.
        // Keep this separate from the API/audio client and fail closed if setup fails.
        let tracking_http = Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(2)
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .build()
            .map_err(|e| log::warn!("history tracking client unavailable: {}", e.without_url()))
            .ok();
        Self {
            http,
            tracking_http,
            auth,
            inprocess_solver: Arc::new(JsChallengeSolver::new()),
            solver: Arc::new(Solver::new(dir.join("solver.js"))),
            session: AsyncMutex::new(None),
            epoch: AtomicU64::new(0),
            app: Mutex::new(None),
            web_pending: Arc::new(Mutex::new(HashMap::new())),
            client_prefs: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        *self.app.lock().unwrap_or_else(|e| e.into_inner()) = Some(app);
    }

    fn app_handle(&self) -> Option<AppHandle> {
        self.app.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn complete_web_solver(&self, id: u64, result: Value) {
        if let Some(tx) = self.web_pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
            let _ = tx.send(result);
        }
    }

    async fn web_exchange(&self, message: Value) -> Result<Value, String> {
        let app = self.app_handle().ok_or_else(|| "no JavaScript runtime".to_owned())?;
        let req_id = random_req_id();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.web_pending.lock().unwrap_or_else(|e| e.into_inner()).insert(req_id, tx);
        if let Err(e) = app.emit("seaow://solver-request", json!({"id": req_id, "message": message})) {
            self.web_pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&req_id);
            return Err(format!("web solver emit failed: {e}"));
        }
        match tokio::time::timeout(WEB_SOLVER_TIMEOUT, rx).await {
            Ok(Ok(val)) => Ok(val),
            _ => {
                self.web_pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&req_id);
                Err("web solver timed out".into())
            }
        }
    }

    async fn web_load(&self, player: &str, code: &str) -> Result<(), String> {
        let answer = self.web_exchange(json!({"op": "load", "player": player, "code": code})).await?;
        if answer["ok"] == true {
            Ok(())
        } else {
            Err(format!("player script not understood: {}", answer["error"].as_str().unwrap_or("?")))
        }
    }

    async fn web_solve(&self, player: &str, sig: &[String], n: &[String]) -> Result<Value, String> {
        let answer = self.web_exchange(json!({"op": "solve", "player": player, "sig": sig, "n": n})).await?;
        if answer["ok"] == true {
            Ok(answer)
        } else {
            Err(answer["error"].as_str().unwrap_or("solver failed").to_owned())
        }
    }

    /// Forgets the session (signing out or switching account). Even if a session is currently being
    /// built, bumping `epoch` ensures the stale session is never reused.
    pub fn reset(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.inprocess_solver.clear();
        if let Ok(mut slot) = self.session.try_lock() {
            *slot = None;
        }
        self.client_prefs.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn record_client_used(&self, id: &str, client: StreamClient) {
        let mut prefs = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if prefs.len() >= CLIENT_PREFS_MAX && !prefs.contains_key(id) {
            prefs.retain(|_, s| s.updated_at.elapsed() < CLIENT_PREFS_TTL);
            if prefs.len() >= CLIENT_PREFS_MAX {
                if let Some(oldest) = prefs.iter().min_by_key(|(_, s)| s.updated_at).map(|(k, _)| k.clone()) {
                    prefs.remove(&oldest);
                }
            }
        }
        prefs.insert(id.to_owned(), ClientTrackState { last_used: client, prefer_alternate: false, updated_at: now });
    }

    /// Marks a track whose resolved stream failed or stalled during playback so the next lookup
    /// switches to the alternate InnerTube client (`WEB_REMIX` <-> `ANDROID_VR`).
    pub fn note_playback_failure(&self, id: &str) {
        let mut prefs = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(entry) = prefs.get_mut(id) {
            entry.prefer_alternate = true;
            entry.updated_at = now;
        } else {
            if prefs.len() >= CLIENT_PREFS_MAX {
                prefs.retain(|_, s| s.updated_at.elapsed() < CLIENT_PREFS_TTL);
                if prefs.len() >= CLIENT_PREFS_MAX {
                    if let Some(oldest) = prefs.iter().min_by_key(|(_, s)| s.updated_at).map(|(k, _)| k.clone()) {
                        prefs.remove(&oldest);
                    }
                }
            }
            prefs.insert(
                id.to_owned(),
                ClientTrackState {
                    last_used: StreamClient::WebRemix,
                    prefer_alternate: true,
                    updated_at: now,
                },
            );
        }
    }

    fn signed_headers(&self) -> Result<(String, String), String> {
        self.auth.request_headers().ok_or_else(|| "signed out".to_owned())
    }
}

#[tauri::command]
pub fn solver_bundle(window: WebviewWindow) -> Result<String, String> {
    require_main_window(&window)?;
    Ok(web_solver_bundle())
}

#[tauri::command]
pub fn solver_respond(window: WebviewWindow, native: tauri::State<'_, Arc<Native>>, id: u64, result: Value) -> Result<(), String> {
    require_main_window(&window)?;
    native.complete_web_solver(id, result);
    Ok(())
}
