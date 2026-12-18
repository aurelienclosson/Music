//! Tauri command bridge for Last.fm scrobbling, delegating to `seaowcore::sync::lastfm`.

use std::collections::HashMap;

use tauri::WebviewWindow;

/// Proxies Last.fm API calls over HTTPS pinned strictly to `ws.audioscrobbler.com`.
#[tauri::command]
pub async fn lastfm_post(
    caller: WebviewWindow,
    params: HashMap<String, String>,
) -> Result<String, String> {
    crate::require_main_window(&caller)?;
    seaowcore::sync::lastfm::post(params).await
}
