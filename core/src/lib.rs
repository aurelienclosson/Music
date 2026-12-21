//! Pure Rust domain core for Seaow Music (`seaowcore`).
//!
//! Shared across Desktop (Windows / Linux), Android, and future native targets with zero Tauri,
//! WebView, or OS windowing dependencies:
//! - [`audio`]: 10-band equalizer, loudness normalization, crossfade, and streaming quality models.
//! - [`catalog`]: YouTube Music domain types and response parsers.
//! - [`connect`]: Seaow Connect & Listen Together protocol domain boundary.
//! - [`error`]: Zero-jargon localized consumer error boundary ([`CoreError`]).
//! - [`library`]: Private owner-only filesystem helpers and cross-platform `Seaow/Music` paths.
//! - [`offline`]: Offline media storage and byte-range access.
//! - [`resolver`]: Pure-Rust YouTube Music stream format selector and player resolver.
//! - [`runtime`]: Unified headless [`runtime::SeaowRuntime`] orchestrating auth, catalog, streams, offline storage, taste, Connect, and Last.fm.
//! - [`sync`]: External account & scrobbling clients (Last.fm HTTPS API & session persistence).
//! - [`taste`]: Pure-Rust on-device listening affinity, session pivot, and local ranking engine.
//! - [`ffi`]: Zero-Tauri UniFFI bridge boundary for native Kotlin (Android) and Swift bindings.

uniffi::setup_scaffolding!("seaowcore");

pub mod audio;
pub mod auth;
pub mod catalog;
pub mod connect;
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub mod desktop;
pub mod error;
pub mod ffi;
pub mod library;
pub mod offline;
pub mod resolver;
pub mod runtime;
pub mod sync;
pub mod taste;
pub mod ytm;

pub use error::{friendly_error_message, CoreError, CoreErrorKind};
