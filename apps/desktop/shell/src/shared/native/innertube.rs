//! InnerTube session management, stream resolution (`WEB_REMIX` + `ANDROID_VR` failover),
//! challenge solving, video clip lookup, and watch-history tracking for [`Native`].

use std::{
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use reqwest::header;
use serde_json::{json, Value};

use crate::audio::Quality;
use crate::resolve::{expiry_of, now, Stream, Tools};
use crate::ytm::USER_AGENT;

use super::formats::{
    best_audio, best_video_with_ceiling, between, build_mobile_player_request, choose_client_order,
    format_playability_error, needs_session_reload, number_after, parse_config,
    parse_iframe_api_player_path, playability_issue, playback_ping_url, player_id, query_value,
    random_cpn, read_format, with_params, Format, PageConfig, StreamClient, MOBILE_CLIENT_VERSION,
    MOBILE_USER_AGENT,
};
use super::solver::{
    inprocess_load, inprocess_solve_pair, load_with_priority, solve_with_priority,
};
use super::{Native, Session, VideoStream};

const ORIGIN: &str = "https://music.youtube.com";
const PLAYER_API: &str = "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";
/// The page and player script are read again after this long.
const SESSION_TTL: Duration = Duration::from_secs(20 * 60);
/// Upper bound for the headless pure-Rust `boa_engine` fallback so `self.session` can never stall.
const INPROCESS_SOLVER_TIMEOUT: Duration = Duration::from_secs(8);

impl Native {
    fn has_js_runtime(&self, tools: &Tools) -> bool {
        self.app_handle().is_some()
            || tools.deno.is_some()
            || seaowcore::resolver::JsChallengeSolver::is_available()
    }

    /// Reads the page and the player script, and prepares the script in the primary isolated
    /// in-app WebWorker JIT solver (with confined Deno fallback, and timeout-bounded in-process
    /// `boa_engine` strictly for headless zero-WebView zero-Deno contexts).
    async fn make_session(&self, tools: &Tools, previous: Option<&Session>, epoch: u64) -> Result<Session, String> {
        let (cookie, _) = self.signed_headers()?;
        if !self.has_js_runtime(tools) {
            return Err("no JavaScript runtime".to_owned());
        }
        let mut page = None;
        for attempt in 0..3 {
            let res = self.http.get(format!("{ORIGIN}/"))
                .header(header::COOKIE, &cookie)
                .send()
                .await;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(text) = resp.text().await {
                        page = Some(text);
                        break;
                    }
                }
                Ok(resp) if (resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE
                    || resp.status() == reqwest::StatusCode::BAD_GATEWAY
                    || resp.status() == reqwest::StatusCode::GATEWAY_TIMEOUT)
                    && attempt + 1 < 3 =>
                {
                    log::warn!("native page fetch status {} (attempt {}); retrying...", resp.status(), attempt + 1);
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Err(e) if (e.is_connect() || e.is_timeout() || e.to_string().contains("reset")) && attempt + 1 < 3 => {
                    log::warn!("native page fetch transient error {} (attempt {}); retrying...", e.without_url(), attempt + 1);
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Ok(resp) => return Err(format!("page status {}", resp.status().as_u16())),
                Err(e) => return Err(format!("page: {}", e.without_url())),
            }
        }
        let page = page.ok_or_else(|| "page fetch failed".to_owned())?;
        let (config, script_origin) = match parse_config(&page) {
            Some(cfg) => (cfg, ORIGIN),
            None => {
                log::warn!("music.youtube.com page config missing; falling back to youtube.com/iframe_api");
                let iframe_resp = self
                    .http
                    .get("https://www.youtube.com/iframe_api")
                    .send()
                    .await
                    .map_err(|e| format!("iframe_api: {}", e.without_url()))?;
                if !iframe_resp.status().is_success() {
                    return Err("page not understood".to_owned());
                }
                let iframe_body = iframe_resp.text().await.map_err(|_| "page not understood".to_owned())?;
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
        let id = player_id(&config.player_path).ok_or("player script not found")?.to_owned();
        if let Some(old) = previous.filter(|s| s.player_id == id) {
            // The same player script: nothing to prepare again.
            return Ok(Session { client_version: config.client_version, visitor_data: config.visitor_data, at: Instant::now(), epoch, ..old.clone() });
        }
        let mut code = None;
        for attempt in 0..3 {
            let res = self.http.get(format!("{script_origin}{}", config.player_path))
                .send()
                .await;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(text) = resp.text().await {
                        code = Some(text);
                        break;
                    }
                }
                Ok(resp) if (resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE
                    || resp.status() == reqwest::StatusCode::BAD_GATEWAY
                    || resp.status() == reqwest::StatusCode::GATEWAY_TIMEOUT)
                    && attempt + 1 < 3 =>
                {
                    log::warn!("player script fetch status {} (attempt {}); retrying...", resp.status(), attempt + 1);
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Err(e) if (e.is_connect() || e.is_timeout() || e.to_string().contains("reset")) && attempt + 1 < 3 => {
                    log::warn!("player script fetch transient error {} (attempt {}); retrying...", e.without_url(), attempt + 1);
                    tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                }
                Ok(resp) => return Err(format!("player script status {}", resp.status().as_u16())),
                Err(e) => return Err(format!("player script: {}", e.without_url())),
            }
        }
        let code = code.ok_or_else(|| "player script fetch failed".to_owned())?;
        let sts = number_after(&code, "signatureTimestamp").or_else(|| number_after(&code, "sts")).ok_or("signature timestamp not found")?;
        let code = Arc::new(code);
        self.load_player_script(tools, &id, &code).await?;
        Ok(Session { client_version: config.client_version, visitor_data: config.visitor_data, player_id: id, sts, code, at: Instant::now(), epoch })
    }

    async fn deno_load_player(&self, deno: std::path::PathBuf, player: String, code: Arc<String>) -> Result<(), String> {
        let solver = self.solver.clone();
        tauri::async_runtime::spawn_blocking(move || solver.load(&deno, &player, &code))
            .await
            .map_err(|e| e.to_string())?
    }

    pub(super) async fn load_player_script(&self, tools: &Tools, id: &str, code: &Arc<String>) -> Result<(), String> {
        let has_app = self.app_handle().is_some();
        let deno = tools.deno.clone();
        if has_app || deno.is_some() {
            let (owned_id, owned_code) = (id.to_owned(), code.clone());
            return load_with_priority(
                has_app,
                deno.is_some(),
                || self.web_load(id, code),
                move || async move {
                    let deno = deno.ok_or_else(|| "no JavaScript runtime".to_owned())?;
                    self.deno_load_player(deno, owned_id, owned_code).await
                },
            )
            .await;
        }
        if seaowcore::resolver::JsChallengeSolver::is_available() {
            let (inprocess, owned_id, owned_code) =
                (self.inprocess_solver.clone(), id.to_owned(), code.clone());
            return match tokio::time::timeout(
                INPROCESS_SOLVER_TIMEOUT,
                tauri::async_runtime::spawn_blocking(move || {
                    inprocess_load(&inprocess, &owned_id, &owned_code)
                }),
            )
            .await
            {
                Ok(join) => join.map_err(|e| e.to_string())?,
                Err(_) => {
                    log::warn!(
                        "in-process boa solver load timed out after {} s",
                        INPROCESS_SOLVER_TIMEOUT.as_secs()
                    );
                    Err("in-process solver timed out".into())
                }
            };
        }
        Err("no JavaScript runtime".to_owned())
    }

    async fn session(&self, tools: &Tools) -> Result<Session, String> {
        let mut slot = self.session.lock().await;
        let cur_epoch = self.epoch.load(Ordering::SeqCst);
        if let Some(session) = slot.as_ref().filter(|s| s.epoch == cur_epoch && s.at.elapsed() < SESSION_TTL) {
            return Ok(session.clone());
        }
        let fresh = self.make_session(tools, slot.as_ref(), cur_epoch).await?;
        if self.epoch.load(Ordering::SeqCst) == cur_epoch {
            *slot = Some(fresh.clone());
        }
        Ok(fresh)
    }

    /// Gets everything ready before the first track is asked for.
    pub async fn warm(&self, tools: &Tools) {
        let started = Instant::now();
        match self.session(tools).await {
            Ok(_) => log::info!("direct stream lookup ready in {} ms", started.elapsed().as_millis()),
            Err(e) => log::info!("direct stream lookup not available: {e}"),
        }
    }

    async fn invalidate_session(&self, epoch: u64) {
        let mut slot = self.session.lock().await;
        if slot.as_ref().is_some_and(|s| s.epoch == epoch) {
            *slot = None;
        }
    }

    async fn player_response(&self, id: &str, session: &Session) -> Result<Value, String> {
        let (cookie, authorization) = self.signed_headers()?;
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": session.client_version,
            "hl": "en",
            "userAgent": USER_AGENT,
        });
        if !session.visitor_data.is_empty() {
            client["visitorData"] = json!(session.visitor_data);
        }
        let body = json!({
            "videoId": id,
            "context": {"client": client},
            "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": session.sts}},
            "contentCheckOk": true,
            "racyCheckOk": true,
        });

        for attempt in 0..3 {
            let mut req = self
                .http
                .post(PLAYER_API)
                .header(header::COOKIE, &cookie)
                .header(header::AUTHORIZATION, &authorization)
                .header(header::ORIGIN, ORIGIN)
                .header("X-Origin", ORIGIN)
                .header("X-Goog-AuthUser", self.auth.authuser())
                .header("X-YouTube-Client-Name", "67")
                .header("X-YouTube-Client-Version", &session.client_version);
            if !session.visitor_data.is_empty() {
                req = req.header("X-Goog-Visitor-Id", &session.visitor_data);
            }
            if let Some(pid) = self.auth.page_id() {
                req = req.header("X-Goog-PageId", pid);
            }

            let response = match req.json(&body).send().await {
                Ok(resp) => resp,
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    let is_transient = e.is_timeout()
                        || e.is_connect()
                        || err_str.contains("connection reset")
                        || err_str.contains("connection closed")
                        || err_str.contains("broken pipe")
                        || err_str.contains("10054");

                    if is_transient && attempt + 1 < 3 {
                        log::warn!("player request transient error (attempt {}): {}; retrying...", attempt + 1, e.without_url());
                        tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                        continue;
                    }
                    return Err(format!("player request: {}", e.without_url()));
                }
            };

            let status = response.status();
            if (status == reqwest::StatusCode::SERVICE_UNAVAILABLE
                || status == reqwest::StatusCode::BAD_GATEWAY
                || status == reqwest::StatusCode::GATEWAY_TIMEOUT
                || status == reqwest::StatusCode::TOO_MANY_REQUESTS)
                && attempt + 1 < 3
            {
                log::warn!("player request answered {status} (attempt {}); retrying...", attempt + 1);
                tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                continue;
            }

            if !status.is_success() {
                return Err(format!("player request answered {}", status.as_u16()));
            }

            match response.json::<Value>().await {
                Ok(val) => return Ok(val),
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    let is_transient = e.is_timeout() || err_str.contains("reset") || err_str.contains("closed");
                    if is_transient && attempt + 1 < 3 {
                        tokio::time::sleep(Duration::from_millis(250 * (1 << attempt))).await;
                        continue;
                    }
                    return Err(format!("player answer: {}", e.without_url()));
                }
            }
        }

        Err("player request failed".to_owned())
    }

    /// Queries YouTube's direct mobile InnerTube client (`ANDROID_VR`), which returns un-ciphered
    /// `url` formats (Opus 251, AAC 140) without needing an external JS runtime.
    async fn mobile_player_response(&self, id: &str) -> Result<Value, String> {
        // Require an active signed-in session even though ANDROID_VR itself must not receive web cookies.
        let _ = self.signed_headers()?;

        for attempt in 0..2 {
            let resp = match build_mobile_player_request(&self.http, id).send().await {
                Ok(resp) => resp,
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    let is_transient = e.is_timeout()
                        || e.is_connect()
                        || err_str.contains("connection reset")
                        || err_str.contains("connection closed")
                        || err_str.contains("broken pipe")
                        || err_str.contains("10054");
                    if is_transient && attempt == 0 {
                        log::warn!("mobile player transient error: {}; retrying...", e.without_url());
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        continue;
                    }
                    return Err(format!("mobile player request: {}", e.without_url()));
                }
            };
            let status = resp.status();
            if (status == reqwest::StatusCode::SERVICE_UNAVAILABLE
                || status == reqwest::StatusCode::BAD_GATEWAY
                || status == reqwest::StatusCode::GATEWAY_TIMEOUT
                || status == reqwest::StatusCode::TOO_MANY_REQUESTS)
                && attempt == 0
            {
                log::warn!("mobile player status {status}; retrying...");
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

    async fn resolve_mobile_client(&self, id: &str, quality: Quality) -> Result<Stream, String> {
        let started = Instant::now();
        let response = self.mobile_player_response(id).await?;
        if let Some((status, reason)) = playability_issue(&response) {
            return Err(format_playability_error("track", status, reason.as_deref()));
        }
        let format = best_audio(&response, quality).and_then(read_format).ok_or("no audio format")?;
        if format.signature.is_some() {
            return Err("mobile format requires signature cipher".into());
        }
        let expires_at = response
            .pointer("/streamingData/expiresInSeconds")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok())
            .map(|secs| now() + secs)
            .or_else(|| expiry_of(&format.url))
            .unwrap_or_else(|| now() + 2 * 3600);
        let ping = response
            .pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl")
            .and_then(Value::as_str)
            .filter(|u| playback_ping_url(u).is_some())
            .map(|base| with_params(base, &[("ver", "2"), ("c", "ANDROID_VR"), ("cver", MOBILE_CLIENT_VERSION), ("cpn", &random_cpn())]));
        log::info!("stream found in {} ms (mobile direct)", started.elapsed().as_millis());
        Ok(Stream::new(format.url, Some(MOBILE_USER_AGENT.to_owned()), expires_at, ping))
    }

    /// Solves the signature and `n` of one address via the isolated in-app WebWorker JIT first
    /// (zero `deno` subprocesses), falling back to confined Deno when present, and using
    /// timeout-bounded in-process `boa_engine` strictly in headless zero-WebView zero-Deno mode.
    pub(super) async fn solve(&self, tools: &Tools, session: &Session, signature: Option<String>, n: Option<String>) -> Result<(Option<String>, Option<String>), String> {
        let (sig_in, n_in): (Vec<String>, Vec<String>) = (signature.iter().cloned().collect(), n.iter().cloned().collect());
        if sig_in.is_empty() && n_in.is_empty() {
            return Ok((None, None));
        }
        let has_app = self.app_handle().is_some();
        let deno_for_solve = tools.deno.clone();
        if has_app || deno_for_solve.is_some() {
            let deno_for_load = tools.deno.clone();
            let (player_id, code) = (session.player_id.clone(), session.code.clone());
            return solve_with_priority(
                has_app,
                deno_for_solve.is_some(),
                &signature,
                &n,
                || self.web_solve(&session.player_id, &sig_in, &n_in),
                || self.web_load(&session.player_id, &session.code),
                || {
                    let (solver, deno, player, sigs, ns) = (
                        self.solver.clone(),
                        deno_for_solve.clone(),
                        session.player_id.clone(),
                        sig_in.clone(),
                        n_in.clone(),
                    );
                    async move {
                        let deno = deno.ok_or_else(|| "no JavaScript runtime".to_owned())?;
                        tauri::async_runtime::spawn_blocking(move || solver.solve(&deno, &player, &sigs, &ns))
                            .await
                            .map_err(|e| e.to_string())?
                    }
                },
                move || async move {
                    let deno = deno_for_load.ok_or_else(|| "no JavaScript runtime".to_owned())?;
                    self.deno_load_player(deno, player_id, code).await
                },
            )
            .await;
        }
        if seaowcore::resolver::JsChallengeSolver::is_available() {
            let (inprocess, player, code, sig_c, n_c) = (
                self.inprocess_solver.clone(),
                session.player_id.clone(),
                session.code.clone(),
                signature,
                n,
            );
            return match tokio::time::timeout(
                INPROCESS_SOLVER_TIMEOUT,
                tauri::async_runtime::spawn_blocking(move || {
                    inprocess_solve_pair(&inprocess, &player, &code, sig_c.as_deref(), n_c.as_deref())
                }),
            )
            .await
            {
                Ok(join) => join.map_err(|e| e.to_string())?,
                Err(_) => {
                    log::warn!(
                        "in-process boa solver timed out after {} s",
                        INPROCESS_SOLVER_TIMEOUT.as_secs()
                    );
                    Err("in-process solver timed out".into())
                }
            };
        }
        Err("no JavaScript runtime".to_owned())
    }

    async fn resolve_web_remix(&self, id: &str, tools: &Tools, quality: Quality) -> Result<Stream, String> {
        let started = Instant::now();
        let mut session = self.session(tools).await?;
        let mut response = self.player_response(id, &session).await?;
        if let Some((status, reason)) = playability_issue(&response) {
            if needs_session_reload(status, reason.as_deref()) {
                log::info!("direct stream (WEB_REMIX) session stale ({}); refreshing once", reason.as_deref().unwrap_or(status));
                self.invalidate_session(session.epoch).await;
                session = self.session(tools).await?;
                response = self.player_response(id, &session).await?;
            }
        }
        if let Some((status, reason)) = playability_issue(&response) {
            return Err(format_playability_error("track", status, reason.as_deref()));
        }
        let format = best_audio(&response, quality).and_then(read_format).ok_or("no audio format")?;
        let n = query_value(&format.url, "n");
        let (signature, solved_n) = self.solve(tools, &session, format.signature.clone(), n).await?;
        let mut set: Vec<(&str, &str)> = Vec::new();
        if let Some(sig) = &signature {
            set.push((&format.parameter, sig));
        }
        if let Some(n) = &solved_n {
            set.push(("n", n));
        }
        let url = with_params(&format.url, &set);
        let expires_at = response
            .pointer("/streamingData/expiresInSeconds")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok())
            .map(|secs| now() + secs)
            .or_else(|| expiry_of(&url))
            .unwrap_or_else(|| now() + 2 * 3600);
        let ping = response
            .pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl")
            .and_then(Value::as_str)
            .filter(|u| playback_ping_url(u).is_some())
            .map(|base| with_params(base, &[("ver", "2"), ("c", "WEB_REMIX"), ("cver", &session.client_version), ("cpn", &random_cpn())]));
        log::info!("stream found in {} ms (direct)", started.elapsed().as_millis());
        Ok(Stream::new(url, Some(USER_AGENT.to_owned()), expires_at, ping))
    }

    /// The best audio stream of a track, with the address that registers a play in the history.
    ///
    /// Whenever a JS challenge runtime (isolated in-app WebWorker JIT primary, confined Deno
    /// fallback, or timeout-bounded headless `boa_engine`) is available, authenticated `WEB_REMIX`
    /// runs first to preserve 256 kbps Premium streams and access to private/uploaded/age-restricted
    /// tracks. Unauthenticated `ANDROID_VR` acts as a fast un-ciphered fallback for non-YTM videos,
    /// solver errors/timeouts, or mid-track playback failures (`note_playback_failure`).
    pub async fn resolve(&self, id: &str, tools: &Tools, quality: Quality) -> Result<Stream, String> {
        let state = self.client_prefs.lock().unwrap_or_else(|e| e.into_inner()).get(id).copied();
        let has_js_runtime = self.has_js_runtime(tools);
        let order = choose_client_order(has_js_runtime, state);
        let mut errors = Vec::with_capacity(order.len());
        for client in order {
            let res = match client {
                StreamClient::WebRemix => self.resolve_web_remix(id, tools, quality).await,
                StreamClient::AndroidVr => self.resolve_mobile_client(id, quality).await,
            };
            match res {
                Ok(stream) => {
                    self.record_client_used(id, client);
                    return Ok(stream);
                }
                Err(err) => {
                    let name = client.log_name();
                    log::warn!("direct stream ({name}) failed: {err}");
                    errors.push(format!("{name}: {err}"));
                }
            }
        }
        Err(if errors.is_empty() {
            "direct lookup failed".to_owned()
        } else {
            errors.join("; ")
        })
    }

    /// The address of a format, with its signature and `n` challenge solved.
    async fn address(&self, tools: &Tools, session: &Session, format: Format) -> Result<String, String> {
        let n = query_value(&format.url, "n");
        let (signature, solved_n) = self.solve(tools, session, format.signature.clone(), n).await?;
        let mut set: Vec<(&str, &str)> = Vec::new();
        if let Some(sig) = &signature {
            set.push((&format.parameter, sig));
        }
        if let Some(n) = &solved_n {
            set.push(("n", n));
        }
        Ok(with_params(&format.url, &set))
    }

    /// The streams that play a clip: its picture (up to 1080 p or requested quality) and the best sound.
    pub async fn resolve_video(&self, id: &str, tools: &Tools, quality: Option<&str>) -> Result<VideoStream, String> {
        let started = Instant::now();
        let max_height = match quality {
            Some("1080") => Some(1080),
            Some("720") => Some(720),
            Some("480") => Some(480),
            Some("360") => Some(360),
            _ => None,
        };
        let web_res: Result<VideoStream, String> = async {
            let mut session = self.session(tools).await?;
            let mut response = self.player_response(id, &session).await?;
            if let Some((status, reason)) = playability_issue(&response) {
                if needs_session_reload(status, reason.as_deref()) {
                    self.invalidate_session(session.epoch).await;
                    session = self.session(tools).await?;
                    response = self.player_response(id, &session).await?;
                }
            }
            if let Some((status, reason)) = playability_issue(&response) {
                return Err(format_playability_error("clip", status, reason.as_deref()));
            }
            let (picture, muxed) = best_video_with_ceiling(&response, max_height).ok_or("no video format")?;
            let video = self.address(tools, &session, read_format(picture).ok_or("video format unreadable")?).await?;
            let audio = if muxed {
                None
            } else {
                let format = best_audio(&response, Quality::High).and_then(read_format).ok_or("no audio format")?;
                Some(self.address(tools, &session, format).await?)
            };
            let ping = response
                .pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl")
                .and_then(Value::as_str)
                .filter(|u| playback_ping_url(u).is_some())
                .map(|base| with_params(base, &[("ver", "2"), ("c", "WEB_REMIX"), ("cver", &session.client_version), ("cpn", &random_cpn())]));
            log::info!("clip streams found in {} ms (direct)", started.elapsed().as_millis());
            Ok(VideoStream { video, audio, user_agent: USER_AGENT.to_owned(), ping })
        }
        .await;

        match web_res {
            Ok(vs) => Ok(vs),
            Err(err) => {
                let response = self.mobile_player_response(id).await.map_err(|_| err.clone())?;
                if let Some((status, reason)) = playability_issue(&response) {
                    return Err(format_playability_error("clip", status, reason.as_deref()));
                }
                let (picture, muxed) = best_video_with_ceiling(&response, max_height).ok_or("no video format")?;
                let vf = read_format(picture).ok_or("video format unreadable")?;
                if vf.signature.is_some() {
                    return Err(err);
                }
                let audio = if muxed {
                    None
                } else {
                    let af = best_audio(&response, Quality::High).and_then(read_format).ok_or("no audio format")?;
                    if af.signature.is_some() {
                        return Err(err);
                    }
                    Some(af.url)
                };
                let ping = response
                    .pointer("/playbackTracking/videostatsPlaybackUrl/baseUrl")
                    .and_then(Value::as_str)
                    .filter(|u| playback_ping_url(u).is_some())
                    .map(|base| with_params(base, &[("ver", "2"), ("c", "ANDROID_VR"), ("cver", MOBILE_CLIENT_VERSION), ("cpn", &random_cpn())]));
                Ok(VideoStream { video: vf.url, audio, user_agent: MOBILE_USER_AGENT.to_owned(), ping })
            }
        }
    }

    /// Registers a play in the account's watch history, as the web player does. Best effort.
    pub async fn register_playback(&self, ping: &str) {
        let Some(ping) = playback_ping_url(ping) else {
            log::warn!("history tracking destination rejected");
            return;
        };
        let Some(http) = self.tracking_http.as_ref() else { return };
        let Ok((cookie, authorization)) = self.signed_headers() else { return };
        for attempt in 0..2 {
            let mut req = http
                .get(ping.clone())
                .header(header::COOKIE, &cookie)
                .header(header::AUTHORIZATION, &authorization)
                .header(header::ORIGIN, ORIGIN)
                .header(header::REFERER, format!("{ORIGIN}/"))
                .header("X-Goog-AuthUser", self.auth.authuser())
                .timeout(Duration::from_secs(10));
            if let Some(pid) = self.auth.page_id() {
                req = req.header("X-Goog-PageId", pid);
            }
            match req.send().await {
                Ok(r) if r.status().is_redirection() => {
                    log::warn!("play history redirect refused (HTTP {})", r.status().as_u16());
                    return;
                }
                Ok(r) if r.status().is_success() => {
                    log::info!("play registered in the history (HTTP {})", r.status().as_u16());
                    return;
                }
                Ok(r) if (r.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE || r.status() == reqwest::StatusCode::BAD_GATEWAY) && attempt == 0 => {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                Err(e) if (e.is_connect() || e.is_timeout()) && attempt == 0 => {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                Ok(r) => {
                    log::info!("play registered in the history (HTTP {})", r.status().as_u16());
                    return;
                }
                Err(e) => {
                    log::warn!("play could not be registered: {}", e.without_url());
                    return;
                }
            }
        }
    }
}
