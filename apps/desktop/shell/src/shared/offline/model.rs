//! Persisted offline index records, frontend IPC view models, and track ownership/orphan pruning.
//!
//! Invariants:
//! - A track remains owned while listed in `standalone_track_ids` OR referenced by at least one
//!   collection in `collections`. [`OfflineIndex::detach_orphans`] removes only tracks with zero
//!   remaining owners.
//! - Legacy indexes with `standalone_track_ids == None` are migrated on load without losing solo
//!   downloads, and legacy collections default `source_complete = true` without fabricating
//!   `last_synced_at`.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use seaowcore::offline::seao::is_safe_id;

use crate::ytm::model::Entry;

fn default_source_complete() -> bool {
    true
}

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTrackRecord {
    pub entry: Entry,
    pub size_bytes: u64,
    pub downloaded_at: u64,
    pub mime_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
    #[serde(default)]
    pub has_lyrics: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineCollectionRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_hash: Option<String>,
    #[serde(default)]
    pub track_ids: Vec<String>,
    pub downloaded_at: u64,
    // Older registrations remain trusted as their recorded membership; no retrospective
    // claim that the server supplied a complete snapshot before this marker existed.
    #[serde(default = "default_source_complete")]
    pub source_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OfflineIndex {
    #[serde(default)]
    pub(super) tracks: Vec<OfflineTrackRecord>,
    #[serde(default)]
    pub(super) collections: Vec<OfflineCollectionRecord>,
    // None identifies an older index. Its unreferenced tracks are migrated as solo downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) standalone_track_ids: Option<HashSet<String>>,
    #[serde(default)]
    pub(super) suppressed_track_ids: HashSet<String>,
    #[serde(default)]
    pub(super) unplayable_track_ids: HashSet<String>,
}

impl OfflineIndex {
    pub(super) fn owns_track(&self, id: &str) -> bool {
        self.standalone_track_ids
            .as_ref()
            .is_some_and(|ids| ids.contains(id))
            || self
                .collections
                .iter()
                .any(|collection| collection.track_ids.iter().any(|track| track == id))
    }

    pub(super) fn detach_orphans(&mut self, candidates: Vec<String>) -> Vec<String> {
        let mut seen = HashSet::new();
        let orphaned: Vec<String> = candidates
            .into_iter()
            .filter(|id| is_safe_id(id) && seen.insert(id.clone()) && !self.owns_track(id))
            .collect();
        let ids: HashSet<&str> = orphaned.iter().map(String::as_str).collect();
        self.tracks
            .retain(|track| !ids.contains(track.entry.id.as_str()));
        orphaned
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTrackView {
    pub entry: Entry,
    pub size_bytes: u64,
    pub downloaded_at: u64,
    pub has_lyrics: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineCollectionView {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub track_ids: Vec<String>,
    pub downloaded_count: usize,
    pub total_count: usize,
    pub downloaded_at: u64,
    pub source_complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<u64>,
    /// The unique new transfers reserved by the latest launch, excluding shared active jobs.
    /// Absent after restarting the app, when that launch's in-memory baseline is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_track_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OfflineStateView {
    pub generation: u64,
    pub revision: u64,
    pub tracks: Vec<OfflineTrackView>,
    pub collections: Vec<OfflineCollectionView>,
    pub queue: Vec<String>,
    pub progress: HashMap<String, u8>,
    pub total_bytes: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_track_ids: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineSyncResult {
    pub synced_ids: Vec<String>,
    pub deferred_ids: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnqueueMode {
    Manual,
    Sync,
}

#[derive(Clone)]
pub(super) struct QueuedTrack {
    pub(super) entry: Entry,
    pub(super) lang: String,
}
