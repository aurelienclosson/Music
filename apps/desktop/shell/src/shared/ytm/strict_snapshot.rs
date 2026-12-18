//! Fail-closed strict playlist snapshot parser and fetcher for destructive offline reconciliation.
//!
//! Invariants:
//! - Every response is validated for signed-in status, absence of error/alert envelopes, unique
//!   playlist shelf structure, exact row video ID consistency, non-cyclic well-formed continuation
//!   tokens, and header track-count parity before a snapshot is accepted.
//! - [`Ytm::load_playlist_snapshot_strict`] intentionally neither reads nor writes `page_cache`,
//!   and checks account key + `playlist_snapshot_epoch` + cancellation before and after every await.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};

use super::client::{valid_id, valid_token, CancelHandle, Ytm, API};
use super::model::{Entry, Kind, Page};
use super::parse;
use super::playlist_loader::{PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};

fn strict_snapshot_error(reason: &str) -> String {
    format!("playlist_snapshot_incomplete:{reason}")
}

/// A recognized playlist list, including every musical row and its explicit next token.
pub(super) struct StrictPlaylistBatch {
    pub(super) tracks: Vec<Entry>,
    pub(super) next: Option<String>,
}

fn strict_snapshot_response(v: &Value) -> Result<(), String> {
    if !v.is_object()
        || v.get("error").is_some()
        || v.get("alerts")
            .is_some_and(|alerts| !alerts.as_array().is_some_and(Vec::is_empty))
        || v.pointer("/responseContext/mainAppWebResponseContext/loggedOut")
            .and_then(Value::as_bool)
            == Some(true)
    {
        return Err(strict_snapshot_error("response"));
    }
    Ok(())
}

/// Traverse only the browse-page containers, never cards, recommendations, or arbitrary JSON.
fn strict_first_playlist_shelves<'a>(v: &'a Value, shelves: &mut Vec<&'a Value>) {
    if let Some(values) = v.as_array() {
        for value in values {
            strict_first_playlist_shelves(value, shelves);
        }
    } else if let Some(object) = v.as_object() {
        if let Some(shelf) = object.get("musicPlaylistShelfRenderer") {
            shelves.push(shelf);
        }
        for key in [
            "contents",
            "singleColumnBrowseResultsRenderer",
            "twoColumnBrowseResultsRenderer",
            "secondaryContents",
            "tabs",
            "tabRenderer",
            "content",
            "sectionListRenderer",
        ] {
            if let Some(child) = object.get(key) {
                strict_first_playlist_shelves(child, shelves);
            }
        }
    }
}

fn strict_valid_token(token: &str) -> bool {
    if !valid_token(token) {
        return false;
    }
    let bytes = token.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len()
                || !bytes[index + 1].is_ascii_hexdigit()
                || !bytes[index + 2].is_ascii_hexdigit()
            {
                return false;
            }
            index += 3;
        } else {
            index += 1;
        }
    }
    true
}

fn strict_snapshot_token(value: &Value, next: &mut Option<String>) -> Result<(), String> {
    let token = value
        .as_str()
        .filter(|token| strict_valid_token(token))
        .ok_or_else(|| strict_snapshot_error("token"))?;
    // Even two equal advertisements are ambiguous; an endpoint must have one next page.
    if next.is_some() {
        return Err(strict_snapshot_error("multiple_tokens"));
    }
    *next = Some(token.to_owned());
    Ok(())
}

fn strict_shelf_tokens(shelf: &Value, next: &mut Option<String>) -> Result<(), String> {
    if shelf.as_object().is_some_and(|object| {
        object.keys().any(|key| {
            key.to_ascii_lowercase().contains("continuation")
                && !matches!(key.as_str(), "continuations" | "continuationEndpoint")
        })
    }) {
        return Err(strict_snapshot_error("continuation_shape"));
    }
    if let Some(continuations) = shelf.get("continuations") {
        let continuations = continuations
            .as_array()
            .ok_or_else(|| strict_snapshot_error("continuations"))?;
        for continuation in continuations {
            let token = continuation
                .pointer("/nextContinuationData/continuation")
                .ok_or_else(|| strict_snapshot_error("continuation_shape"))?;
            strict_snapshot_token(token, next)?;
        }
    }
    if let Some(endpoint) = shelf.get("continuationEndpoint") {
        let token = endpoint
            .pointer("/continuationCommand/token")
            .ok_or_else(|| strict_snapshot_error("continuation_shape"))?;
        strict_snapshot_token(token, next)?;
    }
    Ok(())
}

fn strict_row_identity(item: &Value, renderer: &str, parsed_id: &str) -> Result<(), String> {
    let mut found = false;
    let mut check = |value: &Value| -> Result<(), String> {
        let id = value
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or_else(|| strict_snapshot_error("track_id"))?;
        if id != parsed_id {
            return Err(strict_snapshot_error("ambiguous_track_id"));
        }
        found = true;
        Ok(())
    };
    for path in [
        "/playlistItemData/videoId",
        "/videoId",
        "/navigationEndpoint/watchEndpoint/videoId",
        "/navigationEndpoint/watchPlaylistEndpoint/videoId",
        "/onTap/watchEndpoint/videoId",
        "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/command/watchEndpoint/videoId",
        "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
    ] {
        if let Some(id) = item.pointer(path) {
            check(id)?;
        }
    }
    let title_path = if renderer == "musicResponsiveListItemRenderer" {
        "/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs"
    } else {
        "/title/runs"
    };
    if let Some(runs) = item.pointer(title_path).and_then(Value::as_array) {
        for run in runs {
            for path in [
                "/navigationEndpoint/watchEndpoint/videoId",
                "/navigationEndpoint/watchPlaylistEndpoint/videoId",
            ] {
                if let Some(id) = run.pointer(path) {
                    check(id)?;
                }
            }
        }
    }
    if !found {
        return Err(strict_snapshot_error("missing_track_id"));
    }
    Ok(())
}

fn strict_playlist_rows(
    rows: &[Value],
    mut next: Option<String>,
) -> Result<StrictPlaylistBatch, String> {
    let mut tracks = Vec::with_capacity(rows.len().min(PLAYLIST_MAX_TRACKS));
    for (index, row) in rows.iter().enumerate() {
        let object = row
            .as_object()
            .ok_or_else(|| strict_snapshot_error("row"))?;
        let renderers = [
            "musicResponsiveListItemRenderer",
            "musicMultiRowListItemRenderer",
            "continuationItemRenderer",
        ];
        let mut recognized = object.keys().filter(|key| renderers.contains(&key.as_str()));
        let renderer = recognized
            .next()
            .ok_or_else(|| strict_snapshot_error("unknown_row"))?;
        if recognized.next().is_some()
            || object
                .keys()
                .any(|key| key.ends_with("Renderer") && !renderers.contains(&key.as_str()))
        {
            return Err(strict_snapshot_error("ambiguous_row"));
        }
        let item = &row[renderer];
        if renderer == "continuationItemRenderer" {
            if index + 1 != rows.len() {
                return Err(strict_snapshot_error("continuation_position"));
            }
            let token = item
                .pointer("/continuationEndpoint/continuationCommand/token")
                .ok_or_else(|| strict_snapshot_error("continuation_shape"))?;
            strict_snapshot_token(token, &mut next)?;
            continue;
        }
        let entry = if renderer == "musicResponsiveListItemRenderer" {
            parse::list_item(item, false)
        } else {
            parse::multi_row(item)
        }
        .filter(|entry| matches!(entry.kind, Kind::Track | Kind::Episode) && valid_id(&entry.id))
        .ok_or_else(|| strict_snapshot_error("unreadable_track"))?;
        strict_row_identity(item, renderer, &entry.id)?;
        // Unavailable rows with a recoverable ID still belong to the playlist. A row without
        // an ID fails the whole snapshot instead of silently deleting its previous membership.
        tracks.push(entry);
        if tracks.len() > PLAYLIST_MAX_TRACKS {
            return Err(strict_snapshot_error("track_limit"));
        }
    }
    Ok(StrictPlaylistBatch { tracks, next })
}

fn strict_playlist_shelf(shelf: &Value, playlist: &str) -> Result<StrictPlaylistBatch, String> {
    if let Some(id) = shelf.get("playlistId") {
        let id = id
            .as_str()
            .ok_or_else(|| strict_snapshot_error("playlist_id"))?;
        if id.strip_prefix("VL").unwrap_or(id) != playlist {
            return Err(strict_snapshot_error("playlist_id"));
        }
    }
    let rows = shelf
        .get("contents")
        .and_then(Value::as_array)
        .ok_or_else(|| strict_snapshot_error("contents"))?;
    let mut next = None;
    strict_shelf_tokens(shelf, &mut next)?;
    strict_playlist_rows(rows, next)
}

pub(super) fn strict_first_playlist(
    v: &Value,
    playlist: &str,
) -> Result<(Page, StrictPlaylistBatch), String> {
    strict_snapshot_response(v)?;
    let mut shelves = Vec::new();
    strict_first_playlist_shelves(v, &mut shelves);
    if shelves.len() != 1 {
        return Err(strict_snapshot_error("playlist_shape"));
    }
    let batch = strict_playlist_shelf(shelves[0], playlist)?;
    let mut page = parse::page(v);
    // In particular, a header alone is never evidence that a playlist is empty.
    if !page
        .header
        .as_ref()
        .is_some_and(|header| !header.title.trim().is_empty())
    {
        return Err(strict_snapshot_error("playlist_header"));
    }
    page.tracks.clear();
    page.shelves.clear();
    page.continuation = None;
    page.songs_playlist_id = None;
    Ok((page, batch))
}

pub(super) fn strict_playlist_continuation(
    v: &Value,
    playlist: &str,
) -> Result<StrictPlaylistBatch, String> {
    strict_snapshot_response(v)?;
    let mut candidates = Vec::new();
    for path in [
        "/continuationContents/musicPlaylistShelfContinuation",
        "/continuationContents/musicShelfContinuation",
        "/musicPlaylistShelfContinuation",
        "/musicShelfContinuation",
    ] {
        if let Some(shelf) = v.pointer(path) {
            candidates.push(strict_playlist_shelf(shelf, playlist)?);
        }
    }
    if let Some(items) = v.get("continuationItems") {
        let rows = items
            .as_array()
            .ok_or_else(|| strict_snapshot_error("contents"))?;
        candidates.push(strict_playlist_rows(rows, None)?);
    }
    for key in ["onResponseReceivedActions", "onResponseReceivedEndpoints"] {
        if let Some(actions) = v.get(key) {
            let actions = actions
                .as_array()
                .ok_or_else(|| strict_snapshot_error("actions"))?;
            for action in actions {
                let append = action
                    .get("appendContinuationItemsAction")
                    .ok_or_else(|| strict_snapshot_error("action_shape"))?;
                let rows = append
                    .get("continuationItems")
                    .and_then(Value::as_array)
                    .ok_or_else(|| strict_snapshot_error("contents"))?;
                candidates.push(strict_playlist_rows(rows, None)?);
            }
        }
    }
    if candidates.len() != 1 {
        return Err(strict_snapshot_error("continuation_shape"));
    }
    Ok(candidates.pop().expect("one validated continuation"))
}

#[derive(Default)]
pub(super) struct StrictPlaylistChain {
    tracks: Vec<Entry>,
    seen_tokens: HashSet<String>,
    next: Option<String>,
    pages: usize,
}

impl StrictPlaylistChain {
    pub(super) fn append(&mut self, batch: StrictPlaylistBatch) -> Result<(), String> {
        if self.pages > 0 && self.next.is_none() {
            return Err(strict_snapshot_error("already_complete"));
        }
        let count = self
            .tracks
            .len()
            .checked_add(batch.tracks.len())
            .ok_or_else(|| strict_snapshot_error("track_limit"))?;
        if count > PLAYLIST_MAX_TRACKS || self.pages >= PLAYLIST_TRACKS_MAX_PAGES {
            return Err(strict_snapshot_error("limit"));
        }
        if let Some(token) = &batch.next {
            if !strict_valid_token(token) || !self.seen_tokens.insert(token.clone()) {
                return Err(strict_snapshot_error("token_cycle"));
            }
            if count == PLAYLIST_MAX_TRACKS || self.pages + 1 == PLAYLIST_TRACKS_MAX_PAGES {
                return Err(strict_snapshot_error("limit_with_continuation"));
            }
        }
        self.tracks.extend(batch.tracks);
        self.next = batch.next;
        self.pages += 1;
        Ok(())
    }

    pub(super) fn finish(self, expected_count: Option<usize>) -> Result<Vec<Entry>, String> {
        if self.pages == 0 || self.next.is_some() {
            return Err(strict_snapshot_error("unfinished"));
        }
        if expected_count.is_some_and(|count| count != self.tracks.len()) {
            return Err(strict_snapshot_error("track_count"));
        }
        Ok(self.tracks)
    }
}

pub(super) fn strict_snapshot_context(
    expected_account: &[u8; 32],
    current_account: Option<[u8; 32]>,
    expected_epoch: u64,
    current_epoch: u64,
    cancelled: bool,
) -> Result<(), String> {
    if cancelled {
        Err("aborted".into())
    } else if current_account.as_ref() != Some(expected_account) {
        Err("auth_changed".into())
    } else if expected_epoch != current_epoch {
        Err("playlist_snapshot_changed".into())
    } else {
        Ok(())
    }
}

impl Ytm {
    fn check_playlist_snapshot(
        &self,
        account: &[u8; 32],
        epoch: u64,
        cancel: Option<&CancelHandle>,
    ) -> Result<(), String> {
        strict_snapshot_context(
            account,
            self.auth.offline_key(),
            epoch,
            self.playlist_snapshot_epoch.load(Ordering::Acquire),
            cancel.is_some_and(CancelHandle::is_cancelled),
        )
    }

    async fn wait_playlist_snapshot<T>(
        &self,
        account: &[u8; 32],
        epoch: u64,
        cancel: Option<&CancelHandle>,
        future: impl std::future::Future<Output = T>,
    ) -> Result<T, String> {
        self.check_playlist_snapshot(account, epoch, cancel)?;
        let result = if let Some(cancel) = cancel {
            // Register the waiter before checking the flag to avoid losing notify_waiters()
            // between the flag read and the first poll of the notification future.
            let notification = cancel.notify.notified();
            tokio::pin!(notification);
            notification.as_mut().enable();
            if cancel.is_cancelled() {
                return Err("aborted".into());
            }
            tokio::select! {
                biased;
                _ = &mut notification => return Err("aborted".into()),
                result = future => result,
            }
        } else {
            future.await
        };
        self.check_playlist_snapshot(account, epoch, cancel)?;
        Ok(result)
    }

    /// A fresh, fail-closed playlist snapshot for destructive offline reconciliation.
    /// No result is returned until every recognized page reaches an explicit terminal list.
    /// This intentionally neither reads nor writes the permissive Desktop page cache.
    pub async fn load_playlist_snapshot_strict(
        &self,
        playlist: &str,
        lang: &str,
        cancel: Option<Arc<CancelHandle>>,
    ) -> Result<Page, String> {
        let playlist = playlist.strip_prefix("VL").unwrap_or(playlist);
        if !valid_id(playlist) {
            return Err("invalid id".into());
        }
        let account = self
            .auth
            .offline_key()
            .ok_or_else(|| "auth_required".to_owned())?;
        let epoch = self.playlist_snapshot_epoch.load(Ordering::Acquire);
        let cancel = cancel.as_deref();
        let fetch_lock = self
            .wait_playlist_snapshot(&account, epoch, cancel, self.playlist_fetch_lock(playlist))
            .await?;
        let _fetch_guard = self
            .wait_playlist_snapshot(&account, epoch, cancel, fetch_lock.lock())
            .await?;
        let browse_id = if playlist.starts_with("MPSP") {
            playlist.to_owned()
        } else {
            format!("VL{playlist}")
        };
        let first = self
            .wait_playlist_snapshot(
                &account,
                epoch,
                cancel,
                self.call("browse", json!({"browseId": browse_id}), lang),
            )
            .await??;
        let (mut page, batch) = strict_first_playlist(&first, playlist)?;
        let mut chain = StrictPlaylistChain::default();
        chain.append(batch)?;
        let body = self.continuation_body(lang);
        let mut response = Vec::with_capacity(256 * 1024);
        while let Some(token) = chain.next.as_ref() {
            let url = format!(
                "{API}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false"
            );
            self.wait_playlist_snapshot(
                &account,
                epoch,
                cancel,
                self.send_raw_continuation(&url, &body, &mut response),
            )
            .await??;
            let answer: Value =
                serde_json::from_slice(&response).map_err(|_| strict_snapshot_error("json"))?;
            chain.append(strict_playlist_continuation(&answer, playlist)?)?;
        }
        self.check_playlist_snapshot(&account, epoch, cancel)?;
        let expected_count = page
            .header
            .as_ref()
            .and_then(|header| parse::parse_stats_track_count(&header.stats));
        page.tracks = chain.finish(expected_count)?;
        page.continuation = None;
        for track in &mut page.tracks {
            track.trim_metadata();
        }
        self.check_playlist_snapshot(&account, epoch, cancel)?;
        Ok(page)
    }
}
