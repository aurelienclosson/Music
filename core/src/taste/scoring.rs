//! Pure in-memory contextual Smart Flow scoring, Anti-15-Skips Session Pivot, search re-ranking,
//! and greedy artist-diversity spacing.
//!
//! All routines in this module operate exclusively on borrowed in-memory snapshots with zero I/O
//! and bounded `O(N log N)` / `O(N * K)` complexity (`< 1 ms` on 500-track playlists).

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use crate::catalog::model::Entry;

use super::storage::{MarkovEdge, TasteProfile};
use super::{
    extract_artist_keys, normalize_key, primary_artist_key, ListeningContext,
    TasteTrackCandidate,
};

/// Fast non-cryptographic FNV-1a hasher used strictly for ephemeral per-call scoring caches.
#[derive(Default)]
pub(crate) struct FnvHasher(u64);

impl Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325u64
        } else {
            self.0
        };
        let mut i = 0;
        while i < bytes.len() {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }
        self.0 = h;
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FnvHasher>>;
pub(crate) type FastSet<T> = HashSet<T, BuildHasherDefault<FnvHasher>>;

/// Number of consecutive fast skips required to trigger Anti-15-Skips Session Pivot Mode.
pub(crate) const PIVOT_FAST_SKIP_THRESHOLD: u32 = 2;

/// Penalty applied to every artist skipped in the current session when Session Pivot Mode is active.
pub(crate) const PIVOT_AVOID_ARTIST_PENALTY: f32 = -4.0;

/// Lookahead window used by the O(N) greedy diversity pass to eliminate back-to-back artist clumps.
pub(crate) const DIVERSITY_LOOKAHEAD: usize = 16;

/// Seconds in 7 days, used to recognize forgotten positive gems eligible for exploration resurfacing.
const FORGOTTEN_GEM_AGE_SECS: u64 = 7 * 24 * 3600;

/// Ephemeral session state (never written to disk; cleared on restart, sign-out, or account switch).
#[derive(Debug, Default)]
pub(crate) struct SessionState {
    pub(crate) consecutive_fast_skips: u32,
    pub(crate) session_pivot_active: bool,
    pub(crate) last_completed_track_id: Option<String>,
    pub(crate) last_completed_artist: Option<String>,
    pub(crate) session_anchor_track_id: Option<String>,
    pub(crate) session_anchor_artist: Option<String>,
    pub(crate) session_avoid_tracks: FastSet<String>,
    pub(crate) session_avoid_artists: FastSet<String>,
    pub(crate) session_avoid_albums: FastSet<String>,
}

/// Compact intermediate score entry avoiding candidate clones until final output assembly.
#[derive(Clone, Copy)]
pub(crate) struct ScoredIndex {
    pub(crate) orig_idx: usize,
    pub(crate) artist_group: u32,
    pub(crate) score: f32,
}

/// Precomputed per-unique-artist scoring terms cached across all tracks by that artist.
#[derive(Clone, Copy)]
struct ArtistPrecomputed {
    group_id: u32,
    avoided: bool,
    base_score: f32,
}

/// Computes contextual Smart Flow scores for every track in `candidates`.
pub(crate) fn score_all_candidates(
    profile: &TasteProfile,
    session: &SessionState,
    candidates: &[TasteTrackCandidate],
    current_track_id: Option<&str>,
    recent_ids: &[String],
    ctx: ListeningContext,
    now_ts: u64,
) -> Vec<ScoredIndex> {
    let dp = ctx.daypart().index();
    let pivot_active = session.session_pivot_active
        || session.consecutive_fast_skips >= PIVOT_FAST_SKIP_THRESHOLD;

    let recent_set: Option<FastSet<&str>> = if recent_ids.len() > 16 {
        let mut s = FastSet::with_capacity_and_hasher(recent_ids.len(), Default::default());
        for r in recent_ids {
            s.insert(r.as_str());
        }
        Some(s)
    } else {
        None
    };
    let has_recent = !recent_ids.is_empty();
    let has_avoid_tracks = !session.session_avoid_tracks.is_empty();
    let has_avoid_artists = !session.session_avoid_artists.is_empty();
    let has_avoid_albums = !session.session_avoid_albums.is_empty();

    // Resolve current artist key once (from candidates or persisted profile).
    let current_artist_key: String = current_track_id
        .and_then(|cid| {
            candidates
                .iter()
                .find(|c| c.id == cid)
                .map(|c| primary_artist_key(&c.artist))
                .filter(|k| !k.is_empty())
                .or_else(|| {
                    profile
                        .tracks
                        .get(cid)
                        .map(|t| primary_artist_key(&t.artist))
                        .filter(|k| !k.is_empty())
                })
        })
        .unwrap_or_default();

    // Pre-resolve Markov transition source slices outside the inner candidate loop.
    let flow_source_id = current_track_id.or(session.last_completed_track_id.as_deref());
    let flow_edges: &[MarkovEdge] = if pivot_active {
        &[]
    } else {
        flow_source_id
            .filter(|id| !session.session_avoid_tracks.contains(*id))
            .and_then(|id| profile.tracks.get(id))
            .map_or(&[], |t| t.transitions.as_slice())
    };
    let artist_flow_edges: &[MarkovEdge] = if pivot_active
        || current_artist_key.is_empty()
        || session.session_avoid_artists.contains(&current_artist_key)
    {
        &[]
    } else {
        profile
            .artists
            .get(&current_artist_key)
            .map_or(&[], |a| a.related_artists.as_slice())
    };

    let anchor_track_edges: &[MarkovEdge] = if pivot_active {
        &[]
    } else {
        session
            .session_anchor_track_id
            .as_deref()
            .and_then(|id| profile.tracks.get(id))
            .map_or(&[], |t| t.transitions.as_slice())
    };
    let anchor_artist_edges: &[MarkovEdge] = if pivot_active {
        &[]
    } else {
        session
            .session_anchor_artist
            .as_deref()
            .and_then(|k| profile.artists.get(k))
            .map_or(&[], |a| a.related_artists.as_slice())
    };

    // During Pivot Mode, collect artists closely adjacent to avoided artists so truly distinct
    // contrasting clusters receive an extra lift.
    let avoided_neighbors: FastSet<&str> = if pivot_active && has_avoid_artists {
        let mut set = FastSet::default();
        for avoided in &session.session_avoid_artists {
            if let Some(a_stats) = profile.artists.get(avoided) {
                for edge in &a_stats.related_artists {
                    set.insert(edge.to_id.as_str());
                }
            }
        }
        set
    } else {
        FastSet::default()
    };

    // Deterministic seed combining profile state, context, and current track position.
    let mut base_seed = mix64(
        profile
            .total_signals
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ u64::from(session.consecutive_fast_skips).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (u64::from(ctx.hour_of_day) << 8)
            ^ u64::from(ctx.car_or_bluetooth)
            ^ (recent_ids.len() as u64).wrapping_mul(0x94D0_49BB_1331_11EB),
    );
    if let Some(cid) = current_track_id {
        base_seed = mix64(base_seed ^ fnv1a_64(cid.as_bytes()));
    }

    // Cache all artist-level lookups and scoring per unique raw artist string.
    let mut artist_cache: FastMap<&str, ArtistPrecomputed> =
        FastMap::with_capacity_and_hasher(candidates.len().min(64), Default::default());
    let mut norm_group_ids: FastMap<String, u32> =
        FastMap::with_capacity_and_hasher(candidates.len().min(64), Default::default());
    let mut next_group_id: u32 = 1;
    let mut out = Vec::with_capacity(candidates.len());

    let has_tracks_profile = !profile.tracks.is_empty();
    let has_flow_edges = !flow_edges.is_empty();
    let has_anchor_track_edges = !anchor_track_edges.is_empty();

    for (orig_idx, cand) in candidates.iter().enumerate() {
        let artist_pre = if cand.artist.is_empty() {
            ArtistPrecomputed {
                group_id: 0,
                avoided: false,
                base_score: 0.0,
            }
        } else if let Some(&cached) = artist_cache.get(cand.artist.as_str()) {
            cached
        } else {
            let p_artist = primary_artist_key(&cand.artist);
            let computed = if p_artist.is_empty() {
                ArtistPrecomputed {
                    group_id: 0,
                    avoided: false,
                    base_score: 0.0,
                }
            } else {
                let a_stats = profile.artists.get(&p_artist);
                let mut a_score = 0.0f32;
                if let Some(a) = a_stats {
                    a_score += (a.bayesian_affinity() - 0.5) * 1.5;
                    a_score += daypart_context_score(&a.daypart_pos, &a.daypart_neg, dp, 0.7, 0.4);
                    if ctx.car_or_bluetooth {
                        let car_b = (a.car_pos + 0.5) / (a.car_pos + a.car_neg + 1.0);
                        a_score += (car_b - 0.5) * 0.4;
                    }
                }
                if !pivot_active {
                    let a_flow_w = lookup_edge_weight(artist_flow_edges, &p_artist);
                    if a_flow_w > 0.0 {
                        a_score += 0.6 * (a_flow_w / (a_flow_w + 1.5));
                    }
                    if session.session_anchor_artist.as_deref() == Some(p_artist.as_str())
                        && p_artist != current_artist_key
                    {
                        a_score += 0.75;
                    }
                    let anchor_a_w = lookup_edge_weight(anchor_artist_edges, &p_artist);
                    if anchor_a_w > 0.0 {
                        a_score += 0.65 * (anchor_a_w / (anchor_a_w + 1.5));
                    }
                }
                if !current_artist_key.is_empty() && p_artist == current_artist_key {
                    a_score -= 1.6;
                }

                let avoided = has_avoid_artists
                    && (session.session_avoid_artists.contains(&p_artist)
                        || (cand.artist.contains(',')
                            && extract_artist_keys(&cand.artist)
                                .iter()
                                .any(|k| session.session_avoid_artists.contains(k))));

                if pivot_active {
                    if avoided {
                        a_score += PIVOT_AVOID_ARTIST_PENALTY;
                    } else {
                        if !avoided_neighbors.contains(p_artist.as_str()) {
                            a_score += 0.45;
                        }
                        if let Some(a) = a_stats {
                            let a_dp_pos = a.daypart_pos[dp];
                            if a_dp_pos > 0.0 {
                                a_score += 0.6 * (a_dp_pos / (a_dp_pos + 1.5));
                            }
                        }
                    }
                } else if avoided {
                    a_score -= 1.5;
                }

                let group_id = if let Some(&gid) = norm_group_ids.get(&p_artist) {
                    gid
                } else {
                    let gid = next_group_id;
                    next_group_id = next_group_id.saturating_add(1);
                    norm_group_ids.insert(p_artist, gid);
                    gid
                };

                ArtistPrecomputed {
                    group_id,
                    avoided,
                    base_score: a_score,
                }
            };
            artist_cache.insert(cand.artist.as_str(), computed);
            computed
        };

        let t_stats = has_tracks_profile
            .then(|| profile.tracks.get(&cand.id))
            .flatten();

        let mut score = artist_pre.base_score;

        // (a) Smoothed Bayesian track affinity + daypart + car/BT context.
        if let Some(t) = t_stats {
            score += (t.bayesian_affinity() - 0.5) * 2.4;
            let mag = 0.25 * (1.0 + t.pos_score).ln() - 0.30 * (1.0 + t.neg_score).ln();
            score += mag.clamp(-0.8, 0.8);
            if t.is_chronically_skipped() {
                score -= 1.2;
            }
            score += daypart_context_score(&t.daypart_pos, &t.daypart_neg, dp, 1.4, 1.2);
            if ctx.car_or_bluetooth {
                let car_b = (t.car_pos + 0.5) / (t.car_pos + t.car_neg + 1.0);
                score += (car_b - 0.5) * 0.8;
            }
        }

        // (b) Track-level Markov transitions and live manual-pick anchor.
        if has_flow_edges {
            let flow_w = lookup_edge_weight(flow_edges, &cand.id);
            if flow_w > 0.0 {
                score += 1.6 * (flow_w / (flow_w + 1.5));
            }
        }
        if has_anchor_track_edges {
            let anchor_t_w = lookup_edge_weight(anchor_track_edges, &cand.id);
            if anchor_t_w > 0.0 {
                score += 0.9 * (anchor_t_w / (anchor_t_w + 1.5));
            }
        }

        // (c) Strong recency cooldown penalty.
        let is_recent = has_recent
            && match &recent_set {
                Some(set) => set.contains(cand.id.as_str()),
                None => recent_ids.iter().any(|r| r == &cand.id),
            };
        if current_track_id == Some(cand.id.as_str()) {
            score -= 8.0;
        } else if is_recent {
            score -= 5.0;
        }

        // (d) Track/album session avoidance and Anti-15-Skips contrasting cluster lift.
        let track_avoided = has_avoid_tracks && session.session_avoid_tracks.contains(&cand.id);
        let album_avoided = has_avoid_albums
            && !cand.album.is_empty()
            && session
                .session_avoid_albums
                .contains(&normalize_key(&cand.album));

        if pivot_active {
            if track_avoided {
                score -= 6.0;
            }
            if album_avoided {
                score -= 1.5;
            }
            if !track_avoided && !artist_pre.avoided && !album_avoided {
                score += 1.25;
                if let Some(t) = t_stats {
                    let dp_pos = t.daypart_pos[dp];
                    if dp_pos > 0.0 {
                        score += 1.4 * (dp_pos / (dp_pos + 1.5));
                    }
                }
            }
        } else if track_avoided {
            score -= 3.5;
        }

        // (e) Deterministic-seeded UCB/exploration jitter (~15-20% variation) + forgotten gems.
        if !track_avoided && !(pivot_active && artist_pre.avoided) {
            if let Some(t) = t_stats {
                if t.fast_skips == 0 {
                    let exposures = t.completions + t.late_skips + t.replays;
                    score += 0.35 / (1.0 + exposures as f32).sqrt();
                    if (t.completions > 0 || t.likes > 0)
                        && !is_recent
                        && t.last_event_ts > 0
                        && now_ts.saturating_sub(t.last_event_ts) >= FORGOTTEN_GEM_AGE_SECS
                    {
                        score += 0.25;
                    }
                }
            } else {
                score += 0.35;
            }
        }
        let u01 = hash_to_unit_f32(base_seed, &cand.id);
        score += (u01 - 0.5) * 0.40;

        out.push(ScoredIndex {
            orig_idx,
            artist_group: artist_pre.group_id,
            score,
        });
    }

    out
}

/// Orders scored indices while minimizing back-to-back same-artist placement in `O(N * K)`.
pub(crate) fn apply_diversity_order(mut items: Vec<ScoredIndex>) -> Vec<ScoredIndex> {
    items.sort_unstable_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.orig_idx.cmp(&b.orig_idx))
    });

    let len = items.len();
    let mut used = vec![false; len];
    let mut ordered = Vec::with_capacity(len);
    let mut head = 0usize;
    let mut last_artist_group: u32 = 0;

    for _ in 0..len {
        while head < len && used[head] {
            head += 1;
        }
        // Fast path: items is sorted descending and repeat penalty is <= 0, so whenever the head
        // candidate already has a different artist than the previous track it is strictly optimal.
        let head_item = items[head];
        let best_idx = if last_artist_group == 0 || head_item.artist_group != last_artist_group {
            head
        } else {
            let mut best = head;
            let best_eff = head_item.score - 1.5;
            let mut inspected = 1usize;
            let mut cursor = head + 1;
            while cursor < len && inspected < DIVERSITY_LOOKAHEAD {
                if !used[cursor] {
                    let item = items[cursor];
                    if item.artist_group != last_artist_group {
                        if item.score > best_eff {
                            best = cursor;
                        }
                        break;
                    }
                    inspected += 1;
                }
                cursor += 1;
            }
            best
        };

        used[best_idx] = true;
        let picked = items[best_idx];
        last_artist_group = picked.artist_group;
        ordered.push(picked);
    }

    ordered
}

/// Computes a non-destructive search re-ranking score for one `Kind::Track` search hit.
pub(crate) fn score_search_song(
    profile: &TasteProfile,
    entry: &Entry,
    song_rank: usize,
    norm_query: Option<&str>,
    dp: usize,
    car_or_bluetooth: bool,
) -> f32 {
    // Preserve YouTube Music's own text-match ranking as a gentle monotonic baseline.
    let mut score = -0.18 * (song_rank as f32);

    // Protect exact title or artist text matches so intentional searches stay accurate.
    if let Some(q) = norm_query {
        let norm_title = normalize_key(&entry.title);
        let norm_artist = normalize_key(&entry.artist);
        if norm_title == q || norm_artist == q {
            score += 2.5;
        } else if !norm_title.is_empty() && !norm_artist.is_empty() {
            let combined_a = format!("{norm_artist} {norm_title}");
            let combined_b = format!("{norm_title} {norm_artist}");
            if combined_a == q || combined_b == q {
                score += 2.5;
            } else if norm_title.starts_with(q) || norm_title.contains(q) {
                score += 0.6;
            }
        } else if norm_title.starts_with(q) || norm_title.contains(q) {
            score += 0.6;
        }
    }

    if let Some(t) = profile.tracks.get(&entry.id) {
        if t.is_chronically_skipped() {
            score -= 2.5;
        } else if t.completions > 0 || t.likes > 0 || t.replays > 0 || t.manual_picks > 0 {
            score += 1.2 * ((t.bayesian_affinity() - 0.5) * 2.0);
            let dp_b = (t.daypart_pos[dp] + 0.5) / (t.daypart_pos[dp] + t.daypart_neg[dp] + 1.0);
            score += 0.30 * ((dp_b - 0.5) * 2.0);
            if car_or_bluetooth {
                let car_b = (t.car_pos + 0.5) / (t.car_pos + t.car_neg + 1.0);
                score += 0.15 * ((car_b - 0.5) * 2.0);
            }
        } else if t.neg_score > t.pos_score {
            score += 0.8 * ((t.bayesian_affinity() - 0.5) * 2.0);
        }
    }

    let p_artist = primary_artist_key(&entry.artist);
    if !p_artist.is_empty() {
        if let Some(a) = profile.artists.get(&p_artist) {
            score += 0.45 * ((a.bayesian_affinity() - 0.5) * 2.0);
        }
    }

    score
}

/// Evaluates daypart-specific Bayesian affinity combined with daypart concentration specialty.
pub(crate) fn daypart_context_score(
    daypart_pos: &[f32; 4],
    daypart_neg: &[f32; 4],
    dp: usize,
    bayes_weight: f32,
    specialty_weight: f32,
) -> f32 {
    let dp_pos = daypart_pos[dp];
    let dp_neg = daypart_neg[dp];
    let dp_bayes = (dp_pos + 0.5) / (dp_pos + dp_neg + 1.0);
    let mut score = (dp_bayes - 0.5) * bayes_weight;

    let total_pos: f32 = daypart_pos.iter().sum();
    if total_pos > 0.0 {
        let share = dp_pos / total_pos;
        let confidence = total_pos / (total_pos + 1.0);
        score += (share - 0.25) * specialty_weight * confidence;
    }
    score
}

fn lookup_edge_weight(edges: &[MarkovEdge], target_id: &str) -> f32 {
    edges
        .iter()
        .find(|edge| edge.to_id == target_id)
        .map_or(0.0, |edge| edge.weight)
}

pub(crate) const fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

pub(crate) fn hash_to_unit_f32(seed: u64, key: &str) -> f32 {
    let mixed = mix64(seed ^ fnv1a_64(key.as_bytes()));
    let mantissa = (mixed >> 40) as u32;
    (mantissa as f32) / ((1u32 << 24) as f32)
}
