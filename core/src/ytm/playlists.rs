//! Playlist CRUD, track membership edits, batch additions, metadata updates, and custom cover
//! upload/removal via pure-Rust HTTP/2 InnerTube requests.
//!
//! Invariants:
//! - Every mutating operation strips any leading `"VL"` prefix and acquires [`YtmClient::playlist_lock`].
//! - Non-idempotent creations (`playlist/create`) and additions (`ACTION_ADD_VIDEO`) use
//!   [`YtmClient::call_once`] (`0` retries) and omit `dedupeOption` by default
//!   (`DEDUPE_OPTION_SKIP` is sent ONLY when `allow_duplicate == true`).
//! - Track removals invalidate cache first, resolve fresh `setVideoId`s (including ATV/OMV
//!   counterparts), fall back to `ACTION_REMOVE_VIDEO_BY_VIDEO_ID` only when no `setVideoId`
//!   exists, and retry once with a fresh load if YouTube rejects stale `setVideoId`s.

use std::collections::HashSet;

use base64::Engine as _;
use reqwest::header;
use serde_json::{json, Value};

use crate::catalog::model::{Entry, PlaylistChoice};
use crate::catalog::parse;
use crate::offline::seao::is_allowed_cover_mime;

use super::client::{valid_id, YtmClient, ORIGIN};

const MAX_PLAYLIST_COVER_BYTES: usize = 5 * 1024 * 1024;

/// Builds InnerTube `browse/edit_playlist` removal actions for `target_id` and its optional
/// ATV/OMV counterpart, preferring explicit `setVideoId`s over `ACTION_REMOVE_VIDEO_BY_VIDEO_ID`.
pub fn build_remove_playlist_actions(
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
/// Omitting `dedupeOption` enforces YouTube Music's default duplicate rejection (`STATUS_FAILED`).
/// Setting `"dedupeOption": "DEDUPE_OPTION_SKIP"` is emitted ONLY when `allow_duplicate == true`.
pub fn build_add_playlist_action(video_id: &str, allow_duplicate: bool) -> Value {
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
pub fn dedupe_batch_video_ids(ids: Vec<String>, existing: &HashSet<String>) -> Vec<String> {
    let mut seen: HashSet<String> = existing.clone();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if valid_id(&id) && seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

/// Validates and builds `browse/edit_playlist` actions for renaming a user playlist and/or
/// updating its description. Rejects system/generated playlists (`LM`, `SE`, `RD*`, `MPSP*`).
pub fn build_playlist_update_actions(
    playlist: &str,
    title: Option<&str>,
    description: Option<&str>,
) -> Result<Vec<Value>, String> {
    if !is_editable_user_playlist(playlist) {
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

fn is_editable_user_playlist(playlist: &str) -> bool {
    valid_id(playlist)
        && playlist != "LM"
        && playlist != "SE"
        && !playlist.starts_with("RD")
        && !playlist.starts_with("MPSP")
}

/// Decodes a custom playlist cover payload (`data:image/...;base64,...` or raw base64 JPEG).
pub(crate) fn decode_cover_image_payload(raw: &str) -> Result<(Vec<u8>, String), String> {
    let trimmed = raw.trim();
    let (mime, b64) = if let Some(rest) = trimmed.strip_prefix("data:") {
        let (meta, payload) = rest
            .split_once(',')
            .ok_or_else(|| "invalid cover data".to_owned())?;
        let mime = meta.split(';').next().unwrap_or("image/jpeg").trim();
        (mime.to_ascii_lowercase(), payload)
    } else {
        ("image/jpeg".to_owned(), trimmed)
    };
    if !is_allowed_cover_mime(&mime) {
        return Err("unsupported cover mime".into());
    }
    let cleaned: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if cleaned.is_empty() || cleaned.len() > MAX_PLAYLIST_COVER_BYTES * 2 {
        return Err("invalid cover size".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&cleaned)
        .map_err(|_| "invalid cover base64".to_owned())?;
    if bytes.is_empty() || bytes.len() > MAX_PLAYLIST_COVER_BYTES {
        return Err("invalid cover size".into());
    }
    Ok((bytes, mime))
}

impl YtmClient {
    /// Creates a new user playlist (`privacy`: `PRIVATE`, `UNLISTED`, or `PUBLIC`) using
    /// non-retried [`YtmClient::call_once`] and returns its playlist ID.
    pub async fn playlist_create(
        &self,
        title: &str,
        description: Option<&str>,
        privacy: &str,
        initial_video_id: Option<&str>,
        lang: &str,
    ) -> Result<String, String> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 150 {
            return Err("invalid title".into());
        }
        let description = description.unwrap_or_default();
        if description.chars().count() > 5000 {
            return Err("invalid description".into());
        }
        if !matches!(privacy, "PRIVATE" | "UNLISTED" | "PUBLIC") {
            return Err("invalid privacy".into());
        }
        let mut body = json!({
            "title": title,
            "description": description.trim(),
            "privacyStatus": privacy
        });
        if let Some(vid) = initial_video_id {
            if !valid_id(vid) {
                return Err("invalid id".into());
            }
            body["videoIds"] = json!([vid]);
        }
        let answer = self.call_once("playlist/create", body, lang).await?;
        match answer
            .get("playlistId")
            .and_then(Value::as_str)
            .filter(|p| valid_id(p))
        {
            Some(playlist) => {
                self.invalidate_library_cache();
                Ok(playlist.to_owned())
            }
            None => {
                log::warn!("playlist was not created: {}", parse::page_shape(&answer));
                Err("refused".into())
            }
        }
    }

    /// Deletes a user playlist and invalidates both its playlist cache and library cache.
    pub async fn playlist_delete(&self, id: &str, lang: &str) -> Result<(), String> {
        let playlist = id.strip_prefix("VL").unwrap_or(id);
        if !valid_id(playlist) {
            return Err("invalid id".into());
        }
        let pl_lock = self.playlist_lock(playlist).await;
        let _guard = pl_lock.lock().await;

        let answer = self
            .call("playlist/delete", json!({"playlistId": playlist}), lang)
            .await?;
        log::info!("playlist delete response: {}", parse::page_shape(&answer));
        self.invalidate_playlist(playlist);
        self.invalidate_library_cache();
        Ok(())
    }

    /// Lists playlists the signed-in account can add `video_id` to, along with membership status.
    pub async fn playlists_for(
        &self,
        video_id: &str,
        lang: &str,
    ) -> Result<Vec<PlaylistChoice>, String> {
        if !valid_id(video_id) {
            return Err("invalid id".into());
        }
        let answer = self
            .call(
                "playlist/get_add_to_playlist",
                json!({"videoIds": [video_id], "excludeWatchLater": false}),
                lang,
            )
            .await?;
        Ok(parse::playlist_choices(&answer))
    }

    /// Adds a track to or removes all occurrences (including ATV/OMV counterparts) of a track
    /// from a playlist.
    pub async fn playlist_edit(
        &self,
        playlist: &str,
        video_id: &str,
        add: bool,
        allow_duplicate: bool,
        set_video_id: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        let playlist = playlist.strip_prefix("VL").unwrap_or(playlist);
        if !valid_id(playlist) || !valid_id(video_id) {
            return Err("invalid id".into());
        }
        let pl_lock = self.playlist_lock(playlist).await;
        let _guard = pl_lock.lock().await;

        if playlist == "LM" {
            self.invalidate_playlist("LM");
            let endpoint = if add { "like/like" } else { "like/removelike" };
            self.call(endpoint, json!({"target": {"videoId": video_id}}), lang)
                .await?;
            self.invalidate_playlist("LM");
            return Ok(());
        }

        let keep_unique = add && !allow_duplicate;
        if add {
            self.invalidate_playlist(playlist);
            let action = build_add_playlist_action(video_id, allow_duplicate);
            let answer = self
                .call_once(
                    "browse/edit_playlist",
                    json!({"playlistId": playlist, "actions": [action]}),
                    lang,
                )
                .await?;
            let status = answer
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or_default();
            return if status == "STATUS_SUCCEEDED" {
                self.invalidate_playlist(playlist);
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

        let clean_explicit = set_video_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()));

        self.invalidate_playlist(playlist);
        let mut entries: Vec<Entry> = match self.load_full_playlist(playlist, lang, None).await {
            Ok(page) => page.tracks,
            Err(e) => {
                log::warn!(
                    "playlist VL{playlist} load before removal failed ({e}); proceeding with explicit/fallback id"
                );
                Vec::new()
            }
        };

        let has_direct_set_id = entries
            .iter()
            .any(|e| e.id == video_id && e.set_video_id.is_some());
        let counterpart = if has_direct_set_id {
            None
        } else {
            self.counterpart_of(video_id).await.ok().flatten()
        };

        let mut actions = build_remove_playlist_actions(
            &entries,
            video_id,
            counterpart.as_deref(),
            clean_explicit,
        );
        self.invalidate_playlist(playlist);

        let mut answer = self
            .call(
                "browse/edit_playlist",
                json!({"playlistId": playlist, "actions": actions}),
                lang,
            )
            .await?;
        let mut status = answer
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();

        if status != "STATUS_SUCCEEDED" {
            self.invalidate_playlist(playlist);
            if let Ok(fresh_page) = self.load_full_playlist(playlist, lang, None).await {
                entries = fresh_page.tracks;
                let retry_cp = if entries.iter().any(|e| e.id == video_id) {
                    None
                } else {
                    counterpart
                        .clone()
                        .or(self.counterpart_of(video_id).await.ok().flatten())
                };
                actions =
                    build_remove_playlist_actions(&entries, video_id, retry_cp.as_deref(), None);
                self.invalidate_playlist(playlist);
                answer = self
                    .call(
                        "browse/edit_playlist",
                        json!({"playlistId": playlist, "actions": actions}),
                        lang,
                    )
                    .await?;
                status = answer
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
            }
        }

        if status == "STATUS_SUCCEEDED" {
            self.invalidate_playlist(playlist);
            Ok(())
        } else {
            log::warn!("playlist remove was not accepted (status {status})");
            Err("refused".into())
        }
    }

    /// Adds multiple unique tracks to a playlist in batches of 50 using `call_once`.
    pub async fn playlist_add_tracks(
        &self,
        playlist: &str,
        ids: Vec<String>,
        lang: &str,
    ) -> Result<usize, String> {
        let playlist = playlist.strip_prefix("VL").unwrap_or(playlist);
        if !valid_id(playlist) {
            return Err("invalid id".into());
        }
        let pl_lock = self.playlist_lock(playlist).await;
        let _guard = pl_lock.lock().await;

        let existing: HashSet<String> = match self.load_full_playlist(playlist, lang, None).await {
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
            let answer = self
                .call_once(
                    "browse/edit_playlist",
                    json!({"playlistId": playlist, "actions": actions}),
                    lang,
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
            self.invalidate_playlist(playlist);
        }
        Ok(added_count)
    }

    /// Renames a user playlist and/or updates its description.
    pub async fn playlist_update(
        &self,
        playlist_id: &str,
        title: Option<&str>,
        description: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        let playlist = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let actions = build_playlist_update_actions(playlist, title, description)?;
        if actions.is_empty() {
            return Ok(());
        }
        let pl_lock = self.playlist_lock(playlist).await;
        let _guard = pl_lock.lock().await;

        let answer = self
            .call(
                "browse/edit_playlist",
                json!({"playlistId": playlist, "actions": actions}),
                lang,
            )
            .await?;
        let status = answer
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if status == "STATUS_SUCCEEDED" {
            self.invalidate_playlist(playlist);
            self.invalidate_library_cache();
            Ok(())
        } else {
            log::warn!("playlist update was not accepted (status {status})");
            Err("refused".into())
        }
    }

    /// Uploads and applies a custom square playlist cover image (`Some(data_uri_or_b64)`) or
    /// removes the existing custom cover (`None`) over pure HTTP/2 InnerTube endpoints.
    pub async fn playlist_set_cover(
        &self,
        playlist_id: &str,
        image_data: Option<&str>,
        lang: &str,
    ) -> Result<(), String> {
        let playlist = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        if !is_editable_user_playlist(playlist) {
            return Err("invalid id".into());
        }
        let pl_lock = self.playlist_lock(playlist).await;
        let _guard = pl_lock.lock().await;

        let action = match image_data.map(str::trim).filter(|s| !s.is_empty()) {
            None => json!({
                "action": "ACTION_REMOVE_CUSTOM_THUMBNAIL",
                "deletedCustomThumbnail": {
                    "type": "PLAYLIST_IMAGE_TYPE_CUSTOM_THUMBNAIL",
                    "name": "studio_square_thumbnail"
                }
            }),
            Some(raw) => {
                let (bytes, mime) = decode_cover_image_payload(raw)?;
                if self.auth.auth_headers().is_none() {
                    return Err("auth_required".into());
                }
                let upload_url = format!(
                    "{}/playlist_image_upload/playlist_custom_thumbnail",
                    self.origin_base
                );
                let req = self
                    .http
                    .post(&upload_url)
                    .header(header::ORIGIN, ORIGIN)
                    .header(header::REFERER, format!("{ORIGIN}/"))
                    .header(header::CONTENT_TYPE, &mime)
                    .header("X-Goog-Upload-Protocol", "raw")
                    .header("X-Goog-Upload-Header-Content-Length", bytes.len().to_string())
                    .body(bytes);
                let req = self.attach_web_remix_headers(req, true);
                let resp = req.send().await.map_err(|_| "network".to_owned())?;
                if !resp.status().is_success() {
                    return Err(match resp.status().as_u16() {
                        401 | 403 => "auth_required".to_owned(),
                        code => format!("http {code}"),
                    });
                }
                let upload_json: Value = resp
                    .json()
                    .await
                    .map_err(|_| "unreadable".to_owned())?;
                let blob_id = upload_json
                    .get("encryptedBlobId")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "refused".to_owned())?;
                json!({
                    "action": "ACTION_SET_CUSTOM_THUMBNAIL",
                    "addedCustomThumbnail": {
                        "imageKey": {
                            "type": "PLAYLIST_IMAGE_TYPE_CUSTOM_THUMBNAIL",
                            "name": "studio_square_thumbnail"
                        },
                        "playlistThumbnailData": {
                            "croppedSquareThumbnailData": {
                                "blobId": blob_id
                            }
                        }
                    }
                })
            }
        };

        let answer = self
            .call_once(
                "browse/edit_playlist",
                json!({"playlistId": playlist, "actions": [action]}),
                lang,
            )
            .await?;
        let status = answer
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if status == "STATUS_SUCCEEDED" {
            self.invalidate_playlist(playlist);
            self.invalidate_library_cache();
            Ok(())
        } else {
            log::warn!("playlist cover mutation was not accepted (status {status})");
            Err("refused".into())
        }
    }
}
