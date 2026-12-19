//! Pure-Rust, in-process YouTube/InnerTube JavaScript challenge solver and stream format selector.
//!
//! Eliminates external JavaScript/Python runtime subprocesses (`deno.exe`, `yt-dlp.exe`) and
//! external `%LOCALAPPDATA%` cache directories across Desktop and Mobile targets:
//! - [`bundle`]: Embedded `yt-dlp/ejs` AST extractor (`WEB_SOLVER_LIB`, `WEB_SOLVER_JSC`) and
//!   [`SANDBOX_PREAMBLE`] builder (`web_solver_bundle`).
//! - [`js_solver`]: [`JsChallengeSolver`], [`SolvedChallenges`], and [`SolverError`] executing
//!   preprocessed YouTube player scripts in-process inside isolated `boa_engine::Context` realms
//!   with zero OS, filesystem, or network capabilities.
//! - [`formats`]: Shared InnerTube client failover policy (`WEB_REMIX` <-> `ANDROID_VR`),
//!   bootstrap/iframe config parsers, playability classification, SSRF-safe tracking URL allowlist,
//!   and audio/video bitrate & codec format selectors.
//!
//! Nothing in this module spawns child processes, touches the filesystem, or logs track IDs or
//! signed media stream URLs.

pub mod bundle;
pub mod formats;
pub mod js_solver;
#[cfg(feature = "js_solver")]
mod sandbox;

#[cfg(test)]
mod tests;

pub use bundle::{web_solver_bundle, SANDBOX_PREAMBLE, WEB_SOLVER_JSC, WEB_SOLVER_LIB};
pub use formats::*;
pub use js_solver::{
    JsChallengeSolver, SolvedChallenges, SolverError, DEFAULT_MAX_CACHED_PLAYERS,
};
