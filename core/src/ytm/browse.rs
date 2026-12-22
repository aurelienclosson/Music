//! Browsing, search, listening history, page resolution, continuations, video counterpart
//! lookup, and allowlisted raw InnerTube access for [`YtmClient`].
//!
//! Invariants:
//! - [`YtmClient::page`] preserves album/podcast header inheritance (cover, artist, album title,
//!   non-stat subtitle) and artist `songs_playlist_id` pre-loading while guarding cache insertion
//!   against `playlist_snapshot_epoch`.
//! - [`YtmClient::innertube`] restricts access to [`ALLOWED_INNERTUBE_ENDPOINTS`], requires a JSON
//!   object payload, and enforces [`MAX_INNERTUBE_BODY_BYTES`] (64 KiB).

use serde_json::{json, Value};

use crate::catalog::model::{ArtistRef, Entry, Kind, Page, SearchResults, Shelf};
use crate::catalog::parse;

use super::client::{
    is_playlist_backed_id, page_browse_id, strip_vl_prefix, valid_id, valid_token, YtmClient,
    MAX_QUERY,
};

/// Search filter parameter that restricts InnerTube search results to videos.
const VIDEOS_ONLY: &str = "EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D";

/// Allowlisted `music.youtube.com/youtubei/v1/*` endpoints exposed via [`YtmClient::innertube`].
pub const ALLOWED_INNERTUBE_ENDPOINTS: &[&str] = &[
    "account/account_menu",
    "account/accounts_list",
    "browse",
    "browse/edit_playlist",
    "feedback",
    "like/dislike",
    "like/like",
    "like/removelike",
    "music/get_browse_id",
    "music/get_queue",
    "music/get_search_suggestions",
    "next",
    "player",
    "playlist/create",
    "playlist/delete",
    "search",
    "subscription/subscribe",
    "subscription/unsubscribe",
];

/// Maximum serialized byte size for arbitrary allowlisted InnerTube request bodies.
pub const MAX_INNERTUBE_BODY_BYTES: usize = 64 * 1024;

fn clean_query(query: &str) -> Result<&str, String> {
    let q = query.trim();
    if q.chars().count() > MAX_QUERY {
        return Err("query too long".into());
    }
    Ok(q)
}

/// Validates an endpoint and JSON payload before forwarding to [`YtmClient::innertube`].
pub fn validate_innertube_request(endpoint: &str, body: &Value) -> Result<(), String> {
    if !ALLOWED_INNERTUBE_ENDPOINTS.contains(&endpoint) {
        return Err("disallowed endpoint".into());
    }
    if !body.is_object() {
        return Err("body must be a JSON object".into());
    }
    let serialized = serde_json::to_vec(body).map_err(|_| "invalid body".to_owned())?;
    if serialized.len() > MAX_INNERTUBE_BODY_BYTES {
        return Err("body too large".into());
    }
    Ok(())
}

/// Returns `true` when `normalized_id` (already stripped of `"VL"`) represents a playlist-backed
/// or playlist-kind page eligible for `/next` (`playlistPanelRenderer`) fallback.
pub(super) fn is_playlist_like_id(kind: &str, normalized_id: &str) -> bool {
    is_playlist_backed_id(normalized_id)
        || (kind == "playlist"
            && !normalized_id.starts_with("MPREb_")
            && !normalized_id.starts_with("MPSP")
            && !normalized_id.starts_with("FEmusic_")
            && !normalized_id.starts_with("UC"))
}

/// Returns `true` when an InnerTube `/browse` payload contains a genuine track/playlist shelf
/// under `/contents` (`musicPlaylistShelfRenderer` or a non-suggestions `musicShelfRenderer`).
pub(super) fn has_real_browse_shelf(raw: &Value) -> bool {
    let Some(contents) = raw.pointer("/contents") else {
        return false;
    };
    let mut playlist_shelves = Vec::new();
    parse::find_all(contents, "musicPlaylistShelfRenderer", &mut playlist_shelves);
    if !playlist_shelves.is_empty() {
        return true;
    }
    let mut generic_shelves = Vec::new();
    parse::find_all(contents, "musicShelfRenderer", &mut generic_shelves);
    generic_shelves
        .into_iter()
        .any(|shelf| !parse::is_suggestions_shelf(shelf))
}

impl YtmClient {
    /// Fetches the YouTube Music Home page (`FEmusic_home`), cached in memory within TTL.
    pub async fn home(&self, lang: &str) -> Result<Page, String> {
        let key = format!("home:{lang}");
        if let Some(cached) = self.get_cached_page(&key) {
            return Ok(cached);
        }
        let snapshot_epoch = self.snapshot_epoch();
        let data = self
            .call("browse", json!({"browseId": "FEmusic_home"}), lang)
            .await?;
        self.store_home_mood_params(&data);
        let page = parse::page(&data);
        self.set_cached_page_if_epoch(key, page.clone(), snapshot_epoch);
        Ok(page)
    }

    /// Fetches a named browse section (`explore`, `new`/`new_releases`, `charts`, `podcasts`,
    /// `mood_chill`, `mood_focus`, `mood_night`, or `library_*`), served from memory cache within TTL.
    pub async fn browse(&self, section: &str, lang: &str) -> Result<Page, String> {
        let key = format!("browse:{section}:{lang}");
        if let Some(cached) = self.get_cached_page(&key) {
            return Ok(cached);
        }
        let snapshot_epoch = self.snapshot_epoch();

        if matches!(section, "mood_chill" | "mood_focus" | "mood_night") {
            let page = self.browse_home_mood(section, lang).await?;
            if !page.shelves.is_empty() || !page.tracks.is_empty() {
                self.set_cached_page_if_epoch(key, page.clone(), snapshot_epoch);
            }
            return Ok(page);
        }

        if section == "podcasts" {
            let shows_fut = self.call(
                "search",
                json!({
                    "query": "podcast",
                    "params": "EgWKAQJQAWoSEBEQCRAQEAoQFRADEAQQBRAO"
                }),
                lang,
            );
            let feed_fut = self.call(
                "browse",
                json!({
                    "browseId": "FEmusic_home",
                    "params": "ggNCSgQIDBADSgQICRABSgQIBBABSgQIBxABSgQIAxABSgQICBABSgQIChABSgQIDRABSgQIDhABSgQIBRABSgQIBhAB"
                }),
                lang,
            );
            let (shows_res, feed_res) = tokio::join!(shows_fut, feed_fut);

            let mut page = match feed_res {
                Ok(ref feed_data) => parse::page(feed_data),
                Err(_) => Page::default(),
            };

            if let Ok(ref shows_data) = shows_res {
                let sr = parse::search(shows_data);
                let mut shows = Vec::new();
                for mut entry in sr.top.into_iter().chain(sr.entries) {
                    if entry.kind == Kind::Podcast || entry.id.starts_with("MPSP") {
                        entry.kind = Kind::Podcast;
                        if !shows.iter().any(|s: &Entry| s.id == entry.id) {
                            shows.push(entry);
                        }
                    }
                }
                if !shows.is_empty() {
                    page.shelves.insert(
                        0,
                        Shelf {
                            title: "Podcasts".into(),
                            entries: shows,
                        },
                    );
                }
            }

            if page.shelves.is_empty() && page.tracks.is_empty() {
                if let Ok(search_data) = self
                    .call("search", json!({"query": "podcasts"}), lang)
                    .await
                {
                    let sr = parse::search(&search_data);
                    let shows: Vec<Entry> = sr
                        .entries
                        .iter()
                        .filter(|e| e.kind == Kind::Podcast || e.id.starts_with("MPSP"))
                        .cloned()
                        .collect();
                    let episodes: Vec<Entry> = sr
                        .entries
                        .into_iter()
                        .filter(|e| e.kind == Kind::Episode)
                        .collect();
                    if !shows.is_empty() {
                        page.shelves.push(Shelf {
                            title: "Podcasts".into(),
                            entries: shows,
                        });
                    }
                    if !episodes.is_empty() {
                        page.shelves.push(Shelf {
                            title: if lang == "fr" {
                                "Épisodes".into()
                            } else {
                                "Episodes".into()
                            },
                            entries: episodes,
                        });
                    }
                }
            }

            if !page.shelves.is_empty() || !page.tracks.is_empty() {
                self.set_cached_page_if_epoch(key, page.clone(), snapshot_epoch);
            }
            return Ok(page);
        }

        let browse_id = match section {
            "explore" => "FEmusic_explore",
            "new" | "new_releases" => "FEmusic_new_releases_albums",
            "charts" => "FEmusic_charts",
            "library" | "library_playlists" => "FEmusic_liked_playlists",
            "library_albums" => "FEmusic_liked_albums",
            "library_artists" => "FEmusic_library_corpus_artists",
            "library_profiles" => "FEmusic_library_corpus_channels",
            "library_podcasts" => "FEmusic_library_podcasts",
            _ => return Err("unknown section".into()),
        };

        match self.call("browse", json!({"browseId": browse_id}), lang).await {
            Ok(data) => {
                let page = parse::page(&data);
                self.set_cached_page_if_epoch(key, page.clone(), snapshot_epoch);
                Ok(page)
            }
            Err(e) => {
                if section.starts_with("library") {
                    log::info!(
                        "library section {section} returned empty or unavailable ({e}); recovering with empty page"
                    );
                    Ok(Page::default())
                } else {
                    Err(e)
                }
            }
        }
    }

    /// Fetches an `album`, `playlist`, `artist`, `profile`, or `podcast` page with caching,
    /// album/podcast header inheritance, and artist `songs_playlist_id` pre-loading.
    pub async fn page(&self, kind: &str, id: &str, lang: &str) -> Result<Page, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let normalized_id = if matches!(kind, "album" | "playlist" | "podcast")
            || id.starts_with("VLMPSP")
        {
            strip_vl_prefix(id)
        } else {
            id
        };
        let browse_id = page_browse_id(kind, normalized_id)?;
        let key = format!("page:{kind}:{normalized_id}:{lang}");
        if let Some(cached) = self.get_cached_page(&key) {
            return Ok(cached);
        }

        let snapshot_epoch = self.snapshot_epoch();
        let browse_raw = self
            .call("browse", json!({"browseId": browse_id}), lang)
            .await?;
        let mut page = parse::page(&browse_raw);

        if normalized_id.starts_with("MPSPPL") && page.tracks.is_empty() {
            let fallback_pl = format!("VL{}", &normalized_id[4..]);
            if let Ok(pl_raw) = self
                .call("browse", json!({"browseId": fallback_pl}), lang)
                .await
            {
                let pl_page = parse::page(&pl_raw);
                if !pl_page.tracks.is_empty() {
                    page.tracks = pl_page.tracks;
                    page.continuation = pl_page.continuation;
                    if page.header.is_none() {
                        page.header = pl_page.header;
                    }
                }
            }
        }

        let is_playlist_like = is_playlist_like_id(kind, normalized_id);
        let has_browse_shelf = has_real_browse_shelf(&browse_raw);

        if is_playlist_like
            && page.tracks.is_empty()
            && page.shelves.is_empty()
            && (page.header.is_none() || !has_browse_shelf)
        {
            if let Ok(next_raw) = self
                .call(
                    "next",
                    json!({"playlistId": normalized_id, "isAudioOnly": true}),
                    lang,
                )
                .await
            {
                let next_page = parse::playlist_panel_page(&next_raw);
                if !next_page.tracks.is_empty() {
                    page.tracks = next_page.tracks;
                    if page.header.is_none() {
                        page.header = next_page.header;
                    }
                } else if page.header.is_none() && next_page.header.is_some() {
                    page.header = next_page.header;
                }
            }
        }

        if page.header.is_none() && page.tracks.is_empty() && page.shelves.is_empty() {
            return Err("page_unavailable".into());
        }

        if kind == "artist" {
            if let Some(songs_pl) = page.songs_playlist_id.clone() {
                if let Ok(songs_raw) = self
                    .call("browse", json!({"browseId": format!("VL{songs_pl}")}), lang)
                    .await
                {
                    let mut songs_page = parse::page(&songs_raw);
                    if !songs_page.tracks.is_empty() {
                        if let Some(header) = &page.header {
                            let name = header.title.as_str();
                            for t in &mut songs_page.tracks {
                                if t.artist.is_empty() && !name.is_empty() {
                                    t.artist = name.to_owned();
                                    t.artist_id = Some(id.to_owned());
                                }
                            }
                        }
                        for t in &mut songs_page.tracks {
                            t.trim_metadata();
                        }
                        self.set_cached_page_if_epoch(
                            format!("page:playlist:{songs_pl}:{lang}"),
                            songs_page.clone(),
                            snapshot_epoch,
                        );
                        page.tracks = songs_page.tracks;
                        page.continuation = songs_page.continuation;
                    }
                }
            }
        }

        if kind == "album" || normalized_id.starts_with("MPSP") || kind == "podcast" {
            if let Some(header) = &page.header {
                let fallback_artist = if !header.artist.is_empty() {
                    header.artist.clone()
                } else {
                    header.title.clone()
                };
                for track in &mut page.tracks {
                    track.cover = track.cover.take().or_else(|| header.cover.clone());
                    if (track.artist.is_empty() || parse::is_stat(&track.artist))
                        && !fallback_artist.is_empty()
                    {
                        track.artist = fallback_artist.clone();
                        if track.artist_id.is_none() {
                            track.artist_id = header.artist_id.clone();
                        }
                        if track.artists.is_empty() {
                            if let Some(ref artist_id) = track.artist_id {
                                track.artists = vec![ArtistRef {
                                    name: fallback_artist.clone(),
                                    id: artist_id.clone(),
                                }];
                            }
                        }
                        if track.subtitle.is_empty() || parse::is_stat(&track.subtitle) {
                            track.subtitle = fallback_artist.clone();
                        }
                    }
                    if track.album.is_empty() {
                        track.album = header.title.clone();
                        track.album_id = Some(normalized_id.to_owned());
                    }
                }
            }
        }

        for track in &mut page.tracks {
            track.trim_metadata();
        }

        let should_cache = !page.tracks.is_empty()
            || !page.shelves.is_empty()
            || (page.header.is_some() && (!is_playlist_like || has_browse_shelf));
        if self.snapshot_epoch() == snapshot_epoch && should_cache {
            if let Some(existing) = self.get_cached_page(&key) {
                if existing.continuation.is_none() {
                    return Ok(existing);
                }
            }
            self.set_cached_page_if_epoch(key, page.clone(), snapshot_epoch);
        }
        Ok(page)
    }

    /// Fetches the next page of tracks or shelves for a continuation token.
    pub async fn continue_page(&self, token: &str, lang: &str) -> Result<Page, String> {
        if !valid_token(token) {
            return Err("invalid token".into());
        }
        let url = format!(
            "{}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false",
            self.api_base
        );
        Ok(parse::page(&self.post(url, json!({}), lang).await?))
    }

    /// Fetches the signed-in account's listening history (`FEmusic_history`), grouped by period.
    pub async fn history(&self, lang: &str) -> Result<Page, String> {
        log::info!("fetching listening history with lang={lang}");
        match self
            .call("browse", json!({"browseId": "FEmusic_history"}), lang)
            .await
        {
            Ok(data) => {
                let page = parse::history(&data);
                if page.shelves.is_empty() && page.tracks.is_empty() {
                    Ok(Page::default())
                } else {
                    Ok(page)
                }
            }
            Err(e) => {
                log::warn!(
                    "history request returned error or is unavailable/paused ({e}); returning empty page"
                );
                Ok(Page::default())
            }
        }
    }

    /// Searches YouTube Music across songs, videos, albums, artists, playlists, and podcasts.
    pub async fn search(&self, query: &str, lang: &str) -> Result<SearchResults, String> {
        self.search_with_params(query, None, lang).await
    }

    /// Searches YouTube Music with an optional InnerTube filter `params` token.
    pub async fn search_with_params(
        &self,
        query: &str,
        params: Option<&str>,
        lang: &str,
    ) -> Result<SearchResults, String> {
        let q = clean_query(query)?;
        if q.is_empty() {
            return Ok(SearchResults::default());
        }
        let mut body = json!({ "query": q });
        if let Some(p) = params.filter(|p| !p.is_empty()) {
            body["params"] = json!(p);
        }
        Ok(parse::search(&self.call("search", body, lang).await?))
    }

    /// Fetches search autocomplete query suggestions.
    pub async fn suggest(&self, query: &str, lang: &str) -> Result<Vec<String>, String> {
        let q = clean_query(query)?;
        if q.is_empty() {
            return Ok(Vec::new());
        }
        Ok(parse::suggestions(
            &self
                .call("music/get_search_suggestions", json!({"input": q}), lang)
                .await?,
        ))
    }

    /// Resolves the music video clip `videoId` corresponding to a track: itself if already a
    /// clip, YouTube Music's linked counterpart, or the best matching video search candidate.
    pub async fn video_of(&self, id: &str) -> Result<Option<String>, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), "en")
            .await?;
        let Some(played) = parse::played(&next) else {
            return Ok(None);
        };
        if played.clip {
            return Ok(Some(played.id).filter(|v| valid_id(v)));
        }
        if let Some(clip) = played.counterpart.as_ref().filter(|v| valid_id(v)) {
            return Ok(Some(clip.clone()));
        }
        let query: String = format!("{} {}", played.title, played.artist)
            .chars()
            .take(MAX_QUERY)
            .collect();
        let found = self
            .call(
                "search",
                json!({"query": query.trim(), "params": VIDEOS_ONLY}),
                "en",
            )
            .await?;
        Ok(parse::pick_clip(&played, &parse::search(&found).entries).filter(|v| valid_id(v)))
    }

    /// Resolves the paired ATV/OMV counterpart `videoId` if YouTube Music links one to `id`.
    pub async fn counterpart_of(&self, id: &str) -> Result<Option<String>, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), "en")
            .await?;
        let Some(played) = parse::played(&next) else {
            return Ok(None);
        };
        if let Some(cp) = played.counterpart.filter(|v| valid_id(v) && v != id) {
            return Ok(Some(cp));
        }
        if played.id != id && valid_id(&played.id) {
            return Ok(Some(played.id));
        }
        Ok(None)
    }

    /// Resolves the authoritative music video clip `videoId` for `id` strictly from InnerTube
    /// `next` metadata (`played.clip` or `played.counterpart`), with zero fuzzy text-search
    /// guessing so audio-only tracks without an official/linked video return `Ok(None)`.
    pub async fn authoritative_video_clip_id(&self, id: &str) -> Result<Option<String>, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        if let Some(cached) = self.get_cached_clip_counterpart(id) {
            return Ok(cached);
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), "en")
            .await?;
        let resolved = parse::played(&next).and_then(|played| {
            if played.clip && valid_id(&played.id) {
                Some(played.id)
            } else {
                played.counterpart.filter(|cp| valid_id(cp))
            }
        });
        self.set_cached_clip_counterpart(id.to_owned(), resolved.clone());
        Ok(resolved)
    }

    /// Allowlisted raw InnerTube bridge for extensible features, with optional cache invalidation.
    pub async fn innertube(
        &self,
        endpoint: &str,
        body: Value,
        lang: &str,
        invalidate_playlist: Option<&str>,
        invalidate_library: bool,
    ) -> Result<Value, String> {
        validate_innertube_request(endpoint, &body)?;

        let target_playlist = invalidate_playlist.map(strip_vl_prefix);
        if let Some(pl) = target_playlist {
            if !valid_id(pl) {
                return Err("invalid playlist id".into());
            }
        }

        let sub_targets: Vec<String> =
            if endpoint == "subscription/subscribe" || endpoint == "subscription/unsubscribe" {
                body.get("channelIds")
                    .and_then(Value::as_array)
                    .map(|ids| {
                        ids.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

        let answer = if let Some(pl) = target_playlist {
            let pl_lock = self.playlist_lock(pl).await;
            let _guard = pl_lock.lock().await;
            let res = self.call(endpoint, body, lang).await?;
            self.invalidate_playlist(pl);
            res
        } else {
            self.call(endpoint, body, lang).await?
        };

        if invalidate_library {
            self.invalidate_library_cache();
            if endpoint == "like/like" || endpoint == "like/removelike" {
                self.invalidate_collection_pages();
            } else if !sub_targets.is_empty() {
                self.invalidate_artist_pages(&sub_targets);
            }
        }

        Ok(answer)
    }
}
