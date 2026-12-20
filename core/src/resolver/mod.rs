//! In-process YouTube/InnerTube JavaScript challenge solver and stream format selector.
//!
//! Eliminates external JavaScript/Python runtime subprocesses (`deno.exe`, `yt-dlp.exe`) and
//! external `%LOCALAPPDATA%` cache directories across Desktop and Mobile targets:
//! - `ast_extract` & `ast_match`: Native Rust `oxc_parser` YouTube player AST extractor (`H`, `z`,
//!   `S`, `T`, `V`, `q`, `X`, `B`, `U`, `m`, `J`) with zero JS codegen.
//! - `tree_shake` & `scope_refs`: Scope-aware transitive dependency tree-shaker slicing original
//!   player source bytes directly via `oxc_ast_visit`.
//! - `sandbox` & `sandbox_bootstrap`: Persistent warm QuickJS-NG (`rquickjs`) worker realms with
//!   isolated per-player runtimes, 64 MiB memory / 2 MiB stack / 2 s deadline limits, frozen
//!   `location`, and automatic raw `H`-filtered fallback.
//! - [`js_solver`]: [`JsChallengeSolver`], [`SolvedChallenges`], and [`SolverError`] facade.
//! - [`formats`]: Shared InnerTube client failover policy (`WEB_REMIX` <-> `ANDROID_VR`),
//!   bootstrap/iframe config parsers, playability classification, SSRF-safe tracking URL allowlist,
//!   and audio/video bitrate & codec format selectors.
//!
//! Nothing in this module spawns child processes, touches the filesystem, or logs track IDs or
//! signed media stream URLs.

#[cfg(feature = "js_solver")]
mod ast_extract;
#[cfg(feature = "js_solver")]
mod ast_match;
pub mod formats;
pub mod innertube;
pub mod js_solver;
#[cfg(feature = "js_solver")]
mod sandbox;
#[cfg(feature = "js_solver")]
mod sandbox_bootstrap;
#[cfg(feature = "js_solver")]
mod scope_refs;
#[cfg(feature = "js_solver")]
mod tree_shake;

#[cfg(test)]
mod tests;

pub use formats::*;
pub use innertube::{
    stream_expiry_unix, InnerTubeStreamResolver, ResolvedAudioStream, ResolvedVideoStream,
    StreamAuthProvider,
};
pub use js_solver::{
    JsChallengeSolver, SolvedChallenges, SolverError, DEFAULT_MAX_CACHED_PLAYERS,
};
