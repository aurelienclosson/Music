//! Loopback WebDriver BiDi session capture for Firefox-family browsers (Firefox, LibreWolf,
//! Zen Browser, Floorp — native, Flatpak, or Snap) without Geckodriver.
//!
//! Speaks W3C WebDriver BiDi strictly over `ws://127.0.0.1:<port>/session`, reuses all
//! [`super::cdp_login`] YouTube cookie filtering, passive SSO bouncing, and `window.ytcfg`
//! extraction helpers, redacts secrets in logs, and closes Firefox cleanly via `browser.close`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::time::timeout as tokio_timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

use super::cdp_login::{
    build_ytm_cookie_header, has_google_auth_cookies, is_google_account_landing_url,
    is_myaccount_google_url, is_youtube_non_music_landing_url, is_youtube_oops_url,
    is_ytm_signed_in_url, parse_ytcfg_eval_result, scrub_url_for_log, sleep_checking_cancel,
    CdpCapturedSession, CdpCookie, CdpLoginError, YtcfgProbe, GOOGLE_YT_PASSIVE_SSO_URL,
    MUSIC_HOME_URL, YTCFG_PROBE_JS,
};
use super::sapisid::{extract_authuser_from_url, GOOGLE_LOGIN_URL};

const BIDI_STARTUP_WAIT_MAX: Duration = Duration::from_secs(25);
const BIDI_STARTUP_POLL_STEP: Duration = Duration::from_millis(250);
const BIDI_POLL_INTERVAL: Duration = Duration::from_millis(450);
const BIDI_IO_TIMEOUT: Duration = Duration::from_secs(4);
const BIDI_CLOSE_TIMEOUT: Duration = Duration::from_millis(900);
const BOUNCE_COOLDOWN: Duration = Duration::from_millis(2000);
const MAX_AUTH_BOUNCES: u8 = 5;
const MAX_EMPTY_CONTEXT_POLLS: u8 = 4;
const MAX_YTM_HYDRATION_POLLS: u8 = 4;
const SIGNED_OUT_YTM_BOUNCE_POLLS: u8 = 2;

#[derive(Debug, Clone)]
struct BidiContext {
    id: String,
    url: String,
}

async fn send_bidi_call<S>(
    ws: &mut S,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, String>
where
    S: SinkExt<Message>
        + StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + Unpin,
    S::Error: std::fmt::Display,
{
    let req = json!({ "id": id, "method": method, "params": params });
    ws.send(Message::Text(req.to_string().into()))
        .await
        .map_err(|e| format!("failed to send BiDi {method}: {e}"))?;
    while let Some(frame) = ws.next().await {
        match frame.map_err(|e| format!("BiDi read error during {method}: {e}"))? {
            Message::Text(txt) => {
                let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                    continue;
                };
                if val.get("id").and_then(Value::as_u64) == Some(id) {
                    if val.get("type").and_then(Value::as_str) == Some("error")
                        || val.get("error").is_some()
                    {
                        let msg = val
                            .get("message")
                            .and_then(Value::as_str)
                            .or_else(|| val.get("error").and_then(Value::as_str))
                            .unwrap_or("unknown error");
                        return Err(format!("BiDi {method} error: {msg}"));
                    }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
            }
            Message::Ping(data) => {
                let _ = ws.send(Message::Pong(data)).await;
            }
            Message::Close(_) => {
                return Err(format!("BiDi socket closed before {method} response"));
            }
            _ => {}
        }
    }
    Err(format!("BiDi socket ended before {method} response"))
}

fn parse_bidi_contexts(result: &Value) -> Vec<BidiContext> {
    let mut out = Vec::new();
    let Some(list) = result.get("contexts").and_then(Value::as_array) else {
        return out;
    };
    for item in list {
        let Some(id) = item.get("context").and_then(Value::as_str) else {
            continue;
        };
        let url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        out.push(BidiContext {
            id: id.to_owned(),
            url,
        });
    }
    out
}

/// Converts W3C WebDriver BiDi `storage.getCookies` response items into [`CdpCookie`].
pub(crate) fn parse_bidi_cookies(result: &Value) -> Vec<CdpCookie> {
    let Some(list) = result.get("cookies").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut cookies = Vec::with_capacity(list.len());
    for item in list {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(domain) = item.get("domain").and_then(Value::as_str) else {
            continue;
        };
        let value = match item.get("value") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Object(obj)) => {
                if obj.get("type").and_then(Value::as_str) != Some("string") {
                    continue;
                }
                match obj.get("value").and_then(Value::as_str) {
                    Some(s) => s.to_owned(),
                    None => continue,
                }
            }
            _ => continue,
        };
        cookies.push(CdpCookie {
            name: name.to_owned(),
            value,
            domain: domain.to_owned(),
            path: item
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("/")
                .to_owned(),
            expires: item.get("expiry").and_then(Value::as_f64).unwrap_or(-1.0),
            secure: item.get("secure").and_then(Value::as_bool).unwrap_or(false),
            http_only: item
                .get("httpOnly")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    cookies
}

async fn best_effort_bidi_close<S>(ws: &mut S, seq: &mut u64)
where
    S: SinkExt<Message>
        + StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + Unpin,
    S::Error: std::fmt::Display,
{
    *seq += 1;
    let close_res = tokio_timeout(
        BIDI_CLOSE_TIMEOUT,
        send_bidi_call(ws, *seq, "browser.close", json!({})),
    )
    .await;
    if close_res.is_err() {
        *seq += 1;
        let _ = tokio_timeout(
            BIDI_CLOSE_TIMEOUT,
            send_bidi_call(ws, *seq, "session.end", json!({})),
        )
        .await;
    }
    let _ = ws.close().await;
}

/// Polls a local Firefox WebDriver BiDi endpoint on `ws://127.0.0.1:{port}/session` until Google
/// Sign-In reaches YouTube Music with valid `SAPISID` + session cookies, extracts `(authuser,
/// page_id)`, closes the browser via `browser.close`, and returns [`CdpCapturedSession`].
pub async fn poll_bidi_for_ytm_session(
    port: u16,
    cancel: Arc<AtomicBool>,
    mut child_alive: impl FnMut() -> bool,
    timeout: Duration,
) -> Result<CdpCapturedSession, CdpLoginError> {
    let ws_url = format!("ws://127.0.0.1:{port}/session");
    let start = Instant::now();
    let overall_deadline = start + timeout;
    let startup_deadline = overall_deadline.min(start + BIDI_STARTUP_WAIT_MAX);
    let mut seq = 0u64;
    let mut dead_startup_polls = 0u8;

    let mut ws = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CdpLoginError::Cancelled);
        }
        if Instant::now() >= overall_deadline {
            return Err(CdpLoginError::Timeout);
        }
        if let Ok(Ok((mut socket, _))) = tokio_timeout(BIDI_IO_TIMEOUT, connect_async(&ws_url)).await
        {
            seq += 1;
            let new_res = tokio_timeout(
                BIDI_IO_TIMEOUT,
                send_bidi_call(&mut socket, seq, "session.new", json!({ "capabilities": {} })),
            )
            .await;
            if matches!(new_res, Ok(Ok(_))) {
                log::info!("bidi_login: connected to loopback WebDriver BiDi session");
                break socket;
            }
        }
        if !child_alive() {
            dead_startup_polls = dead_startup_polls.saturating_add(1);
            if dead_startup_polls >= 2 {
                return Err(CdpLoginError::BrowserClosed);
            }
        } else {
            dead_startup_polls = 0;
        }
        if Instant::now() >= startup_deadline {
            return Err(if Instant::now() >= overall_deadline {
                CdpLoginError::Timeout
            } else {
                CdpLoginError::Protocol(
                    "Firefox WebDriver BiDi endpoint did not respond within 25s".into(),
                )
            });
        }
        if sleep_checking_cancel(BIDI_STARTUP_POLL_STEP, &cancel).await {
            return Err(CdpLoginError::Cancelled);
        }
    };

    let (mut saw_context, mut empty_polls, mut ytm_ready_polls, mut signed_out_polls) =
        (false, 0u8, 0u8, 0u8);
    let (mut bounce_count, mut last_bounce_at): (u8, Option<Instant>) = (0, None);
    let mut last_logged_page = String::new();

    loop {
        if cancel.load(Ordering::Relaxed) {
            best_effort_bidi_close(&mut ws, &mut seq).await;
            return Err(CdpLoginError::Cancelled);
        }
        if Instant::now() >= overall_deadline {
            best_effort_bidi_close(&mut ws, &mut seq).await;
            return Err(CdpLoginError::Timeout);
        }

        seq += 1;
        let tree_res = tokio_timeout(
            BIDI_IO_TIMEOUT,
            send_bidi_call(&mut ws, seq, "browsingContext.getTree", json!({})),
        )
        .await;

        let Ok(Ok(tree_val)) = tree_res else {
            return Err(CdpLoginError::BrowserClosed);
        };
        let contexts = parse_bidi_contexts(&tree_val);
        if contexts.is_empty() {
            if saw_context {
                empty_polls = empty_polls.saturating_add(1);
                if empty_polls >= MAX_EMPTY_CONTEXT_POLLS {
                    return Err(CdpLoginError::BrowserClosed);
                }
            }
        } else {
            saw_context = true;
            empty_polls = 0;
            let summary = scrub_url_for_log(&contexts[0].url);
            if summary != last_logged_page {
                log::info!(
                    "bidi_login: active page {summary} (contexts={})",
                    contexts.len()
                );
                last_logged_page = summary;
            }
        }

        if let Some(page) = contexts.iter().find(|c| is_ytm_signed_in_url(&c.url)) {
            seq += 1;
            let cookies = tokio_timeout(
                BIDI_IO_TIMEOUT,
                send_bidi_call(&mut ws, seq, "storage.getCookies", json!({})),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .map(|v| parse_bidi_cookies(&v))
            .unwrap_or_default();

            if let Some(cookie_header) = build_ytm_cookie_header(&cookies) {
                signed_out_polls = 0;
                ytm_ready_polls = ytm_ready_polls.saturating_add(1);
                let (url_user, url_page) = Url::parse(&page.url)
                    .ok()
                    .map(|u| extract_authuser_from_url(&u))
                    .unwrap_or((None, None));
                seq += 1;
                let eval_params = json!({
                    "expression": YTCFG_PROBE_JS,
                    "target": { "context": page.id },
                    "awaitPromise": false,
                });
                let probe = tokio_timeout(
                    BIDI_IO_TIMEOUT,
                    send_bidi_call(&mut ws, seq, "script.evaluate", eval_params),
                )
                .await
                .ok()
                .and_then(Result::ok)
                .map(|v| parse_ytcfg_eval_result(&v))
                .unwrap_or_else(YtcfgProbe::default);

                if probe.logged_in || ytm_ready_polls >= MAX_YTM_HYDRATION_POLLS {
                    let authuser = probe
                        .session_index
                        .or(url_user)
                        .unwrap_or_else(|| "0".to_owned());
                    let page_id = probe.page_id.or(url_page);
                    log::info!(
                        "bidi_login: captured YTM session (logged_in={}, authuser={authuser}, has_page_id={})",
                        probe.logged_in,
                        page_id.is_some()
                    );
                    best_effort_bidi_close(&mut ws, &mut seq).await;
                    return Ok(CdpCapturedSession {
                        cookie_header,
                        authuser,
                        page_id,
                    });
                }
            } else {
                ytm_ready_polls = 0;
                signed_out_polls = signed_out_polls.saturating_add(1);
                if signed_out_polls >= SIGNED_OUT_YTM_BOUNCE_POLLS
                    && has_google_auth_cookies(&cookies)
                    && bounce_count < MAX_AUTH_BOUNCES
                    && last_bounce_at.is_none_or(|t| t.elapsed() >= BOUNCE_COOLDOWN)
                {
                    log::info!(
                        "bidi_login: signed-out music.youtube.com with Google cookies; bouncing to passive YouTube SSO"
                    );
                    seq += 1;
                    let nav = json!({
                        "context": page.id,
                        "url": GOOGLE_YT_PASSIVE_SSO_URL,
                        "wait": "none",
                    });
                    if tokio_timeout(
                        BIDI_IO_TIMEOUT,
                        send_bidi_call(&mut ws, seq, "browsingContext.navigate", nav),
                    )
                    .await
                    .is_ok_and(|r| r.is_ok())
                    {
                        bounce_count += 1;
                        signed_out_polls = 0;
                        last_bounce_at = Some(Instant::now());
                    }
                }
            }
        } else {
            ytm_ready_polls = 0;
            signed_out_polls = 0;
            let bounce_target = contexts.iter().find(|c| {
                is_youtube_oops_url(&c.url)
                    || is_youtube_non_music_landing_url(&c.url)
                    || is_google_account_landing_url(&c.url)
            });
            if let Some(target) = bounce_target {
                if bounce_count < MAX_AUTH_BOUNCES
                    && last_bounce_at.is_none_or(|t| t.elapsed() >= BOUNCE_COOLDOWN)
                {
                    seq += 1;
                    let cookies = tokio_timeout(
                        BIDI_IO_TIMEOUT,
                        send_bidi_call(&mut ws, seq, "storage.getCookies", json!({})),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .map(|v| parse_bidi_cookies(&v))
                    .unwrap_or_default();
                    let dest = if build_ytm_cookie_header(&cookies).is_some() {
                        Some(MUSIC_HOME_URL)
                    } else if is_youtube_oops_url(&target.url) {
                        Some(if has_google_auth_cookies(&cookies) {
                            GOOGLE_YT_PASSIVE_SSO_URL
                        } else {
                            GOOGLE_LOGIN_URL
                        })
                    } else if is_myaccount_google_url(&target.url)
                        || has_google_auth_cookies(&cookies)
                    {
                        Some(GOOGLE_YT_PASSIVE_SSO_URL)
                    } else {
                        None
                    };
                    if let Some(url) = dest {
                        log::info!(
                            "bidi_login: bouncing {} -> {}",
                            scrub_url_for_log(&target.url),
                            scrub_url_for_log(url)
                        );
                        seq += 1;
                        let nav = json!({
                            "context": target.id,
                            "url": url,
                            "wait": "none",
                        });
                        if tokio_timeout(
                            BIDI_IO_TIMEOUT,
                            send_bidi_call(&mut ws, seq, "browsingContext.navigate", nav),
                        )
                        .await
                        .is_ok_and(|r| r.is_ok())
                        {
                            bounce_count += 1;
                            last_bounce_at = Some(Instant::now());
                        }
                    }
                }
            }
        }

        if sleep_checking_cancel(BIDI_POLL_INTERVAL, &cancel).await {
            best_effort_bidi_close(&mut ws, &mut seq).await;
            return Err(CdpLoginError::Cancelled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    #[test]
    fn parse_bidi_cookies_handles_bytes_value_objects_and_filters_ytm() {
        let raw = json!({
            "cookies": [
                {
                    "name": "SAPISID",
                    "value": { "type": "string", "value": "sap_ff" },
                    "domain": ".youtube.com",
                    "path": "/",
                    "secure": true,
                    "httpOnly": false
                },
                {
                    "name": "SID",
                    "value": { "type": "string", "value": "sid_ff" },
                    "domain": ".youtube.com",
                    "path": "/",
                    "secure": true,
                    "httpOnly": true
                },
                {
                    "name": "RAW_BIN",
                    "value": { "type": "base64", "value": "AAAA" },
                    "domain": ".youtube.com"
                }
            ]
        });
        let cookies = parse_bidi_cookies(&raw);
        assert_eq!(cookies.len(), 2);
        assert_eq!(
            build_ytm_cookie_header(&cookies).as_deref(),
            Some("SAPISID=sap_ff; SID=sid_ff")
        );
    }

    #[tokio::test]
    async fn loopback_bidi_session_bounces_myaccount_captures_cookies_and_closes_firefox() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let closed = Arc::new(AtomicBool::new(false));
        let bounced = Arc::new(AtomicBool::new(false));
        let polls = Arc::new(AtomicUsize::new(0));
        let (closed_s, bounced_s, polls_s) =
            (Arc::clone(&closed), Arc::clone(&bounced), Arc::clone(&polls));

        let server = tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let Ok(mut ws) = accept_async(stream).await else {
                return;
            };
            while let Some(Ok(Message::Text(txt))) = ws.next().await {
                let Ok(req) = serde_json::from_str::<Value>(&txt) else {
                    continue;
                };
                let id = req.get("id").and_then(Value::as_u64).unwrap_or(0);
                let method = req.get("method").and_then(Value::as_str).unwrap_or("");
                let resp = match method {
                    "session.new" => json!({
                        "type": "success",
                        "id": id,
                        "result": { "sessionId": "ff-1", "capabilities": {} }
                    }),
                    "browsingContext.getTree" => {
                        let p = polls_s.fetch_add(1, Ordering::SeqCst);
                        let url = if bounced_s.load(Ordering::SeqCst) {
                            "https://music.youtube.com/"
                        } else if p == 0 {
                            "https://accounts.google.com/ServiceLogin?service=youtube"
                        } else {
                            "https://myaccount.google.com/security-checkup"
                        };
                        json!({
                            "type": "success",
                            "id": id,
                            "result": { "contexts": [{ "context": "ctx-1", "url": url }] }
                        })
                    }
                    "browsingContext.navigate" => {
                        if req.pointer("/params/url").and_then(Value::as_str)
                            == Some(GOOGLE_YT_PASSIVE_SSO_URL)
                        {
                            bounced_s.store(true, Ordering::SeqCst);
                        }
                        json!({ "type": "success", "id": id, "result": { "navigation": "nav-1" } })
                    }
                    "storage.getCookies" => {
                        let cookies = if bounced_s.load(Ordering::SeqCst) {
                            json!([
                                { "name": "SAPISID", "value": { "type": "string", "value": "sap_ok" }, "domain": ".youtube.com" },
                                { "name": "SID", "value": { "type": "string", "value": "sid_ok" }, "domain": ".youtube.com" }
                            ])
                        } else {
                            json!([
                                { "name": "SID", "value": { "type": "string", "value": "gsid" }, "domain": ".google.com" }
                            ])
                        };
                        json!({ "type": "success", "id": id, "result": { "cookies": cookies } })
                    }
                    "script.evaluate" => json!({
                        "type": "success",
                        "id": id,
                        "result": {
                            "type": "success",
                            "result": {
                                "type": "string",
                                "value": "{\"loggedIn\":true,\"sessionIndex\":\"0\",\"pageId\":\"10987\"}"
                            }
                        }
                    }),
                    "browser.close" => {
                        closed_s.store(true, Ordering::SeqCst);
                        json!({ "type": "success", "id": id, "result": {} })
                    }
                    _ => json!({ "type": "error", "id": id, "error": "unknown command" }),
                };
                let _ = ws.send(Message::Text(resp.to_string().into())).await;
                if method == "browser.close" {
                    let _ = ws.close(None).await;
                    break;
                }
            }
        });

        let session = poll_bidi_for_ytm_session(
            port,
            Arc::new(AtomicBool::new(false)),
            || true,
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        assert_eq!(
            session,
            CdpCapturedSession {
                cookie_header: "SAPISID=sap_ok; SID=sid_ok".into(),
                authuser: "0".into(),
                page_id: Some("10987".into()),
            }
        );
        assert!(closed.load(Ordering::SeqCst));
        server.abort();
    }
}
