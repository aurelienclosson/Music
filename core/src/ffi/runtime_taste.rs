//! UniFFI [`FfiSeaowRuntime`] extension methods exposing the on-device [`crate::taste::TasteEngine`]
//! (`Smart Flow`) to Native Android Kotlin and future Swift clients.
//!
//! Kept in its own focused submodule so `core/src/ffi/runtime.rs` remains cleanly under the
//! repository file-size budget while exporting all `taste_*` methods directly on `FfiSeaowRuntime`.

use crate::catalog::model::SearchResults;
use crate::taste::{ListeningContext, TasteSignal, TasteTrackCandidate};

use super::runtime::FfiSeaowRuntime;
use super::runtime_types::{from_json_str, map_string_err, to_json_string, FfiCoreError};

#[uniffi::export]
impl FfiSeaowRuntime {
    /// Records an implicit listening signal (`TasteSignal` JSON) and atomically persists `taste.json`.
    pub fn taste_record_signal(&self, signal_json: String) -> Result<(), FfiCoreError> {
        let signal: TasteSignal = from_json_str(&signal_json)?;
        self.inner_runtime()
            .taste_record_signal(signal)
            .map_err(map_string_err)
    }

    /// Ranks a JSON array of [`TasteTrackCandidate`] entries using on-device Smart Flow scoring
    /// (Bayesian affinity, Markov flow, daypart/car context, recency cooldown, and Anti-15-Skips
    /// Session Pivot) and returns the reordered JSON array.
    pub fn taste_rank_queue_json(
        &self,
        candidates_json: String,
        current_track_id: Option<String>,
        recent_ids: Vec<String>,
        hour_of_day: u8,
        car_mode: bool,
    ) -> Result<String, FfiCoreError> {
        let candidates: Vec<TasteTrackCandidate> = from_json_str(&candidates_json)?;
        let ctx = ListeningContext::new(hour_of_day, car_mode);
        let ranked = self.inner_runtime().taste_rank_queue(
            &candidates,
            current_track_id.as_deref(),
            &recent_ids,
            ctx,
        );
        to_json_string(&ranked)
    }

    /// Non-destructively re-ranks `Kind::Track` entries inside a [`SearchResults`] JSON payload
    /// according to local listening history and active context.
    pub fn taste_rerank_search_json(
        &self,
        search_json: String,
        hour_of_day: u8,
        car_mode: bool,
    ) -> Result<String, FfiCoreError> {
        let results: SearchResults = from_json_str(&search_json)?;
        let ctx = ListeningContext::new(hour_of_day, car_mode);
        let reranked = self.inner_runtime().taste_rerank_search(results, ctx);
        to_json_string(&reranked)
    }

    /// Builds up to `limit` locally known [`TasteTrackCandidate`] tracks suited for the active
    /// daypart and returns them as a JSON array (empty when fewer than 3 signals exist).
    pub fn taste_for_you_now_json(
        &self,
        limit: u32,
        hour_of_day: u8,
        car_mode: bool,
    ) -> Result<String, FfiCoreError> {
        let ctx = ListeningContext::new(hour_of_day, car_mode);
        let tracks = self
            .inner_runtime()
            .taste_for_you_now(limit as usize, ctx);
        to_json_string(&tracks)
    }

    /// Clears all on-device taste history and deletes `taste.json` from local storage.
    pub fn taste_reset(&self) -> Result<(), FfiCoreError> {
        self.inner_runtime().taste_reset().map_err(map_string_err)
    }
}
