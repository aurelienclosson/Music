//! Loopback Chrome DevTools Protocol (CDP) session capture for ephemeral Google Sign-In.
//!
//! Communicates strictly over `127.0.0.1` (`.no_proxy()`), auto-bounces post-login Google Account
//! landings (`myaccount.google.com`, `ManageAccount`, `gds`/`ogs.google.com`, `www.google.com/`)
//! to [`YOUTUBE_SSO_URL`] / [`MUSIC_HOME_URL`], filters YouTube auth cookies, extracts `(authuser,
//! page_id)` from `music.youtube.com` `window.ytcfg`, redacts secrets in `Debug`, and closes CDP.

use std::{collections::BTreeMap, fmt, sync::{atomic::{AtomicBool, Ordering}, Arc}, time::{Duration, Instant}};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::time::{sleep, timeout as tokio_timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

use super::sapisid::{extract_authuser_from_url, is_trusted_auth_navigation, is_valid_cookie_header, MAX_COOKIE_HEADER_BYTES};

/// YouTube SSO token-exchange URL forwarding an authenticated Google session into YouTube Music.
pub const YOUTUBE_SSO_URL: &str = "https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next=https%3A%2F%2Fmusic.youtube.com%2F";
/// Canonical YouTube Music home destination URL.
pub const MUSIC_HOME_URL: &str = "https://music.youtube.com/";

const CDP_STARTUP_WAIT_MAX: Duration = Duration::from_secs(15);
const CDP_STARTUP_POLL_STEP: Duration = Duration::from_millis(200);
const CDP_POLL_INTERVAL: Duration = Duration::from_millis(450);
const CDP_CANCEL_SLICE: Duration = Duration::from_millis(150);
const CDP_IO_TIMEOUT: Duration = Duration::from_secs(3);
const CDP_CLOSE_TIMEOUT: Duration = Duration::from_millis(900);
const BOUNCE_COOLDOWN: Duration = Duration::from_millis(2000);
const MAX_AUTH_BOUNCES: u8 = 5;
const MAX_EMPTY_PAGE_POLLS: u8 = 3;
const MAX_YTM_HYDRATION_POLLS: u8 = 4;
const YTCFG_PROBE_JS: &str = "(() => { try { const c = window.ytcfg; const g = (k) => (c && typeof c.get === 'function' ? c.get(k) : (c && c.data_ ? c.data_[k] : undefined)); return JSON.stringify({ loggedIn: !!g('LOGGED_IN'), sessionIndex: g('SESSION_INDEX') != null ? String(g('SESSION_INDEX')) : null, pageId: g('DELEGATED_SESSION_ID') ? String(g('DELEGATED_SESSION_ID')) : null }); } catch (_) { return '{}'; } })()";
const ESSENTIAL_AUTH_COOKIES: &[&str] = &[
    "SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID", "APISID", "SID", "__Secure-3PSID", "__Secure-1PSID",
    "HSID", "SSID", "LOGIN_INFO", "SIDCC", "__Secure-1PSIDCC", "__Secure-3PSIDCC", "__Secure-1PSIDTS", "__Secure-3PSIDTS", "SOCS", "CONSENT",
];

/// Errors returned while polling a local Chromium CDP endpoint for YouTube Music authentication.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CdpLoginError {
    #[error("sign-in was cancelled")] Cancelled,
    #[error("browser window was closed before completing sign-in")] BrowserClosed,
    #[error("sign-in timed out waiting for YouTube Music authentication")] Timeout,
    #[error("browser debug protocol error: {0}")] Protocol(String),
}

/// Authenticated YouTube Music session captured from an ephemeral CDP login popup.
#[derive(Clone, PartialEq, Eq)]
pub struct CdpCapturedSession { pub cookie_header: String, pub authuser: String, pub page_id: Option<String> }
impl fmt::Debug for CdpCapturedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CdpCapturedSession").field("cookie_header", &"[REDACTED]").field("authuser", &self.authuser).field("page_id", &self.page_id).finish()
    }
}

/// Cookie record returned by CDP `Storage.getCookies` or `Network.getAllCookies`.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpCookie {
    pub name: String, pub value: String, pub domain: String, #[serde(default)] pub path: String,
    #[serde(default)] pub expires: f64, #[serde(default)] pub secure: bool, #[serde(default)] pub http_only: bool,
}
impl fmt::Debug for CdpCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CdpCookie").field("name", &self.name).field("value", &"[REDACTED]").field("domain", &self.domain)
            .field("path", &self.path).field("expires", &self.expires).field("secure", &self.secure).field("http_only", &self.http_only).finish()
    }
}

/// Target descriptor returned by `GET /json/list` on Chromium's remote debugging endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CdpTargetInfo {
    #[serde(default)] pub id: String, #[serde(rename = "type", default)] pub target_type: String,
    #[serde(default)] pub url: String, #[serde(rename = "webSocketDebuggerUrl", default)] pub ws_url: Option<String>,
}
#[derive(Debug, Deserialize)]
struct CdpVersionInfo { #[serde(rename = "webSocketDebuggerUrl", default)] ws_url: Option<String> }
#[derive(Default)]
struct YtcfgProbe { logged_in: bool, session_index: Option<String>, page_id: Option<String> }

fn is_google_tld_suffix(suffix: &str) -> bool {
    suffix == "google.com" || matches!(suffix.split('.').collect::<Vec<_>>().as_slice(),
        ["google", cc] | ["google", "co" | "com", cc] if cc.len() == 2 && cc.bytes().all(|b| b.is_ascii_lowercase()))
}

fn parse_trusted_yt_host(url: &str) -> Option<String> {
    const BLOCKED: &[&str] = &["/signin", "/logout", "/signout", "/servicelogin", "/accountchooser", "/checkcookie", "/setsid", "/channel_switcher", "/account"];
    let p = Url::parse(url.trim()).ok()?;
    if p.scheme() != "https" || p.port().is_some() || !p.username().is_empty() || p.password().is_some() { return None; }
    let path = p.path().to_ascii_lowercase();
    (!BLOCKED.iter().any(|b| path == *b || path.strip_prefix(b).is_some_and(|r| r.starts_with('/')))).then(|| p.host_str().map(str::to_ascii_lowercase))?
}

/// Returns `true` when `url` is a signed-in HTTPS `music.youtube.com` destination (excluding
/// `/signin`, `/channel_switcher`, `/account`, and `accounts.google.com`).
pub fn is_ytm_signed_in_url(url: &str) -> bool { parse_trusted_yt_host(url).is_some_and(|h| h == "music.youtube.com") }

fn is_youtube_non_music_landing_url(url: &str) -> bool {
    parse_trusted_yt_host(url).is_some_and(|h| matches!(h.as_str(), "youtube.com" | "www.youtube.com" | "m.youtube.com"))
}

fn is_myaccount_google_url(url: &str) -> bool {
    Url::parse(url.trim()).ok().is_some_and(|p| p.scheme() == "https" && is_trusted_auth_navigation(&p)
        && p.host_str().map(str::to_ascii_lowercase).is_some_and(|h| {
            h == "myaccount.google.com" || h.strip_prefix("myaccount.").is_some_and(is_google_tld_suffix)
        }))
}

/// Returns `true` when `url` is a post-login Google Account landing page (`myaccount.google.com`,
/// `gds`/`ogs.google.com`, `www.google.com/`, or `accounts.google.com/ManageAccount`) that
/// stranded the `--app` login popup instead of continuing to YouTube Music.
pub fn is_google_account_landing_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url.trim()) else { return false };
    if parsed.scheme() != "https" || !is_trusted_auth_navigation(&parsed) { return false; }
    let Some(raw_host) = parsed.host_str() else { return false };
    let (host, path) = (raw_host.to_ascii_lowercase(), parsed.path());
    if host == "myaccount.google.com" || host.strip_prefix("myaccount.").is_some_and(is_google_tld_suffix)
        || matches!(host.as_str(), "gds.google.com" | "ogs.google.com") { return true; }
    if is_google_tld_suffix(&host) || host.strip_prefix("www.").is_some_and(is_google_tld_suffix) {
        return path.is_empty() || path == "/";
    }
    if host.strip_prefix("accounts.").is_some_and(is_google_tld_suffix) {
        if path.is_empty() || path == "/" { return true; }
        let lp = path.to_ascii_lowercase();
        const FLOWS: &[&str] = &[
            "/servicelogin", "/accountchooser", "/v3/signin", "/signin", "/interactivelogin",
            "/challenge", "/speedbump", "/o/oauth2", "/checkcookie", "/setsid", "/addsession", "/logout",
        ];
        if FLOWS.iter().any(|p| lp == *p || lp.strip_prefix(p).is_some_and(|r| r.starts_with('/'))) { return false; }
        return lp == "/manageaccount" || lp.starts_with("/manageaccount/")
            || lp == "/signoutoptions" || lp.starts_with("/signoutoptions/")
            || ((lp.starts_with("/b/") || lp.starts_with("/u/"))
                && (lp.ends_with("/manageaccount") || lp.contains("/manageaccount/")));
    }
    false
}

fn has_google_auth_cookies(cookies: &[CdpCookie]) -> bool {
    const AUTH: &[&str] = &["SID", "__Secure-3PSID", "__Secure-1PSID", "SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"];
    cookies.iter().any(|c| !c.value.trim().is_empty() && AUTH.contains(&c.name.trim()) && {
        let d = c.domain.trim().trim_start_matches('.').to_ascii_lowercase();
        is_google_tld_suffix(&d) || d.split_once('.').is_some_and(|(_, r)| is_google_tld_suffix(r))
            || d == "youtube.com" || d.ends_with(".youtube.com")
    })
}

fn ytm_cookie_domain_priority(domain: &str) -> Option<u8> {
    match domain.trim().to_ascii_lowercase().as_str() {
        "music.youtube.com" | ".music.youtube.com" => Some(3),
        ".youtube.com" | "youtube.com" => Some(2),
        "www.youtube.com" | ".www.youtube.com" => Some(1),
        _ => None,
    }
}

fn append_cookie_bounded(header: &mut String, name: &str, value: &str) {
    let extra = name.len() + 1 + value.len() + usize::from(!header.is_empty()) * 2;
    if header.len() + extra <= MAX_COOKIE_HEADER_BYTES {
        if !header.is_empty() { header.push_str("; "); }
        header.push_str(name); header.push('='); header.push_str(value);
    }
}

/// Filters CDP cookies to YouTube domains (`music.youtube.com` > `.youtube.com` > `www.youtube.com`),
/// deduplicates by name, requires (`SAPISID` | `__Secure-3PAPISID`) and (`SID` | `__Secure-3PSID`
/// | `HSID` | `SSID`), and returns a validated HTTP `Cookie` header string.
pub fn build_ytm_cookie_header(cookies: &[CdpCookie]) -> Option<String> {
    let mut selected: BTreeMap<&str, (u8, usize, &str)> = BTreeMap::new();
    for cookie in cookies {
        let Some(priority) = ytm_cookie_domain_priority(&cookie.domain) else { continue };
        let (name, value) = (cookie.name.trim(), cookie.value.trim());
        if name.is_empty() || value.is_empty()
            || name.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'=' || b == b';')
            || value.bytes().any(|b| b.is_ascii_control() || b == b';') { continue; }
        let path_len = cookie.path.len().max(1);
        if selected.get(name).is_some_and(|&(p, l, _)| p > priority || (p == priority && l <= path_len)) { continue; }
        selected.insert(name, (priority, path_len, value));
    }
    if !(selected.contains_key("SAPISID") || selected.contains_key("__Secure-3PAPISID"))
        || !["SID", "__Secure-3PSID", "HSID", "SSID"].iter().any(|k| selected.contains_key(k)) { return None; }
    let mut header = String::new();
    for (name, (_, _, value)) in &selected {
        if !header.is_empty() { header.push_str("; "); }
        header.push_str(name); header.push('='); header.push_str(value);
    }
    if header.len() > MAX_COOKIE_HEADER_BYTES {
        header.clear();
        for &k in ESSENTIAL_AUTH_COOKIES {
            if let Some(&(_, _, v)) = selected.get(k) { append_cookie_bounded(&mut header, k, v); }
        }
        for (name, (_, _, v)) in &selected {
            if !ESSENTIAL_AUTH_COOKIES.contains(name) { append_cookie_bounded(&mut header, name, v); }
        }
    }
    is_valid_cookie_header(&header).then_some(header)
}

fn normalize_loopback_ws_url(raw: &str, expected_port: u16) -> Option<String> {
    let mut parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "ws" || parsed.port() != Some(expected_port) { return None; }
    let host = parsed.host_str()?;
    if host.eq_ignore_ascii_case("localhost") { parsed.set_host(Some("127.0.0.1")).ok()?; }
    else if host != "127.0.0.1" { return None; }
    Some(parsed.to_string())
}

async fn send_cdp_call<S>(ws: &mut S, id: u64, method: &str, params: Option<Value>) -> Result<Value, String>
where
    S: SinkExt<Message> + StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    S::Error: fmt::Display,
{
    let payload = params.map_or_else(|| json!({"id": id, "method": method}), |p| json!({"id": id, "method": method, "params": p}));
    ws.send(Message::Text(payload.to_string().into())).await.map_err(|e| format!("failed to send CDP {method}: {e}"))?;
    while let Some(frame) = ws.next().await {
        match frame.map_err(|e| format!("CDP read error during {method}: {e}"))? {
            Message::Text(txt) => {
                let Ok(val) = serde_json::from_str::<Value>(&txt) else { continue };
                if val.get("id").and_then(Value::as_u64) == Some(id) {
                    if let Some(err) = val.get("error") { return Err(format!("CDP {method} error: {err}")); }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
            }
            Message::Ping(data) => { let _ = ws.send(Message::Pong(data)).await; }
            Message::Close(_) => return Err(format!("CDP socket closed before {method} response")),
            _ => {}
        }
    }
    Err(format!("CDP socket ended before {method} response"))
}

async fn cdp_oneshot(ws_url: &str, limit: Duration, id: u64, method: &str, params: Option<Value>) -> Option<Value> {
    let (mut ws, _) = tokio_timeout(limit, connect_async(ws_url)).await.ok()?.ok()?;
    let res = tokio_timeout(limit, send_cdp_call(&mut ws, id, method, params)).await.ok()?.ok();
    let _ = ws.close(None).await;
    res
}

fn parse_cookies_result(result: Value) -> Vec<CdpCookie> {
    result.get("cookies").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn clean_identity_token(raw: &str) -> Option<String> {
    let t = raw.trim();
    (!t.is_empty() && !t.bytes().any(|b| b.is_ascii_control())
        && !matches!(t.to_ascii_lowercase().as_str(), "none" | "null" | "undefined")).then(|| t.to_owned())
}

fn parse_ytcfg_eval_result(res: &Value) -> YtcfgProbe {
    let raw_val = res.get("result").unwrap_or(res);
    let raw_val = raw_val.get("value").unwrap_or(raw_val);
    let parsed;
    let obj = match raw_val {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(v) => { parsed = v; &parsed }
            Err(_) => return YtcfgProbe::default(),
        },
        other => other,
    };
    let str_field = |k: &str| obj.get(k).and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())))
        .and_then(|s| clean_identity_token(&s));
    YtcfgProbe {
        logged_in: obj.get("loggedIn").and_then(Value::as_bool).unwrap_or(false),
        session_index: str_field("sessionIndex"), page_id: str_field("pageId"),
    }
}

async fn best_effort_browser_close(browser_ws_url: Option<&str>) {
    if let Some(ws_url) = browser_ws_url { let _ = cdp_oneshot(ws_url, CDP_CLOSE_TIMEOUT, 2, "Browser.close", None).await; }
}

async fn fetch_all_cdp_cookies(browser_ws_url: Option<&str>, page_ws_url: Option<&str>, need_ytm: bool) -> Vec<CdpCookie> {
    let mut cookies = Vec::new();
    if let Some(ws_url) = browser_ws_url {
        if let Some(res) = cdp_oneshot(ws_url, CDP_IO_TIMEOUT, 1, "Storage.getCookies", None).await { cookies.extend(parse_cookies_result(res)); }
    }
    if cookies.is_empty() || (need_ytm && build_ytm_cookie_header(&cookies).is_none()) {
        if let Some(ws_url) = page_ws_url {
            if let Some(res) = cdp_oneshot(ws_url, CDP_IO_TIMEOUT, 1, "Network.getAllCookies", None).await { cookies.extend(parse_cookies_result(res)); }
        }
    }
    cookies
}

async fn try_bounce_landing_page(pages: &[&CdpTargetInfo], browser_ws: Option<&str>, port: u16, bounce_count: u8) -> bool {
    let sso_or_home = if bounce_count < 2 { YOUTUBE_SSO_URL } else { MUSIC_HOME_URL };
    if let Some(yt_page) = pages.iter().copied().find(|t| is_youtube_non_music_landing_url(&t.url)) {
        let Some(pws) = yt_page.ws_url.as_deref().and_then(|u| normalize_loopback_ws_url(u, port)) else { return false };
        let cookies = fetch_all_cdp_cookies(browser_ws, Some(&pws), true).await;
        let dest = if build_ytm_cookie_header(&cookies).is_some() { MUSIC_HOME_URL }
            else if has_google_auth_cookies(&cookies) { sso_or_home } else { return false };
        return cdp_oneshot(&pws, CDP_IO_TIMEOUT, 1, "Page.navigate", Some(json!({ "url": dest }))).await.is_some();
    }
    if let Some(acct_page) = pages.iter().copied().find(|t| is_google_account_landing_url(&t.url)) {
        let Some(pws) = acct_page.ws_url.as_deref().and_then(|u| normalize_loopback_ws_url(u, port)) else { return false };
        if is_myaccount_google_url(&acct_page.url) || has_google_auth_cookies(&fetch_all_cdp_cookies(browser_ws, Some(&pws), false).await) {
            return cdp_oneshot(&pws, CDP_IO_TIMEOUT, 1, "Page.navigate", Some(json!({ "url": sso_or_home }))).await.is_some();
        }
    }
    false
}

async fn sleep_checking_cancel(duration: Duration, cancel: &AtomicBool) -> bool {
    let end = Instant::now() + duration;
    loop {
        if cancel.load(Ordering::Relaxed) { return true; }
        let rem = end.saturating_duration_since(Instant::now());
        if rem.is_zero() { return false; }
        sleep(rem.min(CDP_CANCEL_SLICE)).await;
    }
}

async fn fetch_version_ws(client: &reqwest::Client, port: u16) -> Option<Option<String>> {
    let resp = client.get(format!("http://127.0.0.1:{port}/json/version")).send().await.ok()?;
    let info = resp.status().is_success().then_some(resp)?.json::<CdpVersionInfo>().await.ok()?;
    Some(info.ws_url.as_deref().and_then(|raw| normalize_loopback_ws_url(raw, port)))
}

async fn fetch_targets(client: &reqwest::Client, port: u16) -> Option<Vec<CdpTargetInfo>> {
    let resp = client.get(format!("http://127.0.0.1:{port}/json/list")).send().await.ok()?;
    resp.status().is_success().then_some(resp)?.json::<Vec<CdpTargetInfo>>().await.ok()
}

/// Polls a local Chromium CDP endpoint on `127.0.0.1:{port}` until Google Sign-In reaches YouTube
/// Music with valid `SAPISID` + session cookies (auto-bouncing Google Account landings via
/// `Page.navigate`), extracts `(authuser, page_id)`, sends `Browser.close`, and returns the session.
pub async fn poll_cdp_for_ytm_session(
    port: u16, cancel: Arc<AtomicBool>, mut child_alive: impl FnMut() -> bool, timeout: Duration,
) -> Result<CdpCapturedSession, CdpLoginError> {
    let client = reqwest::Client::builder().no_proxy().timeout(CDP_IO_TIMEOUT).build()
        .map_err(|e| CdpLoginError::Protocol(format!("failed to build loopback HTTP client: {e}")))?;
    let start = Instant::now();
    let (overall_deadline, startup_deadline) = (start + timeout, (start + timeout).min(start + CDP_STARTUP_WAIT_MAX));
    let mut browser_ws_url: Option<String> = loop {
        if cancel.load(Ordering::Relaxed) { return Err(CdpLoginError::Cancelled); }
        if !child_alive() { return Err(CdpLoginError::BrowserClosed); }
        if Instant::now() >= overall_deadline { return Err(CdpLoginError::Timeout); }
        if let Some(ws_opt) = fetch_version_ws(&client, port).await {
            if fetch_targets(&client, port).await.is_some() { break ws_opt; }
        }
        if Instant::now() >= startup_deadline {
            return Err(if Instant::now() >= overall_deadline { CdpLoginError::Timeout }
                else { CdpLoginError::Protocol("browser remote debugging endpoint did not respond within 15s".into()) });
        }
        if sleep_checking_cancel(CDP_STARTUP_POLL_STEP, &cancel).await { return Err(CdpLoginError::Cancelled); }
    };
    let (mut saw_page_target, mut empty_page_polls, mut ytm_ready_polls) = (false, 0u8, 0u8);
    let (mut bounce_count, mut last_bounce_at): (u8, Option<Instant>) = (0, None);
    loop {
        if cancel.load(Ordering::Relaxed) { best_effort_browser_close(browser_ws_url.as_deref()).await; return Err(CdpLoginError::Cancelled); }
        if !child_alive() { return Err(CdpLoginError::BrowserClosed); }
        if Instant::now() >= overall_deadline { best_effort_browser_close(browser_ws_url.as_deref()).await; return Err(CdpLoginError::Timeout); }
        if let Some(targets) = fetch_targets(&client, port).await {
            let pages: Vec<&CdpTargetInfo> = targets.iter().filter(|t| t.target_type == "page").collect();
            if pages.is_empty() {
                if saw_page_target {
                    empty_page_polls = empty_page_polls.saturating_add(1);
                    if empty_page_polls >= MAX_EMPTY_PAGE_POLLS { return Err(CdpLoginError::BrowserClosed); }
                }
            } else { saw_page_target = true; empty_page_polls = 0; }
            if browser_ws_url.is_none() && !pages.is_empty() { browser_ws_url = fetch_version_ws(&client, port).await.flatten(); }
            if let Some(page) = pages.iter().copied().find(|t| is_ytm_signed_in_url(&t.url)) {
                let page_ws = page.ws_url.as_deref().and_then(|u| normalize_loopback_ws_url(u, port));
                let cookies = fetch_all_cdp_cookies(browser_ws_url.as_deref(), page_ws.as_deref(), true).await;
                if let Some(cookie_header) = build_ytm_cookie_header(&cookies) {
                    ytm_ready_polls = ytm_ready_polls.saturating_add(1);
                    let (url_user, url_page) = Url::parse(&page.url).ok().map(|u| extract_authuser_from_url(&u)).unwrap_or((None, None));
                    let eval_params = json!({ "expression": YTCFG_PROBE_JS, "returnByValue": true });
                    let probe = match page_ws.as_deref() {
                        Some(ws) => cdp_oneshot(ws, CDP_IO_TIMEOUT, 2, "Runtime.evaluate", Some(eval_params)).await
                            .map(|v| parse_ytcfg_eval_result(&v)).unwrap_or_default(),
                        None => YtcfgProbe::default(),
                    };
                    if probe.logged_in || page_ws.is_none() || ytm_ready_polls >= MAX_YTM_HYDRATION_POLLS {
                        let authuser = probe.session_index.or(url_user).unwrap_or_else(|| "0".to_owned());
                        let page_id = probe.page_id.or(url_page);
                        best_effort_browser_close(browser_ws_url.as_deref()).await;
                        return Ok(CdpCapturedSession { cookie_header, authuser, page_id });
                    }
                } else { ytm_ready_polls = 0; }
            } else {
                ytm_ready_polls = 0;
                if bounce_count < MAX_AUTH_BOUNCES && last_bounce_at.is_none_or(|t| t.elapsed() >= BOUNCE_COOLDOWN)
                    && try_bounce_landing_page(&pages, browser_ws_url.as_deref(), port, bounce_count).await
                {
                    bounce_count += 1; last_bounce_at = Some(Instant::now());
                }
            }
        }
        if sleep_checking_cancel(CDP_POLL_INTERVAL, &cancel).await {
            best_effort_browser_close(browser_ws_url.as_deref()).await;
            return Err(CdpLoginError::Cancelled);
        }
    }
}

/// Polls a local Chromium CDP endpoint on `127.0.0.1:{port}` until Google Sign-In reaches YouTube
/// Music with valid `SAPISID` + session cookies, sends `Browser.close`, and returns the `Cookie` header.
pub async fn poll_cdp_for_ytm_cookies(
    port: u16, cancel: Arc<AtomicBool>, child_alive: impl FnMut() -> bool, timeout: Duration,
) -> Result<String, CdpLoginError> {
    poll_cdp_for_ytm_session(port, cancel, child_alive, timeout).await.map(|s| s.cookie_header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Mutex};
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};
    use tokio_tungstenite::accept_async;

    fn mk_cookie(name: &str, value: &str, domain: &str) -> CdpCookie {
        CdpCookie { name: name.into(), value: value.into(), domain: domain.into(), path: "/".into(), expires: -1.0, secure: true, http_only: true }
    }

    #[test]
    fn ytm_signed_in_url_detection_enforces_host_scheme_and_excludes_signin() {
        for ok in ["https://music.youtube.com/", "https://music.youtube.com/library?authuser=0", "https://MUSIC.YOUTUBE.COM/explore"] { assert!(is_ytm_signed_in_url(ok), "should accept {ok}"); }
        for bad in ["https://music.youtube.com/signin?next=/", "https://music.youtube.com/signin/v2", "https://music.youtube.com/channel_switcher", "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com%2F", "https://www.youtube.com/signin?action_handle_signin=true", "http://music.youtube.com/", "https://music.youtube.com.evil.com/", "about:blank"] { assert!(!is_ytm_signed_in_url(bad), "should reject {bad}"); }
    }

    #[test]
    fn google_account_landing_url_detects_post_login_pages_and_excludes_active_auth_flows() {
        for ok in ["https://myaccount.google.com/security-checkup", "https://myaccount.google.com/?utm_source=sign_in_no_continue", "https://myaccount.google.com/intro", "https://gds.google.com/web/chip", "https://ogs.google.com/u/0/widget/account", "https://www.google.com/", "https://www.google.fr/", "https://accounts.google.com/ManageAccount", "https://accounts.google.com/b/0/ManageAccount", "https://accounts.google.com/SignOutOptions", "https://accounts.google.com/"] { assert!(is_google_account_landing_url(ok), "should detect landing {ok}"); }
        for bad in ["https://accounts.google.com/v3/signin/identifier", "https://accounts.google.com/ServiceLogin", "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmyaccount.google.com%2FManageAccount", "https://accounts.google.com/AccountChooser", "https://accounts.google.com/InteractiveLogin", "https://accounts.google.com/signin/v2/challenge/pwd", "https://accounts.google.com/challenge/totp", "https://accounts.google.com/speedbump/gaplustos", "https://consent.google.com/m?continue=https%3A%2F%2Fmusic.youtube.com%2F", "https://consent.youtube.com/m?continue=https%3A%2F%2Fmusic.youtube.com%2F", "https://www.youtube.com/channel_switcher", "https://www.google.com/search?q=music", "http://myaccount.google.com/security-checkup", "https://myaccount.google.com.evil.com/"] { assert!(!is_google_account_landing_url(bad), "should NOT bounce {bad}"); }
    }

    #[test]
    fn cookie_header_filters_domains_deduplicates_by_priority_and_checks_sapisid_and_sid() {
        let cookies = vec![mk_cookie("SAPISID", "www_val", "www.youtube.com"), mk_cookie("SAPISID", "root_val", ".youtube.com"), mk_cookie("SAPISID", "music_val", "music.youtube.com"), mk_cookie("SID", "sid_root", ".youtube.com"), mk_cookie("SID", "sid_www", "www.youtube.com"), mk_cookie("PREF", "tz=Europe.Paris", ".youtube.com"), mk_cookie("NID", "google_only", ".google.com"), mk_cookie("BAD", "evil\r\nInject: 1", ".youtube.com")];
        let header = build_ytm_cookie_header(&cookies).expect("valid YTM cookies");
        assert!(header.contains("SAPISID=music_val") && header.contains("SID=sid_root") && header.contains("PREF=tz=Europe.Paris") && !header.contains("NID=") && !header.contains("BAD="));
        assert!(!format!("{:?}", cookies[0]).contains("www_val") && format!("{:?}", cookies[0]).contains("[REDACTED]"));
        assert!(build_ytm_cookie_header(&[mk_cookie("SAPISID", "a", ".youtube.com")]).is_none() && build_ytm_cookie_header(&[mk_cookie("SID", "b", ".youtube.com")]).is_none());
        assert_eq!(build_ytm_cookie_header(&[mk_cookie("__Secure-3PAPISID", "sp3", ".youtube.com"), mk_cookie("__Secure-3PSID", "sid3", ".youtube.com")]).as_deref(), Some("__Secure-3PAPISID=sp3; __Secure-3PSID=sid3"));
    }

    async fn spawn_mock_cdp_server(
        use_page_fallback: bool, simulate_myaccount_bounce: bool,
    ) -> (u16, Arc<AtomicBool>, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (close_received, bounced_to_ytm) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let navigated_urls = Arc::new(Mutex::new(Vec::<String>::new()));
        let (cf0, bf0, nl0, lp0) = (Arc::clone(&close_received), Arc::clone(&bounced_to_ytm), Arc::clone(&navigated_urls), Arc::new(AtomicUsize::new(0)));
        let handle = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (close_flag, bounce_flag, nav_log, list_polls) = (Arc::clone(&cf0), Arc::clone(&bf0), Arc::clone(&nl0), Arc::clone(&lp0));
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let Ok(n) = stream.peek(&mut buf).await else { return };
                    let head = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                    if head.contains("upgrade: websocket") {
                        let is_page = head.contains("/devtools/page/");
                        let Ok(mut ws) = accept_async(stream).await else { return };
                        while let Some(Ok(Message::Text(txt))) = ws.next().await {
                            let Ok(req) = serde_json::from_str::<Value>(&txt) else { continue };
                            let (id, method) = (req.get("id").and_then(Value::as_u64).unwrap_or(0), req.get("method").and_then(Value::as_str).unwrap_or(""));
                            let resp = match method {
                                "Page.navigate" if is_page => {
                                    if let Some(u) = req.pointer("/params/url").and_then(Value::as_str) {
                                        nav_log.lock().unwrap().push(u.to_owned());
                                        if u == YOUTUBE_SSO_URL { bounce_flag.store(true, Ordering::SeqCst); }
                                    }
                                    json!({"id": id, "result": {"frameId": "F1"}})
                                }
                                "Runtime.evaluate" if is_page && simulate_myaccount_bounce => json!({"id": id, "result": {"result": {"type": "string", "value": "{\"loggedIn\":true,\"sessionIndex\":\"1\",\"pageId\":\"10987654321\"}"}}}),
                                "Storage.getCookies" if !use_page_fallback => json!({"id": id, "result": {"cookies": [
                                    {"name": "SAPISID", "value": "sap_ok", "domain": ".youtube.com"}, {"name": "SID", "value": "sid_ok", "domain": ".youtube.com"}, {"name": "GOOGLE_SECRET", "value": "skip", "domain": ".google.com"}
                                ]}}),
                                "Storage.getCookies" => json!({"id": id, "result": {"cookies": []}}),
                                "Network.getAllCookies" if is_page => json!({"id": id, "result": {"cookies": [
                                    {"name": "__Secure-3PAPISID", "value": "p3_ok", "domain": "music.youtube.com"}, {"name": "HSID", "value": "hsid_ok", "domain": ".youtube.com"}
                                ]}}),
                                "Browser.close" => { close_flag.store(true, Ordering::SeqCst); json!({"id": id, "result": {}}) }
                                _ => json!({"id": id, "error": {"code": -32601, "message": "unknown"}}),
                            };
                            let _ = ws.send(Message::Text(resp.to_string().into())).await;
                            if method == "Browser.close" { let _ = ws.close(None).await; break; }
                        }
                    } else {
                        let _ = stream.read(&mut buf).await;
                        let req = String::from_utf8_lossy(&buf);
                        let body = if req.starts_with("GET /json/version") {
                            json!({"webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/browser/test")}).to_string()
                        } else if req.starts_with("GET /json/list") {
                            let poll = list_polls.fetch_add(1, Ordering::SeqCst);
                            let url = if simulate_myaccount_bounce && bounce_flag.load(Ordering::SeqCst) { "https://music.youtube.com/" }
                                else if poll < 2 { "https://accounts.google.com/ServiceLogin?service=youtube" }
                                else if simulate_myaccount_bounce { "https://myaccount.google.com/security-checkup" } else { "https://music.youtube.com/" };
                            json!([{"id": "P1", "type": "page", "url": url, "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/page/P1")}]).to_string()
                        } else { "{}".into() };
                        let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                    }
                });
            }
        });
        (port, close_received, navigated_urls, handle)
    }

    #[tokio::test]
    async fn end_to_end_loopback_cdp_captures_cookies_and_sends_browser_close() {
        let (port, closed, _, server) = spawn_mock_cdp_server(false, false).await;
        assert_eq!(poll_cdp_for_ytm_cookies(port, Arc::new(AtomicBool::new(false)), || true, Duration::from_secs(10)).await.unwrap(), "SAPISID=sap_ok; SID=sid_ok");
        assert!(closed.load(Ordering::SeqCst));
        server.abort();
    }

    #[tokio::test]
    async fn page_ws_network_get_all_cookies_fallback_succeeds_and_closes_browser() {
        let (port, closed, _, server) = spawn_mock_cdp_server(true, false).await;
        assert_eq!(poll_cdp_for_ytm_cookies(port, Arc::new(AtomicBool::new(false)), || true, Duration::from_secs(10)).await.unwrap(), "HSID=hsid_ok; __Secure-3PAPISID=p3_ok");
        assert!(closed.load(Ordering::SeqCst));
        server.abort();
    }

    #[tokio::test]
    async fn myaccount_security_checkup_auto_bounces_to_youtube_sso_and_extracts_ytcfg_identity() {
        let (port, closed, nav_urls, server) = spawn_mock_cdp_server(false, true).await;
        let session = poll_cdp_for_ytm_session(port, Arc::new(AtomicBool::new(false)), || true, Duration::from_secs(10)).await.unwrap();
        assert_eq!(nav_urls.lock().unwrap().as_slice(), &[YOUTUBE_SSO_URL.to_owned()]);
        assert_eq!(session, CdpCapturedSession { cookie_header: "SAPISID=sap_ok; SID=sid_ok".into(), authuser: "1".into(), page_id: Some("10987654321".into()) });
        assert!(!format!("{session:?}").contains("sap_ok") && format!("{session:?}").contains("[REDACTED]"));
        assert!(closed.load(Ordering::SeqCst));
        server.abort();
    }

    #[tokio::test]
    async fn cancel_browser_closed_and_timeout_errors_return_promptly() {
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(true)), || true, Duration::from_secs(5)).await, Err(CdpLoginError::Cancelled));
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(false)), || false, Duration::from_secs(5)).await, Err(CdpLoginError::BrowserClosed));
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(false)), || true, Duration::ZERO).await, Err(CdpLoginError::Timeout));
    }
}
