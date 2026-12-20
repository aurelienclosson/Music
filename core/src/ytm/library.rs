//! Signed-in user library pagination, track ratings (`like/like`, `like/removelike`,
//! `like/dislike`), library collection saving, and artist channel subscriptions.
//!
//! Invariants:
//! - [`YtmClient::library`] walks `FEmusic_liked_playlists` grid continuations up to
//!   [`LIBRARY_MAX_PAGES`] (40 pages), guarding against cyclic tokens and normalizing away
//!   leading `"VL"` prefixes.
//! - Every mutating library action validates IDs, acquires `playlist_lock` where applicable,
//!   and invalidates the affected cache prefixes atomically.

use std::collections::HashSet;

use serde_json::json;

use crate::catalog::model::{Entry, Kind};
use crate::catalog::parse;

use super::client::{valid_id, valid_token, YtmClient};

/// Maximum number of `FEmusic_liked_playlists` continuation pages fetched by [`YtmClient::library`].
pub const LIBRARY_MAX_PAGES: usize = 40;

/// Track rating state accepted by [`YtmClient::set_like`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikeStatus {
    Like,
    RemoveLike,
    Dislike,
}

impl LikeStatus {
    /// Returns the YouTube Music InnerTube endpoint for this rating action.
    pub const fn endpoint(self) -> &'static str {
        match self {
            Self::Like => "like/like",
            Self::RemoveLike => "like/removelike",
            Self::Dislike => "like/dislike",
        }
    }
}

impl YtmClient {
    /// Lists every playlist in the signed-in account's library (`FEmusic_liked_playlists`),
    /// walking up to [`LIBRARY_MAX_PAGES`] continuation pages while deduplicating canonical IDs.
    pub async fn library(&self, lang: &str) -> Result<Vec<Entry>, String> {
        let first = self
            .call("browse", json!({"browseId": "FEmusic_liked_playlists"}), lang)
            .await?;
        log::info!("library page: {}", parse::page_shape(&first));
        let mut page = parse::page(&first);
        let mut found: Vec<Entry> = Vec::new();
        let mut seen_tokens: HashSet<String> = HashSet::new();

        for turn in 0..LIBRARY_MAX_PAGES {
            let all_entries = page
                .shelves
                .iter()
                .flat_map(|s| s.entries.iter())
                .chain(page.tracks.iter());
            for entry in all_entries {
                let is_pl = entry.kind == Kind::Playlist
                    || entry.id.starts_with("PL")
                    || entry.id.starts_with("RD")
                    || entry.id.starts_with("VL")
                    || entry.id == "LM";
                if is_pl {
                    let mut pl = entry.clone();
                    pl.kind = Kind::Playlist;
                    if let Some(stripped) = pl.id.strip_prefix("VL") {
                        pl.id = stripped.to_owned();
                    }
                    if !found.iter().any(|f| f.id == pl.id) {
                        found.push(pl);
                    }
                }
            }
            let Some(token) = page.continuation.take().filter(|t| valid_token(t)) else {
                break;
            };
            if !seen_tokens.insert(token.clone()) {
                log::warn!("library continuation turn {turn} repeated token; stopping pagination");
                break;
            }
            let url = format!(
                "{}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false",
                self.api_base
            );
            let answer = match self.post(url, json!({}), lang).await {
                Ok(ans) => ans,
                Err(e) => {
                    log::warn!(
                        "library continuation turn {turn} failed ({e}); returning {} playlists gathered so far",
                        found.len()
                    );
                    break;
                }
            };
            if turn == 0 {
                log::info!("library continuation: {}", parse::page_shape(&answer));
            }
            page = parse::page(&answer);
        }

        log::info!("library: {} playlists", found.len());
        Ok(found)
    }

    /// Sets a track's like/dislike/neutral rating (`like/like`, `like/removelike`, `like/dislike`)
    /// and invalidates the Liked Music (`LM`) playlist cache.
    pub async fn set_like(
        &self,
        video_id: &str,
        status: LikeStatus,
        lang: &str,
    ) -> Result<(), String> {
        if !valid_id(video_id) {
            return Err("invalid id".into());
        }
        let pl_lock = self.playlist_lock("LM").await;
        let _guard = pl_lock.lock().await;
        self.invalidate_playlist("LM");
        self.call(
            status.endpoint(),
            json!({ "target": { "videoId": video_id } }),
            lang,
        )
        .await?;
        self.invalidate_playlist("LM");
        Ok(())
    }

    /// Saves or removes an album (via its `audio_playlist_id`) or public playlist in the user's
    /// YouTube Music Library (`like/like` / `like/removelike` targeting `playlistId`).
    pub async fn save_to_library(
        &self,
        playlist_id: &str,
        save: bool,
        lang: &str,
    ) -> Result<(), String> {
        let bare = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        if !valid_id(bare) {
            return Err("invalid id".into());
        }
        let endpoint = if save { "like/like" } else { "like/removelike" };
        self.call(endpoint, json!({ "target": { "playlistId": bare } }), lang)
            .await?;
        self.invalidate_playlist(bare);
        self.invalidate_library_cache();
        self.invalidate_collection_pages();
        Ok(())
    }

    /// Subscribes or unsubscribes to an artist channel (`subscription/subscribe` or
    /// `subscription/unsubscribe`) and invalidates library and artist page caches.
    pub async fn toggle_subscribe(
        &self,
        channel_id: &str,
        subscribe: bool,
        lang: &str,
    ) -> Result<(), String> {
        if !valid_id(channel_id) {
            return Err("invalid id".into());
        }
        let endpoint = if subscribe {
            "subscription/subscribe"
        } else {
            "subscription/unsubscribe"
        };
        self.call(endpoint, json!({ "channelIds": [channel_id] }), lang)
            .await?;
        self.invalidate_library_cache();
        self.invalidate_artist_pages(&[channel_id.to_owned()]);
        Ok(())
    }
}
