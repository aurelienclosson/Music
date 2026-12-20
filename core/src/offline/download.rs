//! Streaming `.seao` v2 audio downloader with HTTP `206 Partial Content` Range resume,
//! `Content-Length` verification, SSRF-safe cover encryption, and atomic index commit.
//!
//! Invariants:
//! - Audio streams are encrypted directly into 64 KiB `ChaCha20-Poly1305` AEAD chunks in an
//!   owner-only (`0600`) `.tmp` container guarded by [`PendingDownload`] — zero plaintext audio
//!   ever touches disk.
//! - Stream errors redact signed URLs via `error.without_url()`.
//! - Mid-stream drops or premature EOFs retry up to twice with `Range: bytes=<offset>-`,
//!   verifying HTTP `206`, allowlisted final host, and exact `Content-Range` start byte.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};

use reqwest::header;

use crate::catalog::model::Entry;
use crate::library::fs_secure;
use crate::offline::seao::{
    derive_file_keys, encode_header, encrypt_chunk, is_allowed_cover_mime, is_safe_id,
    mime_to_code, normalize_cover_url, random_salt, write_encrypted_blob, SEAO_CHUNK_SIZE,
    SEAO_HEADER_LEN,
};
use crate::ytm::USER_AGENT;

use super::manager::OfflineManager;
use super::store::{
    content_range_starts_at, decode_cover_data_uri, is_browser_user_agent, locked, now_secs,
    stream_download_error, OfflineTrackRecord, PendingDownload, MAX_COVER_BYTES, ORIGIN,
};

impl OfflineManager {
    fn build_stream_req(
        &self,
        url: &str,
        ua: &str,
        range_start: Option<u64>,
    ) -> reqwest::RequestBuilder {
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
    }

    async fn try_resume_stream(
        &self,
        url: &str,
        ua: &str,
        written_plain: u64,
    ) -> Option<reqwest::Response> {
        let resumed = self
            .build_stream_req(url, ua, Some(written_plain))
            .send()
            .await
            .ok()?;
        let ok = resumed.status() == reqwest::StatusCode::PARTIAL_CONTENT
            && self.is_allowed_stream(resumed.url().as_str())
            && content_range_starts_at(
                resumed
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
                written_plain,
            );
        ok.then_some(resumed)
    }

    /// Downloads an audio stream into a 64 KiB `ChaCha20-Poly1305` `.seao` v2 container with
    /// HTTP `206` Range resume, `Content-Length` verification, cover caching, and atomic commit.
    pub async fn download_stream(
        &self,
        track_meta: Entry,
        stream_url: &str,
        user_agent: &str,
        vault_key: &[u8; 32],
    ) -> Result<OfflineTrackRecord, String> {
        let id = track_meta.id.clone();
        if !is_safe_id(&id) {
            return Err("invalid track id".into());
        }
        if !self.is_allowed_stream(stream_url) {
            return Err("blocked_stream_host".into());
        }

        let (generation, job) = {
            let _mutation = locked(&self.mutation);
            let pair = locked(&self.queue).start_job(&id);
            self.publish_snapshot_locked();
            pair
        };

        let result = self
            .download_stream_inner(
                &track_meta,
                stream_url,
                user_agent,
                vault_key,
                generation,
                job,
            )
            .await;

        {
            let _mutation = locked(&self.mutation);
            locked(&self.queue).finish_job(&id, generation, job);
            self.publish_snapshot_locked();
        }
        result
    }

    async fn download_stream_inner(
        &self,
        track_meta: &Entry,
        stream_url: &str,
        user_agent: &str,
        vault_key: &[u8; 32],
        generation: u64,
        job: u64,
    ) -> Result<OfflineTrackRecord, String> {
        let id = &track_meta.id;
        let ua = if user_agent.trim().is_empty() {
            USER_AGENT
        } else {
            user_agent
        };

        self.report_progress(id, generation, job, 2);
        let mut resp = self
            .build_stream_req(stream_url, ua, None)
            .send()
            .await
            .map_err(stream_download_error)?;
        if !resp.status().is_success() {
            return Err(format!("stream HTTP {}", resp.status().as_u16()));
        }
        if !self.is_allowed_stream(resp.url().as_str()) {
            return Err("blocked_stream_host".into());
        }
        self.report_progress(id, generation, job, 10);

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
        let keys = derive_file_keys(vault_key, &salt);
        let dest_path = self.track_path(id);
        let tmp_path = dest_path.with_extension(format!("seao.{generation}.{job}.tmp"));
        let _pending_guard = PendingDownload(tmp_path.clone());

        let mut file = self.write_if_current(generation, vault_key, Some((id, job)), || {
            let mut f = File::options()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)
                .map_err(|e| e.to_string())?;
            fs_secure::set_private_file_permissions(&tmp_path).map_err(|e| e.to_string())?;
            f.write_all(&[0u8; SEAO_HEADER_LEN as usize])
                .map_err(|e| e.to_string())?;
            Ok(f)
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
                    if self.is_aborted(id, generation, job, vault_key) {
                        return Err("aborted".into());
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
                            self.write_if_current(generation, vault_key, Some((id, job)), || {
                                file.write_all(&sealed).map_err(|e| e.to_string())
                            })?;
                            written_disk += sealed.len() as u64;
                            chunk_index += 1;
                            pending.clear();
                        }
                        let take = (SEAO_CHUNK_SIZE as usize - pending.len()).min(slice.len());
                        pending.extend_from_slice(&slice[..take]);
                        written_plain += take as u64;
                        slice = &slice[take..];
                    }
                    if total_expected > 0 && written_plain > total_expected {
                        return Err("content_length_mismatch".into());
                    }
                    if let Some(scaled) =
                        written_plain.saturating_mul(80).checked_div(total_expected)
                    {
                        let pct = (10 + scaled.min(80) as u8).min(90);
                        if pct >= last_pct + 5 {
                            last_pct = pct;
                            self.report_progress(id, generation, job, pct);
                        }
                    }
                }
                Ok(None) => {
                    if total_expected > 0 && written_plain < total_expected && resume_attempts < 2 {
                        resume_attempts += 1;
                        if self.is_aborted(id, generation, job, vault_key) {
                            return Err("aborted".into());
                        }
                        if let Some(resumed) =
                            self.try_resume_stream(stream_url, ua, written_plain).await
                        {
                            resp = resumed;
                            continue;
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
                        if self.is_aborted(id, generation, job, vault_key) {
                            return Err("aborted".into());
                        }
                        if let Some(resumed) =
                            self.try_resume_stream(stream_url, ua, written_plain).await
                        {
                            resp = resumed;
                            continue;
                        }
                    }
                    return Err(stream_download_error(e));
                }
            }
        }

        if written_plain == 0
            || pending.is_empty()
            || (total_expected > 0 && written_plain != total_expected)
        {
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
        let final_header =
            encode_header(vault_key, &salt, written_plain, SEAO_CHUNK_SIZE, &mime_type);
        self.write_if_current(generation, vault_key, Some((id, job)), || {
            file.write_all(&final_sealed).map_err(|e| e.to_string())?;
            file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            file.write_all(&final_header).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())
        })?;
        drop(file);

        let cover_hash = match track_meta.cover.as_deref() {
            Some(url) => self
                .ensure_cover_cached_inner(url, vault_key, generation, Some((id, job)))
                .await
                .ok(),
            None => None,
        };

        let record = self.write_if_current(generation, vault_key, Some((id, job)), || {
            fs::rename(&tmp_path, &dest_path).map_err(|e| e.to_string())?;
            let rec = OfflineTrackRecord {
                entry: track_meta.clone(),
                size_bytes: written_disk,
                downloaded_at: now_secs(),
                mime_type,
                cover_hash,
                has_lyrics: self.lyrics_path(id).is_file(),
            };
            {
                let mut idx = locked(&self.index);
                idx.tracks.retain(|t| t.entry.id != *id);
                idx.tracks.push(rec.clone());
                if !idx.owns_track(id) {
                    idx.standalone_track_ids
                        .get_or_insert_with(HashSet::new)
                        .insert(id.clone());
                }
                idx.suppressed_track_ids.remove(id);
                idx.unplayable_track_ids.remove(id);
                self.save_index(&idx);
            }
            locked(&self.queue).changed();
            Ok(rec)
        })?;

        self.report_progress(id, generation, job, 100);
        Ok(record)
    }

    /// Fetches an SSRF-validated cover URL (or `data:` URI) into `covers/<hash>.seao`.
    pub async fn cache_cover(&self, cover_url: &str, vault_key: &[u8; 32]) -> Result<String, String> {
        let generation = locked(&self.queue).generation;
        self.ensure_cover_cached_inner(cover_url, vault_key, generation, None)
            .await
    }

    /// Encrypts raw cover artwork bytes directly into `covers/<hash>.seao`.
    pub fn store_cover_bytes(
        &self,
        cover_url: &str,
        bytes: &[u8],
        mime_type: &str,
        vault_key: &[u8; 32],
    ) -> Result<String, String> {
        if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES {
            return Err("invalid_cover_size".into());
        }
        if !is_allowed_cover_mime(mime_type) {
            return Err("unsupported_cover_mime".into());
        }
        let (_, hash) = normalize_cover_url(cover_url);
        let generation = locked(&self.queue).generation;
        self.write_if_current(generation, vault_key, None, || {
            write_encrypted_blob(&self.cover_path(&hash), vault_key, bytes, mime_type)?;
            Ok(hash)
        })
    }

    pub(super) async fn ensure_cover_cached_inner(
        &self,
        cover_url: &str,
        vault_key: &[u8; 32],
        generation: u64,
        job: Option<(&str, u64)>,
    ) -> Result<String, String> {
        let raw_url = cover_url.trim();
        if raw_url.is_empty() {
            return Err("empty_cover_url".into());
        }
        let (fetch_url, hash) = normalize_cover_url(raw_url);
        let dest = self.cover_path(&hash);
        if dest.is_file() {
            return Ok(hash);
        }
        if let Some(after_data) = fetch_url.strip_prefix("data:") {
            let (bytes, mime) = decode_cover_data_uri(after_data)?;
            self.write_if_current(generation, vault_key, job, || {
                write_encrypted_blob(&dest, vault_key, &bytes, &mime)
            })?;
            return Ok(hash);
        }
        if !self.is_allowed_cover(&fetch_url) {
            return Err("blocked_cover_host".into());
        }
        let mut resp = self
            .http
            .get(&fetch_url)
            .send()
            .await
            .map_err(stream_download_error)?;
        if !resp.status().is_success() || !self.is_allowed_cover(resp.url().as_str()) {
            return Err("blocked_cover_host".into());
        }
        if resp
            .content_length()
            .is_some_and(|len| len > MAX_COVER_BYTES as u64)
        {
            return Err("invalid_cover_size".into());
        }
        let mime = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("image/jpeg")
            .to_owned();
        if !is_allowed_cover_mime(&mime) {
            return Err("unsupported_cover_mime".into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(stream_download_error)? {
            if bytes.len().saturating_add(chunk.len()) > MAX_COVER_BYTES {
                return Err("invalid_cover_size".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err("empty_cover_body".into());
        }
        self.write_if_current(generation, vault_key, job, || {
            write_encrypted_blob(&dest, vault_key, &bytes, &mime)
        })?;
        Ok(hash)
    }
}
