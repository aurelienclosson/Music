//! Cookie parsing, SAPISIDHASH signing, Google auth navigation allowlisting,
//! Netscape cookie serialization, and platform WebView cookie wiping.

#[cfg(windows)]
use std::time::Duration;

use sha1::{Digest, Sha1};
#[cfg(any(not(target_os = "android"), test))]
use tauri::Url;
#[cfg(not(target_os = "android"))]
use tauri::WebviewWindow;

#[cfg(not(target_os = "android"))]
use super::MUSIC_URL;
use super::{SavedIdentity, Session, MOBILE_COOKIE_SCOPE_VERSION};

#[cfg(any(target_os = "android", test))]
pub(super) fn valid_mobile_cookie_header(value: &str) -> bool {
    !value.is_empty() && value.len() <= 65_536 && !value.bytes().any(|b| b.is_ascii_control())
}

#[cfg(any(target_os = "android", test))]
pub(super) fn mobile_cookie_identity(
    before: &Session,
    refresh_only: bool,
    authuser: Option<String>,
    page_id: Option<String>,
) -> (String, Option<String>) {
    if refresh_only {
        return (before.authuser.clone(), before.page_id.clone());
    }
    (
        authuser
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "0".to_string()),
        page_id.filter(|p| !p.trim().is_empty() && p != "none"),
    )
}

pub(super) fn restored_identity(saved: SavedIdentity, android: bool) -> Session {
    let mut session = Session::default();
    if !saved.authuser.is_empty() {
        session.authuser = saved.authuser;
    }
    session.page_id = saved.page_id;
    session.cookie_scope_version = saved.cookie_scope_version;
    if !android || saved.cookie_scope_version == MOBILE_COOKIE_SCOPE_VERSION {
        if let (Some(ch), Some(sap)) = (saved.cookie_header, saved.sapisid) {
            if !ch.is_empty() && !sap.is_empty() {
                session.cookie_header = ch;
                session.sapisid = sap;
                session.signed_in = true;
                if let Some(name) = saved.name.filter(|n| !n.trim().is_empty()) {
                    session.name = name;
                }
            }
        }
    }
    session
}

#[cfg(any(target_os = "android", test))]
pub(super) fn sapisid_from_header(cookie_header: &str) -> Option<String> {
    let mut fallback = None;
    for part in cookie_header.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if !v.is_empty() {
                if k == "SAPISID" {
                    return Some(v.to_owned());
                }
                if k == "__Secure-3PAPISID"
                    || (fallback.is_none() && (k == "__Secure-1PAPISID" || k == "APISID"))
                {
                    fallback = Some(v.to_owned());
                }
            }
        }
    }
    fallback
}

#[cfg(any(not(target_os = "android"), test))]
fn is_google_country_domain(lower: &str) -> bool {
    let labels: Vec<&str> = lower.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let len = labels.len();
    // Matches `google.<cc>` or `<sub...>.google.<cc>` (e.g. accounts.google.fr, consent.google.de)
    if labels[len - 2] == "google"
        && labels[len - 1].len() == 2
        && labels[len - 1].bytes().all(|b| b.is_ascii_lowercase())
    {
        return true;
    }
    // Matches `google.co.<cc>` / `google.com.<cc>` (e.g. accounts.google.co.uk, google.com.br)
    if len >= 3
        && labels[len - 3] == "google"
        && matches!(labels[len - 2], "co" | "com")
        && labels[len - 1].len() == 2
        && labels[len - 1].bytes().all(|b| b.is_ascii_lowercase())
    {
        return true;
    }
    false
}

/// Checks whether a navigation URL belongs strictly to official HTTPS Google / YouTube auth hosts
/// (including localized Google country domains such as `accounts.google.fr`) or initial `about:blank`.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn is_trusted_auth_navigation(url: &Url) -> bool {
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

pub(super) fn sapisid_hash(ts: u64, sapisid: &str, origin: &str) -> String {
    let digest = Sha1::digest(format!("{ts} {sapisid} {origin}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(not(target_os = "android"))]
pub(super) type Cookie = tauri::webview::Cookie<'static>;

#[cfg(not(target_os = "android"))]
pub(super) fn google_cookies(window: &WebviewWindow) -> Vec<Cookie> {
    let mut all = Vec::new();
    for url in [
        MUSIC_URL,
        "https://www.youtube.com/",
        "https://accounts.google.com/",
        "https://www.google.com/",
    ] {
        if let Ok(parsed) = Url::parse(url) {
            if let Ok(found) = window.cookies_for_url(parsed) {
                for c in found {
                    if !all.iter().any(|a: &Cookie| {
                        a.name() == c.name() && a.domain() == c.domain() && a.path() == c.path()
                    }) {
                        all.push(c);
                    }
                }
            }
        }
    }
    all
}

#[cfg(not(target_os = "android"))]
pub(super) fn is_for_music(c: &Cookie) -> bool {
    c.domain()
        .map(|d| d.trim_start_matches('.'))
        .is_some_and(|d| d == "youtube.com" || d == "music.youtube.com")
}

#[cfg(not(target_os = "android"))]
pub(super) fn netscape(cookies: &[Cookie]) -> String {
    netscape_where(cookies, is_for_music)
}

#[cfg(not(target_os = "android"))]
fn netscape_where(cookies: &[Cookie], keep: impl Fn(&Cookie) -> bool) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for c in cookies.iter().filter(|c| keep(c)) {
        let domain = c.domain().unwrap_or("youtube.com");
        let expires = c
            .expires_datetime()
            .map(|t| t.unix_timestamp().max(0))
            .unwrap_or(0);
        out.push_str(&format!(
            "{}{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            if c.http_only().unwrap_or(false) {
                "#HttpOnly_"
            } else {
                ""
            },
            domain,
            if domain.starts_with('.') {
                "TRUE"
            } else {
                "FALSE"
            },
            c.path().unwrap_or("/"),
            if c.secure().unwrap_or(false) {
                "TRUE"
            } else {
                "FALSE"
            },
            expires,
            c.name(),
            c.value()
        ));
    }
    out
}

#[cfg(windows)]
pub(super) async fn wipe_cookies(window: &WebviewWindow) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let asked = window.with_webview(move |webview| {
        use webview2_com::{
            ClearBrowsingDataCompletedHandler,
            Microsoft::Web::WebView2::Win32::{
                ICoreWebView2Profile2, ICoreWebView2_13, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
            },
        };
        use windows::core::Interface;
        let done = tx.clone();
        let started = (|| -> windows::core::Result<()> {
            unsafe {
                let core = webview.controller().CoreWebView2()?;
                let profile: ICoreWebView2Profile2 =
                    core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
                profile.ClearBrowsingData(
                    COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
                    &ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                        let _ = done.send(());
                        Ok(())
                    })),
                )
            }
        })();
        if let Err(e) = started {
            log::warn!("cookies could not be cleared at the source: {e}");
            let _ = tx.send(());
        }
    });
    if asked.is_ok() {
        let _ =
            tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(4)))
                .await;
    }
}

#[cfg(all(not(windows), not(target_os = "android")))]
pub(super) async fn wipe_cookies(window: &WebviewWindow) {
    let _ = window.clear_all_browsing_data();
}
