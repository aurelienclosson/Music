//! Native Rust `oxc_parser` + persistent warm QuickJS-NG YouTube challenge solver facade.
//!
//! Owns [`JsChallengeSolver`], [`SolvedChallenges`], and [`SolverError`], enforcing these
//! architectural and security invariants:
//! - Zero external processes (`deno`, `node`, `yt-dlp`) and zero filesystem or `%LOCALAPPDATA%`
//!   cache writes: every AST extraction, tree-shake, and challenge call runs strictly in RAM.
//! - Native Rust `oxc_parser` extracts YouTube's `sig` / `n` challenge functions and performs
//!   scope-aware transitive tree-shaking via verbatim byte slicing (zero JS codegen).
//! - Each cached player owns a persistent warm QuickJS-NG (`rquickjs`) worker thread with an
//!   isolated `Runtime` + `Context`, compiled `sig` / `n` closures retained in RAM (zero
//!   per-track re-evaluation), 64 MiB heap / 2 MiB stack / 2 s deadline limits, frozen
//!   `globalThis.location = "https://www.youtube.com/watch?v=yt-dlp-wins"`, and zero host
//!   filesystem, network, or OS globals.

use std::collections::HashMap;
#[cfg(feature = "js_solver")]
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, RwLock,
    },
};

use serde::{Deserialize, Serialize};
#[cfg(feature = "js_solver")]
use sha2::{Digest, Sha256};

#[cfg(feature = "js_solver")]
use super::{
    ast_extract::extract_player_scripts,
    sandbox::{PlayerWorker, WorkerInitResult},
};

/// Default maximum number of distinct YouTube player scripts retained warm in memory per solver.
pub const DEFAULT_MAX_CACHED_PLAYERS: usize = 4;

/// Solved YouTube stream protection parameters keyed by original challenge token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolvedChallenges {
    /// Deciphered signature values keyed by raw cipher challenge (`s`).
    pub sig: HashMap<String, String>,
    /// Transformed throttling values keyed by raw `n` query parameter.
    pub n: HashMap<String, String>,
}

/// Errors produced while loading a YouTube player script or solving `sig` / `n` challenges.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolverError {
    /// `seaowcore` was built without the default `js_solver` Cargo feature.
    #[error("Playback stream preparation is unavailable.")]
    EngineDisabled,

    /// Empty `player_id` or empty `player_js` supplied by caller.
    #[error("Unable to prepare playback stream right now.")]
    InvalidInput(String),

    /// `solve` was called for a `player_id` not currently loaded in the cache.
    #[error("Playback session expired. Retrying stream preparation.")]
    UnknownPlayer(String),

    /// The player script failed syntax parsing, AST extraction, or sandbox initialization.
    #[error("Unable to prepare playback stream right now.")]
    InvalidPlayerScript(String),

    /// The player script did not expose the requested `sig` or `n` function.
    #[error("Unable to prepare playback stream right now.")]
    MissingChallengeFunction {
        player_id: String,
        kind: &'static str,
    },

    /// Runtime exception, non-string return value, or resource limit hit during challenge call.
    #[error("Unable to prepare playback stream right now.")]
    ExecutionFailed {
        kind: &'static str,
        reason: String,
    },
}

#[cfg(feature = "js_solver")]
#[derive(Debug)]
struct CachedPlayer {
    code_sha256: [u8; 32],
    preprocessed_js: RwLock<String>,
    has_sig: bool,
    has_n: bool,
    worker: PlayerWorker,
}

#[cfg(feature = "js_solver")]
#[derive(Debug, Default)]
struct PlayerCache {
    order: VecDeque<String>,
    entries: HashMap<String, Arc<CachedPlayer>>,
}

/// Thread-safe (`Send + Sync`) in-process YouTube JavaScript challenge solver.
pub struct JsChallengeSolver {
    max_cached_players: usize,
    #[cfg(feature = "js_solver")]
    cache: RwLock<PlayerCache>,
    #[cfg(feature = "js_solver")]
    preprocess_runs: AtomicU64,
}

impl std::fmt::Debug for JsChallengeSolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JsChallengeSolver")
            .field("available", &Self::is_available())
            .field("max_cached_players", &self.max_cached_players)
            .field("cached_players", &self.cached_player_count())
            .finish()
    }
}

impl Default for JsChallengeSolver {
    fn default() -> Self {
        Self::new()
    }
}

impl JsChallengeSolver {
    /// Creates an in-process challenge solver retaining up to [`DEFAULT_MAX_CACHED_PLAYERS`]
    /// warm QuickJS-NG player runtimes in memory.
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_MAX_CACHED_PLAYERS)
    }

    /// Creates an in-process challenge solver with an explicit maximum player cache capacity
    /// (clamped to at least `1`).
    pub fn with_capacity(max_cached_players: usize) -> Self {
        Self {
            max_cached_players: max_cached_players.max(1),
            #[cfg(feature = "js_solver")]
            cache: RwLock::new(PlayerCache::default()),
            #[cfg(feature = "js_solver")]
            preprocess_runs: AtomicU64::new(0),
        }
    }

    /// Returns `true` when compiled with the `js_solver` (`oxc_parser` + `rquickjs`) feature.
    pub const fn is_available() -> bool {
        cfg!(feature = "js_solver")
    }

    /// Returns whether `player_id` is currently loaded and ready to solve challenges.
    pub fn has_player(&self, player_id: &str) -> bool {
        #[cfg(feature = "js_solver")]
        {
            self.cache
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .entries
                .contains_key(player_id)
        }
        #[cfg(not(feature = "js_solver"))]
        {
            let _ = player_id;
            false
        }
    }

    /// Returns the number of warm player runtimes currently cached in memory.
    pub fn cached_player_count(&self) -> usize {
        #[cfg(feature = "js_solver")]
        {
            self.cache
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .entries
                .len()
        }
        #[cfg(not(feature = "js_solver"))]
        {
            0
        }
    }

    /// Returns how many times AST extraction and warm VM instantiation have executed.
    pub fn preprocess_count(&self) -> u64 {
        #[cfg(feature = "js_solver")]
        {
            self.preprocess_runs.load(Ordering::Relaxed)
        }
        #[cfg(not(feature = "js_solver"))]
        {
            0
        }
    }

    /// Returns a copy of the active extracted JavaScript slice for `player_id`, if loaded.
    pub fn preprocessed_script(&self, player_id: &str) -> Option<String> {
        #[cfg(feature = "js_solver")]
        {
            let entry = self
                .cache
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .entries
                .get(player_id)
                .cloned()?;
            let script = entry
                .preprocessed_js
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            Some(script)
        }
        #[cfg(not(feature = "js_solver"))]
        {
            let _ = player_id;
            None
        }
    }

    /// Evicts and shuts down all cached warm player runtimes from memory.
    pub fn clear(&self) {
        #[cfg(feature = "js_solver")]
        {
            let drained: Vec<Arc<CachedPlayer>> = {
                let mut guard = self.cache.write().unwrap_or_else(|e| e.into_inner());
                guard.order.clear();
                guard.entries.drain().map(|(_, v)| v).collect()
            };
            drop(drained);
        }
    }

    /// Parses and tree-shakes `player_js` via native Rust `oxc_parser`, instantiates a warm
    /// isolated QuickJS-NG worker retaining compiled `sig` / `n` closures, and caches it under
    /// `player_id` (falling back automatically to the raw `H`-filtered slice if needed).
    pub fn load_player(&self, player_id: &str, player_js: &str) -> Result<(), SolverError> {
        #[cfg(not(feature = "js_solver"))]
        {
            let _ = (player_id, player_js);
            Err(SolverError::EngineDisabled)
        }
        #[cfg(feature = "js_solver")]
        {
            let trimmed_id = player_id.trim();
            if trimmed_id.is_empty() {
                return Err(SolverError::InvalidInput("player_id must not be empty".into()));
            }
            if player_js.trim().is_empty() {
                return Err(SolverError::InvalidInput("player_js must not be empty".into()));
            }

            let digest: [u8; 32] = Sha256::digest(player_js.as_bytes()).into();
            {
                let guard = self.cache.read().unwrap_or_else(|e| e.into_inner());
                if guard
                    .entries
                    .get(trimmed_id)
                    .is_some_and(|cached| cached.code_sha256 == digest)
                {
                    return Ok(());
                }
            }

            let extracted = extract_player_scripts(player_js)?;
            let WorkerInitResult {
                worker,
                active_script,
                has_sig,
                has_n,
            } = PlayerWorker::spawn(extracted)?;

            if !has_sig && !has_n {
                return Err(SolverError::InvalidPlayerScript(
                    "failed to instantiate challenge functions".into(),
                ));
            }

            self.preprocess_runs.fetch_add(1, Ordering::Relaxed);

            let new_entry = Arc::new(CachedPlayer {
                code_sha256: digest,
                preprocessed_js: RwLock::new(active_script),
                has_sig,
                has_n,
                worker,
            });

            // Collect displaced entries and drop them strictly outside the write lock.
            let mut evicted_entries = Vec::new();
            {
                let mut guard = self.cache.write().unwrap_or_else(|e| e.into_inner());
                guard.order.retain(|id| id != trimmed_id);
                while guard.order.len() >= self.max_cached_players {
                    if let Some(evicted_id) = guard.order.pop_front() {
                        if let Some(old) = guard.entries.remove(&evicted_id) {
                            evicted_entries.push(old);
                        }
                    }
                }
                guard.order.push_back(trimmed_id.to_owned());
                if let Some(replaced) = guard.entries.insert(trimmed_id.to_owned(), new_entry) {
                    evicted_entries.push(replaced);
                }
            }
            drop(evicted_entries);
            Ok(())
        }
    }

    /// Solves batches of `sig` and `n` challenges for a previously loaded `player_id` on its
    /// persistent warm QuickJS-NG worker with zero script re-evaluation.
    pub fn solve(
        &self,
        player_id: &str,
        sig: &[String],
        n: &[String],
    ) -> Result<SolvedChallenges, SolverError> {
        #[cfg(not(feature = "js_solver"))]
        {
            let _ = (player_id, sig, n);
            Err(SolverError::EngineDisabled)
        }
        #[cfg(feature = "js_solver")]
        {
            let trimmed_id = player_id.trim();
            if trimmed_id.is_empty() {
                return Err(SolverError::InvalidInput("player_id must not be empty".into()));
            }
            let entry = {
                let guard = self.cache.read().unwrap_or_else(|e| e.into_inner());
                guard
                    .entries
                    .get(trimmed_id)
                    .cloned()
                    .ok_or_else(|| SolverError::UnknownPlayer(trimmed_id.to_owned()))?
            };

            if sig.is_empty() && n.is_empty() {
                return Ok(SolvedChallenges::default());
            }
            if !sig.is_empty() && !entry.has_sig {
                return Err(SolverError::MissingChallengeFunction {
                    player_id: trimmed_id.to_owned(),
                    kind: "sig",
                });
            }
            if !n.is_empty() && !entry.has_n {
                return Err(SolverError::MissingChallengeFunction {
                    player_id: trimmed_id.to_owned(),
                    kind: "n",
                });
            }

            let (solved, swapped_script) = entry.worker.solve_batches(trimmed_id, sig, n)?;
            if let Some(raw_script) = swapped_script {
                let mut script_guard = entry
                    .preprocessed_js
                    .write()
                    .unwrap_or_else(|e| e.into_inner());
                *script_guard = raw_script;
            }
            Ok(solved)
        }
    }

    /// Convenience helper solving an optional `(sig, n)` pair for a single format URL.
    pub fn solve_pair(
        &self,
        player_id: &str,
        sig: Option<&str>,
        n: Option<&str>,
    ) -> Result<(Option<String>, Option<String>), SolverError> {
        let sig_in: Vec<String> = sig.into_iter().map(str::to_owned).collect();
        let n_in: Vec<String> = n.into_iter().map(str::to_owned).collect();
        if sig_in.is_empty() && n_in.is_empty() {
            #[cfg(not(feature = "js_solver"))]
            {
                return Err(SolverError::EngineDisabled);
            }
            #[cfg(feature = "js_solver")]
            {
                if !self.has_player(player_id.trim()) {
                    return Err(SolverError::UnknownPlayer(player_id.trim().to_owned()));
                }
                return Ok((None, None));
            }
        }
        let mut solved = self.solve(player_id, &sig_in, &n_in)?;
        let sig_out = match sig {
            Some(s) => Some(solved.sig.remove(s).ok_or_else(|| SolverError::ExecutionFailed {
                kind: "sig",
                reason: "missing solved signature value".into(),
            })?),
            None => None,
        };
        let n_out = match n {
            Some(token) => Some(solved.n.remove(token).ok_or_else(|| {
                SolverError::ExecutionFailed {
                    kind: "n",
                    reason: "missing solved n parameter".into(),
                }
            })?),
            None => None,
        };
        Ok((sig_out, n_out))
    }
}
