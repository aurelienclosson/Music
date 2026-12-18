//! Main-window-gated Tauri IPC commands for offline state inspection, playlist synchronization,
//! track/collection downloads, removal, and full purge.
//!
//! Invariants:
//! - Every command verifies `require_main_window(&window)?`.
//! - Playlist downloads and background sync use `ytm.load_playlist_snapshot_strict` with a bounded
//!   timeout (`SYNC_TIMEOUT`) and cancel token tied to `PendingCollectionRequest`.

use std::collections::HashSet;
use std::sync::Arc;

use tauri::{AppHandle, Manager, State, WebviewWindow};

use seaowcore::offline::seao::is_safe_id;

use crate::player::Player;
use crate::require_main_window;
use crate::ytm::model::Entry;
use crate::ytm::Ytm;

use super::model::{
    now_secs, EnqueueMode, OfflineCollectionRecord, OfflineStateView, OfflineSyncResult,
};
use super::queue::{locked, PendingCollectionRequest, SYNC_COLLECTION_BATCH, SYNC_TIMEOUT};
use super::store::OfflineStore;

#[tauri::command]
pub fn offline_state(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
) -> Result<OfflineStateView, String> {
    require_main_window(&window)?;
    let proxy = app.try_state::<Player>().and_then(|p| p.proxy().cloned());
    Ok(offline.state_view(proxy.as_ref()))
}

/// Refreshes existing pinned playlists only. The response acknowledges applied complete
/// snapshots and reserved missing files, never completion of the subsequent downloads.
#[tauri::command]
pub async fn offline_sync_collections(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
    ytm: State<'_, Ytm>,
    ids: Option<Vec<String>>,
    lang: String,
) -> Result<OfflineSyncResult, String> {
    require_main_window(&window)?;
    offline.auth.check_playback()?;
    let account_key = offline
        .auth
        .offline_key()
        .ok_or_else(|| "signin_required".to_owned())?;
    let generation = locked(&offline.queue).generation;
    let guard = offline.sync.try_lock().ok();
    let candidates = offline.sync_candidates(ids, guard.is_some())?;
    if guard.is_none() {
        return Ok(OfflineSyncResult {
            synced_ids: Vec::new(),
            deferred_ids: candidates,
        });
    }
    let deadline = tokio::time::Instant::now() + SYNC_TIMEOUT;
    let lang = if lang == "fr" { "fr" } else { "en" };
    let mut result = OfflineSyncResult::default();
    for (index, id) in candidates.into_iter().enumerate() {
        if index >= SYNC_COLLECTION_BATCH
            || tokio::time::Instant::now() >= deadline
            || locked(&offline.queue).generation != generation
            || offline.auth.offline_key() != Some(account_key)
        {
            result.deferred_ids.push(id);
            continue;
        }
        let Ok((record, request, cancel)) =
            offline.begin_sync_request(&id, generation, &account_key)
        else {
            result.deferred_ids.push(id);
            continue;
        };
        let _pending_request = PendingCollectionRequest {
            queue: &offline.queue,
            id: id.clone(),
            request,
        };
        let snapshot = tokio::time::timeout_at(
            deadline,
            ytm.load_playlist_snapshot_strict(&id, lang, Some(cancel)),
        )
        .await;
        let Ok(Ok(page)) = snapshot else {
            result.deferred_ids.push(id);
            continue;
        };
        let record = offline.synced_record(record, &page);
        match offline.prepare_enqueue_mode(
            page.tracks,
            lang,
            generation,
            &account_key,
            Some((record, request)),
            EnqueueMode::Sync,
        ) {
            Ok(to_spawn) => {
                offline.emit_state(&app);
                offline.spawn_workers(&app, generation, to_spawn);
                result.synced_ids.push(id);
            }
            Err(_) => result.deferred_ids.push(id),
        }
    }
    drop(guard);
    Ok(result)
}

#[tauri::command]
pub async fn offline_download_track(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
    track: Entry,
    lang: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let generation = locked(&offline.queue).generation;
    offline.auth.check_playback()?;
    let account_key = offline
        .auth
        .offline_key()
        .ok_or_else(|| "signin_required".to_owned())?;
    if !is_safe_id(&track.id) {
        return Err("invalid track id".into());
    }
    offline.enqueue_tracks(&app, vec![track], &lang, generation, &account_key, None)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn offline_download_collection(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
    ytm: State<'_, Ytm>,
    kind: String,
    id: String,
    title: Option<String>,
    subtitle: Option<String>,
    cover: Option<String>,
    tracks: Option<Vec<Entry>>,
    lang: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let generation = locked(&offline.queue).generation;
    offline.auth.check_playback()?;
    let account_key = offline
        .auth
        .offline_key()
        .ok_or_else(|| "signin_required".to_owned())?;
    let bare_id = id.strip_prefix("VL").unwrap_or(&id).to_owned();
    if !is_safe_id(&bare_id) {
        return Err("invalid collection id".into());
    }
    let request = offline.begin_collection_request(&bare_id, generation, &account_key)?;
    let _pending_request = PendingCollectionRequest {
        queue: &offline.queue,
        id: bare_id.clone(),
        request,
    };

    let is_podcast = kind == "podcast" || bare_id.starts_with("MPSP");
    let is_strict_playlist = !is_podcast && kind != "album";
    let (resolved_header, mut resolved_tracks, source_complete) = if is_strict_playlist {
        let cancel =
            offline.attach_collection_cancel(&bare_id, generation, &account_key, request)?;
        let page = tokio::time::timeout(
            SYNC_TIMEOUT,
            ytm.load_playlist_snapshot_strict(&bare_id, &lang, Some(cancel)),
        )
        .await
        .map_err(|_| "collection_incomplete".to_owned())??;
        (page.header, page.tracks, true)
    } else if kind == "album" {
        let page = ytm.page("album", &bare_id, &lang).await?;
        if page.continuation.is_some() {
            return Err("collection_incomplete".into());
        }
        (page.header, page.tracks, true)
    } else {
        match tracks {
            Some(list) if !list.is_empty() => (None, list, true),
            _ => {
                let page = if is_podcast {
                    ytm.load_full_playlist(&bare_id, &lang, None).await?
                } else {
                    ytm.page(&kind, &bare_id, &lang).await?
                };
                (page.header, page.tracks, true)
            }
        }
    };

    if resolved_tracks.is_empty() && !(is_strict_playlist && source_complete) {
        return Err("empty_collection".into());
    }

    let final_title = title
        .filter(|s| !s.trim().is_empty())
        .or_else(|| resolved_header.as_ref().map(|h| h.title.clone()))
        .unwrap_or_else(|| bare_id.clone());
    let final_subtitle = subtitle
        .filter(|s| !s.trim().is_empty())
        .or_else(|| resolved_header.as_ref().map(|h| h.subtitle.clone()))
        .unwrap_or_default();
    let final_artist = resolved_header
        .as_ref()
        .map(|h| h.artist.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| final_subtitle.clone());
    let final_artist_id = resolved_header.as_ref().and_then(|h| h.artist_id.clone());
    let final_description = resolved_header
        .as_ref()
        .map(|h| h.description.clone())
        .unwrap_or_default();
    let final_cover = cover
        .filter(|s| !s.trim().is_empty())
        .or_else(|| resolved_header.as_ref().and_then(|h| h.cover.clone()))
        .or_else(|| resolved_tracks.first().and_then(|t| t.cover.clone()));

    let cover_hash = offline
        .ensure_cover_cached(final_cover.as_deref(), &account_key, generation, None)
        .await;

    let stored_cover = if final_cover
        .as_deref()
        .is_some_and(|u| u.trim().starts_with("http://127.0.0.1:"))
    {
        locked(&offline.index)
            .collections
            .iter()
            .find(|c| c.id == bare_id)
            .and_then(|c| c.cover.clone())
            .filter(|u| !u.trim().starts_with("http://127.0.0.1:"))
    } else {
        final_cover.clone()
    };

    for t in &mut resolved_tracks {
        if t.cover.is_none() {
            t.cover = final_cover.clone();
        }
        if t.artist.is_empty() && !final_artist.is_empty() {
            t.artist = final_artist.clone();
        }
        if t.album.is_empty() && (kind == "album" || bare_id.starts_with("MPSP")) {
            t.album = final_title.clone();
            t.album_id = Some(bare_id.clone());
        }
    }

    let mut seen_tracks = HashSet::new();
    resolved_tracks.retain(|track| is_safe_id(&track.id) && seen_tracks.insert(track.id.clone()));
    if resolved_tracks.is_empty() && !(is_strict_playlist && source_complete) {
        return Err("empty_collection".into());
    }
    let track_ids: Vec<String> = resolved_tracks
        .iter()
        .filter(|t| is_safe_id(&t.id))
        .map(|t| t.id.clone())
        .collect();

    let col_kind = if bare_id.starts_with("MPSP") || kind == "podcast" {
        "podcast".to_owned()
    } else if kind == "album" {
        "album".to_owned()
    } else {
        "playlist".to_owned()
    };

    let record = OfflineCollectionRecord {
        id: bare_id.clone(),
        kind: col_kind,
        title: final_title,
        subtitle: final_subtitle,
        artist: final_artist,
        artist_id: final_artist_id,
        description: final_description,
        cover: stored_cover,
        cover_hash,
        track_ids,
        downloaded_at: now_secs(),
        source_complete,
        last_synced_at: (is_strict_playlist || kind == "album").then(now_secs),
    };

    offline.enqueue_tracks(
        &app,
        resolved_tracks,
        &lang,
        generation,
        &account_key,
        Some((record, request)),
    )
}

#[tauri::command]
pub fn offline_remove_track(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
    id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    offline.remove_track(&app, &id);
    Ok(())
}

#[tauri::command]
pub fn offline_remove_collection(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
    id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    offline.remove_collection(&app, &id);
    Ok(())
}

#[tauri::command]
pub fn offline_clear_all(
    window: WebviewWindow,
    app: AppHandle,
    offline: State<'_, Arc<OfflineStore>>,
) -> Result<(), String> {
    require_main_window(&window)?;
    offline.purge_all(Some(&app));
    Ok(())
}
