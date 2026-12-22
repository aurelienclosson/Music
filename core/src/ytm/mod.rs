//! Pure-Rust HTTP/2 YouTube Music InnerTube catalog, mutations, and synced lyrics (YTM + LRCLIB)
//! client.
//!
//! Module layout:
//! - [`client`]: HTTP/2 `reqwest` transport, decoupled [`YtmAuthProvider`], jittered retries,
//!   non-retried `call_once`, cancellation handles, and per-playlist async locks.
//! - [`cache`]: Bounded LRU+TTL page cache with atomic `account_epoch` and
//!   `playlist_snapshot_epoch` invalidation.
//! - [`browse`]: Home, Explore/Charts/Podcasts/Library sections, page resolution with header
//!   inheritance, continuations, history, search, suggest, `video_of`, `counterpart_of`, and
//!   allowlisted raw InnerTube bridge.
//! - [`library`]: Paginated user playlist enumeration (`FEmusic_liked_playlists`), `set_like`,
//!   `save_to_library`, and `toggle_subscribe`.
//! - [`playlist_loader`]: Deduplicated full paginated playlist loading (up to 250 pages / 10k tracks).
//! - [`strict_snapshot`]: Fail-closed strict playlist snapshot fetcher for offline reconciliation.
//! - [`playlists`]: Playlist CRUD, fresh-`setVideoId` counterpart removals, deduplicated adds,
//!   metadata updates, and custom cover upload/removal.
//! - [`lyrics`]: 4-tier lyrics cascade (offline cache -> YTM `IOS_MUSIC` timed -> LRCLIB -> YTM plain).

pub mod browse;
pub mod cache;
mod cancel;
pub mod client;
pub mod library;
pub mod lyrics;
mod moods;
pub mod playlist_loader;
pub mod playlists;
pub mod strict_snapshot;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_pages;

pub use browse::{validate_innertube_request, ALLOWED_INNERTUBE_ENDPOINTS, MAX_INNERTUBE_BODY_BYTES};
pub use cache::{MAX_CACHE_ENTRIES, PAGE_CACHE_TTL};
pub use client::{
    is_playlist_backed_id, locale, page_browse_id, strip_vl_prefix, valid_id, valid_token,
    AnonymousAuthProvider, CancelGuard, CancelHandle, YtmAuthHeaders, YtmAuthProvider, YtmClient,
    DEFAULT_API_BASE, ORIGIN, USER_AGENT, WEB_REMIX_CLIENT_NAME_HEADER,
};
pub use library::{LikeStatus, LIBRARY_MAX_PAGES};
pub use lyrics::{parse_lrc, parse_plain_lyrics, LyricsTrackMeta};
pub use playlist_loader::{PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};
pub use playlists::{
    build_add_playlist_action, build_playlist_update_actions, build_remove_playlist_actions,
    dedupe_batch_video_ids,
};

/// Alias preserved for callers migrating from the desktop shell's `Ytm` naming.
pub type Ytm = YtmClient;
