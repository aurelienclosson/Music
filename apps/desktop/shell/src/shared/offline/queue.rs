//! Download queue state machine, monotonic generation/revision guards, RAII temporary file and
//! collection request cleanup, and permanent vs transient unplayable error classification.
//!
//! Invariants:
//! - Every `purge_all` increments `generation` and resets `active_workers = 0` so stale worker tasks
//!   from a previous account/session can never commit files or occupy worker slots.
//! - Every job carries a monotonic `job` token; cancelling and restarting a track invalidates only
//!   the superseded attempt.
//! - [`PendingDownload`] deletes its own `.tmp` path on drop without touching newer retries.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::ytm::CancelHandle;

use super::model::QueuedTrack;

pub(super) const OFFLINE_EVENT: &str = "seaow://offline";
pub(super) const MAX_CONCURRENT_DOWNLOADS: usize = 2;
pub(super) const MAX_COVER_BYTES: usize = 5 * 1024 * 1024;
pub(super) const ORIGIN: &str = "https://music.youtube.com";
pub(super) const SYNC_COLLECTION_BATCH: usize = 8;
pub(super) const SYNC_MAX_IDS: usize = 128;
pub(super) const SYNC_TIMEOUT: Duration = Duration::from_secs(90);
pub(super) const UNPLAYABLE_SYNC_COOLDOWN: Duration = Duration::from_secs(6 * 3600);
const UNPLAYABLE_COOLDOWN_MAX: usize = 512;

pub(super) fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn is_unplayable_sync_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    if lower.starts_with("direct lookup failed (") {
        let Some(inner) = err
            .strip_prefix("direct lookup failed (")
            .and_then(|rest| rest.rsplit_once(')').map(|(body, _)| body))
        else {
            return false;
        };
        let mut saw_web_unplayable = false;
        for part in inner.split("; ") {
            let p = part.trim();
            if let Some(web_err) = p.strip_prefix("WEB_REMIX: ") {
                let wl = web_err.to_ascii_lowercase();
                let is_perm = wl.starts_with("track not playable (unplayable")
                    || wl.starts_with("track not playable (error");
                let is_recoverable = wl.contains("reload")
                    || wl.contains("sign in")
                    || wl.contains("not a bot")
                    || wl.contains("try again");
                if !is_perm || is_recoverable {
                    return false;
                }
                saw_web_unplayable = true;
            } else if let Some(vr_err) = p.strip_prefix("ANDROID_VR: ") {
                if !vr_err.to_ascii_lowercase().contains("track not playable (") {
                    return false;
                }
            } else {
                return false;
            }
        }
        return saw_web_unplayable;
    }
    if lower.starts_with("yt-dlp found no stream") {
        let is_transient = lower.contains("sign in to confirm")
            || lower.contains("not a bot")
            || lower.contains("429")
            || lower.contains("timed out")
            || lower.contains("reload");
        let is_perm = lower.contains("video unavailable")
            || lower.contains("private video")
            || lower.contains("this video is not available")
            || lower.contains("this video has been removed")
            || lower.contains("no longer available");
        return is_perm && !is_transient;
    }
    false
}

#[derive(Default)]
pub(super) struct QueueState {
    pub(super) queued: VecDeque<QueuedTrack>,
    pub(super) in_progress: HashMap<String, u8>,
    pub(super) jobs: HashMap<String, u64>,
    pub(super) next_job: u64,
    pub(super) active_workers: usize,
    pub(super) generation: u64,
    pub(super) revision: u64,
    pub(super) collection_requests: HashMap<String, u64>,
    pub(super) collection_transfers: HashMap<String, Vec<String>>,
    pub(super) collection_syncs: HashMap<String, (u64, Arc<CancelHandle>)>,
    pub(super) suppression_versions: HashMap<String, u64>,
    pub(super) unplayable_cooldown: HashMap<String, Instant>,
    pub(super) sync_cursor: usize,
}

impl QueueState {
    pub(super) fn changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    pub(super) fn begin_collection(&mut self, id: &str) -> u64 {
        if let Some((_, cancel)) = self.collection_syncs.remove(id) {
            cancel.cancel();
        }
        self.next_job = self.next_job.wrapping_add(1);
        self.collection_requests
            .insert(id.to_owned(), self.next_job);
        self.next_job
    }

    pub(super) fn start_job(&mut self, id: &str) -> u64 {
        self.next_job = self.next_job.wrapping_add(1);
        self.jobs.insert(id.to_owned(), self.next_job);
        self.in_progress.insert(id.to_owned(), 0);
        self.changed();
        self.next_job
    }

    pub(super) fn is_current(&self, id: &str, generation: u64, job: u64) -> bool {
        self.generation == generation && self.jobs.get(id) == Some(&job)
    }

    pub(super) fn finish_job(&mut self, id: &str, generation: u64, job: u64) {
        if self.is_current(id, generation, job) {
            self.jobs.remove(id);
            self.in_progress.remove(id);
            self.changed();
        }
    }

    pub(super) fn note_unplayable_for_sync(&mut self, id: &str, generation: u64, job: u64) {
        if !self.is_current(id, generation, job) {
            return;
        }
        let now = Instant::now();
        if self.unplayable_cooldown.len() >= UNPLAYABLE_COOLDOWN_MAX
            && !self.unplayable_cooldown.contains_key(id)
        {
            self.unplayable_cooldown
                .retain(|_, at| at.elapsed() < UNPLAYABLE_SYNC_COOLDOWN);
            if self.unplayable_cooldown.len() >= UNPLAYABLE_COOLDOWN_MAX {
                if let Some(oldest) = self
                    .unplayable_cooldown
                    .iter()
                    .min_by_key(|(_, at)| *at)
                    .map(|(k, _)| k.clone())
                {
                    self.unplayable_cooldown.remove(&oldest);
                }
            }
        }
        self.unplayable_cooldown.insert(id.to_owned(), now);
    }

    pub(super) fn is_unplayable_cooled_down(&self, id: &str) -> bool {
        self.unplayable_cooldown
            .get(id)
            .is_some_and(|at| at.elapsed() < UNPLAYABLE_SYNC_COOLDOWN)
    }

    pub(super) fn set_progress(
        &mut self,
        id: &str,
        generation: u64,
        job: u64,
        percent: u8,
    ) -> Option<u64> {
        if !self.is_current(id, generation, job) {
            return None;
        }
        self.in_progress.insert(id.to_owned(), percent.min(100));
        self.changed();
        Some(self.revision)
    }

    pub(super) fn cancel(&mut self, id: &str) {
        self.queued.retain(|item| item.entry.id != id);
        self.jobs.remove(id);
        self.in_progress.remove(id);
        self.changed();
    }

    pub(super) fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.queued.clear();
        self.in_progress.clear();
        self.jobs.clear();
        self.collection_requests.clear();
        self.collection_transfers.clear();
        for (_, cancel) in self.collection_syncs.values() {
            cancel.cancel();
        }
        self.collection_syncs.clear();
        self.suppression_versions.clear();
        self.unplayable_cooldown.clear();
        self.sync_cursor = 0;
        self.changed();
        // Old workers belong to the previous generation and cannot occupy these slots.
        self.active_workers = 0;
    }
}

/// Each attempt owns its temporary file, including on network/disk errors or cancellation.
pub(super) struct PendingDownload(pub(super) PathBuf);

impl Drop for PendingDownload {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Release failed/cancelled collection resolutions without invalidating a newer retry.
pub(super) struct PendingCollectionRequest<'a> {
    pub(super) queue: &'a Mutex<QueueState>,
    pub(super) id: String,
    pub(super) request: u64,
}

impl Drop for PendingCollectionRequest<'_> {
    fn drop(&mut self) {
        let mut queue = locked(self.queue);
        if queue.collection_requests.get(&self.id) == Some(&self.request) {
            queue.collection_requests.remove(&self.id);
        }
        if queue
            .collection_syncs
            .get(&self.id)
            .is_some_and(|(request, _)| *request == self.request)
        {
            if let Some((_, cancel)) = queue.collection_syncs.remove(&self.id) {
                cancel.cancel();
            }
        }
    }
}
