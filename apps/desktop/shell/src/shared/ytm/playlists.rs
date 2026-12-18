//! Playlist CRUD, track membership reading, batch additions, metadata edits, and custom cover
//! synchronization Tauri commands.
//!
//! Invariants:
//! - Every mutating command requires `require_main_window(&window)?` and acquires the per-playlist
//!   async `playlist_lock` after stripping any leading `"VL"` prefix.
//! - Non-idempotent playlist creations and track additions use `call_once` (`0` retries) and omit
//!   `dedupeOption` by default (`DEDUPE_OPTION_SKIP` is sent ONLY when `allow_duplicate == true`).
//! - Track removals resolve fresh `setVideoId`s (including ATV/OMV counterparts) before falling
//!   back to `ACTION_REMOVE_VIDEO_BY_VIDEO_ID`.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{Manager, State, WebviewWindow};

use crate::require_main_window;

use super::client::{valid_id, Ytm};
use super::model::{Entry, Kind, PlaylistChoice};
use super::parse;
use super::sync_cover;

/// Creates a playlist on the account and gives its id. `privacy`: `PRIVATE`, `UNLISTED` or `PUBLIC`.
#[tauri::command]
pub async fn ytm_playlist_create(
    window: WebviewWindow,
    ytm: State<'_, Ytm>,
    title: String,
    description: Option<String>,
    privacy: String,
    id: Option<String>,
    lang: String,
) -> Result<String, String> {
    require_main_window(&window)?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 150 {
        return Err("invalid title".into());
    }
    let description = description.unwrap_or_default();
    if description.chars().count() > 5000 {
        return Err("invalid description".into());
    }
    if !matches!(privacy.as_str(), "PRIVATE" | "UNLISTED" | "PUBLIC") {
        return Err("invalid privacy".into());
    }
    let mut body = json!({
        "title": title,
        "description": description.trim(),
        "privacyStatus": privacy
    });
    if let Some(id) = id {
        if !valid_id(&id) {
            return Err("invalid id".into());
        }
        // The first song goes in with the playlist, so that it is never created empty by mistake.
        body["videoIds"] = json!([id]);
    }
    let answer = ytm.call_once("playlist/create", body, &lang).await?;
    match answer
        .get("playlistId")
        .and_then(Value::as_str)
        .filter(|p| valid_id(p))
    {
        Some(playlist) => {
            ytm.invalidate_library_cache();
            Ok(playlist.to_owned())
        }
        None => {
            log::warn!("playlist was not created: {}", parse::page_shape(&answer));
            Err("refused".into())
        }
    }
}

/// Deletes a playlist of the account.
#[tauri::command]
pub async fn ytm_playlist_delete(
    window: WebviewWindow,
    ytm: State<'_, Ytm>,
    id: String,
    lang: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let playlist = id.strip_prefix("VL").unwrap_or(&id);
    if !valid_id(playlist) {
        return Err("invalid id".into());
    }
    let pl_lock = ytm.playlist_lock(playlist).await;
    let _guard = pl_lock.lock().await;

    let answer = ytm
        .call("playlist/delete", json!({"playlistId": playlist}), &lang)
        .await?;
    log::info!("playlist delete response: {}", parse::page_shape(&answer));
    ytm.invalidate_playlist(playlist);
    ytm.invalidate_library_cache();
    Ok(())
}

/// Playlists the account can add the song to, each with whether it already holds the song.
#[tauri::command]
pub async fn ytm_playlists_for(
    ytm: State<'_, Ytm>,
    id: String,
    lang: String,
) -> Result<Vec<PlaylistChoice>, String> {
    if !valid_id(&id) {
        return Err("invalid id".into());
    }
    let answer = ytm
        .call(
            "playlist/get_add_to_playlist",
            json!({"videoIds": [id], "excludeWatchLater": false}),
            &lang,
        )
        .await?;
    let choices = parse::playlist_choices(&answer);
    log::info!(
        "add to playlist: {}; {} hold the song",
        parse::choices_shape(&answer),
        choices.iter().filter(|c| c.contains).count()
    );
    Ok(choices)
}

/// The ids of the songs a playlist of the account holds. The "add to playlist" answer does not
/// say which playlists hold a song, so the app reads each playlist once (and caches the full
/// playlist page in `page_cache`), remembers it and keeps it up to date with its own edits.
#[tauri::command]
pub async fn ytm_playlist_ids(
    app: tauri::AppHandle,
    ytm: State<'_, Ytm>,
    playlist: String,
    lang: String,
) -> Result<Vec<String>, String> {
    let page = match ytm.load_full_playlist(&playlist, &lang, None).await {
        Ok(p) => p,
        Err(e) => {
            if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
                let proxy = app
                    .try_state::<crate::player::Player>()
                    .and_then(|p| p.proxy().cloned());
                if let Some(p) = offline.collection_page("playlist", &playlist, proxy.as_ref()) {
                    p
                } else {
                    return Err(e);
                }
            } else {
                return Err(e);
            }
        }
    };
    let mut ids: Vec<String> = page
        .tracks
        .into_iter()
        .filter(|e| matches!(e.kind, Kind::Track | Kind::Episode))
        .map(|t| t.id)
        .collect();
    ids.shrink_to_fit();
    Ok(ids)
}

/// Reads all tracks of a playlist across all continuations (up to `PLAYLIST_TRACKS_MAX_PAGES` /
/// `PLAYLIST_MAX_TRACKS`).
#[tauri::command]
pub async fn ytm_playlist_tracks(
    app: tauri::AppHandle,
    ytm: State<'_, Ytm>,
    playlist: String,
    lang: String,
    cancel_id: Option<String>,
) -> Result<Vec<Entry>, String> {
    match ytm.load_full_playlist(&playlist, &lang, cancel_id).await {
        Ok(page) => Ok(page.tracks),
        Err(e) => {
            if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
                let proxy = app
                    .try_state::<crate::player::Player>()
                    .and_then(|p| p.proxy().cloned());
                if let Some(page) = offline.collection_page("playlist", &playlist, proxy.as_ref()) {
                    return Ok(page.tracks);
                }
            }
            Err(e)
        }
    }
}

/// Builds the InnerTube `browse/edit_playlist` removal actions for a track.
/// Prefers `ACTION_REMOVE_VIDEO` with explicit `setVideoId` (which YouTube Music requires for
/// reliable user-playlist deletions), covering every matching occurrence including audio/video
/// counterparts. Falls back to `ACTION_REMOVE_VIDEO_BY_VIDEO_ID` only when no `setVideoId` can be
/// determined.
pub(super) fn build_remove_playlist_actions(
    entries: &[Entry],
    target_id: &str,
    counterpart_id: Option<&str>,
    explicit_set_video_id: Option<&str>,
) -> Vec<Value> {
    let mut actions = Vec::new();
    let mut seen_set_ids: HashSet<String> = HashSet::new();

    for entry in entries {
        let matches_target = entry.id == target_id
            || counterpart_id.is_some_and(|cp| !cp.is_empty() && entry.id == cp);
        if !matches_target {
            continue;
        }
        if let Some(svid) = entry
            .set_video_id
            .as_deref()
            .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()))
        {
            if seen_set_ids.insert(svid.to_owned()) {
                actions.push(json!({
                    "action": "ACTION_REMOVE_VIDEO",
                    "setVideoId": svid,
                    "removedVideoId": entry.id
                }));
            }
        }
    }

    if let Some(svid) = explicit_set_video_id
        .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()))
    {
        if seen_set_ids.insert(svid.to_owned()) {
            actions.push(json!({
                "action": "ACTION_REMOVE_VIDEO",
                "setVideoId": svid,
                "removedVideoId": target_id
            }));
        }
    }

    if actions.is_empty() {
        actions.push(json!({
            "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID",
            "removedVideoId": target_id
        }));
        if let Some(cp) =
            counterpart_id.filter(|cp| !cp.is_empty() && *cp != target_id && valid_id(cp))
        {
            actions.push(json!({
                "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID",
                "removedVideoId": cp
            }));
        }
    }

    actions
}

/// Builds a single InnerTube `ACTION_ADD_VIDEO` payload.
///
/// In YouTube Music's `browse/edit_playlist` API:
/// - Omitting `dedupeOption` enforces YouTube's default duplicate check (returns `STATUS_FAILED`
///   when the video already exists in the playlist).
/// - Setting `"dedupeOption": "DEDUPE_OPTION_SKIP"` instructs YouTube to SKIP duplicate checking
///   and append another copy unconditionally.
pub(super) fn build_add_playlist_action(video_id: &str, allow_duplicate: bool) -> Value {
    let mut action = json!({
        "action": "ACTION_ADD_VIDEO",
        "addedVideoId": video_id
    });
    if allow_duplicate {
        action["dedupeOption"] = json!("DEDUPE_OPTION_SKIP");
    }
    action
}

/// Preserves input order while keeping only valid, unique video IDs not already in `existing`.
pub(super) fn dedupe_batch_video_ids(ids: Vec<String>, existing: &HashSet<String>) -> Vec<String> {
    let mut seen: HashSet<String> = existing.clone();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if valid_id(&id) && seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

/// Adds the song to a playlist of the account, or takes it out (every copy of it).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ytm_playlist_edit(
    window: WebviewWindow,
    ytm: State<'_, Ytm>,
    playlist: String,
    id: String,
    add: bool,
    allow_duplicate: Option<bool>,
    set_video_id: Option<String>,
    lang: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    // Library pages name a playlist `VL<id>`; the edit call wants the bare id.
    let playlist = playlist.strip_prefix("VL").unwrap_or(&playlist);
    if !valid_id(playlist) || !valid_id(&id) {
        return Err("invalid id".into());
    }
    let pl_lock = ytm.playlist_lock(playlist).await;
    let _guard = pl_lock.lock().await;

    if playlist == "LM" {
        ytm.invalidate_playlist("LM");
        let endpoint = if add { "like/like" } else { "like/removelike" };
        ytm.call(endpoint, json!({"target": {"videoId": id}}), &lang)
            .await?;
        ytm.invalidate_playlist("LM");
        return Ok(());
    }

    let allow_dup = allow_duplicate.unwrap_or(false);
    let keep_unique = add && !allow_dup;
    if add {
        ytm.invalidate_playlist(playlist);
        let action = build_add_playlist_action(&id, allow_dup);
        // Never auto-retry non-idempotent playlist additions: a transient HTTP 500 or socket
        // drop after server commit would otherwise insert duplicate copies on retry.
        let answer = ytm
            .call_once(
                "browse/edit_playlist",
                json!({"playlistId": playlist, "actions": [action]}),
                &lang,
            )
            .await?;
        let status = answer
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return if status == "STATUS_SUCCEEDED" {
            ytm.invalidate_playlist(playlist);
            Ok(())
        } else {
            log::warn!("playlist add was not accepted (status {status})");
            Err(if keep_unique && status == "STATUS_FAILED" {
                "duplicate"
            } else {
                "refused"
            }
            .into())
        };
    }

    // Removing a track from a user playlist:
    // YouTube Music frequently ignores or silently drops `ACTION_REMOVE_VIDEO_BY_VIDEO_ID`
    // unless `ACTION_REMOVE_VIDEO` with each item's `playlistSetVideoId` is sent (and when
    // tracks exist in the playlist as an audio/video counterpart ID).
    let clean_explicit = set_video_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()));

    // Always drop cached playlist pages before resolving `setVideoId`s so a stale browse snapshot
    // can never miss a recently added item and silently fall back to `ACTION_REMOVE_VIDEO_BY_VIDEO_ID`.
    ytm.invalidate_playlist(playlist);
    let mut entries: Vec<Entry> = match ytm.load_full_playlist(playlist, &lang, None).await {
        Ok(page) => page.tracks,
        Err(e) => {
            log::warn!("playlist VL{playlist} load before removal failed ({e}); proceeding with explicit/fallback id");
            Vec::new()
        }
    };

    let has_direct_set_id = entries
        .iter()
        .any(|e| e.id == id && e.set_video_id.is_some());
    let counterpart = if has_direct_set_id {
        None
    } else {
        ytm.counterpart_of(&id).await.ok().flatten()
    };

    let mut actions =
        build_remove_playlist_actions(&entries, &id, counterpart.as_deref(), clean_explicit);
    ytm.invalidate_playlist(playlist);

    let mut answer = ytm
        .call(
            "browse/edit_playlist",
            json!({"playlistId": playlist, "actions": actions}),
            &lang,
        )
        .await?;
    let mut status = answer
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();

    // If the first attempt failed (e.g. stale cached `setVideoId`) or fell back without `setVideoId`,
    // force a fresh uncached playlist load once and retry with fresh `setVideoId`s.
    if status != "STATUS_SUCCEEDED" {
        ytm.invalidate_playlist(playlist);
        if let Ok(fresh_page) = ytm.load_full_playlist(playlist, &lang, None).await {
            entries = fresh_page.tracks;
            let retry_cp = if entries.iter().any(|e| e.id == id) {
                None
            } else {
                counterpart
                    .clone()
                    .or(ytm.counterpart_of(&id).await.ok().flatten())
            };
            actions = build_remove_playlist_actions(&entries, &id, retry_cp.as_deref(), None);
            ytm.invalidate_playlist(playlist);
            answer = ytm
                .call(
                    "browse/edit_playlist",
                    json!({"playlistId": playlist, "actions": actions}),
                    &lang,
                )
                .await?;
            status = answer
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or_default();
        }
    }

    if status == "STATUS_SUCCEEDED" {
        ytm.invalidate_playlist(playlist);
        Ok(())
    } else {
        log::warn!("playlist remove was not accepted (status {status})");
        Err("refused".into())
    }
}

/// Adds multiple tracks to a playlist in fast batches (50 actions per InnerTube request).
#[tauri::command]
pub async fn ytm_playlist_add_tracks(
    window: WebviewWindow,
    ytm: State<'_, Ytm>,
    playlist: String,
    ids: Vec<String>,
    lang: String,
) -> Result<usize, String> {
    require_main_window(&window)?;
    let playlist = playlist.strip_prefix("VL").unwrap_or(&playlist);
    if !valid_id(playlist) {
        return Err("invalid id".into());
    }
    let pl_lock = ytm.playlist_lock(playlist).await;
    let _guard = pl_lock.lock().await;

    let existing: HashSet<String> = match ytm.load_full_playlist(playlist, &lang, None).await {
        Ok(page) => page.tracks.into_iter().map(|t| t.id).collect(),
        Err(_) => HashSet::new(),
    };
    let valid_ids = dedupe_batch_video_ids(ids, &existing);
    if valid_ids.is_empty() {
        return Ok(0);
    }

    let mut added_count = 0;
    for chunk in valid_ids.chunks(50) {
        let actions: Vec<Value> = chunk
            .iter()
            .map(|id| build_add_playlist_action(id, false))
            .collect();
        let answer = ytm
            .call_once(
                "browse/edit_playlist",
                json!({"playlistId": playlist, "actions": actions}),
                &lang,
            )
            .await?;
        let status = answer
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if status == "STATUS_SUCCEEDED" {
            added_count += chunk.len();
        } else {
            log::warn!("batch playlist edit status: {status}");
        }
    }
    if added_count > 0 {
        ytm.invalidate_playlist(playlist);
    }
    Ok(added_count)
}

/// Validates and builds the InnerTube `browse/edit_playlist` actions for updating a playlist's
/// title and/or description. Rejects system/generated playlists (`LM`, `SE`, `RD*`, `MPSP*`).
pub(super) fn build_playlist_update_actions(
    playlist: &str,
    title: Option<&str>,
    description: Option<&str>,
) -> Result<Vec<Value>, String> {
    if !valid_id(playlist)
        || playlist == "LM"
        || playlist == "SE"
        || playlist.starts_with("RD")
        || playlist.starts_with("MPSP")
    {
        return Err("invalid id".into());
    }
    let mut actions = Vec::new();
    if let Some(raw_title) = title {
        let trimmed = raw_title.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 150 {
            return Err("invalid title".into());
        }
        actions.push(json!({
            "action": "ACTION_SET_PLAYLIST_NAME",
            "playlistName": trimmed
        }));
    }
    if let Some(raw_desc) = description {
        let trimmed = raw_desc.trim();
        if trimmed.chars().count() > 5000 {
            return Err("invalid description".into());
        }
        actions.push(json!({
            "action": "ACTION_SET_PLAYLIST_DESCRIPTION",
            "playlistDescription": trimmed
        }));
    }
    Ok(actions)
}

/// Renames a user playlist and/or updates its description on YouTube Music.
#[tauri::command]
pub async fn ytm_playlist_update(
    window: WebviewWindow,
    ytm: State<'_, Ytm>,
    playlist_id: String,
    title: Option<String>,
    description: Option<String>,
    lang: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let playlist = playlist_id.strip_prefix("VL").unwrap_or(&playlist_id);
    let actions = build_playlist_update_actions(playlist, title.as_deref(), description.as_deref())?;
    if actions.is_empty() {
        return Ok(());
    }
    let pl_lock = ytm.playlist_lock(playlist).await;
    let _guard = pl_lock.lock().await;

    let answer = ytm
        .call(
            "browse/edit_playlist",
            json!({"playlistId": playlist, "actions": actions}),
            &lang,
        )
        .await?;
    let status = answer
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if status == "STATUS_SUCCEEDED" {
        ytm.invalidate_playlist(playlist);
        ytm.invalidate_library_cache();
        Ok(())
    } else {
        log::warn!("playlist update was not accepted (status {status})");
        Err("refused".into())
    }
}

/// Sets or removes the custom playlist cover image and synchronises it with YouTube Music.
#[tauri::command]
pub async fn ytm_playlist_set_cover(
    window: WebviewWindow,
    app: tauri::AppHandle,
    playlist_id: String,
    image_data: Option<String>,
) -> Result<(), String> {
    require_main_window(&window)?;
    let res = sync_cover::sync_playlist_cover(&app, &playlist_id, image_data.as_deref()).await;
    if res.is_ok() {
        if let Some(ytm) = app.try_state::<Ytm>() {
            ytm.invalidate_playlist(&playlist_id);
        }
    }
    res
}
