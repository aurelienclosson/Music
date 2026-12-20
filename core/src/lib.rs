//! Pure Rust domain core for Seaow Music (`seaowcore`).
//!
//! Shared across Desktop (Windows / Linux), Android, and future native targets with zero Tauri,
//! WebView, or OS windowing dependencies:
//! - [`audio`]: 10-band equalizer, loudness normalization, crossfade, and streaming quality models.
//! - [`catalog`]: YouTube Music domain types and JSON response parsers.
//! - [`connect`]: Seaow Connect & Listen Together protocol domain boundary.
//! - [`library`]: Private owner-only filesystem helpers and cross-platform `Seaow/Music` paths.
//! - [`offline`]: Authenticated `.seao` v2 AEAD offline container cryptography and byte-range access.
//! - [`resolver`]: Pure-Rust in-process YouTube/InnerTube JS challenge solver and stream format selector.
//! - [`runtime`]: Unified headless [`runtime::SeaowRuntime`] orchestrating auth, catalog, streams, offline vault, taste, Connect, and Last.fm.
//! - [`sync`]: External account & scrobbling clients (Last.fm HTTPS API).
//! - [`taste`]: Pure-Rust on-device Smart Flow listening affinity, session pivot, and local ranking engine.
//! - [`ffi`]: Zero-Tauri UniFFI bridge boundary for native Kotlin (Android) and Swift bindings.

uniffi::setup_scaffolding!("seaowcore");

pub mod audio;
pub mod auth;
pub mod catalog;
pub mod connect;
pub mod ffi;
pub mod library;
pub mod offline;
pub mod resolver;
pub mod runtime;
pub mod sync;
pub mod taste;
pub mod ytm;
