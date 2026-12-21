//! Full paginated playlist loading with per-playlist fetch-lock deduplication, cooperative
//! cancellation, and epoch-guarded caching.
//!
//! Invariants:
//! - Concurrent full-playlist loads for the same playlist ID (bare or `VL`-prefixed) serialize
//!   on [`YtmClient::playlist_fetch_lock`] so duplicate continuation chains never hit YouTube Music.
//! - Cache insertion checks `playlist_snapshot_epoch` captured before acquiring the fetch lock so
//!   in-flight fetches started before an edit or account switch never overwrite fresh state.
//! - Bounded at [`PLAYLIST_TRACKS_MAX_PAGES`] (250 pages) and [`PLAYLIST_MAX_TRACKS`] (10,000
//!   tracks) with cyclic continuation token protection.

use std::collections::HashSet;
use std::fmt::Write as _;

use serde_json::{json, Value};

use crate::catalog::model::{Entry, Header, Kind, Page};
use crate::catalog::parse;

use super::browse::{has_real_browse_shelf, is_playlist_like_id};
use super::client::{page_browse_id, strip_vl_prefix, valid_id, valid_token, YtmClient};

/// Maximum tracks supported for a single playlist (YouTube's hard cap).
pub const PLAYLIST_MAX_TRACKS: usize = 10_000;
/// Maximum continuation pages read when loading a full playlist (comfortably covers 10k tracks).
pub const PLAYLIST_TRACKS_MAX_PAGES: usize = 250;

fn fill_podcast_episode_defaults(
    playlist: &str,
    page_header: &Option<Header>,
    tracks: &mut [Entry],
) {
    if !playlist.starts_with("MPSP") {
        return;
    }
    if let Some(ref header) = page_header {
        let fallback_artist = if !header.artist.is_empty() {
            header.artist.clone()
        } else {
            header.title.clone()
        };
        for track in tracks {
            track.cover = track.cover.take().or_else(|| header.cover.clone());
            if track.artist.is_empty() && !fallback_artist.is_empty() {
                track.artist = fallback_artist.clone();
            }
            if track.album.is_empty() {
                track.album = header.title.clone();
                track.album_id = Some(playlist.to_owned());
            }
        }
    }
}

impl YtmClient {
    /// Loads the complete `Page` of a playlist across all continuation pages (up to
    /// [`PLAYLIST_TRACKS_MAX_PAGES`] / [`PLAYLIST_MAX_TRACKS`]), deduplicating concurrent loads
    /// and caching the complete result (`continuation: None`).
    pub async fn load_full_playlist(
        &self,
        playlist: &str,
        lang: &str,
        cancel_id: Option<String>,
    ) -> Result<Page, String> {
        let playlist = strip_vl_prefix(playlist);
        if !valid_id(playlist) {
            return Err("invalid id".into());
        }

        let cache_key = format!("page:playlist:{playlist}:{lang}");
        if let Some(cached) = self.get_cached_page(&cache_key) {
            if cached.continuation.is_none()
                && (!cached.tracks.is_empty() || cached.header.is_some())
            {
                return Ok(cached);
            }
        }

        let mut keys = Vec::new();
        if let Some(ref cid) = cancel_id {
            if !cid.is_empty() {
                keys.push(cid.clone());
            }
        }
        let cancel_reg = if keys.is_empty() {
            None
        } else {
            Some(self.register_cancel(&keys))
        };
        let cancel_handle = cancel_reg.as_ref().map(|(h, _)| h.clone());

        if let Some(ref ch) = cancel_handle {
            if ch.is_cancelled() {
                return Err("aborted".into());
            }
        }

        let snapshot_epoch = self.snapshot_epoch();
        let fetch_lock = self.playlist_fetch_lock(playlist).await;
        let _fetch_guard = match cancel_handle {
            Some(ref ch) => tokio::select! {
                biased;
                _ = ch.cancelled() => {
                    log::info!("playlist VL{playlist} wait for fetch lock cancelled");
                    return Err("aborted".into());
                }
                guard = fetch_lock.lock() => guard,
            },
            None => fetch_lock.lock().await,
        };

        let cached_page = self.get_cached_page(&cache_key);
        if let Some(ref cached) = cached_page {
            if cached.continuation.is_none()
                && (!cached.tracks.is_empty() || cached.header.is_some())
            {
                return Ok(cached.clone());
            }
        }

        let browse_id = page_browse_id("playlist", playlist)?;

        let (mut page, had_browse_shelf) = if let Some(cached) = cached_page {
            (cached, true)
        } else {
            let first = match cancel_handle {
                Some(ref ch) => tokio::select! {
                    biased;
                    _ = ch.cancelled() => {
                        log::info!("playlist {browse_id} initial fetch cancelled");
                        return Err("aborted".into());
                    }
                    res = self.call("browse", json!({"browseId": browse_id}), lang) => res?,
                },
                None => {
                    self.call("browse", json!({"browseId": browse_id}), lang)
                        .await?
                }
            };
            let mut parsed = parse::page(&first);
            let is_playlist_like = is_playlist_like_id("playlist", playlist);
            let has_browse_shelf = has_real_browse_shelf(&first);
            if is_playlist_like
                && parsed.tracks.is_empty()
                && parsed.shelves.is_empty()
                && (parsed.header.is_none() || !has_browse_shelf)
            {
                let next_res = match cancel_handle {
                    Some(ref ch) => tokio::select! {
                        biased;
                        _ = ch.cancelled() => {
                            log::info!("playlist VL{playlist} next fallback cancelled");
                            return Err("aborted".into());
                        }
                        res = self.call(
                            "next",
                            json!({"playlistId": playlist, "isAudioOnly": true}),
                            lang,
                        ) => res,
                    },
                    None => {
                        self.call(
                            "next",
                            json!({"playlistId": playlist, "isAudioOnly": true}),
                            lang,
                        )
                        .await
                    }
                };
                if let Ok(next_raw) = next_res {
                    let next_page = parse::playlist_panel_page(&next_raw);
                    if !next_page.tracks.is_empty() {
                        parsed.tracks = next_page.tracks;
                        if parsed.header.is_none() {
                            parsed.header = next_page.header;
                        }
                    } else if parsed.header.is_none() && next_page.header.is_some() {
                        parsed.header = next_page.header;
                    }
                }
            }
            (parsed, has_browse_shelf)
        };

        let page_header = page.header.clone();
        let page_shelves = page.shelves.clone();
        let estimated_count = page_header
            .as_ref()
            .and_then(|h| parse::parse_stats_track_count(&h.stats));
        let initial_cap = match estimated_count {
            Some(count) => count.clamp(page.tracks.len(), PLAYLIST_MAX_TRACKS),
            None if page.continuation.is_some() => {
                (page.tracks.len() * 4).clamp(512, PLAYLIST_MAX_TRACKS)
            }
            None => page.tracks.len(),
        };

        let mut all_tracks = Vec::with_capacity(initial_cap);
        all_tracks.extend(
            page.tracks
                .into_iter()
                .filter(|e| matches!(e.kind, Kind::Track | Kind::Episode)),
        );

        let mut next_token = page.continuation.take().filter(|t| valid_token(t));
        if next_token.is_none() || all_tracks.len() >= PLAYLIST_MAX_TRACKS {
            fill_podcast_episode_defaults(playlist, &page_header, &mut all_tracks);
            for track in &mut all_tracks {
                track.trim_metadata();
            }
            all_tracks.shrink_to_fit();
            let full_page = Page {
                header: page_header,
                tracks: all_tracks,
                shelves: page_shelves,
                continuation: None,
                songs_playlist_id: None,
            };
            let should_cache = !full_page.tracks.is_empty()
                || !full_page.shelves.is_empty()
                || (full_page.header.is_some() && had_browse_shelf);
            if should_cache {
                self.set_cached_page_if_epoch(cache_key, full_page.clone(), snapshot_epoch);
            }
            return Ok(full_page);
        }

        let body_bytes = self.continuation_body(lang);
        let mut url_buf = String::with_capacity(512);
        let mut response_buf = Vec::with_capacity(256 * 1024);
        let mut seen_tokens: HashSet<String> = HashSet::new();
        let mut hit_limit = false;

        for page_idx in 1..PLAYLIST_TRACKS_MAX_PAGES {
            if let Some(ref ch) = cancel_handle {
                if ch.is_cancelled() {
                    log::info!(
                        "playlist VL{playlist} continuation cancelled before page {page_idx}"
                    );
                    return Err("aborted".into());
                }
            }

            let Some(token) = next_token.take() else {
                break;
            };

            if !seen_tokens.insert(token.clone()) {
                log::warn!(
                    "playlist VL{playlist} cyclic continuation token at page {page_idx}; terminating loop"
                );
                break;
            }

            url_buf.clear();
            let _ = write!(
                url_buf,
                "{}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false",
                self.api_base
            );

            let send_res = match cancel_handle {
                Some(ref ch) => tokio::select! {
                    biased;
                    _ = ch.cancelled() => {
                        log::info!("playlist VL{playlist} continuation cancelled at page {page_idx}");
                        return Err("aborted".into());
                    }
                    res = self.send_raw_continuation(&url_buf, &body_bytes, &mut response_buf) => res,
                },
                None => {
                    self.send_raw_continuation(&url_buf, &body_bytes, &mut response_buf)
                        .await
                }
            };

            if let Err(e) = send_res {
                log::warn!(
                    "playlist VL{playlist} continuation failed at page {page_idx} ({e}); aborting after {} tracks",
                    all_tracks.len()
                );
                return Err(e);
            }

            let answer: Value = match serde_json::from_slice(&response_buf) {
                Ok(v) => v,
                Err(e) => {
                    log::warn!(
                        "YouTube Music continuation answer unreadable at page {page_idx}: {e}"
                    );
                    return Err("unreadable".into());
                }
            };

            let prev_len = all_tracks.len();
            next_token = parse::extract_playlist_continuation_into(&answer, &mut all_tracks)
                .filter(|t| valid_token(t));

            if all_tracks.len() == prev_len && next_token.is_none() {
                break;
            }

            if all_tracks.len() >= PLAYLIST_MAX_TRACKS {
                all_tracks.truncate(PLAYLIST_MAX_TRACKS);
                break;
            }

            if page_idx + 1 == PLAYLIST_TRACKS_MAX_PAGES && next_token.is_some() {
                hit_limit = true;
            }
        }

        if hit_limit {
            log::warn!(
                "playlist VL{playlist} reached max continuation page limit ({PLAYLIST_TRACKS_MAX_PAGES}); returning {} tracks",
                all_tracks.len()
            );
        }

        fill_podcast_episode_defaults(playlist, &page_header, &mut all_tracks);
        for track in &mut all_tracks {
            track.trim_metadata();
        }
        all_tracks.shrink_to_fit();

        let full_page = Page {
            header: page_header,
            tracks: all_tracks,
            shelves: page_shelves,
            continuation: None,
            songs_playlist_id: None,
        };

        let should_cache = !full_page.tracks.is_empty()
            || !full_page.shelves.is_empty()
            || (full_page.header.is_some() && had_browse_shelf);
        if should_cache {
            self.set_cached_page_if_epoch(cache_key, full_page.clone(), snapshot_epoch);
        }
        Ok(full_page)
    }

    /// Returns all track/episode IDs in a playlist across all continuation pages.
    pub async fn playlist_ids(&self, playlist: &str, lang: &str) -> Result<Vec<String>, String> {
        let page = self.load_full_playlist(playlist, lang, None).await?;
        let mut ids: Vec<String> = page
            .tracks
            .into_iter()
            .filter(|e| matches!(e.kind, Kind::Track | Kind::Episode))
            .map(|t| t.id)
            .collect();
        ids.shrink_to_fit();
        Ok(ids)
    }

    /// Returns all track/episode entries in a playlist across all continuation pages.
    pub async fn playlist_tracks(
        &self,
        playlist: &str,
        lang: &str,
        cancel_id: Option<String>,
    ) -> Result<Vec<Entry>, String> {
        Ok(self.load_full_playlist(playlist, lang, cancel_id).await?.tracks)
    }
}
