//! Loopback Chrome DevTools Protocol (CDP) cookie capture for ephemeral Google Sign-In.
//!
//! Enforces strict security and confinement invariants:
//! - Communicates exclusively over `127.0.0.1` with `.no_proxy()` enabled so system proxies never
//!   intercept local CDP traffic, and pins every WebSocket debugger URL to loopback + exact port.
//! - Waits until the user leaves `accounts.google.com` / `/signin` for `music.youtube.com` (or
//!   post-auth `youtube.com`) before extracting cookies.
//! - Filters cookies to YouTube domains (`music.youtube.com` > `.youtube.com` > `www.youtube.com`),
//!   requires `SAPISID`/`__Secure-3PAPISID` + session cookies, redacts values in `Debug`, and
//!   sends `Browser.close` over CDP before returning.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::time::{sleep, timeout as tokio_timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

use super::sapisid::{is_valid_cookie_header, MAX_COOKIE_HEADER_BYTES};

const CDP_STARTUP_WAIT_MAX: Duration = Duration::from_secs(15);
const CDP_STARTUP_POLL_STEP: Duration = Duration::from_millis(200);
const CDP_POLL_INTERVAL: Duration = Duration::from_millis(450);
const CDP_CANCEL_SLICE: Duration = Duration::from_millis(150);
const CDP_IO_TIMEOUT: Duration = Duration::from_secs(3);
const CDP_CLOSE_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_EMPTY_PAGE_POLLS: u8 = 3;
const ESSENTIAL_AUTH_COOKIES: &[&str] = &[
    "SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID", "APISID", "SID", "__Secure-3PSID",
    "__Secure-1PSID", "HSID", "SSID", "LOGIN_INFO", "SIDCC", "__Secure-1PSIDCC",
    "__Secure-3PSIDCC", "__Secure-1PSIDTS", "__Secure-3PSIDTS", "SOCS", "CONSENT",
];

/// Errors returned while polling a local Chromium CDP endpoint for YouTube Music cookies.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CdpLoginError {
    #[error("sign-in was cancelled")] Cancelled,
    #[error("browser window was closed before completing sign-in")] BrowserClosed,
    #[error("sign-in timed out waiting for YouTube Music authentication")] Timeout,
    #[error("browser debug protocol error: {0}")] Protocol(String),
}

/// Cookie record returned by CDP `Storage.getCookies` or `Network.getAllCookies`.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    #[serde(default)] pub path: String,
    #[serde(default)] pub expires: f64,
    #[serde(default)] pub secure: bool,
    #[serde(default)] pub http_only: bool,
}

impl fmt::Debug for CdpCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CdpCookie")
            .field("name", &self.name).field("value", &"[REDACTED]")
            .field("domain", &self.domain).field("path", &self.path)
            .field("expires", &self.expires).field("secure", &self.secure)
            .field("http_only", &self.http_only).finish()
    }
}

/// Target descriptor returned by `GET /json/list` on Chromium's remote debugging endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CdpTargetInfo {
    #[serde(default)] pub id: String,
    #[serde(rename = "type", default)] pub target_type: String,
    #[serde(default)] pub url: String,
    #[serde(rename = "webSocketDebuggerUrl", default)] pub ws_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CdpVersionInfo {
    #[serde(rename = "webSocketDebuggerUrl", default)] ws_url: Option<String>,
}

fn parse_trusted_yt_host(url: &str) -> Option<String> {
    const BLOCKED: &[&str] = &[
        "/signin", "/logout", "/signout", "/servicelogin", "/accountchooser", "/checkcookie", "/setsid",
    ];
    let parsed = Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "https" || parsed.port().is_some()
        || !parsed.username().is_empty() || parsed.password().is_some()
    {
        return None;
    }
    let path = parsed.path().to_ascii_lowercase();
    if BLOCKED.iter().any(|p| path == *p || path.strip_prefix(p).is_some_and(|r| r.starts_with('/'))) {
        return None;
    }
    Some(parsed.host_str()?.to_ascii_lowercase())
}

/// Returns `true` when `url` is a signed-in HTTPS `music.youtube.com` destination (excluding
/// `/signin` and other auth interstitial paths as well as `accounts.google.com`).
pub fn is_ytm_signed_in_url(url: &str) -> bool {
    parse_trusted_yt_host(url).is_some_and(|h| h == "music.youtube.com")
}

fn is_youtube_post_auth_url(url: &str) -> bool {
    parse_trusted_yt_host(url).is_some_and(|h| {
        matches!(h.as_str(), "music.youtube.com" | "youtube.com" | "www.youtube.com" | "m.youtube.com")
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
        header.push_str(name);
        header.push('=');
        header.push_str(value);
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
            || value.bytes().any(|b| b.is_ascii_control() || b == b';')
        {
            continue;
        }
        let path_len = cookie.path.len().max(1);
        if selected.get(name).is_some_and(|&(p, l, _)| p > priority || (p == priority && l <= path_len)) {
            continue;
        }
        selected.insert(name, (priority, path_len, value));
    }
    let has_sapisid = selected.contains_key("SAPISID") || selected.contains_key("__Secure-3PAPISID");
    let has_session = ["SID", "__Secure-3PSID", "HSID", "SSID"].iter().any(|k| selected.contains_key(k));
    if !has_sapisid || !has_session { return None; }

    let mut header = String::new();
    for (name, (_, _, value)) in &selected {
        if !header.is_empty() { header.push_str("; "); }
        header.push_str(name);
        header.push('=');
        header.push_str(value);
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

async fn send_cdp_command<S>(ws: &mut S, id: u64, method: &str) -> Result<Value, String>
where
    S: SinkExt<Message> + StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    S::Error: fmt::Display,
{
    ws.send(Message::Text(json!({ "id": id, "method": method }).to_string().into()))
        .await.map_err(|e| format!("failed to send CDP {method}: {e}"))?;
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

fn parse_cookies_result(result: Value) -> Vec<CdpCookie> {
    result.get("cookies").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

async fn best_effort_browser_close(browser_ws_url: Option<&str>) {
    let Some(ws_url) = browser_ws_url else { return };
    if let Ok(Ok((mut ws, _))) = tokio_timeout(CDP_CLOSE_TIMEOUT, connect_async(ws_url)).await {
        let _ = tokio_timeout(CDP_CLOSE_TIMEOUT, send_cdp_command(&mut ws, 2, "Browser.close")).await;
        let _ = ws.close(None).await;
    }
}

async fn fetch_cookies_and_maybe_close(browser_ws_url: Option<&str>, page_ws_url: Option<&str>) -> Option<String> {
    if let Some(ws_url) = browser_ws_url {
        if let Ok(Ok((mut ws, _))) = tokio_timeout(CDP_IO_TIMEOUT, connect_async(ws_url)).await {
            if let Ok(Ok(res)) = tokio_timeout(CDP_IO_TIMEOUT, send_cdp_command(&mut ws, 1, "Storage.getCookies")).await {
                if let Some(header) = build_ytm_cookie_header(&parse_cookies_result(res)) {
                    let _ = tokio_timeout(CDP_CLOSE_TIMEOUT, send_cdp_command(&mut ws, 2, "Browser.close")).await;
                    let _ = ws.close(None).await;
                    return Some(header);
                }
            }
            let _ = ws.close(None).await;
        }
    }
    if let Some(ws_url) = page_ws_url {
        if let Ok(Ok((mut ws, _))) = tokio_timeout(CDP_IO_TIMEOUT, connect_async(ws_url)).await {
            let res = tokio_timeout(CDP_IO_TIMEOUT, send_cdp_command(&mut ws, 1, "Network.getAllCookies")).await;
            let _ = ws.close(None).await;
            if let Ok(Ok(val)) = res {
                if let Some(header) = build_ytm_cookie_header(&parse_cookies_result(val)) {
                    best_effort_browser_close(browser_ws_url).await;
                    return Some(header);
                }
            }
        }
    }
    None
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
/// Music with valid `SAPISID` + session cookies, sends `Browser.close`, and returns the `Cookie` header.
pub async fn poll_cdp_for_ytm_cookies(
    port: u16, cancel: Arc<AtomicBool>, mut child_alive: impl FnMut() -> bool, timeout: Duration,
) -> Result<String, CdpLoginError> {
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

    let (mut saw_page_target, mut empty_page_polls) = (false, 0u8);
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
            let signed_in = pages.iter().copied().find(|t| is_ytm_signed_in_url(&t.url))
                .or_else(|| pages.iter().copied().find(|t| is_youtube_post_auth_url(&t.url)));
            if let Some(page) = signed_in {
                if browser_ws_url.is_none() { browser_ws_url = fetch_version_ws(&client, port).await.flatten(); }
                let page_ws = page.ws_url.as_deref().and_then(|u| normalize_loopback_ws_url(u, port));
                if let Some(h) = fetch_cookies_and_maybe_close(browser_ws_url.as_deref(), page_ws.as_deref()).await {
                    return Ok(h);
                }
            }
        }
        if sleep_checking_cancel(CDP_POLL_INTERVAL, &cancel).await {
            best_effort_browser_close(browser_ws_url.as_deref()).await;
            return Err(CdpLoginError::Cancelled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    fn mk_cookie(name: &str, value: &str, domain: &str) -> CdpCookie {
        CdpCookie { name: name.into(), value: value.into(), domain: domain.into(), path: "/".into(), expires: -1.0, secure: true, http_only: true }
    }

    #[test]
    fn ytm_signed_in_url_detection_enforces_host_scheme_and_excludes_signin() {
        for ok in ["https://music.youtube.com/", "https://music.youtube.com/library?authuser=0", "https://MUSIC.YOUTUBE.COM/explore"] {
            assert!(is_ytm_signed_in_url(ok), "should accept {ok}");
        }
        for bad in [
            "https://music.youtube.com/signin?next=/", "https://music.youtube.com/signin/v2",
            "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com%2F",
            "https://www.youtube.com/signin?action_handle_signin=true",
            "http://music.youtube.com/", "https://music.youtube.com.evil.com/", "about:blank",
        ] { assert!(!is_ytm_signed_in_url(bad), "should reject {bad}"); }
    }

    #[test]
    fn cookie_header_filters_domains_deduplicates_by_priority_and_checks_sapisid_and_sid() {
        let cookies = vec![
            mk_cookie("SAPISID", "www_val", "www.youtube.com"),
            mk_cookie("SAPISID", "root_val", ".youtube.com"),
            mk_cookie("SAPISID", "music_val", "music.youtube.com"),
            mk_cookie("SID", "sid_root", ".youtube.com"),
            mk_cookie("SID", "sid_www", "www.youtube.com"),
            mk_cookie("PREF", "tz=Europe.Paris", ".youtube.com"),
            mk_cookie("NID", "google_only", ".google.com"),
            mk_cookie("BAD", "evil\r\nInject: 1", ".youtube.com"),
        ];
        let header = build_ytm_cookie_header(&cookies).expect("valid YTM cookies");
        assert!(header.contains("SAPISID=music_val") && header.contains("SID=sid_root"));
        assert!(header.contains("PREF=tz=Europe.Paris") && !header.contains("NID=") && !header.contains("BAD="));
        let dbg = format!("{:?}", cookies[0]);
        assert!(!dbg.contains("www_val") && dbg.contains("[REDACTED]"));
        assert!(build_ytm_cookie_header(&[mk_cookie("SAPISID", "a", ".youtube.com")]).is_none());
        assert!(build_ytm_cookie_header(&[mk_cookie("SID", "b", ".youtube.com")]).is_none());
        let secure_pair = vec![mk_cookie("__Secure-3PAPISID", "sp3", ".youtube.com"), mk_cookie("__Secure-3PSID", "sid3", ".youtube.com")];
        assert_eq!(build_ytm_cookie_header(&secure_pair).as_deref(), Some("__Secure-3PAPISID=sp3; __Secure-3PSID=sid3"));
    }

    async fn spawn_mock_cdp_server(use_page_fallback: bool) -> (u16, Arc<AtomicBool>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let close_received = Arc::new(AtomicBool::new(false));
        let (close_flag, list_polls) = (Arc::clone(&close_received), Arc::new(AtomicUsize::new(0)));
        let handle = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (close_flag, list_polls) = (Arc::clone(&close_flag), Arc::clone(&list_polls));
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
                                "Storage.getCookies" if !use_page_fallback => json!({"id": id, "result": {"cookies": [
                                    {"name": "SAPISID", "value": "sap_ok", "domain": ".youtube.com"},
                                    {"name": "SID", "value": "sid_ok", "domain": ".youtube.com"},
                                    {"name": "GOOGLE_SECRET", "value": "skip", "domain": ".google.com"}
                                ]}}),
                                "Storage.getCookies" => json!({"id": id, "result": {"cookies": []}}),
                                "Network.getAllCookies" if is_page => json!({"id": id, "result": {"cookies": [
                                    {"name": "__Secure-3PAPISID", "value": "p3_ok", "domain": "music.youtube.com"},
                                    {"name": "HSID", "value": "hsid_ok", "domain": ".youtube.com"}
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
                            let url = if list_polls.fetch_add(1, Ordering::SeqCst) < 2 {
                                "https://accounts.google.com/ServiceLogin?service=youtube"
                            } else { "https://music.youtube.com/" };
                            json!([{"id": "P1", "type": "page", "url": url, "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/page/P1")}]).to_string()
                        } else { "{}".into() };
                        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        let _ = stream.write_all(resp.as_bytes()).await;
                    }
                });
            }
        });
        (port, close_received, handle)
    }

    #[tokio::test]
    async fn end_to_end_loopback_cdp_captures_cookies_and_sends_browser_close() {
        let (port, closed, server) = spawn_mock_cdp_server(false).await;
        let header = poll_cdp_for_ytm_cookies(port, Arc::new(AtomicBool::new(false)), || true, Duration::from_secs(10)).await.unwrap();
        assert_eq!(header, "SAPISID=sap_ok; SID=sid_ok");
        assert!(closed.load(Ordering::SeqCst), "Browser.close must be sent");
        server.abort();
    }

    #[tokio::test]
    async fn page_ws_network_get_all_cookies_fallback_succeeds_and_closes_browser() {
        let (port, closed, server) = spawn_mock_cdp_server(true).await;
        let header = poll_cdp_for_ytm_cookies(port, Arc::new(AtomicBool::new(false)), || true, Duration::from_secs(10)).await.unwrap();
        assert_eq!(header, "HSID=hsid_ok; __Secure-3PAPISID=p3_ok");
        assert!(closed.load(Ordering::SeqCst), "Browser.close must be sent");
        server.abort();
    }

    #[tokio::test]
    async fn cancel_browser_closed_and_timeout_errors_return_promptly() {
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(true)), || true, Duration::from_secs(5)).await, Err(CdpLoginError::Cancelled));
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(false)), || false, Duration::from_secs(5)).await, Err(CdpLoginError::BrowserClosed));
        assert_eq!(poll_cdp_for_ytm_cookies(1, Arc::new(AtomicBool::new(false)), || true, Duration::ZERO).await, Err(CdpLoginError::Timeout));
    }
}
