//! Core C-ABI operation dispatcher for Auth (5), Catalog & Mutations (20), Streams/Video/Offline
//! (14), Social/Taste delegation (25), and the M1B Desktop extension seam (`desktop_*`).

use std::sync::atomic::{compiler_fence, Ordering};
use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Map, Value};

use crate::catalog::model::Entry;
use crate::offline::seao::is_allowed_cover_mime;

use super::c_api_helpers::{
    invalid_arg, opt_bool, opt_lang, opt_non_empty_str, opt_str, opt_string_vec, opt_u32, opt_u64,
    parse_stream_quality, parse_value_or_json_str, req_bool, req_str, to_value,
};
use super::c_api_social::try_dispatch_social_or_taste;
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::{map_string_err, FfiCoreError};

fn zeroize_bytes(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, aligned, uniquely borrowed mutable reference.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

fn require_runtime(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
) -> Result<&Arc<FfiSeaowRuntime>, FfiCoreError> {
    runtime.ok_or_else(|| invalid_arg("Audio engine is not ready."))
}

/// Extension seam for M1B `desktop_*` ops (accepts `Option<&Arc<FfiSeaowRuntime>>` so handleless
/// bootstrap ops like `desktop_storage_paths` can execute before `seaow_c_open`).
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn dispatch_desktop_op(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    op: &str,
    args: &Map<String, Value>,
) -> Result<Value, FfiCoreError> {
    crate::desktop::dispatch::dispatch_desktop_op(runtime, op, args)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn dispatch_desktop_op(
    _runtime: Option<&Arc<FfiSeaowRuntime>>,
    _op: &str,
    _args: &Map<String, Value>,
) -> Result<Value, FfiCoreError> {
    Err(invalid_arg("This feature is not available on this device."))
}

fn resolve_playlist_cover_input(args: &Map<String, Value>) -> Result<Option<String>, FfiCoreError> {
    if let Some(raw) = opt_non_empty_str(args, &["imageData", "image_data"])? {
        if let Some(rest) = raw.trim().strip_prefix("data:") {
            let (meta, _) = rest
                .split_once(',')
                .ok_or_else(|| invalid_arg("Invalid request. Please try again."))?;
            let mime = meta.split(';').next().unwrap_or("image/jpeg").trim();
            if !is_allowed_cover_mime(&mime.to_ascii_lowercase()) {
                return Err(invalid_arg("Unsupported image format."));
            }
        }
        return Ok(Some(raw.to_owned()));
    }

    if let Some(b64) = opt_non_empty_str(args, &["bytesBase64", "bytes_base64"])? {
        let mime = opt_non_empty_str(args, &["mimeType", "mime_type"])?
            .map(|m| m.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "image/jpeg".to_owned());
        if !is_allowed_cover_mime(&mime) {
            return Err(invalid_arg("Unsupported image format."));
        }
        return Ok(Some(format!("data:{mime};base64,{}", b64.trim())));
    }

    Ok(None)
}

/// Dispatches stateful runtime operations and the `desktop_*` M1B extension seam.
pub(crate) fn dispatch_op(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    op: &str,
    args: &Map<String, Value>,
) -> Result<Value, FfiCoreError> {
    if op.starts_with("desktop_") {
        return dispatch_desktop_op(runtime, op, args);
    }

    let rt = require_runtime(runtime)?;

    if let Some(res) = try_dispatch_social_or_taste(rt, op, args) {
        return res;
    }

    let lang = opt_lang(args);
    match op {
        // --- Auth (5 ops; strictly uses FfiAuthSnapshot so cookie_header never leaks) ---
        "auth_snapshot" => to_value(&rt.auth_snapshot()),
        "verify_and_commit_cookies" => {
            let cookie_header = req_str(args, &["cookieHeader", "cookie_header"])?;
            let authuser = opt_str(args, &["authuser"])?.map(str::to_owned);
            let page_id = opt_str(args, &["pageId", "page_id"])?.map(str::to_owned);
            let scope_version =
                opt_u32(args, &["cookieScopeVersion", "cookie_scope_version"])?.unwrap_or(1);
            let snap = rt.verify_and_commit_cookies(
                cookie_header.to_owned(),
                authuser,
                page_id,
                scope_version,
            )?;
            to_value(&snap)
        }
        "refresh_session" => to_value(&rt.refresh_session()?),
        "sign_out" => to_value(&rt.sign_out()?),
        "offline_vault_key" => match rt.inner_runtime().offline_vault_key() {
            Some(mut key) => {
                let encoded = STANDARD.encode(key.as_slice());
                zeroize_bytes(&mut key);
                Ok(Value::String(encoded))
            }
            None => Ok(Value::Null),
        },

        // --- Catalog & Mutations (20 ops) ---
        "home" => {
            let page = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().home(&lang))
                .map_err(map_string_err)?;
            to_value(&page)
        }
        "browse" => {
            let section = req_str(args, &["section"])?;
            let page = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().browse(section, &lang))
                .map_err(map_string_err)?;
            to_value(&page)
        }
        "page" => {
            let kind = req_str(args, &["kind"])?;
            let id = req_str(args, &["id"])?;
            let page = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().page(kind, id, &lang))
                .map_err(map_string_err)?;
            to_value(&page)
        }
        "continue_page" => {
            let token = req_str(args, &["token"])?;
            let page = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().continue_page(token, &lang))
                .map_err(map_string_err)?;
            to_value(&page)
        }
        "library" => {
            let entries = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().library(&lang))
                .map_err(map_string_err)?;
            to_value(&entries)
        }
        "history" => {
            let page = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().history(&lang))
                .map_err(map_string_err)?;
            to_value(&page)
        }
        "playlist_tracks" => {
            let id = req_str(args, &["id", "playlistId", "playlist_id"])?;
            let tracks = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().playlist_tracks(id, &lang))
                .map_err(map_string_err)?;
            to_value(&tracks)
        }
        "search" => {
            let query = req_str(args, &["query"])?;
            let res = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().search(query, &lang))
                .map_err(map_string_err)?;
            to_value(&res)
        }
        "suggest" => {
            let query = req_str(args, &["query"])?;
            let res = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().suggest(query, &lang))
                .map_err(map_string_err)?;
            to_value(&res)
        }
        "lyrics" => {
            let id = req_str(args, &["id", "videoId", "video_id"])?;
            let title = opt_str(args, &["title"])?.map(str::to_owned);
            let artist = opt_str(args, &["artist"])?.map(str::to_owned);
            let album = opt_str(args, &["album"])?.map(str::to_owned);
            let duration_secs = opt_u32(args, &["durationSecs", "duration_secs", "duration"])?;
            let res = rt.lyrics(id.to_owned(), lang, title, artist, album, duration_secs)?;
            to_value(&res)
        }
        "set_like" => {
            let video_id = req_str(args, &["videoId", "video_id", "id"])?;
            let status = req_str(args, &["status"])?;
            rt.set_like(video_id.to_owned(), status.to_owned(), lang)?;
            Ok(Value::Null)
        }
        "save_to_library" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id", "id"])?;
            let save = req_bool(args, &["save"])?;
            rt.save_to_library(playlist_id.to_owned(), save, lang)?;
            Ok(Value::Null)
        }
        "toggle_subscribe" => {
            let channel_id = req_str(args, &["channelId", "channel_id", "id"])?;
            let subscribe = req_bool(args, &["subscribe"])?;
            rt.toggle_subscribe(channel_id.to_owned(), subscribe, lang)?;
            Ok(Value::Null)
        }
        "playlist_create" => {
            let title = req_str(args, &["title"])?;
            let description = opt_str(args, &["description"])?;
            let privacy = opt_str(args, &["privacy"])?.unwrap_or("PRIVATE");
            let initial_video_id = opt_non_empty_str(args, &["initialVideoId", "initial_video_id"])?;
            let created_id = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().playlist_create(
                    title,
                    description,
                    privacy,
                    initial_video_id,
                    &lang,
                ))
                .map_err(map_string_err)?;
            Ok(Value::String(created_id))
        }
        "playlist_delete" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id", "id"])?;
            rt.playlist_delete(playlist_id.to_owned(), lang)?;
            Ok(Value::Null)
        }
        "playlists_for" => {
            let video_id = req_str(args, &["videoId", "video_id", "id"])?;
            let choices = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().playlists_for(video_id, &lang))
                .map_err(map_string_err)?;
            to_value(&choices)
        }
        "playlist_edit" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id"])?;
            let video_id = req_str(args, &["videoId", "video_id"])?;
            let add = req_bool(args, &["add"])?;
            let allow_duplicate =
                opt_bool(args, &["allowDuplicate", "allow_duplicate"])?.unwrap_or(false);
            let set_video_id =
                opt_str(args, &["setVideoId", "set_video_id"])?.map(str::to_owned);
            rt.playlist_edit(
                playlist_id.to_owned(),
                video_id.to_owned(),
                add,
                allow_duplicate,
                set_video_id,
                lang,
            )?;
            Ok(Value::Null)
        }
        "playlist_update" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id", "id"])?;
            let title = opt_str(args, &["title"])?.map(str::to_owned);
            let description = opt_str(args, &["description"])?.map(str::to_owned);
            rt.playlist_update(playlist_id.to_owned(), title, description, lang)?;
            Ok(Value::Null)
        }
        "playlist_add_tracks" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id", "playlist", "id"])?;
            let ids = opt_string_vec(args, &["videoIds", "video_ids", "ids"])?;
            let count = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().playlist_add_tracks(playlist_id, ids, &lang))
                .map_err(map_string_err)?;
            to_value(&count)
        }
        "playlist_set_cover" => {
            let playlist_id = req_str(args, &["playlistId", "playlist_id", "id"])?;
            let image_data = resolve_playlist_cover_input(args)?;
            rt.tokio_rt()
                .block_on(rt.inner_runtime().playlist_set_cover(
                    playlist_id,
                    image_data.as_deref(),
                    &lang,
                ))
                .map_err(map_string_err)?;
            Ok(Value::Null)
        }

        // --- Streams, Video Clips & Offline (14 ops) ---
        "warm_resolver" => {
            rt.warm_resolver()?;
            Ok(Value::Null)
        }
        "resolve_audio_stream" => {
            let id = req_str(args, &["id", "videoId", "video_id", "trackId", "track_id"])?;
            let quality = parse_stream_quality(args)?;
            to_value(&rt.resolve_audio_stream(id.to_owned(), quality)?)
        }
        "video_clip_id" => {
            let id = req_str(args, &["id", "videoId", "video_id"])?;
            to_value(&rt.video_clip_id(id.to_owned())?)
        }
        "has_video_clip" => {
            let id = req_str(args, &["id", "videoId", "video_id"])?;
            Ok(Value::Bool(rt.has_video_clip(id.to_owned())?))
        }
        "resolve_video_stream" => {
            let id = req_str(args, &["id", "videoId", "video_id"])?;
            let max_height = opt_u64(args, &["maxHeight", "max_height"])?;
            to_value(&rt.resolve_video_stream(id.to_owned(), max_height)?)
        }
        "note_playback_failure" => {
            let id = req_str(args, &["id", "videoId", "video_id"])?;
            rt.note_playback_failure(id.to_owned());
            Ok(Value::Null)
        }
        "register_playback" => {
            let ping_url = req_str(args, &["pingUrl", "ping_url"])?;
            rt.register_playback(ping_url.to_owned())?;
            Ok(Value::Null)
        }
        "offline_snapshot" => to_value(&rt.inner_runtime().offline_snapshot()),
        "download_track" => {
            let entry: Entry = parse_value_or_json_str(
                args,
                &["track", "entry", "trackJson", "track_json"],
                false,
            )?;
            let quality = parse_stream_quality(args)?;
            let record = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().download_track(entry, quality.to_domain()))
                .map_err(map_string_err)?;
            to_value(&record)
        }
        "download_collection" => {
            let kind = req_str(args, &["kind"])?;
            let id = req_str(args, &["id"])?;
            let quality = parse_stream_quality(args)?;
            let snap = rt
                .tokio_rt()
                .block_on(rt.inner_runtime().download_collection(
                    kind,
                    id,
                    &lang,
                    quality.to_domain(),
                ))
                .map_err(map_string_err)?;
            to_value(&snap)
        }
        "remove_offline_track" => {
            let id = req_str(args, &["id", "videoId", "video_id", "trackId", "track_id"])?;
            rt.remove_offline_track(id.to_owned());
            Ok(Value::Null)
        }
        "remove_offline_collection" => {
            let id = req_str(args, &["id", "collectionId", "collection_id"])?;
            rt.remove_offline_collection(id.to_owned());
            Ok(Value::Null)
        }
        "read_offline_cover" => {
            let cover_url = req_str(args, &["coverUrl", "cover_url", "url"])?;
            let cover = rt.read_offline_cover(cover_url.to_owned())?;
            Ok(json!({
                "bytesBase64": STANDARD.encode(&cover.bytes),
                "mimeType": cover.mime_type,
            }))
        }
        "purge_offline" => {
            rt.purge_offline();
            Ok(Value::Null)
        }

        _ => Err(invalid_arg("Invalid request. Please try again.")),
    }
}
