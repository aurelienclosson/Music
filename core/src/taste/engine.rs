//! Thread-safe [`TasteEngine`] facade managing implicit listening signals, live session state,
//! atomic persistence (`taste.json`), Smart Flow ranking, search re-ranking, and local shelves.
//!
//! Enforces strict linearizability between `record_signal` and `reset_and_delete` (so an account
//! switch or sign-out wipe can never be overwritten by a racing write) while keeping all ranking
//! paths strictly read-only in memory (`< 1 ms` on 500-track playlists).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::catalog::model::{Entry, Kind, SearchResults};

use super::scoring::{
    apply_diversity_order, daypart_context_score, hash_to_unit_f32, mix64, score_all_candidates,
    score_search_song, SessionState, DIVERSITY_LOOKAHEAD, PIVOT_AVOID_ARTIST_PENALTY,
    PIVOT_FAST_SKIP_THRESHOLD,
};
use super::storage::{
    delete_profile_file, load_profile, save_profile, ArtistStats, TasteProfile, TrackStats,
    MIN_SIGNALS_FOR_SHELF,
};
use super::{
    extract_artist_keys, normalize_key, now_unix_secs, primary_artist_key, ListeningContext,
    ScoredTrack, TasteSignal, TasteSignalKind, TasteSummary, TasteTrackCandidate,
};

struct EngineInner {
    profile: TasteProfile,
    session: SessionState,
    storage_path: Option<PathBuf>,
}

/// Thread-safe, pure-Rust on-device taste and Smart Flow recommendation engine.
pub struct TasteEngine {
    inner: RwLock<EngineInner>,
}

impl TasteEngine {
    /// Opens a persistent [`TasteEngine`] backed by `storage_path` (typically `Seaow/Music/taste.json`).
    pub fn open(storage_path: PathBuf) -> Self {
        let profile = load_profile(&storage_path);
        Self {
            inner: RwLock::new(EngineInner {
                profile,
                session: SessionState::default(),
                storage_path: Some(storage_path),
            }),
        }
    }

    /// Creates an ephemeral in-memory [`TasteEngine`] with no disk persistence (ideal for unit tests).
    pub fn in_memory() -> Self {
        Self {
            inner: RwLock::new(EngineInner {
                profile: TasteProfile::default(),
                session: SessionState::default(),
                storage_path: None,
            }),
        }
    }

    /// Returns the configured persistence file path, if any.
    pub fn storage_path(&self) -> Option<PathBuf> {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        guard.storage_path.clone()
    }

    /// Returns lightweight counters summarizing learned history and live session pivot status.
    pub fn summary(&self) -> TasteSummary {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        TasteSummary {
            total_signals: guard.profile.total_signals,
            tracked_songs: guard.profile.tracks.len(),
            tracked_artists: guard.profile.artists.len(),
            consecutive_fast_skips: guard.session.consecutive_fast_skips,
            session_pivot_active: guard.session.session_pivot_active,
        }
    }

    /// Returns a cloned copy of persisted stats for `track_id`, if recorded.
    pub fn track_stats(&self, track_id: &str) -> Option<TrackStats> {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        guard.profile.tracks.get(track_id).cloned()
    }

    /// Returns a cloned copy of persisted stats for `artist`, if recorded.
    pub fn artist_stats(&self, artist: &str) -> Option<ArtistStats> {
        let key = primary_artist_key(artist);
        if key.is_empty() {
            return None;
        }
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        guard.profile.artists.get(&key).cloned()
    }

    /// Records a single implicit listening signal, updates live session & Markov state, enforces
    /// LRU bounds, and atomically persists `taste.json` when disk storage is configured.
    pub fn record_signal(&self, signal: TasteSignal) -> Result<(), String> {
        let track_id = signal.track.id.trim().to_owned();
        if track_id.is_empty() {
            return Err("invalid track id: must not be empty".into());
        }

        let ctx = ListeningContext::new(signal.context.hour_of_day, signal.context.car_or_bluetooth);
        let dp = ctx.daypart().index();
        let now_ts = signal.timestamp_secs.unwrap_or_else(now_unix_secs);
        let artist_keys = extract_artist_keys(&signal.track.artist);
        let primary_artist = artist_keys.first().cloned().unwrap_or_default();
        let album_key = normalize_key(&signal.track.album);

        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let EngineInner {
            profile,
            session,
            storage_path,
        } = &mut *guard;

        profile.total_signals = profile.total_signals.saturating_add(1);
        profile.event_seq = profile.event_seq.saturating_add(1);
        let seq = profile.event_seq;

        // Reinforce Markov transition from previous completed track before updating session pointer.
        if signal.kind == TasteSignalKind::Completed {
            if let Some(prev_track_id) = session.last_completed_track_id.clone() {
                if prev_track_id != track_id {
                    if let Some(prev_stats) = profile.tracks.get_mut(&prev_track_id) {
                        prev_stats.reinforce_transition(&track_id, 1.0, now_ts);
                    }
                }
            }
            if !primary_artist.is_empty() {
                if let Some(prev_artist) = session.last_completed_artist.clone() {
                    if prev_artist != primary_artist {
                        if let Some(prev_artist_stats) = profile.artists.get_mut(&prev_artist) {
                            prev_artist_stats.reinforce_related(&primary_artist, 0.5, now_ts);
                        }
                    }
                }
            }
        }

        // Update track statistics.
        let t_stats = profile.tracks.entry(track_id.clone()).or_default();
        t_stats.merge_metadata(&signal.track);
        t_stats.last_event_ts = now_ts;
        t_stats.last_event_seq = seq;
        apply_track_signal(t_stats, signal.kind, dp, ctx.car_or_bluetooth, now_ts);

        // Update artist statistics for each credited artist.
        for (idx, a_key) in artist_keys.iter().enumerate() {
            let weight_scale = if idx == 0 { 1.0 } else { 0.6 };
            let a_stats = profile.artists.entry(a_key.clone()).or_default();
            if idx == 0 && !signal.track.artist.trim().is_empty() {
                a_stats.display_name = signal.track.artist.clone();
            } else if a_stats.display_name.is_empty() {
                a_stats.display_name = a_key.clone();
            }
            a_stats.last_event_ts = now_ts;
            a_stats.last_event_seq = seq;
            apply_artist_signal(a_stats, signal.kind, dp, ctx.car_or_bluetooth, weight_scale);
        }

        // Update live session state machine.
        update_session_state(
            session,
            signal.kind,
            &track_id,
            &primary_artist,
            &artist_keys,
            &album_key,
        );

        profile.enforce_limits();

        if let Some(path) = storage_path.as_deref() {
            save_profile(path, profile)?;
        }
        Ok(())
    }

    /// Ranks `candidates` for Smart Flow shuffle playback, applying contextual bandit scoring,
    /// Markov flow, Anti-15-Skips Session Pivot, recency cooldowns, exploration jitter, and
    /// back-to-back artist spacing.
    pub fn rank_shuffle_queue(
        &self,
        candidates: &[TasteTrackCandidate],
        current_track_id: Option<&str>,
        recent_ids: &[String],
        ctx: ListeningContext,
    ) -> Vec<TasteTrackCandidate> {
        if candidates.is_empty() {
            return Vec::new();
        }
        let ctx = ListeningContext::new(ctx.hour_of_day, ctx.car_or_bluetooth);
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let now_ts = now_unix_secs();
        let scored = score_all_candidates(
            &guard.profile,
            &guard.session,
            candidates,
            current_track_id,
            recent_ids,
            ctx,
            now_ts,
        );
        apply_diversity_order(scored)
            .into_iter()
            .map(|item| candidates[item.orig_idx].clone())
            .collect()
    }

    /// Same as [`Self::rank_shuffle_queue`], returning numeric scores and active pivot flag.
    pub fn rank_shuffle_queue_scored(
        &self,
        candidates: &[TasteTrackCandidate],
        current_track_id: Option<&str>,
        recent_ids: &[String],
        ctx: ListeningContext,
    ) -> Vec<ScoredTrack> {
        if candidates.is_empty() {
            return Vec::new();
        }
        let ctx = ListeningContext::new(ctx.hour_of_day, ctx.car_or_bluetooth);
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let now_ts = now_unix_secs();
        let pivot_active = guard.session.session_pivot_active;
        let scored = score_all_candidates(
            &guard.profile,
            &guard.session,
            candidates,
            current_track_id,
            recent_ids,
            ctx,
            now_ts,
        );
        apply_diversity_order(scored)
            .into_iter()
            .map(|item| ScoredTrack {
                track: candidates[item.orig_idx].clone(),
                score: item.score,
                pivot_active,
            })
            .collect()
    }

    /// Picks the single best next Smart Flow track from `candidates`.
    pub fn pick_next_smart_track(
        &self,
        candidates: &[TasteTrackCandidate],
        current_track_id: Option<&str>,
        recent_ids: &[String],
        ctx: ListeningContext,
    ) -> Option<TasteTrackCandidate> {
        if candidates.is_empty() {
            return None;
        }
        let ctx = ListeningContext::new(ctx.hour_of_day, ctx.car_or_bluetooth);
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let now_ts = now_unix_secs();
        let scored = score_all_candidates(
            &guard.profile,
            &guard.session,
            candidates,
            current_track_id,
            recent_ids,
            ctx,
            now_ts,
        );
        scored
            .into_iter()
            .min_by(|a, b| {
                b.score
                    .total_cmp(&a.score)
                    .then_with(|| a.orig_idx.cmp(&b.orig_idx))
            })
            .map(|entry| candidates[entry.orig_idx].clone())
    }

    /// Non-destructively re-ranks `Kind::Track` entries inside `results` using learned local taste.
    ///
    /// Preserves `results.top`, every non-song entry's exact slot, and 100% of returned tracks.
    pub fn rerank_search_results(
        &self,
        results: SearchResults,
        ctx: ListeningContext,
    ) -> SearchResults {
        self.rerank_search_results_for_query(results, None, ctx)
    }

    /// Non-destructively re-ranks `Kind::Track` entries inside `results` while keeping exact
    /// matches for `query` (title or artist) firmly prioritized at the top.
    pub fn rerank_search_results_for_query(
        &self,
        mut results: SearchResults,
        query: Option<&str>,
        ctx: ListeningContext,
    ) -> SearchResults {
        if results.entries.len() <= 1 {
            return results;
        }
        let ctx = ListeningContext::new(ctx.hour_of_day, ctx.car_or_bluetooth);
        let dp = ctx.daypart().index();
        let norm_query = query.map(normalize_key).filter(|q| !q.is_empty());

        let song_slots: Vec<usize> = results
            .entries
            .iter()
            .enumerate()
            .filter_map(|(idx, e)| (e.kind == Kind::Track).then_some(idx))
            .collect();
        if song_slots.len() <= 1 {
            return results;
        }

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        if guard.profile.total_signals == 0 {
            return results;
        }

        let mut ranked_songs: Vec<(usize, f32)> = song_slots
            .iter()
            .enumerate()
            .map(|(song_rank, &entry_idx)| {
                let entry = &results.entries[entry_idx];
                let score = score_search_song(
                    &guard.profile,
                    entry,
                    song_rank,
                    norm_query.as_deref(),
                    dp,
                    ctx.car_or_bluetooth,
                );
                (entry_idx, score)
            })
            .collect();

        ranked_songs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut extracted: Vec<Option<Entry>> = results.entries.into_iter().map(Some).collect();
        let mut reordered_songs: Vec<Entry> = Vec::with_capacity(song_slots.len());
        for (orig_idx, _) in ranked_songs {
            if let Some(entry) = extracted[orig_idx].take() {
                reordered_songs.push(entry);
            }
        }
        for (slot_idx, entry) in song_slots.into_iter().zip(reordered_songs) {
            extracted[slot_idx] = Some(entry);
        }
        results.entries = extracted.into_iter().flatten().collect();
        results
    }

    /// Builds up to `limit` locally known tracks best suited for the current daypart & history.
    ///
    /// Returns an empty list on cold start (`total_signals < 3`).
    pub fn build_for_you_now(
        &self,
        limit: usize,
        ctx: ListeningContext,
    ) -> Vec<TasteTrackCandidate> {
        if limit == 0 {
            return Vec::new();
        }
        let ctx = ListeningContext::new(ctx.hour_of_day, ctx.car_or_bluetooth);
        let dp = ctx.daypart().index();
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let profile = &guard.profile;
        let session = &guard.session;

        if profile.total_signals < MIN_SIGNALS_FOR_SHELF || profile.tracks.is_empty() {
            return Vec::new();
        }

        let base_seed = mix64(
            profile
                .total_signals
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ u64::from(ctx.hour_of_day)
                ^ if ctx.car_or_bluetooth { 0xA5A5 } else { 0 },
        );

        let mut scored: Vec<(String, String, f32)> = Vec::new();
        for (id, stats) in &profile.tracks {
            if id.is_empty() || stats.title.trim().is_empty() {
                continue;
            }
            if stats.pos_score <= 0.0
                || stats.is_chronically_skipped()
                || (stats.neg_score > stats.pos_score && stats.likes == 0)
                || session.session_avoid_tracks.contains(id)
            {
                continue;
            }

            let artist_key = primary_artist_key(&stats.artist);
            let a_stats = (!artist_key.is_empty())
                .then(|| profile.artists.get(&artist_key))
                .flatten();

            let mut score = (stats.bayesian_affinity() - 0.5) * 2.2
                + 0.25 * (1.0 + stats.pos_score).ln();
            if let Some(a) = a_stats {
                score += (a.bayesian_affinity() - 0.5) * 1.0;
            }

            score += daypart_context_score(&stats.daypart_pos, &stats.daypart_neg, dp, 1.8, 1.5);
            if let Some(a) = a_stats {
                score += daypart_context_score(&a.daypart_pos, &a.daypart_neg, dp, 0.7, 0.5);
            }

            if ctx.car_or_bluetooth {
                let car_b = (stats.car_pos + 0.5) / (stats.car_pos + stats.car_neg + 1.0);
                score += (car_b - 0.5) * 0.9;
                if let Some(a) = a_stats {
                    let a_car = (a.car_pos + 0.5) / (a.car_pos + a.car_neg + 1.0);
                    score += (a_car - 0.5) * 0.4;
                }
            }

            if session.session_pivot_active
                && !artist_key.is_empty()
                && session.session_avoid_artists.contains(&artist_key)
            {
                score += PIVOT_AVOID_ARTIST_PENALTY;
            }

            let jitter = (hash_to_unit_f32(base_seed, id) - 0.5) * 0.20;
            score += jitter;
            scored.push((id.clone(), artist_key, score));
        }

        scored.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

        let mut artist_counts: HashMap<String, u32> = HashMap::new();
        let mut chosen: Vec<TasteTrackCandidate> = Vec::with_capacity(limit.min(scored.len()));
        let mut used = vec![false; scored.len()];
        let mut head = 0usize;

        while chosen.len() < limit {
            while head < scored.len() && used[head] {
                head += 1;
            }
            if head >= scored.len() {
                break;
            }
            let mut best_idx = head;
            let mut best_eff = f32::NEG_INFINITY;
            let mut inspected = 0usize;
            let mut cursor = head;
            while cursor < scored.len() && inspected < DIVERSITY_LOOKAHEAD {
                if !used[cursor] {
                    let (_, ref a_key, base_score) = scored[cursor];
                    let rep = if a_key.is_empty() {
                        0
                    } else {
                        *artist_counts.get(a_key).unwrap_or(&0)
                    };
                    let eff = base_score - 0.9 * (rep as f32);
                    if eff > best_eff {
                        best_eff = eff;
                        best_idx = cursor;
                    }
                    inspected += 1;
                }
                cursor += 1;
            }
            used[best_idx] = true;
            let (ref id, ref a_key, _) = scored[best_idx];
            if !a_key.is_empty() {
                *artist_counts.entry(a_key.clone()).or_insert(0) += 1;
            }
            if let Some(stats) = profile.tracks.get(id) {
                chosen.push(stats.to_candidate(id));
            }
        }

        chosen
    }

    /// Clears all learned preferences and live session memory and deletes `taste.json` from disk.
    pub fn reset_and_delete(&self) -> Result<(), String> {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.profile = TasteProfile::default();
        guard.session = SessionState::default();
        if let Some(path) = guard.storage_path.as_deref() {
            delete_profile_file(path)?;
        }
        Ok(())
    }

    /// Persists the current profile snapshot immediately to `path`.
    pub fn flush_to(&self, path: &Path) -> Result<(), String> {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        save_profile(path, &guard.profile)
    }
}

fn apply_track_signal(
    t_stats: &mut TrackStats,
    kind: TasteSignalKind,
    dp: usize,
    car_or_bluetooth: bool,
    now_ts: u64,
) {
    match kind {
        TasteSignalKind::Completed => {
            t_stats.pos_score += 1.2;
            t_stats.completions = t_stats.completions.saturating_add(1);
            t_stats.daypart_pos[dp] += 1.2;
            if car_or_bluetooth {
                t_stats.car_pos += 1.2;
            }
            t_stats.last_completed_ts = now_ts;
        }
        TasteSignalKind::Replayed => {
            t_stats.pos_score += 1.6;
            t_stats.replays = t_stats.replays.saturating_add(1);
            t_stats.daypart_pos[dp] += 1.6;
            if car_or_bluetooth {
                t_stats.car_pos += 1.6;
            }
            t_stats.last_completed_ts = now_ts;
        }
        TasteSignalKind::Liked => {
            t_stats.pos_score += 2.0;
            t_stats.likes = t_stats.likes.saturating_add(1);
            t_stats.daypart_pos[dp] += 1.5;
            if car_or_bluetooth {
                t_stats.car_pos += 1.0;
            }
        }
        TasteSignalKind::ManualSearchPick => {
            t_stats.pos_score += 2.5;
            t_stats.manual_picks = t_stats.manual_picks.saturating_add(1);
            t_stats.daypart_pos[dp] += 2.0;
            if car_or_bluetooth {
                t_stats.car_pos += 1.5;
            }
        }
        TasteSignalKind::FastSkip => {
            t_stats.neg_score += 1.5;
            t_stats.fast_skips = t_stats.fast_skips.saturating_add(1);
            t_stats.daypart_neg[dp] += 1.5;
            if car_or_bluetooth {
                t_stats.car_neg += 1.0;
            }
        }
        TasteSignalKind::LateSkip => {
            t_stats.pos_score += 0.3;
            t_stats.late_skips = t_stats.late_skips.saturating_add(1);
            t_stats.daypart_pos[dp] += 0.3;
            if car_or_bluetooth {
                t_stats.car_pos += 0.2;
            }
        }
    }
}

fn apply_artist_signal(
    a_stats: &mut ArtistStats,
    kind: TasteSignalKind,
    dp: usize,
    car_or_bluetooth: bool,
    scale: f32,
) {
    match kind {
        TasteSignalKind::Completed => {
            a_stats.pos_score += 0.5 * scale;
            a_stats.completions = a_stats.completions.saturating_add(1);
            a_stats.daypart_pos[dp] += 0.5 * scale;
            if car_or_bluetooth {
                a_stats.car_pos += 0.5 * scale;
            }
        }
        TasteSignalKind::Replayed => {
            a_stats.pos_score += 0.6 * scale;
            a_stats.daypart_pos[dp] += 0.6 * scale;
            if car_or_bluetooth {
                a_stats.car_pos += 0.6 * scale;
            }
        }
        TasteSignalKind::Liked => {
            a_stats.pos_score += 0.8 * scale;
            a_stats.daypart_pos[dp] += 0.6 * scale;
            if car_or_bluetooth {
                a_stats.car_pos += 0.5 * scale;
            }
        }
        TasteSignalKind::ManualSearchPick => {
            a_stats.pos_score += 1.0 * scale;
            a_stats.daypart_pos[dp] += 0.8 * scale;
            if car_or_bluetooth {
                a_stats.car_pos += 0.6 * scale;
            }
        }
        TasteSignalKind::FastSkip => {
            a_stats.neg_score += 0.7 * scale;
            a_stats.fast_skips = a_stats.fast_skips.saturating_add(1);
            a_stats.daypart_neg[dp] += 0.7 * scale;
            if car_or_bluetooth {
                a_stats.car_neg += 0.5 * scale;
            }
        }
        TasteSignalKind::LateSkip => {
            a_stats.pos_score += 0.15 * scale;
            a_stats.daypart_pos[dp] += 0.15 * scale;
        }
    }
}

fn update_session_state(
    session: &mut SessionState,
    kind: TasteSignalKind,
    track_id: &str,
    primary_artist: &str,
    artist_keys: &[String],
    album_key: &str,
) {
    match kind {
        TasteSignalKind::Completed | TasteSignalKind::Replayed => {
            session.consecutive_fast_skips = 0;
            session.session_pivot_active = false;
            session.session_avoid_tracks.remove(track_id);
            for key in artist_keys {
                session.session_avoid_artists.remove(key);
            }
            if !album_key.is_empty() {
                session.session_avoid_albums.remove(album_key);
            }
            session.last_completed_track_id = Some(track_id.to_owned());
            if !primary_artist.is_empty() {
                session.last_completed_artist = Some(primary_artist.to_owned());
            }
        }
        TasteSignalKind::Liked => {
            session.consecutive_fast_skips = 0;
            session.session_pivot_active = false;
            session.session_avoid_tracks.remove(track_id);
            for key in artist_keys {
                session.session_avoid_artists.remove(key);
            }
        }
        TasteSignalKind::ManualSearchPick => {
            session.consecutive_fast_skips = 0;
            session.session_pivot_active = false;
            session.session_avoid_tracks.remove(track_id);
            for key in artist_keys {
                session.session_avoid_artists.remove(key);
            }
            if !album_key.is_empty() {
                session.session_avoid_albums.remove(album_key);
            }
            session.session_anchor_track_id = Some(track_id.to_owned());
            session.session_anchor_artist =
                (!primary_artist.is_empty()).then(|| primary_artist.to_owned());
            session.last_completed_track_id = Some(track_id.to_owned());
            if !primary_artist.is_empty() {
                session.last_completed_artist = Some(primary_artist.to_owned());
            }
        }
        TasteSignalKind::FastSkip => {
            session.consecutive_fast_skips = session.consecutive_fast_skips.saturating_add(1);
            session.session_avoid_tracks.insert(track_id.to_owned());
            for key in artist_keys {
                session.session_avoid_artists.insert(key.clone());
            }
            if !album_key.is_empty() {
                session.session_avoid_albums.insert(album_key.to_owned());
            }
            if session
                .session_anchor_artist
                .as_deref()
                .is_some_and(|a| artist_keys.iter().any(|k| k == a))
            {
                session.session_anchor_track_id = None;
                session.session_anchor_artist = None;
            }
            if session.consecutive_fast_skips >= PIVOT_FAST_SKIP_THRESHOLD {
                session.session_pivot_active = true;
            }
        }
        TasteSignalKind::LateSkip => {
            session.consecutive_fast_skips = 0;
            session.session_pivot_active = false;
            session.session_avoid_tracks.remove(track_id);
        }
    }
}
