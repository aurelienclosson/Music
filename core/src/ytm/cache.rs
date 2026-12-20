//! Bounded in-memory LRU page cache with TTL, automatic account-epoch invalidation, and
//! `playlist_snapshot_epoch` stale-write protection.
//!
//! Invariants:
//! - Entries expire after [`PAGE_CACHE_TTL`] (4 minutes) and total occupancy is strictly capped at
//!   [`MAX_CACHE_ENTRIES`] (50) via least-recently-accessed eviction.
//! - Every cache read/write synchronizes against [`super::client::YtmAuthProvider::account_epoch`]
//!   under the cache mutex; any account switch or sign-out immediately flushes all cached pages
//!   and bumps `playlist_snapshot_epoch`.
//! - [`YtmClient::set_cached_page_if_epoch`] checks `playlist_snapshot_epoch` under the cache
//!   mutex so slow in-flight fetches started before a local playlist edit or account change never
//!   overwrite freshly invalidated state.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::catalog::model::Page;

use super::client::YtmClient;

/// Browsable pages stay cached in memory for 4 minutes unless explicitly invalidated.
pub const PAGE_CACHE_TTL: Duration = Duration::from_secs(4 * 60);
/// Maximum number of cached pages kept in memory to bound total RAM usage.
pub const MAX_CACHE_ENTRIES: usize = 50;

/// Maximum number of cached track -> video clip counterpart lookups kept in memory.
pub const MAX_CLIP_CACHE_ENTRIES: usize = 512;

#[derive(Clone)]
pub(super) struct PageCacheEntry {
    pub(super) inserted_at: Instant,
    pub(super) last_accessed: Instant,
    pub(super) page: Page,
}

pub(super) struct PageCacheState {
    pub(super) account_epoch: u64,
    pub(super) entries: HashMap<String, PageCacheEntry>,
    pub(super) clip_counterparts: HashMap<String, Option<String>>,
}

impl PageCacheState {
    pub(super) fn new(account_epoch: u64) -> Self {
        Self {
            account_epoch,
            entries: HashMap::new(),
            clip_counterparts: HashMap::new(),
        }
    }
}

impl YtmClient {
    /// Synchronizes cache ownership with the auth provider's current `account_epoch`.
    /// Returns `true` if an account epoch change triggered a cache flush.
    pub fn sync_account_epoch(&self) -> bool {
        let current = self.auth.account_epoch();
        if let Ok(mut state) = self.page_cache.lock() {
            return self.sync_epoch_locked(&mut state, current);
        }
        false
    }

    fn sync_epoch_locked(&self, state: &mut PageCacheState, current_account_epoch: u64) -> bool {
        if state.account_epoch == current_account_epoch {
            return false;
        }
        state.account_epoch = current_account_epoch;
        let dropped = state.entries.len();
        state.entries.clear();
        state.entries.shrink_to_fit();
        state.clip_counterparts.clear();
        state.clip_counterparts.shrink_to_fit();
        self.playlist_snapshot_epoch.fetch_add(1, Ordering::AcqRel);
        if dropped > 0 {
            log::info!(
                "account epoch changed to {current_account_epoch}; flushed {dropped} cached pages"
            );
        }
        true
    }

    pub(super) fn get_cached_clip_counterpart(&self, id: &str) -> Option<Option<String>> {
        let current_account = self.auth.account_epoch();
        let mut state = self.page_cache.lock().ok()?;
        if self.sync_epoch_locked(&mut state, current_account) {
            return None;
        }
        state.clip_counterparts.get(id).cloned()
    }

    pub(super) fn set_cached_clip_counterpart(&self, id: String, clip_id: Option<String>) {
        let current_account = self.auth.account_epoch();
        if let Ok(mut state) = self.page_cache.lock() {
            self.sync_epoch_locked(&mut state, current_account);
            if state.clip_counterparts.len() >= MAX_CLIP_CACHE_ENTRIES
                && !state.clip_counterparts.contains_key(&id)
            {
                state.clip_counterparts.clear();
            }
            state.clip_counterparts.insert(id, clip_id);
        }
    }

    /// Returns the current `playlist_snapshot_epoch` after synchronizing account-epoch changes.
    pub fn snapshot_epoch(&self) -> u64 {
        self.sync_account_epoch();
        self.playlist_snapshot_epoch.load(Ordering::Acquire)
    }

    /// Looks up a cached page by key, returning a clone if not expired and matching account epoch.
    pub fn get_cached_page(&self, key: &str) -> Option<Page> {
        let current_account = self.auth.account_epoch();
        let mut state = self.page_cache.lock().ok()?;
        if self.sync_epoch_locked(&mut state, current_account) {
            return None;
        }
        if let Some(entry) = state.entries.get_mut(key) {
            if entry.inserted_at.elapsed() < PAGE_CACHE_TTL {
                entry.last_accessed = Instant::now();
                return Some(entry.page.clone());
            }
            state.entries.remove(key);
        }
        None
    }

    /// Stores a page in the cache, pruning expired entries and enforcing LRU eviction.
    pub fn set_cached_page(&self, key: String, page: Page) {
        let current_account = self.auth.account_epoch();
        if let Ok(mut state) = self.page_cache.lock() {
            self.sync_epoch_locked(&mut state, current_account);
            Self::insert_cached_page(&mut state.entries, key, page);
        }
    }

    /// Atomically checks both `account_epoch` and `playlist_snapshot_epoch` under the cache mutex
    /// before inserting, rejecting stale fetches started before a mutation or account switch.
    pub fn set_cached_page_if_epoch(&self, key: String, page: Page, expected_epoch: u64) -> bool {
        let current_account = self.auth.account_epoch();
        if let Ok(mut state) = self.page_cache.lock() {
            self.sync_epoch_locked(&mut state, current_account);
            if self.playlist_snapshot_epoch.load(Ordering::Acquire) != expected_epoch {
                return false;
            }
            Self::insert_cached_page(&mut state.entries, key, page);
            return true;
        }
        false
    }

    fn insert_cached_page(cache: &mut HashMap<String, PageCacheEntry>, key: String, page: Page) {
        let ttl = PAGE_CACHE_TTL;
        cache.retain(|_, v| v.inserted_at.elapsed() < ttl);

        if !cache.contains_key(&key) {
            while cache.len() >= MAX_CACHE_ENTRIES {
                if let Some(lru_key) = cache
                    .iter()
                    .min_by_key(|(_, v)| v.last_accessed)
                    .map(|(k, _)| k.clone())
                {
                    cache.remove(&lru_key);
                } else {
                    break;
                }
            }
        }

        let now = Instant::now();
        cache.insert(
            key,
            PageCacheEntry {
                inserted_at: now,
                last_accessed: now,
                page,
            },
        );
    }

    /// Invalidates cached pages for `playlist_id` (both bare and `VL`-prefixed across all
    /// languages), plus library browse pages, and bumps `playlist_snapshot_epoch`.
    pub fn invalidate_playlist(&self, playlist_id: &str) {
        self.playlist_snapshot_epoch.fetch_add(1, Ordering::AcqRel);
        let bare = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let prefix1 = format!("page:playlist:{bare}:");
        let prefix2 = format!("page:playlist:VL{bare}:");
        if let Ok(mut state) = self.page_cache.lock() {
            state.entries.retain(|k, _| {
                !k.starts_with(&prefix1)
                    && !k.starts_with(&prefix2)
                    && !k.starts_with("browse:library")
                    && !k.starts_with("browse:FEmusic_liked_playlists")
            });
        }
    }

    /// Invalidates cached library browse pages.
    pub fn invalidate_library_cache(&self) {
        if let Ok(mut state) = self.page_cache.lock() {
            state.entries.retain(|k, _| {
                !k.starts_with("browse:library")
                    && !k.starts_with("browse:FEmusic_liked_playlists")
            });
        }
    }

    /// Invalidates cached album and playlist pages (used when saving/removing library items).
    pub(super) fn invalidate_collection_pages(&self) {
        if let Ok(mut state) = self.page_cache.lock() {
            state
                .entries
                .retain(|k, _| !k.starts_with("page:album:") && !k.starts_with("page:playlist:"));
        }
    }

    /// Invalidates cached artist pages for the given channel IDs.
    pub(super) fn invalidate_artist_pages(&self, channel_ids: &[String]) {
        if channel_ids.is_empty() {
            return;
        }
        if let Ok(mut state) = self.page_cache.lock() {
            state.entries.retain(|k, _| {
                !channel_ids
                    .iter()
                    .any(|id| k.starts_with(&format!("page:artist:{id}:")))
            });
        }
    }

    /// Clears all cached pages, releases backing capacity, and bumps `playlist_snapshot_epoch`.
    pub fn clear_page_cache(&self) {
        let current_account = self.auth.account_epoch();
        self.playlist_snapshot_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut state) = self.page_cache.lock() {
            state.account_epoch = current_account;
            let count = state.entries.len();
            state.entries.clear();
            state.entries.shrink_to_fit();
            state.clip_counterparts.clear();
            state.clip_counterparts.shrink_to_fit();
            log::info!("cleared page cache ({count} entries dropped, memory reclaimed)");
        }
    }
}
