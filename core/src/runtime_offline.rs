//! Offline download, collection pinning, lyrics caching, and cover decryption methods on
//! [`super::SeaowRuntime`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::stream::{self, StreamExt};

use crate::audio::Quality;
use crate::catalog::model::Entry;
use crate::error::CoreError;
use crate::offline::manager::{OfflineCollectionRecord, OfflineSnapshot, OfflineTrackRecord};
use crate::offline::seao::is_safe_id;
use crate::offline::resolve_safe_collection_title;
use crate::ytm::{strip_vl_prefix, LyricsTrackMeta};

use super::{clean_err, SeaowRuntime};

const COLLECTION_DOWNLOAD_CONCURRENCY: usize = 3;

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl SeaowRuntime {
    pub fn offline_snapshot(&self) -> OfflineSnapshot {
        self.offline.snapshot()
    }

    pub async fn download_track(
        &self,
        meta: Entry,
        quality: Quality,
    ) -> Result<OfflineTrackRecord, String> {
        self.download_track_with_lang(meta, "en", quality)
            .await
            .map_err(clean_err)
    }

    async fn download_track_with_lang(
        &self,
        meta: Entry,
        lang: &str,
        quality: Quality,
    ) -> Result<OfflineTrackRecord, String> {
        self.auth.check_playback().map_err(|e| e.to_string())?;
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "Please sign in to continue.".to_owned())?;
        if !is_safe_id(&meta.id) {
            return Err("Invalid track identifier.".into());
        }
        let stream = self.resolver.resolve_audio(&meta.id, quality).await?;
        let mut record = self
            .offline
            .download_stream(meta.clone(), &stream.url, &stream.user_agent, &vault_key)
            .await?;

        self.cache_track_lyrics_best_effort(&meta, lang, &mut record)
            .await;
        Ok(record)
    }

    async fn cache_track_lyrics_best_effort(
        &self,
        meta: &Entry,
        lang: &str,
        record: &mut OfflineTrackRecord,
    ) {
        if self.offline.read_cached_lyrics(&meta.id).is_some() {
            record.has_lyrics = true;
            return;
        }
        let lyrics_meta = LyricsTrackMeta {
            title: (!meta.title.trim().is_empty()).then(|| meta.title.clone()),
            artist: (!meta.artist.trim().is_empty()).then(|| meta.artist.clone()),
            album: (!meta.album.trim().is_empty()).then(|| meta.album.clone()),
            duration_secs: (meta.duration > 0).then_some(meta.duration),
        };
        if let Ok(lyrics) = self
            .ytm
            .fetch_lyrics(&meta.id, lang, Some(&lyrics_meta), None)
            .await
        {
            if !lyrics.lines.is_empty() && self.offline.write_cached_lyrics(&meta.id, &lyrics).is_ok()
            {
                record.has_lyrics = true;
            }
        }
    }

    /// Downloads an entire album, playlist, or podcast collection with bounded concurrency.
    pub async fn download_collection(
        &self,
        kind: &str,
        id: &str,
        lang: &str,
        quality: Quality,
    ) -> Result<OfflineSnapshot, String> {
        self.auth
            .check_playback()
            .map_err(|e| CoreError::from(e).to_string())?;
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "Please sign in to continue.".to_owned())?;
        let bare_id = strip_vl_prefix(id.trim()).to_owned();
        if !is_safe_id(&bare_id) {
            return Err("Invalid collection identifier.".into());
        }

        let normalized_kind = kind.trim().to_ascii_lowercase();
        let is_podcast = normalized_kind == "podcast" || bare_id.starts_with("MPSP");
        let page = if normalized_kind == "album" {
            self.ytm.page("album", &bare_id, lang).await.map_err(clean_err)?
        } else if is_podcast {
            self.ytm
                .load_full_playlist(&bare_id, lang, None)
                .await
                .map_err(clean_err)?
        } else {
            self.ytm
                .load_playlist_snapshot_strict(&bare_id, lang, None)
                .await
                .map_err(clean_err)?
        };
        if page.tracks.is_empty() && normalized_kind == "album" {
            return Err("This collection has no tracks available to download.".into());
        }

        let header = page.header.as_ref();
        let cover = header
            .and_then(|h| h.cover.clone())
            .or_else(|| page.tracks.first().and_then(|t| t.cover.clone()));
        let cover_hash = match cover.as_deref() {
            Some(url) => self.offline.cache_cover(url, &vault_key).await.ok(),
            None => None,
        };
        let now = now_unix_secs();
        let track_ids: Vec<String> = page.tracks.iter().map(|t| t.id.clone()).collect();
        let effective_kind = if normalized_kind.is_empty() {
            "playlist".to_owned()
        } else {
            normalized_kind
        };
        let existing_title = self
            .offline
            .collection_page(&effective_kind, &bare_id)
            .and_then(|p| p.header)
            .map(|h| h.title);
        let record = OfflineCollectionRecord {
            id: bare_id.clone(),
            title: resolve_safe_collection_title(
                header.map(|h| h.title.as_str()),
                existing_title.as_deref(),
                page.tracks.first().map(|t| t.album.as_str()),
                &effective_kind,
                &bare_id,
            ),
            kind: effective_kind,
            subtitle: header.map(|h| h.subtitle.clone()).unwrap_or_default(),
            artist: header.map(|h| h.artist.clone()).unwrap_or_default(),
            artist_id: header.and_then(|h| h.artist_id.clone()),
            description: header.map(|h| h.description.clone()).unwrap_or_default(),
            cover,
            cover_hash,
            track_ids,
            downloaded_at: now,
            source_complete: true,
            last_synced_at: Some(now),
        };
        self.offline.upsert_collection(record).map_err(clean_err)?;

        let aborted = AtomicBool::new(false);
        stream::iter(page.tracks)
            .for_each_concurrent(COLLECTION_DOWNLOAD_CONCURRENCY, |track| {
                let aborted_ref = &aborted;
                async move {
                    if aborted_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    if self.offline_vault_key().as_ref() != Some(&vault_key) {
                        aborted_ref.store(true, Ordering::Relaxed);
                        return;
                    }
                    if self
                        .offline
                        .get_encrypted_source_with_key(&track.id, &vault_key)
                        .is_some()
                    {
                        return;
                    }
                    if let Err(err) = self.download_track_with_lang(track, lang, quality).await {
                        if err == "aborted" {
                            aborted_ref.store(true, Ordering::Relaxed);
                        } else {
                            log::warn!("offline collection track download skipped: {err}");
                        }
                    }
                }
            })
            .await;

        if aborted.load(Ordering::Relaxed) || self.offline_vault_key().as_ref() != Some(&vault_key) {
            return Err("Download was cancelled.".into());
        }
        Ok(self.offline.snapshot())
    }

    pub fn remove_offline_track(&self, id: &str) {
        self.offline.remove_track(id);
    }
    pub fn remove_offline_collection(&self, id: &str) {
        self.offline.remove_collection(id);
    }
    pub fn purge_offline(&self) {
        self.offline.purge_all();
    }

    pub fn read_offline_cover(&self, cover_url: &str) -> Result<(Vec<u8>, String), String> {
        let vault_key = self
            .offline_vault_key()
            .ok_or_else(|| "Please sign in to continue.".to_owned())?;
        self.offline
            .read_decrypted_cover(cover_url, &vault_key)
            .map_err(clean_err)
    }
}
