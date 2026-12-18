//! Background offline download workers, streaming `.seao` v2 AEAD encryption, HTTP `206`
//! range resume, encrypted cover caching, and lyrics persistence.
//!
//! Invariants:
//! - Audio bytes are encrypted in 64 KiB `ChaCha20-Poly1305` chunks directly into an owner-only
//!   `.tmp` container guarded by [`PendingDownload`], verified for exact `content-length`, header
//!   sealed + `fsync`'d, and atomically renamed only if `write_if_current` confirms the session
//!   and job remain active.
//! - HTTP `206` range resumes verify `is_allowed_stream_url` and exact `Content-Range` start byte.
//! - Stream error messages strip signed URLs via `error.without_url()`.

use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;

use reqwest::header;
use tauri::{AppHandle, Manager};

use seaowcore::offline::seao::{
    derive_file_keys, encode_header, encrypt_chunk, is_allowed_cover_mime, is_allowed_cover_url,
    is_allowed_stream_url, mime_to_code, normalize_cover_url, random_salt, write_encrypted_blob,
    SEAO_CHUNK_SIZE, SEAO_HEADER_LEN,
};

use crate::fs_secure;
use crate::player;
use crate::resolve::Resolver;
use crate::ytm::model::Entry;
use crate::ytm::{Ytm, USER_AGENT};

use super::model::{now_secs, OfflineTrackRecord};
use super::queue::{
    is_unplayable_sync_error, locked, PendingDownload, MAX_COVER_BYTES, ORIGIN,
};
use super::store::OfflineStore;

pub(super) fn stream_download_error(error: reqwest::Error) -> String {
    // Stream URLs carry temporary access signatures and may contain the listener's IP.
    // Preserve the request/status error while keeping that URL out of UI errors and logs.
    error.without_url().to_string()
}

pub(super) fn is_browser_user_agent(ua: &str) -> bool {
    !ua.contains("com.google.android") && !ua.contains("Dalvik")
}

pub(super) fn content_range_starts_at(header_val: Option<&str>, expected_start: u64) -> bool {
    let Some(raw) = header_val.map(str::trim) else {
        return false;
    };
    let Some(rest) = raw.strip_prefix("bytes ") else {
        return false;
    };
    let Some((start_s, _)) = rest.trim().split_once('-') else {
        return false;
    };
    start_s.trim().parse::<u64>().ok() == Some(expected_start)
}

fn decode_base64_standard(input: &str) -> Option<Vec<u8>> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lut = [255u8; 256];
    for (i, &c) in TABLE.iter().enumerate() {
        lut[c as usize] = i as u8;
    }
    lut[b'-' as usize] = 62;
    lut[b'_' as usize] = 63;

    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b == b'=' || b.is_ascii_whitespace() {
            continue;
        }
        let val = lut[b as usize];
        if val == 255 {
            return None;
        }
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

impl OfflineStore {
    pub(super) async fn ensure_cover_cached(
        &self,
        cover_url: Option<&str>,
        account_key: &[u8; 32],
        generation: u64,
        job: Option<(&str, u64)>,
    ) -> Option<String> {
        let raw_url = cover_url.map(str::trim).filter(|s| !s.is_empty())?;
        let (fetch_url, hash) = normalize_cover_url(raw_url);
        let dest = self.cover_path(&hash);
        if dest.is_file() {
            return Some(hash);
        }

        if fetch_url.starts_with("data:") {
            let (meta, b64) = fetch_url.split_once(',')?;
            let mime = meta
                .strip_prefix("data:")
                .and_then(|s| s.split(';').next())
                .unwrap_or("image/jpeg");
            if !is_allowed_cover_mime(mime) || b64.len() > MAX_COVER_BYTES * 2 {
                return None;
            }
            let bytes = decode_base64_standard(b64)?;
            if !bytes.is_empty()
                && bytes.len() <= MAX_COVER_BYTES
                && self
                    .write_if_current(generation, account_key, job, || {
                        write_encrypted_blob(&dest, account_key, &bytes, mime)
                    })
                    .is_ok()
            {
                return Some(hash);
            }
            return None;
        }

        if fetch_url.starts_with("http://127.0.0.1:") {
            return dest.is_file().then_some(hash);
        }

        if !is_allowed_cover_url(&fetch_url) {
            return None;
        }

        let mut resp = self.http.get(&fetch_url).send().await.ok()?;
        if !resp.status().is_success() || !is_allowed_cover_url(resp.url().as_str()) {
            return None;
        }
        if resp
            .content_length()
            .is_some_and(|len| len > MAX_COVER_BYTES as u64)
        {
            return None;
        }
        let mime = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("image/jpeg")
            .to_owned();
        if !is_allowed_cover_mime(&mime) {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.ok()? {
            if bytes.len().saturating_add(chunk.len()) > MAX_COVER_BYTES {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        if !bytes.is_empty()
            && self
                .write_if_current(generation, account_key, job, || {
                    write_encrypted_blob(&dest, account_key, &bytes, &mime)
                })
                .is_ok()
        {
            Some(hash)
        } else {
            None
        }
    }

    pub(super) fn spawn_workers(self: &Arc<Self>, app: &AppHandle, generation: u64, to_spawn: usize) {
        for _ in 0..to_spawn {
            let store = Arc::clone(self);
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                store.worker_loop(app_clone, generation).await;
            });
        }
    }

    async fn worker_loop(self: Arc<Self>, app: AppHandle, generation: u64) {
        loop {
            let next_item = {
                let mut q = locked(&self.queue);
                if q.generation != generation {
                    return;
                }
                match q.queued.pop_front() {
                    Some(item) => {
                        let job = q.start_job(&item.entry.id);
                        Some((item, job))
                    }
                    None => {
                        q.active_workers = q.active_workers.saturating_sub(1);
                        None
                    }
                }
            };

            let Some((item, job)) = next_item else {
                self.emit_state(&app);
                return;
            };

            let id = item.entry.id.clone();
            self.report_progress(&app, &id, generation, job, 2);

            let res = self
                .download_single(&app, &item.entry, &item.lang, generation, job)
                .await;
            let cool_down_unplayable = match &res {
                Ok(()) => false,
                Err(e) => {
                    log::warn!("[offline] download failed: {e}");
                    is_unplayable_sync_error(e)
                }
            };

            {
                let _mutation = locked(&self.mutation);
                let mut idx = locked(&self.index);
                let mut q = locked(&self.queue);
                if cool_down_unplayable {
                    q.note_unplayable_for_sync(&id, generation, job);
                    if q.is_current(&id, generation, job)
                        && idx.unplayable_track_ids.insert(id.clone())
                    {
                        self.save_index(&idx);
                    }
                } else if res.is_ok() {
                    q.unplayable_cooldown.remove(&id);
                    if q.is_current(&id, generation, job) && idx.unplayable_track_ids.remove(&id) {
                        self.save_index(&idx);
                    }
                }
                q.finish_job(&id, generation, job);
            }
            self.emit_state(&app);
        }
    }

    fn is_aborted(&self, id: &str, generation: u64, job: u64) -> bool {
        let q = locked(&self.queue);
        !q.is_current(id, generation, job)
    }

    fn report_progress(&self, app: &AppHandle, id: &str, generation: u64, job: u64, percent: u8) {
        let _mutation = locked(&self.mutation);
        let revision = {
            let mut q = locked(&self.queue);
            let Some(revision) = q.set_progress(id, generation, job, percent) else {
                return;
            };
            revision
        };
        self.emit_progress(app, id, percent.min(100), generation, revision);
    }

    async fn download_single(
        &self,
        app: &AppHandle,
        entry: &Entry,
        lang: &str,
        generation: u64,
        job: u64,
    ) -> Result<(), String> {
        let id = &entry.id;
        self.auth.check_playback()?;
        let account_key = self
            .auth
            .offline_key()
            .ok_or_else(|| "signin_required".to_owned())?;

        if self.is_aborted(id, generation, job) {
            return Err("aborted".into());
        }

        let resolver = app
            .try_state::<Arc<Resolver>>()
            .ok_or_else(|| "resolver_unavailable".to_owned())?;
        let tools = player::tools_for(&self.auth)?;
        let build_stream_req = |url: &str, ua: &str, range_start: Option<u64>| {
            let mut req = self.http.get(url).header(header::USER_AGENT, ua);
            if is_browser_user_agent(ua) {
                req = req
                    .header(header::ORIGIN, ORIGIN)
                    .header(header::REFERER, format!("{ORIGIN}/"));
            }
            if let Some(offset) = range_start {
                req = req.header(header::RANGE, format!("bytes={offset}-"));
            }
            req
        };

        let mut stream = resolver.resolve(id, tools.clone()).await?;

        if self.is_aborted(id, generation, job) {
            return Err("aborted".into());
        }
        self.report_progress(app, id, generation, job, 10);

        if !is_allowed_stream_url(&stream.url) {
            return Err("blocked_stream_host".into());
        }

        let mut ua = stream
            .user_agent
            .as_deref()
            .unwrap_or(USER_AGENT)
            .to_owned();
        let mut resp = build_stream_req(&stream.url, &ua, None)
            .send()
            .await
            .map_err(stream_download_error)?;

        if matches!(resp.status().as_u16(), 403 | 410) {
            resolver.invalidate_stream(id);
            stream = resolver.resolve(id, tools).await?;
            if self.is_aborted(id, generation, job) {
                return Err("aborted".into());
            }
            if !is_allowed_stream_url(&stream.url) {
                return Err("blocked_stream_host".into());
            }
            ua = stream
                .user_agent
                .as_deref()
                .unwrap_or(USER_AGENT)
                .to_owned();
            resp = build_stream_req(&stream.url, &ua, None)
                .send()
                .await
                .map_err(stream_download_error)?;
        }

        if !resp.status().is_success() {
            if matches!(resp.status().as_u16(), 403 | 410) {
                resolver.invalidate_stream(id);
            }
            return Err(format!("stream HTTP {}", resp.status().as_u16()));
        }
        if !is_allowed_stream_url(resp.url().as_str()) {
            return Err("blocked_stream_host".into());
        }

        let mime_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            .unwrap_or("audio/webm")
            .trim()
            .to_owned();
        let mime_code = mime_to_code(&mime_type);

        let total_expected = resp.content_length().unwrap_or(0);
        let salt = random_salt()?;
        let keys = derive_file_keys(&account_key, &salt);
        let dest_path = self.track_path(id);
        let tmp_path = dest_path.with_extension(format!("seao.{generation}.{job}.tmp"));
        let _pending = PendingDownload(tmp_path.clone());
        let mut file = self.write_if_current(generation, &account_key, Some((id, job)), || {
            let mut file = File::options()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)
                .map_err(|e| e.to_string())?;
            fs_secure::set_private_file_permissions(&tmp_path).map_err(|e| e.to_string())?;
            file.write_all(&[0u8; SEAO_HEADER_LEN as usize])
                .map_err(|e| e.to_string())?;
            Ok(file)
        })?;

        let mut pending: Vec<u8> = Vec::with_capacity(SEAO_CHUNK_SIZE as usize);
        let mut chunk_index = 0u64;
        let mut written_plain = 0u64;
        let mut written_disk = SEAO_HEADER_LEN;
        let mut last_pct = 10u8;
        let mut resume_attempts = 0u8;

        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if self.is_aborted(id, generation, job) {
                        drop(file);
                        let _ = fs::remove_file(&tmp_path);
                        return Err("aborted".into());
                    }
                    if chunk.is_empty() {
                        continue;
                    }
                    let mut slice: &[u8] = &chunk;
                    while !slice.is_empty() {
                        if pending.len() == SEAO_CHUNK_SIZE as usize {
                            let sealed = encrypt_chunk(
                                &keys,
                                &salt,
                                SEAO_CHUNK_SIZE,
                                mime_code,
                                chunk_index,
                                false,
                                &pending,
                            )?;
                            self.write_if_current(generation, &account_key, Some((id, job)), || {
                                file.write_all(&sealed).map_err(|e| e.to_string())
                            })?;
                            written_disk += sealed.len() as u64;
                            chunk_index += 1;
                            pending.clear();
                        }
                        let space = SEAO_CHUNK_SIZE as usize - pending.len();
                        let take = space.min(slice.len());
                        pending.extend_from_slice(&slice[..take]);
                        written_plain += take as u64;
                        slice = &slice[take..];
                    }

                    if let Some(scaled) =
                        written_plain.saturating_mul(80).checked_div(total_expected)
                    {
                        let pct = (10 + scaled.min(80) as u8).min(90);
                        if pct >= last_pct + 5 {
                            last_pct = pct;
                            self.report_progress(app, id, generation, job, pct);
                        }
                    }
                }
                Ok(None) => {
                    if total_expected > 0 && written_plain < total_expected && resume_attempts < 2 {
                        resume_attempts += 1;
                        if self.is_aborted(id, generation, job) {
                            drop(file);
                            let _ = fs::remove_file(&tmp_path);
                            return Err("aborted".into());
                        }
                        let resumed = build_stream_req(&stream.url, &ua, Some(written_plain))
                            .send()
                            .await
                            .map_err(stream_download_error)?;
                        if resumed.status() == reqwest::StatusCode::PARTIAL_CONTENT
                            && is_allowed_stream_url(resumed.url().as_str())
                            && content_range_starts_at(
                                resumed
                                    .headers()
                                    .get(header::CONTENT_RANGE)
                                    .and_then(|v| v.to_str().ok()),
                                written_plain,
                            )
                        {
                            resp = resumed;
                            continue;
                        }
                        if matches!(resumed.status().as_u16(), 403 | 410) {
                            resolver.invalidate_stream(id);
                        }
                    }
                    break;
                }
                Err(e) => {
                    if written_plain > 0
                        && total_expected > 0
                        && written_plain < total_expected
                        && resume_attempts < 2
                    {
                        resume_attempts += 1;
                        if self.is_aborted(id, generation, job) {
                            drop(file);
                            let _ = fs::remove_file(&tmp_path);
                            return Err("aborted".into());
                        }
                        if let Ok(resumed) = build_stream_req(&stream.url, &ua, Some(written_plain))
                            .send()
                            .await
                        {
                            if resumed.status() == reqwest::StatusCode::PARTIAL_CONTENT
                                && is_allowed_stream_url(resumed.url().as_str())
                                && content_range_starts_at(
                                    resumed
                                        .headers()
                                        .get(header::CONTENT_RANGE)
                                        .and_then(|v| v.to_str().ok()),
                                    written_plain,
                                )
                            {
                                resp = resumed;
                                continue;
                            }
                            if matches!(resumed.status().as_u16(), 403 | 410) {
                                resolver.forget(id);
                            }
                        }
                    }
                    drop(file);
                    let _ = fs::remove_file(&tmp_path);
                    return Err(stream_download_error(e));
                }
            }
        }

        if written_plain == 0
            || pending.is_empty()
            || (total_expected > 0 && written_plain < total_expected)
        {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
            return Err("incomplete_stream".into());
        }

        let final_sealed = encrypt_chunk(
            &keys,
            &salt,
            SEAO_CHUNK_SIZE,
            mime_code,
            chunk_index,
            true,
            &pending,
        )?;
        written_disk += final_sealed.len() as u64;
        let final_header = encode_header(
            &account_key,
            &salt,
            written_plain,
            SEAO_CHUNK_SIZE,
            &mime_type,
        );
        self.write_if_current(generation, &account_key, Some((id, job)), || {
            file.write_all(&final_sealed).map_err(|e| e.to_string())?;
            file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            file.write_all(&final_header).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())
        })?;
        drop(file);

        // Cache cover artwork as encrypted `.seao` blob
        let cover_hash = self
            .ensure_cover_cached(
                entry.cover.as_deref(),
                &account_key,
                generation,
                Some((id, job)),
            )
            .await;

        // Fetch optional lyrics before committing; deletion/logout can happen during either await.
        let mut cached_lyrics = None;
        if let Some(ytm) = app.try_state::<Ytm>() {
            if let Ok(lyrics) = ytm.fetch_lyrics(id, lang).await {
                if !lyrics.lines.is_empty() {
                    cached_lyrics = serde_json::to_string(&lyrics).ok();
                }
            }
        }

        let total_file_bytes = written_disk;
        let has_lyrics = self.write_if_current(generation, &account_key, Some((id, job)), || {
            fs::rename(&tmp_path, &dest_path).map_err(|e| e.to_string())?;
            let has_lyrics = cached_lyrics.is_some_and(|raw| {
                fs_secure::write_private_atomic(&self.lyrics_path(id), raw.as_bytes()).is_ok()
            });
            let mut stored_entry = entry.clone();
            if stored_entry
                .cover
                .as_deref()
                .is_some_and(|u| u.trim().starts_with("http://127.0.0.1:"))
            {
                let prev_remote = locked(&self.index)
                    .tracks
                    .iter()
                    .find(|t| t.entry.id == *id)
                    .and_then(|t| t.entry.cover.clone())
                    .filter(|u| !u.trim().starts_with("http://127.0.0.1:"));
                stored_entry.cover = prev_remote;
            }
            let record = OfflineTrackRecord {
                entry: stored_entry,
                size_bytes: total_file_bytes,
                downloaded_at: now_secs(),
                mime_type,
                cover_hash,
                has_lyrics,
            };

            {
                let mut idx = locked(&self.index);
                idx.tracks.retain(|t| t.entry.id != *id);
                idx.tracks.push(record);
                self.save_index(&idx);
            }
            locked(&self.queue).changed();
            Ok(has_lyrics)
        })?;

        self.report_progress(app, id, generation, job, 100);
        log::info!(
            "[offline] track encrypted and stored ({total_file_bytes} bytes, lyrics={has_lyrics})"
        );
        Ok(())
    }
}
