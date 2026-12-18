//! Collection sync candidate selection, reconciliation against strict server snapshots, and atomic
//! download queue reservation.
//!
//! Invariants:
//! - Background sync (`EnqueueMode::Sync`) never replaces an active manual collection request,
//!   never accepts incomplete snapshots (`source_complete == false`), never alters the original
//!   `downloaded_at` pin timestamp, and respects user tombstones (`suppressed_track_ids`) plus
//!   unplayable cooldowns.
//! - Manual re-downloads (`EnqueueMode::Manual`) explicitly clear tombstones and unplayable
//!   cooldowns unless a track removal occurred *after* the collection request began.

use std::collections::HashSet;
use std::sync::Arc;

use tauri::AppHandle;

use seaowcore::offline::seao::{is_safe_id, normalize_cover_url};

use crate::ytm::model::{Entry, Kind, Page};
use crate::ytm::CancelHandle;

use super::model::{now_secs, EnqueueMode, OfflineCollectionRecord, QueuedTrack};
use super::queue::{
    locked, MAX_CONCURRENT_DOWNLOADS, SYNC_COLLECTION_BATCH, SYNC_MAX_IDS,
    UNPLAYABLE_SYNC_COOLDOWN,
};
use super::store::OfflineStore;

impl OfflineStore {
    pub(super) fn begin_collection_request(
        &self,
        id: &str,
        generation: u64,
        account_key: &[u8; 32],
    ) -> Result<u64, String> {
        self.write_if_current(generation, account_key, None, || {
            Ok(locked(&self.queue).begin_collection(id))
        })
    }

    pub(super) fn sync_candidates(
        &self,
        ids: Option<Vec<String>>,
        rotate: bool,
    ) -> Result<Vec<String>, String> {
        let _mutation = locked(&self.mutation);
        let idx = locked(&self.index);
        let eligible: HashSet<&str> = idx
            .collections
            .iter()
            .filter(|col| col.kind == "playlist")
            .map(|col| col.id.as_str())
            .collect();
        if let Some(ids) = ids {
            if ids.len() > SYNC_MAX_IDS {
                return Err("too_many_collections".into());
            }
            let mut seen = HashSet::new();
            return Ok(ids
                .into_iter()
                .map(|id| id.strip_prefix("VL").unwrap_or(&id).to_owned())
                .filter(|id| {
                    is_safe_id(id) && eligible.contains(id.as_str()) && seen.insert(id.clone())
                })
                .collect());
        }
        let mut candidates: Vec<String> = eligible.into_iter().map(str::to_owned).collect();
        candidates.sort();
        if rotate && !candidates.is_empty() {
            let mut q = locked(&self.queue);
            let start = q.sync_cursor % candidates.len();
            candidates.rotate_left(start);
            q.sync_cursor = (start + SYNC_COLLECTION_BATCH.min(candidates.len())) % candidates.len();
        }
        Ok(candidates)
    }

    pub(super) fn begin_sync_request(
        &self,
        id: &str,
        generation: u64,
        account_key: &[u8; 32],
    ) -> Result<(OfflineCollectionRecord, u64, Arc<CancelHandle>), String> {
        self.write_if_current(generation, account_key, None, || {
            let idx = locked(&self.index);
            let record = idx
                .collections
                .iter()
                .find(|col| col.id == id && col.kind == "playlist")
                .cloned()
                .ok_or_else(|| "aborted".to_owned())?;
            let mut q = locked(&self.queue);
            if q.collection_requests.contains_key(id) {
                return Err("busy".into());
            }
            let request = q.begin_collection(id);
            let cancel = Arc::new(CancelHandle::new());
            q.collection_syncs
                .insert(id.to_owned(), (request, cancel.clone()));
            Ok((record, request, cancel))
        })
    }

    pub(super) fn attach_collection_cancel(
        &self,
        id: &str,
        generation: u64,
        account_key: &[u8; 32],
        request: u64,
    ) -> Result<Arc<CancelHandle>, String> {
        self.write_if_current(generation, account_key, None, || {
            let mut q = locked(&self.queue);
            if q.collection_requests.get(id) != Some(&request) {
                return Err("aborted".into());
            }
            let cancel = Arc::new(CancelHandle::new());
            q.collection_syncs
                .insert(id.to_owned(), (request, cancel.clone()));
            Ok(cancel)
        })
    }

    pub(super) fn synced_record(
        &self,
        mut record: OfflineCollectionRecord,
        page: &Page,
    ) -> OfflineCollectionRecord {
        if let Some(header) = &page.header {
            if !header.title.is_empty() {
                record.title = header.title.clone();
            }
            record.subtitle = header.subtitle.clone();
            record.artist = header.artist.clone();
            record.artist_id = header.artist_id.clone();
            record.description = header.description.clone();
            if record.cover != header.cover {
                record.cover = header.cover.clone();
                record.cover_hash = header
                    .cover
                    .as_deref()
                    .map(normalize_cover_url)
                    .and_then(|(_, hash)| self.cover_path(&hash).is_file().then_some(hash));
            }
        }
        record.source_complete = true;
        record.last_synced_at = Some(now_secs());
        record
    }

    /// Reserve references, transfer baselines and unique jobs in one mutation. Separating this
    /// from worker spawning also keeps ownership/cancellation tests independent of a WebView.
    pub(super) fn prepare_enqueue(
        &self,
        tracks: Vec<Entry>,
        lang: &str,
        generation: u64,
        account_key: &[u8; 32],
        collection: Option<(OfflineCollectionRecord, u64)>,
    ) -> Result<usize, String> {
        self.prepare_enqueue_mode(
            tracks,
            lang,
            generation,
            account_key,
            collection,
            EnqueueMode::Manual,
        )
    }

    pub(super) fn prepare_enqueue_mode(
        &self,
        tracks: Vec<Entry>,
        lang: &str,
        generation: u64,
        account_key: &[u8; 32],
        collection: Option<(OfflineCollectionRecord, u64)>,
        mode: EnqueueMode,
    ) -> Result<usize, String> {
        let mut seen = HashSet::new();
        let tracks: Vec<Entry> = tracks
            .into_iter()
            .filter(|track| is_safe_id(&track.id) && seen.insert(track.id.clone()))
            .collect();
        self.write_if_current(generation, account_key, None, || {
            let mut idx = locked(&self.index);
            let mut q = locked(&self.queue);
            let mut removed = Vec::new();
            let mut manual_order = None;
            let collection_id = if let Some((mut collection, request)) = collection {
                if q.collection_requests.get(&collection.id) != Some(&request) {
                    return Err("aborted".into());
                }
                if mode == EnqueueMode::Sync {
                    let previous = idx
                        .collections
                        .iter()
                        .find(|old| old.id == collection.id && old.kind == "playlist")
                        .ok_or_else(|| "aborted".to_owned())?;
                    if !collection.source_complete {
                        return Err("collection_incomplete".into());
                    }
                    collection.downloaded_at = previous.downloaded_at;
                } else {
                    manual_order = Some(request);
                }
                if tracks.is_empty() && !(collection.kind == "playlist" && collection.source_complete)
                {
                    return Err("empty_collection".into());
                }
                collection.track_ids = tracks.iter().map(|track| track.id.clone()).collect();
                let mut previous = Vec::new();
                idx.collections.retain(|old| {
                    if old.id == collection.id {
                        previous.extend(old.track_ids.iter().cloned());
                        false
                    } else {
                        true
                    }
                });
                let id = collection.id.clone();
                idx.collections.push(collection);
                removed = idx.detach_orphans(previous);
                q.collection_requests.remove(&id);
                Some(id)
            } else {
                if mode == EnqueueMode::Sync {
                    return Err("aborted".into());
                }
                idx.standalone_track_ids
                    .get_or_insert_with(HashSet::new)
                    .extend(tracks.iter().map(|track| track.id.clone()));
                None
            };
            for id in &removed {
                q.cancel(id);
            }
            if mode == EnqueueMode::Manual {
                for track in &tracks {
                    // A manual collection read begun before an explicit removal cannot undo it.
                    let removed_after_request = manual_order.is_some_and(|order| {
                        q.suppression_versions
                            .get(&track.id)
                            .is_some_and(|removed| *removed > order)
                    });
                    if !removed_after_request {
                        idx.suppressed_track_ids.remove(&track.id);
                        q.suppression_versions.remove(&track.id);
                    }
                    idx.unplayable_track_ids.remove(&track.id);
                    q.unplayable_cooldown.remove(&track.id);
                }
            } else {
                q.unplayable_cooldown
                    .retain(|_, at| at.elapsed() < UNPLAYABLE_SYNC_COOLDOWN);
            }
            let previous_batch = collection_id
                .as_ref()
                .and_then(|id| q.collection_transfers.get(id).cloned());
            let previous_active = previous_batch.as_ref().is_some_and(|batch| {
                batch.iter().any(|id| {
                    q.in_progress.contains_key(id)
                        || q.queued.iter().any(|queued| queued.entry.id == *id)
                })
            });
            let membership: HashSet<String> = tracks.iter().map(|track| track.id.clone()).collect();
            idx.tracks
                .retain(|track| self.track_path(&track.entry.id).is_file());
            let existing: HashSet<&str> = idx.tracks.iter().map(|t| t.entry.id.as_str()).collect();
            let mut transfers = Vec::new();
            for mut entry in tracks {
                if idx.suppressed_track_ids.contains(&entry.id) {
                    continue;
                }
                if mode == EnqueueMode::Sync
                    && (q.is_unplayable_cooled_down(&entry.id)
                        || idx.unplayable_track_ids.contains(&entry.id))
                {
                    continue;
                }
                if existing.contains(entry.id.as_str()) {
                    continue;
                }
                if q.in_progress.contains_key(&entry.id)
                    || q.queued.iter().any(|item| item.entry.id == entry.id)
                {
                    continue;
                }
                if matches!(entry.kind, Kind::Other) {
                    entry.kind = Kind::Track;
                }
                transfers.push(entry.id.clone());
                q.queued.push_back(QueuedTrack {
                    entry,
                    lang: lang.to_owned(),
                });
            }
            if let Some(id) = collection_id {
                if mode == EnqueueMode::Sync {
                    let mut batch = if previous_active || transfers.is_empty() {
                        previous_batch.unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    batch.retain(|track| membership.contains(track));
                    for track in transfers {
                        if !batch.contains(&track) {
                            batch.push(track);
                        }
                    }
                    q.collection_transfers.insert(id, batch);
                } else {
                    q.collection_transfers.insert(id, transfers);
                }
            }
            drop(existing);
            let to_spawn = MAX_CONCURRENT_DOWNLOADS
                .saturating_sub(q.active_workers)
                .min(q.queued.len());
            q.active_workers += to_spawn;
            q.changed();
            drop(q);
            self.save_index(&idx);
            if !removed.is_empty() {
                self.gc_unused_covers(&idx);
            }
            drop(idx);
            for id in removed {
                self.remove_track_files(&id);
            }
            Ok(to_spawn)
        })
    }

    pub(super) fn enqueue_tracks(
        self: &Arc<Self>,
        app: &AppHandle,
        tracks: Vec<Entry>,
        lang: &str,
        generation: u64,
        account_key: &[u8; 32],
        collection: Option<(OfflineCollectionRecord, u64)>,
    ) -> Result<(), String> {
        let to_spawn = self.prepare_enqueue(tracks, lang, generation, account_key, collection)?;

        self.emit_state(app);
        self.spawn_workers(app, generation, to_spawn);
        Ok(())
    }
}
