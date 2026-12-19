//! Tauri IPC authentication commands and isolated desktop Google sign-in
//! WebView orchestration.

#[cfg(not(target_os = "android"))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use std::sync::Mutex;
#[cfg(not(target_os = "android"))]
use std::time::Duration;

#[cfg(not(target_os = "android"))]
use tauri::{webview::NewWindowResponse, Url, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

#[cfg(not(target_os = "android"))]
use super::account::extract_authuser_from_url;
#[cfg(not(target_os = "android"))]
use super::cookies::{google_cookies, is_trusted_auth_navigation, wipe_cookies};
#[cfg(target_os = "android")]
use super::mobile_verify::MobileCookieOutcome;
#[cfg(not(target_os = "android"))]
use super::LOGIN_LABEL;
use super::{Auth, AuthInfo, LOGIN_URL, SWITCH_URL};
use crate::ytm::Ytm;

/// Give up waiting for the sign-in window after this long.
#[cfg(not(target_os = "android"))]
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Monotonic generation counter to prevent stale auth tasks from previous login windows.
#[cfg(not(target_os = "android"))]
static AUTH_WINDOW_SESSION: AtomicU64 = AtomicU64::new(0);

#[cfg(not(target_os = "android"))]
const AUTH_PROBE: &str = r#"
(() => {
  for (const name of ['__TAURI__', '__TAURI_INTERNALS__', '__TAURI_IPC__', 'ipc']) {
    try { delete window[name]; } catch (_) {}
  }
  if (window.top !== window) return;
  let reported = false;
  const probe = () => {
    try {
      if (window.location.protocol === 'https:' && window.location.hostname === 'music.youtube.com') {
        const cfg = window.ytcfg;
        const loggedIn = !!(
          cfg &&
          ((typeof cfg.get === 'function' && cfg.get('LOGGED_IN')) ||
            (cfg.data_ && cfg.data_.LOGGED_IN))
        );
        if (!loggedIn) return;

        const sp = new URLSearchParams(window.location.search);
        let u = sp.get('authuser');
        let m = window.location.pathname.match(/\/u\/(\d+)/);
        if (m) u = m[1];
        let p = sp.get('pageId') || '';

        if ((u === null || u === undefined) && cfg && typeof cfg.get === 'function') {
          u = cfg.get('SESSION_INDEX');
          if (!p) p = cfg.get('DELEGATED_SESSION_ID') || '';
        }
        if ((u === null || u === undefined) && cfg && cfg.data_) {
          u = cfg.data_.SESSION_INDEX;
          if (!p) p = cfg.data_.DELEGATED_SESSION_ID || '';
        }

        const notify = (idx, pid) => {
          if (reported) return;
          reported = true;
          const finalIdx = (idx !== null && idx !== undefined && String(idx).trim() !== '') ? String(idx) : '0';
          const finalPid = (pid && String(pid).trim() !== '') ? String(pid) : 'none';
          document.title = '__SEAOW_AUTH__:' + finalIdx + ':' + finalPid;
          window.location.href = 'seaow-probe://identity/' + encodeURIComponent(finalIdx) + '/' + encodeURIComponent(finalPid);
        };

        if (u !== null && u !== undefined) {
          notify(u, p);
          return;
        }

        if (!reported && window.fetch) {
          window.fetch('/youtubei/v1/account/account_menu?prettyPrint=false', {
            method: 'POST',
            credentials: 'include',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              context: {
                client: {
                  clientName: 'WEB_REMIX',
                  clientVersion: (cfg && typeof cfg.get === 'function' && cfg.get('INNERTUBE_CLIENT_VERSION')) || '1.20261005.01.00',
                  hl: 'en',
                  gl: 'US'
                }
              }
            })
          }).then(r => r.json()).then(data => {
            let foundIdx = null;
            let foundPid = null;
            const scan = (obj) => {
              if (!obj || typeof obj !== 'object') return;
              if (obj.accountItemRenderer && obj.accountItemRenderer.isSelected) {
                const ep = obj.accountItemRenderer.serviceEndpoint && obj.accountItemRenderer.serviceEndpoint.selectActiveIdentityEndpoint;
                if (ep && ep.supportedTokens) {
                  for (const tok of ep.supportedTokens) {
                    if (tok.sessionIndex !== undefined && tok.sessionIndex !== null) foundIdx = String(tok.sessionIndex);
                    if (tok.pageId) foundPid = String(tok.pageId);
                  }
                }
              }
              for (const k of Object.keys(obj)) scan(obj[k]);
            };
            scan(data);
            if (foundIdx !== null) notify(foundIdx, foundPid);
          }).catch(() => {});
        }
      }
    } catch (e) {}
  };
  setInterval(probe, 250);
  window.addEventListener('DOMContentLoaded', probe);
  if (document.readyState !== 'loading') probe();
})();
"#;

fn emit(app: &AppHandle, info: &AuthInfo) {
    let _ = app.emit("seaow://auth", info);
}

#[tauri::command]
pub fn auth_state(
    caller: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
) -> Result<AuthInfo, String> {
    crate::require_main_window(&caller)?;
    Ok(auth.info())
}

#[tauri::command]
pub async fn auth_refresh(
    app: AppHandle,
    caller: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
    ytm: State<'_, Ytm>,
) -> Result<AuthInfo, String> {
    crate::require_main_window(&caller)?;
    auth.refresh(&app, &ytm).await;
    Ok(auth.info())
}

async fn open_auth_window(app: &AppHandle, start_url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = app.emit("seaow://mobile-auth", serde_json::json!({"url": start_url}));
        Ok(())
    }
    #[cfg(not(target_os = "android"))]
    {
        let session_id = AUTH_WINDOW_SESSION.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(existing) = app.get_webview_window(LOGIN_LABEL) {
            let _ = existing.destroy();
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let url = Url::parse(start_url).map_err(|e| e.to_string())?;

        let nav_authuser = Arc::new(Mutex::new(None::<String>));
        let nav_pageid = Arc::new(Mutex::new(None::<String>));
        let nav_u = nav_authuser.clone();
        let nav_p = nav_pageid.clone();
        let nav_u_cb = nav_authuser.clone();
        let nav_p_cb = nav_pageid.clone();

        let builder = crate::configure_secondary_webview(WebviewWindowBuilder::new(
            app,
            LOGIN_LABEL,
            WebviewUrl::External(url),
        ))
        .title(crate::app_name(app))
        .inner_size(520.0, 720.0)
        .center()
        .focused(true)
        .always_on_top(true)
        .initialization_script(AUTH_PROBE)
        .on_navigation(move |to| {
            if to.scheme() == "seaow-probe" {
                let path = to.path().trim_start_matches('/');
                let rest = if to.host_str() == Some("identity") {
                    Some(path)
                } else {
                    path.strip_prefix("identity/")
                };
                if let Some(rest) = rest {
                    let parts: Vec<&str> = rest.split('/').collect();
                    let user_idx = parts.first().unwrap_or(&"0").trim().to_string();
                    let pid = parts
                        .get(1)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty() && s != "none");
                    *nav_u_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(
                        if user_idx.is_empty() {
                            "0".to_string()
                        } else {
                            user_idx
                        },
                    );
                    *nav_p_cb.lock().unwrap_or_else(|e| e.into_inner()) = pid;
                }
                return false;
            }
            if !is_trusted_auth_navigation(to) {
                return false;
            }
            if to.host_str() == Some("music.youtube.com") {
                let (u, p) = extract_authuser_from_url(to);
                if let Some(user) = u {
                    *nav_u_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(user);
                }
                if let Some(page) = p {
                    *nav_p_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
                }
            }
            true
        })
        .on_new_window(|_url, _features| NewWindowResponse::Deny);

        let login_win = match builder.build() {
            Ok(win) => win,
            Err(e) => {
                log::warn!("sign-in window could not open: {e}");
                return Err(format!("sign_in_window_failed: {e}"));
            }
        };
        let _ = login_win.show();
        let _ = login_win.set_focus();

        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let started = std::time::Instant::now();
            let mut first_on_music: Option<std::time::Instant> = None;
            let mut detected_authuser = None;
            let mut detected_page_id = None;
            loop {
                tokio::time::sleep(Duration::from_millis(400)).await;
                if AUTH_WINDOW_SESSION.load(Ordering::SeqCst) != session_id {
                    return;
                }
                let Some(login) = handle.get_webview_window(LOGIN_LABEL) else {
                    break;
                };
                if started.elapsed() > LOGIN_TIMEOUT {
                    let _ = login.close();
                    break;
                }
                let on_music = login
                    .url()
                    .map(|u| u.host_str() == Some("music.youtube.com"))
                    .unwrap_or(false);
                if !on_music {
                    first_on_music = None;
                    continue;
                }
                let has_auth_cookie = google_cookies(&login)
                    .iter()
                    .any(|c| c.name() == "SAPISID" || c.name() == "__Secure-3PAPISID");
                if !has_auth_cookie {
                    *nav_u.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    *nav_p.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    first_on_music = None;
                    continue;
                }
                if first_on_music.is_none() {
                    first_on_music = Some(std::time::Instant::now());
                }
                if nav_u.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                    detected_authuser = nav_u.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    detected_page_id = nav_p.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let _ = login.hide();
                    break;
                }
                if let Ok(title) = login.title() {
                    if let Some(rest) = title.strip_prefix("__SEAOW_AUTH__:") {
                        let parts: Vec<&str> = rest.split(':').collect();
                        let user_idx = parts.first().unwrap_or(&"0").trim().to_string();
                        let pid = parts
                            .get(1)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty() && s != "none");
                        detected_authuser = Some(if user_idx.is_empty() {
                            "0".to_string()
                        } else {
                            user_idx
                        });
                        detected_page_id = pid;
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        let _ = login.hide();
                        break;
                    }
                }
                if let Ok(u) = login.url() {
                    let _ = login.eval(r#"
                        (() => {
                            try {
                                const cfg = window.ytcfg;
                                const loggedIn = !!(cfg && ((typeof cfg.get === 'function' && cfg.get('LOGGED_IN')) || (cfg.data_ && cfg.data_.LOGGED_IN)));
                                if (!loggedIn) return;
                                let idx = null;
                                let pid = '';
                                if (cfg && typeof cfg.get === 'function') {
                                    idx = cfg.get('SESSION_INDEX');
                                    pid = cfg.get('DELEGATED_SESSION_ID') || '';
                                }
                                if ((idx === null || idx === undefined) && cfg && cfg.data_) {
                                    idx = cfg.data_.SESSION_INDEX;
                                    pid = cfg.data_.DELEGATED_SESSION_ID || '';
                                }
                                if (idx !== null && idx !== undefined) {
                                    window.location.href = 'seaow-probe://identity/' + encodeURIComponent(String(idx)) + '/' + encodeURIComponent(String(pid || 'none'));
                                }
                            } catch (e) {}
                        })();
                    "#);
                    if let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "authuser") {
                        detected_authuser = Some(v.to_string());
                    }
                    if let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "pageId") {
                        detected_page_id = Some(v.to_string());
                    }
                    let music_duration = first_on_music.map(|t| t.elapsed()).unwrap_or_default();
                    if music_duration >= Duration::from_millis(2000) && has_auth_cookie {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        let _ = login.hide();
                        break;
                    }
                }
            }
            if AUTH_WINDOW_SESSION.load(Ordering::SeqCst) != session_id {
                return;
            }
            if detected_authuser.is_none() {
                detected_authuser = nav_authuser.lock().unwrap_or_else(|e| e.into_inner()).clone();
            }
            if detected_page_id.is_none() {
                detected_page_id = nav_pageid.lock().unwrap_or_else(|e| e.into_inner()).clone();
            }
            if let Some(login) = handle.get_webview_window(LOGIN_LABEL) {
                let _ = login.close();
            }
            let auth = handle.state::<Arc<Auth>>();
            if let Some(user_idx) = detected_authuser {
                auth.set_identity(user_idx, detected_page_id);
            } else if let Some(pid) = detected_page_id {
                let current = auth.authuser();
                auth.set_identity(current, Some(pid));
            }
            let ytm = handle.state::<Ytm>();
            auth.refresh(&handle, &ytm).await;
            emit(&handle, &auth.info());
        });
        Ok(())
    }
}

#[tauri::command]
pub async fn auth_login(app: AppHandle, caller: WebviewWindow) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    open_auth_window(&app, LOGIN_URL).await
}

#[tauri::command]
pub async fn auth_switch(
    app: AppHandle,
    caller: WebviewWindow,
    _auth: State<'_, Arc<Auth>>,
    ytm: State<'_, Ytm>,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    ytm.clear_page_cache();
    open_auth_window(&app, SWITCH_URL).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn auth_mobile_cookies(
    app: AppHandle,
    caller: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
    ytm: State<'_, Ytm>,
    cookie_header: String,
    authuser: Option<String>,
    page_id: Option<String>,
    cookie_scope_version: Option<u32>,
    refresh_only: Option<bool>,
) -> Result<AuthInfo, String> {
    crate::require_main_window(&caller)?;
    #[cfg(not(target_os = "android"))]
    {
        let _ = (
            app,
            auth,
            ytm,
            cookie_header,
            authuser,
            page_id,
            cookie_scope_version,
            refresh_only,
        );
        Err("mobile_auth_only".into())
    }
    #[cfg(target_os = "android")]
    {
        let (info, outcome) = auth
            .verify_and_apply_mobile_cookies_with_accounts(
                cookie_header,
                authuser,
                page_id,
                cookie_scope_version,
                refresh_only == Some(true),
                || ytm.account_menu(),
                || ytm.accounts_list(),
            )
            .await?;
        match outcome {
            MobileCookieOutcome::StaleEpoch => Ok(info),
            MobileCookieOutcome::Verified {
                switched,
                purge_offline,
                halt_playback,
            } => {
                ytm.clear_page_cache();
                if switched || halt_playback {
                    crate::player::halt(&app);
                }
                if switched {
                    if let Some(resolver) = app.try_state::<Arc<crate::resolve::Resolver>>() {
                        resolver.clear();
                    }
                    if let Some(native) = app.try_state::<Arc<crate::native::Native>>() {
                        native.reset();
                    }
                }
                if purge_offline {
                    if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
                        offline.purge_all(Some(&app));
                    }
                }
                emit(&app, &info);
                Ok(info)
            }
        }
    }
}

#[tauri::command]
pub async fn auth_logout(
    app: AppHandle,
    caller: WebviewWindow,
    auth: State<'_, Arc<Auth>>,
    resolver: State<'_, Arc<crate::resolve::Resolver>>,
) -> Result<AuthInfo, String> {
    crate::require_main_window(&caller)?;
    auth.sign_out_locally();
    #[cfg(not(target_os = "android"))]
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(all) = window.cookies() {
            for c in all {
                let domain = c.domain().unwrap_or("").to_lowercase();
                if domain.contains("google.")
                    || domain.contains("youtube.")
                    || domain.contains("gstatic.")
                {
                    let _ = window.delete_cookie(c);
                }
            }
        }
        wipe_cookies(&window).await;
    }
    let _ = app.emit("seaow://mobile-auth-clear", serde_json::json!({}));
    auth.sign_out_locally();
    if let Some(ytm) = app.try_state::<Ytm>() {
        ytm.clear_page_cache();
    }
    if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
        offline.purge_all(Some(&app));
    }
    crate::player::halt(&app);
    resolver.clear();
    let info = auth.info();
    emit(&app, &info);
    Ok(info)
}
