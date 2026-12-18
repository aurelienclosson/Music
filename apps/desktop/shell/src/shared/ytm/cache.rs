//! Bounded in-memory LRU page cache with TTL and epoch-based stale-snapshot protection.
//!
//! Invariants:
//! - Entries expire after [`PAGE_CACHE_TTL`] (4 minutes) and total occupancy is strictly capped at
//!   [`MAX_CACHE_ENTRIES`] (50) via least-recently-accessed eviction.
//! - [`Ytm::set_cached_page_if_epoch`] checks `playlist_snapshot_epoch` under the `page_cache`
//!   mutex so slow in-flight fetches started before a local playlist mutation or logout never
//!   overwrite fresh invalidated state.
//! - Playlist invalidation always normalizes both bare and `VL`-prefixed cache keys and clears
//!   library browse pages atomically.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::client::Ytm;
use super::model::Page;

/// Browsable pages stay in memory for 4 minutes to avoid repeat HTTPS calls (invalidated
/// immediately on playlist edits).
pub(super) const PAGE_CACHE_TTL: Duration = Duration::from_secs(4 * 60);
/// Maximum number of cached pages kept in memory (bounds total cache memory to < 20MB).
pub(super) const MAX_CACHE_ENTRIES: usize = 50;

#[derive(Clone)]
pub(super) struct PageCacheEntry {
    pub(super) inserted_at: Instant,
    pub(super) last_accessed: Instant,
    pub(super) page: Page,
}

impl Ytm {
    /// Looks up a cached page by key, returning a clone if not expired.
    pub fn get_cached_page(&self, key: &str) -> Option<Page> {
        let mut cache = self.page_cache.lock().ok()?;
        if let Some(entry) = cache.get_mut(key) {
            if entry.inserted_at.elapsed() < PAGE_CACHE_TTL {
                entry.last_accessed = Instant::now();
                return Some(entry.page.clone());
            }
            cache.remove(key);
        }
        None
    }

    /// Stores a page in the cache. Prunes expired entries and enforces strict LRU eviction
    /// when at or exceeding `MAX_CACHE_ENTRIES`, ensuring bounded memory usage (< 50MB).
    pub fn set_cached_page(&self, key: String, page: Page) {
        if let Ok(mut cache) = self.page_cache.lock() {
            Self::insert_cached_page(&mut cache, key, page);
        }
    }

    /// Atomically checks `playlist_snapshot_epoch` under `page_cache` lock before caching,
    /// preventing stale pre-invalidation/pre-edit fetches from overwriting fresh cache state.
    pub fn set_cached_page_if_epoch(&self, key: String, page: Page, expected_epoch: u64) -> bool {
        if let Ok(mut cache) = self.page_cache.lock() {
            if self.playlist_snapshot_epoch.load(Ordering::Acquire) != expected_epoch {
                return false;
            }
            Self::insert_cached_page(&mut cache, key, page);
            return true;
        }
        false
    }

    fn insert_cached_page(cache: &mut HashMap<String, PageCacheEntry>, key: String, page: Page) {
        let ttl = PAGE_CACHE_TTL;
        // 1. Evict expired entries past TTL
        cache.retain(|_, v| v.inserted_at.elapsed() < ttl);

        // 2. Strict LRU eviction: if at or over capacity for a new key,
        // evict the least recently accessed entry until under MAX_CACHE_ENTRIES.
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

    /// Invalidates cache entries for a given playlist ID (with or without `VL` prefix, across all
    /// languages), as well as library browse pages.
    pub fn invalidate_playlist(&self, playlist_id: &str) {
        self.playlist_snapshot_epoch.fetch_add(1, Ordering::AcqRel);
        let bare = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let prefix1 = format!("page:playlist:{bare}:");
        let prefix2 = format!("page:playlist:VL{bare}:");
        if let Ok(mut cache) = self.page_cache.lock() {
            cache.retain(|k, _| {
                !k.starts_with(&prefix1)
                    && !k.starts_with(&prefix2)
                    && !k.starts_with("browse:library")
                    && !k.starts_with("browse:FEmusic_liked_playlists")
            });
        }
    }

    /// Invalidates all library browse cache pages (e.g. when a playlist is created or deleted).
    pub fn invalidate_library_cache(&self) {
        if let Ok(mut cache) = self.page_cache.lock() {
            cache.retain(|k, _| {
                !k.starts_with("browse:library")
                    && !k.starts_with("browse:FEmusic_liked_playlists")
            });
        }
    }

    /// Clears the entire page cache and releases its memory allocation back to the OS.
    pub fn clear_page_cache(&self) {
        self.playlist_snapshot_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut cache) = self.page_cache.lock() {
            let count = cache.len();
            cache.clear();
            cache.shrink_to_fit();
            log::info!("cleared page cache ({count} entries dropped, memory reclaimed)");
        }
    }
}
