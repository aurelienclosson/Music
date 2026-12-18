//! Synchronises custom playlist covers with YouTube Music via an automated hidden webview session.
//!
//! When the user changes a playlist cover in Seaow Music, this automation loads the playlist on
//! music.youtube.com using the user's active session, triggers the official cover upload/removal flow,
//! and reports remote success only after the matching playlist mutation is acknowledged.
//! Unknown responses, closed dialogs and timeouts preserve the local cover without claiming a sync.
//! The session runs completely in the background without creating any visible window.

#[cfg(not(target_os = "android"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_os = "android"))]
use std::time::Duration;
use tauri::{AppHandle, Manager};
#[cfg(not(target_os = "android"))]
use tauri::{Url, WebviewUrl, WebviewWindowBuilder};

use crate::auth::{self, Auth};
use crate::fs_secure;
use crate::paths;
use crate::settings::{SettingsPatch, SettingsStore};

#[cfg(not(target_os = "android"))]
fn decode_uri(s: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = s.bytes();
    while let Some(b) = chars.next() {
        if b == b'%' {
            if let (Some(h1), Some(h2)) = (chars.next(), chars.next()) {
                let hex_str = [h1, h2];
                if let Ok(s) = std::str::from_utf8(&hex_str) {
                    if let Ok(val) = u8::from_str_radix(s, 16) {
                        bytes.push(val);
                        continue;
                    }
                }
            }
        }
        bytes.push(b);
    }
    String::from_utf8_lossy(&bytes).to_string()
}

fn is_safe_playlist_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Only an acknowledged, matching playlist-cover mutation proves remote success.
/// Reasons are closed codes: page text and response bodies must never reach the UI.
#[cfg(not(target_os = "android"))]
fn classify_sync_completion(message: &str, removing: bool) -> Result<(), String> {
    let expected = if removing { "playlist_cover_remove_verified" } else { "playlist_cover_update_verified" };
    let (status, reason) = message.split_once('/').unwrap_or(("", ""));
    if status == "ok" && reason == expected {
        return Ok(());
    }
    let rejected = status == "err"
        || reason.starts_with("verification_required")
        || reason.starts_with("ytm_error");
    Err(if rejected { "cover_sync_failed:rejected" } else { "cover_sync_unconfirmed:not_verified" }.into())
}

/// Persists the custom cover in the local settings store and on disk so that
/// the cover is immediately preserved locally regardless of YouTube's backend sync status.
pub fn cache_local_cover(app: &AppHandle, playlist_id: &str, image_data: Option<&str>) {
    let norm = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    if !is_safe_playlist_id(norm) {
        return;
    }

    // 1. Persist in settings.json via SettingsStore
    if let Some(store) = app.try_state::<SettingsStore>() {
        let mut covers = store.get().playlist_covers;
        match image_data {
            Some(data) if !data.is_empty() => {
                covers.insert(norm.to_string(), data.to_string());
            }
            _ => {
                covers.remove(norm);
            }
        }
        if let Err(e) = store.update(SettingsPatch {
            playlist_covers: Some(covers),
            ..Default::default()
        }) {
            log::warn!("[cover_sync] failed to update settings with local cover: {e}");
        } else {
            log::info!("[cover_sync] cached local cover in settings for playlist '{norm}'");
        }
    }

    // 2. Persist directly under Seaow/Seaow Music/covers/{norm}.dat
    if let Ok(data_dir) = paths::app_local_data_dir(app) {
        let covers_dir = data_dir.join("covers");
        let file_path = covers_dir.join(format!("{norm}.dat"));
        match image_data {
            Some(data) if !data.is_empty() => {
                if let Err(e) = fs_secure::write_private_atomic(&file_path, data.as_bytes()) {
                    log::warn!("[cover_sync] failed to write local cover file: {e}");
                }
            }
            _ => {
                let _ = std::fs::remove_file(&file_path);
            }
        }
    }
}

/// Retrieves a locally cached playlist cover if available.
#[allow(dead_code)]
pub fn get_local_cover(app: &AppHandle, playlist_id: &str) -> Option<String> {
    let norm = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    if !is_safe_playlist_id(norm) {
        return None;
    }
    if let Some(store) = app.try_state::<SettingsStore>() {
        if let Some(c) = store.get().playlist_covers.get(norm) {
            return Some(c.clone());
        }
    }
    if let Ok(data_dir) = paths::app_local_data_dir(app) {
        let file_path = data_dir.join("covers").join(format!("{norm}.dat"));
        if let Ok(content) = std::fs::read_to_string(&file_path) {
            return Some(content);
        }
    }
    None
}

pub async fn sync_playlist_cover(
    app: &AppHandle,
    playlist_id: &str,
    image_data: Option<&str>,
) -> Result<(), String> {
    let playlist = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    if !is_safe_playlist_id(playlist) {
        return Err("invalid playlist id".into());
    }

    // CRITICAL: Always store in local cache immediately before any network or webview operation.
    // If YouTube backend sync fails or requires account/phone verification, local cover remains active.
    cache_local_cover(app, playlist, image_data);

    #[cfg(target_os = "android")]
    {
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
    let mut target_url = format!("https://music.youtube.com/playlist?list={playlist}");
    if let Some(auth_state) = app.try_state::<std::sync::Arc<Auth>>() {
        let authuser = auth_state.authuser();
        if !authuser.is_empty() && authuser.bytes().all(|b| b.is_ascii_digit()) {
            target_url.push_str(&format!("&authuser={authuser}"));
        }
        if let Some(pid) = auth_state.page_id() {
            if !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) {
                target_url.push_str(&format!("&pageId={pid}"));
            }
        }
    }
    let Ok(parsed_url) = Url::parse(&target_url) else {
        log::warn!("[cover_sync] invalid target URL for playlist {playlist}");
        return Err("cover_sync_failed:invalid_target".into());
    };

    let label = format!("cover-sync-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    if let Some(old) = app.get_webview_window(&label) {
        let _ = old.destroy();
    }

    let is_remove = image_data.is_none();
    log::info!("[cover_sync] sync_playlist_cover starting for playlist '{playlist_id}' (target: '{target_url}', remove={is_remove})");
    let image_payload = serde_json::to_string(&image_data.unwrap_or("")).unwrap_or_else(|_| "\"\"".into());
    let playlist_payload = serde_json::to_string(playlist).map_err(|_| "cover_sync_failed:invalid_target".to_owned())?;

    let script = format!(
        r#"
(() => {{
  for (const name of ['__TAURI__', '__TAURI_INTERNALS__', '__TAURI_IPC__', 'ipc']) {{
    try {{ delete window[name]; }} catch (_) {{}}
  }}
  if (window.top !== window) return;

  const IS_REMOVE = {is_remove};
  const IMAGE_PAYLOAD = {image_payload};
  const PLAYLIST_ID = {playlist_payload};

  let finished = false;
  let mutationConfirmed = false;
  let mutationStarted = false;
  let fileInputTarget = null;
  let feedDispatched = false;
  const preExistingDialogs = new Set();

  const navigate = (path) => {{
    try {{
      location.href = 'seaow-probe://' + path;
    }} catch (e) {{}}
  }};

  const finish = (status, msg) => {{
    if (finished) return;
    finished = true;
    navigate('finish/' + status + '/' + encodeURIComponent(String(msg || '')));
  }};

  const logState = (step, detail) => {{
    navigate('log/' + encodeURIComponent(step + ': ' + (detail || '')));
  }};

  function findInAllShadows(selector, root = document.documentElement) {{
    let results = [];
    if (!root) return results;
    try {{
      if (root.querySelectorAll) {{
        results.push(...Array.from(root.querySelectorAll(selector)));
      }}
      const all = root.querySelectorAll ? Array.from(root.querySelectorAll('*')) : [];
      for (const el of all) {{
        if (el.shadowRoot) {{
          results.push(...findInAllShadows(selector, el.shadowRoot));
        }}
      }}
    }} catch (e) {{}}
    return results;
  }}

  function getDeepClickable(el) {{
    if (!el) return el;
    let cur = el;
    for (let depth = 0; depth < 5; depth++) {{
      let next = null;
      if (cur.shadowRoot) {{
        next = cur.shadowRoot.querySelector('button, [role="button"], a');
      }}
      if (!next && cur.querySelector) {{
        next = cur.querySelector('button, [role="button"], a');
      }}
      if (next && next !== cur) {{
        cur = next;
      }} else {{
        break;
      }}
    }}
    return cur;
  }}

  function triggerClick(el) {{
    if (!el) return;
    const target = getDeepClickable(el);
    const rect = target.getBoundingClientRect?.() || {{ left: 50, top: 50, width: 20, height: 20 }};
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const opts = {{ bubbles: true, cancelable: true, composed: true, view: window, clientX: cx, clientY: cy }};
    try {{ target.dispatchEvent(new PointerEvent('pointerdown', opts)); }} catch (e) {{}}
    try {{ target.dispatchEvent(new MouseEvent('mousedown', opts)); }} catch (e) {{}}
    try {{ target.dispatchEvent(new PointerEvent('pointerup', opts)); }} catch (e) {{}}
    try {{ target.dispatchEvent(new MouseEvent('mouseup', opts)); }} catch (e) {{}}
    if (typeof target.click === 'function') {{
      try {{ target.click(); }} catch (e) {{}}
    }} else {{
      try {{ target.dispatchEvent(new MouseEvent('click', opts)); }} catch (e) {{}}
    }}
  }}

  function activateMenuItem(item) {{
    if (!item) return;
    triggerClick(item);
    const listbox = item.closest('tp-yt-paper-listbox');
    if (listbox) {{
      try {{
        listbox.dispatchEvent(new CustomEvent('ytmusic-menu-item-activated-internal', {{
          bubbles: true,
          composed: true,
          detail: {{ item }}
        }}));
      }} catch (e) {{}}
    }}
  }}

  // COVER_RESPONSE_CLASSIFIER_START
  // An image upload is preparation; only the matching playlist mutation acknowledges a saved cover.
  function coverMutationRequest(rawUrl, method, body) {{
    if (String(method || 'GET').toUpperCase() !== 'POST') return false;
    try {{
      const url = new URL(String(rawUrl), location.href);
      if (url.hostname !== 'music.youtube.com' || !/^\/youtubei\/v1\/(?:browse\/edit_playlist|playlist\/edit)$/.test(url.pathname)) return false;
      const data = typeof body === 'string' ? JSON.parse(body) : body;
      if (!data || String(data.playlistId || '').replace(/^VL/, '') !== PLAYLIST_ID) return false;
      return Array.isArray(data.actions) && data.actions.some(item => {{
        const match = /^ACTION_(SET|UPDATE|REMOVE|DELETE)_(?:PLAYLIST_)?(?:CUSTOM_)?(?:THUMBNAIL|COVER|IMAGE)(?:_|$)/.exec(String(item?.action || ''));
        return match && (IS_REMOVE ? /^(REMOVE|DELETE)$/.test(match[1]) : /^(SET|UPDATE)$/.test(match[1]));
      }});
    }} catch (_) {{ return false; }}
  }}

  function classifyCoverResponse(rawUrl, method, body, status, answer) {{
    if (!coverMutationRequest(rawUrl, method, body)) return 'unrelated';
    if (status < 200 || status >= 300) return 'rejected';
    if (!answer || typeof answer !== 'object') return 'unconfirmed';
    if (answer.error || /^(STATUS_FAILED|STATUS_REJECTED|STATUS_ERROR)$/.test(answer.status || '')) return 'rejected';
    return answer.status === 'STATUS_SUCCEEDED' ? 'confirmed' : 'unconfirmed';
  }}
  // COVER_RESPONSE_CLASSIFIER_END

  function observeResponse(url, method, body, status, answer) {{
    if (!mutationStarted || finished) return;
    const result = classifyCoverResponse(url, method, body, status, answer);
    if (result === 'confirmed') mutationConfirmed = true;
    else if (result === 'rejected') finish('err', 'playlist_cover_rejected');
  }}

  // Read cloned responses, preserving the page's original response body.
  try {{
    const origFetch = window.fetch;
    window.fetch = async function(...args) {{
      const url = String(args[0]?.url || args[0] || '');
      const method = args[1]?.method || args[0]?.method || 'GET';
      let body = args[1]?.body;
      if (body === undefined && args[0]?.clone) {{
        try {{ body = args[0].clone().text().catch(() => null); }} catch (_) {{}}
      }}
      try {{
        const res = await origFetch.apply(this, args);
        body = await Promise.resolve(body).catch(() => null);
        if (mutationStarted && coverMutationRequest(url, method, body)) {{
          let answer = null;
          try {{ answer = await res.clone().json(); }} catch (_) {{}}
          observeResponse(url, method, body, res.status, answer);
        }}
        return res;
      }} catch (err) {{
        body = await Promise.resolve(body).catch(() => null);
        if (mutationStarted && coverMutationRequest(url, method, body)) finish('err', 'playlist_cover_network_failed');
        throw err;
      }}
    }};

    const origXhrOpen = XMLHttpRequest.prototype.open;
    const origXhrSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(method, url) {{
      this._ytmUrl = String(url || '');
      this._ytmMethod = method;
      return origXhrOpen.apply(this, arguments);
    }};
    XMLHttpRequest.prototype.send = function(body) {{
      const u = this._ytmUrl || '';
      const method = this._ytmMethod || 'GET';
      if (mutationStarted && coverMutationRequest(u, method, body)) {{
        this.addEventListener('load', () => {{
          let answer = null;
          try {{ answer = this.responseType === 'json' ? this.response : JSON.parse(this.responseText); }} catch (_) {{}}
          observeResponse(u, method, body, this.status, answer);
        }});
        this.addEventListener('error', () => finish('err', 'playlist_cover_network_failed'));
        this.addEventListener('abort', () => finish('warn', 'playlist_cover_aborted'));
      }}
      return origXhrSend.apply(this, arguments);
    }};
  }} catch (e) {{}}

  function createFileObject() {{
    const raw = IMAGE_PAYLOAD.trim();
    let mime = 'image/jpeg';
    let b64 = raw;
    if (raw.startsWith('data:')) {{
      const commaIdx = raw.indexOf(',');
      if (commaIdx !== -1) {{
        const meta = raw.slice(0, commaIdx);
        b64 = raw.slice(commaIdx + 1);
        const match = meta.match(/data:([^;]+)/);
        if (match) mime = match[1];
      }}
    }}
    const cleanB64 = b64.replace(/\s/g, '');
    const byteCharacters = atob(cleanB64);
    const byteNumbers = new Uint8Array(byteCharacters.length);
    for (let i = 0; i < byteCharacters.length; i++) {{
      byteNumbers[i] = byteCharacters.charCodeAt(i);
    }}
    const blob = new Blob([byteNumbers], {{ type: mime }});
    return new File([blob], 'playlist_cover.jpg', {{ type: mime, lastModified: Date.now() }});
  }}

  // Polyfill / mock window.showOpenFilePicker if YouTube Music uses File System Access API
  if (window.showOpenFilePicker) {{
    window.showOpenFilePicker = async function() {{
      logState('showOpenFilePicker', 'intercepted');
      const file = createFileObject();
      mutationStarted = true;
      setTimeout(watchForCompletion, 300);
      return [{{
        name: file.name,
        kind: 'file',
        getFile: async () => file
      }}];
    }};
  }}

  // Intercept file input clicks to feed file without opening OS picker
  const origClick = HTMLInputElement.prototype.click;
  HTMLInputElement.prototype.click = function() {{
    if (this.type === 'file') {{
      logState('input_clicked', 'tag=' + this.tagName + ' id=' + (this.id || '(none)'));
      fileInputTarget = this;
      if (!IS_REMOVE && IMAGE_PAYLOAD) {{
        setTimeout(() => feedFile(this), 30);
      }}
      return;
    }}
    return origClick.apply(this, arguments);
  }};

  function feedFile(input) {{
    if (!input || IS_REMOVE || feedDispatched) return;
    feedDispatched = true;
    mutationStarted = true;
    try {{
      logState('feed_file_start', 'id=' + (input.id || '(none)') + ' accept=' + (input.accept || 'all'));
      const file = createFileObject();
      logState('file_created', 'size=' + file.size + ' type=' + file.type);

      const dt = new DataTransfer();
      dt.items.add(file);

      try {{
        const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'files');
        if (desc && desc.set) {{
          desc.set.call(input, dt.files);
        }} else {{
          input.files = dt.files;
        }}
      }} catch (e) {{
        input.files = dt.files;
      }}

      try {{
        Object.defineProperty(input, 'files', {{
          value: dt.files,
          writable: true,
          configurable: true
        }});
      }} catch (e) {{}}

      logState('input_files_len', String(input.files ? input.files.length : 0));

      const createEvt = (name) => new Event(name, {{ bubbles: true, cancelable: true, composed: true }});
      input.dispatchEvent(createEvt('input'));
      input.dispatchEvent(createEvt('change'));

      setTimeout(watchForCompletion, 400);
    }} catch (err) {{
      logState('feed_file_err', String(err));
      finish('err', 'file_feed_failed: ' + err);
    }}
  }}

  // Search items inside the active popup menu
  function getActivePopupItems() {{
    const popups = findInAllShadows('ytmusic-menu-popup-renderer, tp-yt-paper-listbox#items, tp-yt-iron-dropdown:not([style*="display: none"]):not([aria-hidden="true"])');
    const items = [];
    for (const p of popups) {{
      items.push(...Array.from(p.querySelectorAll('ytmusic-menu-service-item-renderer, tp-yt-paper-item, [role="menuitem"], yt-formatted-string')));
    }}
    return items.filter(el => el.textContent.trim().length > 0);
  }}

  function isElementDisabled(el) {{
    if (!el) return true;
    if (el.disabled) return true;
    if (el.getAttribute && el.getAttribute('aria-disabled') === 'true') return true;
    if (el.classList && (el.classList.contains('disabled') || el.classList.contains('iron-disabled'))) return true;
    const parent = el.closest ? el.closest('yt-button-renderer, tp-yt-paper-button, yt-button-shape') : null;
    if (parent) {{
      if (parent.disabled) return true;
      if (parent.getAttribute && parent.getAttribute('aria-disabled') === 'true') return true;
      if (parent.classList && (parent.classList.contains('disabled') || parent.classList.contains('iron-disabled'))) return true;
    }}
    return false;
  }}

  function waitForNetworkOrClose(dialog) {{
    logState('awaiting_upload_completion', 'start');
    let waitTries = 0;
    let closedLogged = false;
    const waitInterval = setInterval(() => {{
      if (finished) {{ clearInterval(waitInterval); return; }}
      waitTries++;
      if (mutationConfirmed) {{
        clearInterval(waitInterval);
        logState('upload_completed', 'success');
        finish('ok', IS_REMOVE ? 'playlist_cover_remove_verified' : 'playlist_cover_update_verified');
        return;
      }}
      const isGone = !document.contains(dialog)
        || dialog.getAttribute('aria-hidden') === 'true'
        || (dialog.style && dialog.style.display === 'none')
        || (window.getComputedStyle(dialog).display === 'none')
        || (window.getComputedStyle(dialog).visibility === 'hidden');
      if (isGone && !closedLogged) {{
        closedLogged = true;
        logState('dialog_closed', 'awaiting_mutation_acknowledgement');
      }}
      if (waitTries > 40) {{
        clearInterval(waitInterval);
        if (mutationConfirmed) {{
          finish('ok', IS_REMOVE ? 'playlist_cover_remove_verified' : 'playlist_cover_update_verified');
        }} else {{
          finish('warn', 'upload_save_timed_out');
        }}
      }}
    }}, 500);
  }}

  function watchForCompletion() {{
    let tries = 0;
    const interval = setInterval(() => {{
      if (finished) {{ clearInterval(interval); return; }}
      tries++;

      if (mutationConfirmed) {{
        clearInterval(interval);
        finish('ok', IS_REMOVE ? 'playlist_cover_remove_verified' : 'playlist_cover_update_verified');
        return;
      }}

      // Check ONLY NEW dialogs that were NOT present before
      const allDialogs = findInAllShadows('tp-yt-paper-dialog:not([aria-hidden="true"]), ytmusic-dialog-renderer, yt-confirm-dialog-renderer, [role="dialog"]:not([aria-hidden="true"])');
      const newDialogs = allDialogs.filter(d => !preExistingDialogs.has(d));

      if (newDialogs.length > 0 && tries % 3 === 0) {{
        logState('new_dialogs_found', newDialogs.map(d => d.tagName + ':' + d.textContent.trim().slice(0, 30)).join(' | '));
      }}

      for (const d of newDialogs) {{
        // Check for channel or phone verification requirements in dialog
        const dTxt = (d.textContent || '').toLowerCase();
        if (
          dTxt.includes('créer une chaîne') ||
          dTxt.includes('create a channel') ||
          dTxt.includes('channel required') ||
          dTxt.includes('chaîne requise') ||
          dTxt.includes('valider votre compte') ||
          dTxt.includes('verify your account') ||
          dTxt.includes('numéro de téléphone') ||
          dTxt.includes('phone number') ||
          dTxt.includes('phone verification') ||
          dTxt.includes('validation par téléphone') ||
          dTxt.includes('youtube.com/verify')
        ) {{
          logState('verification_modal_detected', dTxt.slice(0, 100));
          clearInterval(interval);
          finish('warn', 'verification_required: ' + dTxt.slice(0, 80));
          return;
        }}

        // Deep search all buttons inside all shadow roots of the dialog
        const allCandidates = findInAllShadows('button, [role="button"], yt-button-renderer, yt-button-shape, tp-yt-paper-button, [dialog-confirm], .confirm-button, #confirm-button', d);

        if (allCandidates.length > 0 && tries % 3 === 0) {{
          logState('dialog_candidates', allCandidates.map(c => (c.id || c.tagName) + '[' + (c.getAttribute('aria-label') || c.textContent.trim().slice(0, 15)) + ']').join(', '));
        }}

        let confirmBtn = null;

        // Priority 1: #update-button, #confirm-button or [dialog-confirm]
        for (const el of allCandidates) {{
          if (el.id === 'update-button' || el.id === 'confirm-button' || el.id === 'save-button' || el.hasAttribute('dialog-confirm') || (el.classList && (el.classList.contains('confirm-button') || el.classList.contains('update-button')))) {{
            confirmBtn = el;
            break;
          }}
        }}

        // Priority 2: text/aria matching save/confirm/ok
        if (!confirmBtn) {{
          for (const el of allCandidates) {{
            const txt = el.textContent.trim().toLowerCase();
            const aria = (el.getAttribute('aria-label') || '').toLowerCase();
            const isMatch = txt === 'ok' || txt === 'terminer' || txt === 'enregistrer' || txt === 'sauvegarder' || txt === 'valider' || txt === 'confirmer'
              || txt.includes('enregistrer') || txt.includes('sauvegarder') || txt.includes('valider') || txt.includes('confirmer')
              || txt.includes('terminer') || txt.includes('terminé') || txt.includes('save') || txt.includes('done') || txt.includes('apply')
              || aria === 'ok' || aria.includes('enregistrer') || aria.includes('sauvegarder') || aria.includes('valider') || aria.includes('save') || aria.includes('done');
            if (isMatch && !txt.includes('annuler') && !txt.includes('cancel')) {{
              confirmBtn = el;
              break;
            }}
          }}
        }}

        if (confirmBtn) {{
          const target = getDeepClickable(confirmBtn);
          if (isElementDisabled(confirmBtn) || isElementDisabled(target)) {{
            if (tries % 3 === 0) logState('confirm_disabled', 'waiting for crop ready');
            continue;
          }}
          logState('crop_confirm_clicked', target.tagName + ' txt=' + target.textContent.trim());
          triggerClick(confirmBtn);
          clearInterval(interval);
          waitForNetworkOrClose(d);
          return;
        }}
      }}

      // Check for error notifications or verification requirements
      const toasts = findInAllShadows('ytmusic-toast-renderer, tp-yt-paper-toast');
      for (const t of toasts) {{
        const txt = t.textContent.trim().toLowerCase();
        if (
          txt.includes('chaîne') ||
          txt.includes('channel') ||
          txt.includes('valider') ||
          txt.includes('verify') ||
          txt.includes('téléphone') ||
          txt.includes('phone')
        ) {{
          clearInterval(interval);
          finish('warn', 'verification_required_toast: ' + txt);
          return;
        }}
        if (txt.includes('erreur') || txt.includes('error') || txt.includes('échec') || txt.includes('impossible') || txt.includes('failed')) {{
          clearInterval(interval);
          finish('warn', 'ytm_error: ' + txt);
          return;
        }}
      }}

      if (tries > 50) {{
        clearInterval(interval);
        if (mutationConfirmed) {{
          finish('ok', IS_REMOVE ? 'playlist_cover_remove_verified' : 'playlist_cover_update_verified');
        }} else {{
          finish('warn', 'synchronisation_timeout_no_crop_save');
        }}
      }}
    }}, 400);
  }}

  let attempts = 0;
  let clickedEdit = false;

  const poll = () => {{
    if (finished || clickedEdit) return;
    attempts++;

    // Accept consent if prompted
    if (location.hostname.includes('consent')) {{
      const cBtn = document.querySelector('button[aria-label*="tout accepter" i], button[aria-label*="accept all" i], form[action*="consent"] button');
      if (cBtn) {{
        triggerClick(cBtn);
        setTimeout(poll, 1000);
        return;
      }}
    }}

    // Record pre-existing dialogs before clicking edit
    const currentDialogs = findInAllShadows('tp-yt-paper-dialog, ytmusic-dialog-renderer, yt-confirm-dialog-renderer, [role="dialog"]');
    for (const d of currentDialogs) {{
      preExistingDialogs.add(d);
    }}

    // Target the exact edit button on the artwork
    const editCandidates = [
      ...findInAllShadows('yt-button-renderer.thumbnail-edit-button button'),
      ...findInAllShadows('yt-button-renderer.thumbnail-edit-button'),
      ...findInAllShadows('.thumbnail-edit-button button, .thumbnail-edit-button'),
      ...findInAllShadows('button[aria-label*="miniature" i], button[aria-label*="thumbnail" i], button[aria-label*="couverture" i]'),
      ...findInAllShadows('yt-icon-button[aria-label*="miniature" i], yt-icon-button[aria-label*="thumbnail" i]'),
      ...findInAllShadows('ytmusic-responsive-header-renderer #thumbnail button'),
      ...findInAllShadows('ytmusic-responsive-header-renderer .thumbnail button')
    ];

    if (attempts % 5 === 1) {{
      logState('poll_debug', 'att=' + attempts + ' url=' + location.href + ' title=' + (document.title || '(none)') + ' found=' + editCandidates.length);
    }}

    const editBtn = editCandidates[0] || null;

    if (!editBtn) {{
      if (attempts < 100) {{
        setTimeout(poll, 400);
        return;
      }}
      logState('edit_btn_fail', 'url=' + location.href + ' title=' + document.title + ' btns=' + findInAllShadows('button').length);
      finish('warn', 'edit_button_not_found');
      return;
    }}

    clickedEdit = true;
    const btnLabel = editBtn.getAttribute('aria-label') || editBtn.id || editBtn.tagName;
    logState('edit_button_found', btnLabel);
    triggerClick(editBtn);

    setTimeout(() => {{
      // Case 2: No custom image exists -> file input was triggered directly
      const inputs = findInAllShadows('input[type="file"]');
      if (inputs.length > 0 && !IS_REMOVE) {{
        logState('input_found_direct', 'count=' + inputs.length);
        feedFile(inputs[0]);
        return;
      }}

      // Case 1: Custom image already exists -> popup menu with options
      const popupItems = getActivePopupItems();
      logState('active_popup_items', 'count=' + popupItems.length);
      logState('popup_items_text', popupItems.map(i => i.textContent.trim().replace(/\s+/g, ' ')).join(' | '));

      if (IS_REMOVE) {{
        let removeBtn = null;
        for (const item of popupItems) {{
          const txt = item.textContent.trim().toLowerCase();
          if (txt.includes('supprim') || txt.includes('rétabl') || txt.includes('défaut') || txt.includes('retir') || txt.includes('effac') || txt.includes('origin') || txt.includes('remove') || txt.includes('delete') || txt.includes('revert')) {{
            removeBtn = item;
            break;
          }}
        }}
        if (removeBtn) {{
          logState('remove_item_clicked', removeBtn.textContent.trim());
          mutationStarted = true;
          activateMenuItem(removeBtn);
          setTimeout(() => {{
            const confirmBtn = findInAllShadows('button, yt-button-renderer').find(b => {{
              const t = b.textContent.trim().toLowerCase();
              return t.includes('supprim') || t.includes('rétabl') || t.includes('retir') || t.includes('confirmer') || t.includes('ok');
            }});
            if (confirmBtn) triggerClick(confirmBtn);
            watchForCompletion();
          }}, 600);
          return;
        }}
      }} else {{
        let uploadBtn = null;
        for (const item of popupItems) {{
          const txt = item.textContent.trim().toLowerCase();
          if (txt.includes('biblioth') || txt.includes('sélectionner') || txt.includes('importer') || txt.includes('choisir') || txt.includes('appareil') || txt.includes('photo') || txt.includes('image') || txt.includes('choose') || txt.includes('upload') || txt.includes('library')) {{
            uploadBtn = item;
            break;
          }}
        }}
        if (uploadBtn) {{
          logState('popup_upload_item', uploadBtn.textContent.trim());
          activateMenuItem(uploadBtn);
          setTimeout(() => {{
            const inps = findInAllShadows('input[type="file"]');
            const targetInp = inps[0] || fileInputTarget;
            if (targetInp) {{
              feedFile(targetInp);
            }} else {{
              logState('check_picker', 'awaiting_dialog_or_network');
              setTimeout(watchForCompletion, 500);
            }}
          }}, 600);
          return;
        }}
      }}

      // Fallback: if file input was captured by click hook
      if (fileInputTarget && !IS_REMOVE) {{
        logState('fallback_file_input', 'using_captured_target');
        feedFile(fileInputTarget);
      }} else if (!IS_REMOVE) {{
        const fallbackInps = findInAllShadows('input[type="file"]');
        if (fallbackInps.length > 0) {{
          feedFile(fallbackInps[0]);
        }} else {{
          finish('warn', 'file_input_or_menu_not_found');
        }}
      }} else {{
        finish('warn', 'remove_option_not_found');
      }}
    }}, 700);
  }};

  if (document.readyState === 'complete') {{
    setTimeout(poll, 600);
  }} else {{
    window.addEventListener('load', () => setTimeout(poll, 600));
  }}
}})();
"#
    );

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let tx_mutex = Arc::new(Mutex::new(Some(tx)));

    let tx_clone = tx_mutex.clone();
    // Build window completely invisible: visible(false), focused(false), skip_taskbar(true)
    let built = crate::configure_secondary_webview(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(parsed_url)),
    )
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .inner_size(1280.0, 900.0)
        .initialization_script(&script)
        .on_navigation(move |to| {
            if to.scheme() != "seaow-probe" {
                return auth::is_trusted_auth_navigation(to);
            }
            let host = to.host_str().unwrap_or("");
            let path = to.path().trim_start_matches('/');
            let decoded = decode_uri(path);
            if host == "log" {
                log::info!("[cover_sync] {decoded}");
            } else if host == "finish" {
                log::info!("[cover_sync] finished with: {decoded}");
                if let Some(sender) = tx_clone.lock().ok().and_then(|mut g| g.take()) {
                    let _ = sender.send(decoded);
                }
            }
            false
        })
        .build();

    let window = match built {
        Ok(w) => w,
        Err(e) => {
            log::warn!("[cover_sync] failed to create hidden window for cover sync: {e}; local cover cache retained");
            return Err("cover_sync_failed:webview_unavailable".into());
        }
    };

    let result = tokio::time::timeout(Duration::from_secs(45), rx.recv()).await;
    let _ = window.destroy();

    match result {
        Ok(Some(msg)) => {
            let result = classify_sync_completion(&msg, is_remove);
            if result.is_ok() {
                log::info!("[cover_sync] YouTube Music playlist cover sync succeeded ({msg})");
            } else {
                log::warn!("[cover_sync] YouTube Music playlist cover sync was not confirmed ({msg}); local cover retained.");
            }
            result
        }
        Ok(None) => {
            log::warn!("[cover_sync] YouTube Music playlist cover sync channel closed. Retaining local cover cache.");
            Err("cover_sync_unconfirmed:channel_closed".into())
        }
        Err(_) => {
            log::warn!("[cover_sync] YouTube Music playlist cover sync timed out. Retaining local cover cache.");
            Err("cover_sync_unconfirmed:timeout".into())
        }
    }
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::classify_sync_completion;

    #[test]
    fn only_a_matching_verified_mutation_reports_success() {
        assert!(classify_sync_completion("ok/playlist_cover_update_verified", false).is_ok());
        assert!(classify_sync_completion("ok/playlist_cover_remove_verified", true).is_ok());
        for message in ["ok/removed", "ok/dialog_closed_saved", "ok/upload_verified", "ok/completed_via_network", "ok", "okay/playlist_cover_update_verified", "ok/playlist_cover_remove_verified"] {
            assert!(classify_sync_completion(message, false).unwrap_err().starts_with("cover_sync_unconfirmed:"), "{message}");
        }
    }

    #[test]
    fn rejected_and_unconfirmed_completions_are_distinct_and_sanitized() {
        for message in ["err/network: private body", "warn/verification_required: phone number", "warn/ytm_error: private page text"] {
            assert_eq!(classify_sync_completion(message, false).unwrap_err(), "cover_sync_failed:rejected");
        }
        for message in ["warn/upload_save_timed_out", "warn/edit_button_not_found", "warn/remove_option_not_found", "unknown/private response"] {
            assert_eq!(classify_sync_completion(message, true).unwrap_err(), "cover_sync_unconfirmed:not_verified");
        }
    }
}
