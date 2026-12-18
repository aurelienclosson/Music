//! YouTube Music InnerTube client facade and Tauri IPC command re-exports.
//!
//! Talks to the same `music.youtube.com/youtubei/v1` API as a browser: anonymously until the user
//! signs in (`auth`), then with their session cookies and `SAPISIDHASH` authorization. Domain
//! models and JSON parsers live in `seaowcore::catalog::{model, parse}`; this module composes:
//! - `client`: HTTP/2 transport, retries, cancellation handles, per-playlist locks, video matching.
//! - `cache`: bounded LRU page cache with TTL and `playlist_snapshot_epoch` stale-write guards.
//! - `browse`: search, home, explore/podcasts, page resolution, continuations, InnerTube bridge.
//! - `library`: paginated user playlist library enumeration.
//! - `lyrics`: synchronized (`IOS_MUSIC`, unauthenticated) and plain lyrics with offline cache.
//! - `playlist_loader`: deduplicated full paginated playlist loading and caching.
//! - `strict_snapshot`: fail-closed strict playlist snapshots for offline reconciliation.
//! - `playlists`: main-window-gated playlist CRUD, deduplicated additions, and cover sync.

pub use seaowcore::catalog::{model, parse};
pub mod sync_cover;

mod browse;
mod cache;
mod client;
mod library;
mod lyrics;
mod playlist_loader;
mod playlists;
mod strict_snapshot;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_strict_playlist;

pub use browse::*;
pub(crate) use client::USER_AGENT;
pub use client::{CancelGuard, CancelHandle, Ytm};
pub use library::*;
pub use lyrics::*;
pub use playlist_loader::{PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};
pub use playlists::*;
