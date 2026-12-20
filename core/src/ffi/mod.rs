//! Zero-Tauri UniFFI bridge boundary (`seaowcore`) for native Android (Kotlin) and future Swift
//! targets.
//!
//! Exposes strongly-typed, FFI-safe records, enums, errors, and exported functions delegating
//! directly to `seaowcore`'s pure Rust domain modules:
//! - [`audio`]: 10-band EQ presets, band clamping, loudness normalization, and equal-power crossfade.
//! - [`catalog`]: InnerTube JSON parsers for Home, Explore, Search, Album, Playlist, Artist, and Lyrics.
//! - [`connect`]: Listen Together E2E (`AES-256-GCM` + `PBKDF2-SHA256` 210k + anti-replay `seq`),
//!   Connect hostname sanitization, and atomic `AccountSessionGuard` bindings.
//! - [`offline`]: Authenticated `.seao` v2 AEAD container encryption, 64 KiB range decryption, HTTP
//!   byte-range parsing, and SSRF-safe media URL allowlists.
//! - [`platform`]: Canonical `Seaow/Music` storage path resolution, Seaow Connect snapshot/command
//!   JSON framing, and Last.fm parameter validation & RFC 1321 signature helpers.
//! - [`runtime`]: Stateful [`FfiSeaowRuntime`] UniFFI object unifying auth, catalog, stream
//!   resolution, `.seao` v2 offline downloads, Connect/Together WebSockets, and Last.fm scrobbling.

pub mod audio;
pub mod catalog;
pub mod connect;
pub mod offline;
pub mod platform;
pub mod runtime;
mod runtime_taste;
pub mod runtime_types;
mod runtime_ws;

#[cfg(test)]
mod runtime_tests;
#[cfg(test)]
mod tests;

pub use audio::*;
pub use catalog::*;
pub use connect::*;
pub use offline::*;
pub use platform::*;
pub use runtime::*;
pub use runtime_types::*;

/// Unified FFI error boundary surfaced as `FfiException` in generated Kotlin bindings.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    /// Malformed or unexpected JSON input passed across the FFI boundary.
    #[error("Invalid JSON payload: {reason}")]
    InvalidJson { reason: String },

    /// Caller supplied an out-of-range, empty, or unsafe parameter.
    #[error("Invalid parameter: {reason}")]
    InvalidArgument { reason: String },

    /// AEAD authentication, HKDF derivation, or CSPRNG failure.
    #[error("Cryptography failure: {reason}")]
    Crypto { reason: String },

    /// Requested byte slice or HTTP `Range` header lies outside the payload bounds.
    #[error("Byte range not satisfiable: {reason}")]
    RangeNotSatisfiable { reason: String },

    /// Underlying filesystem read/write error.
    #[error("I/O error: {reason}")]
    Io { reason: String },
}

/// Returns the semantic version of the compiled `seaowcore` library.
#[uniffi::export]
pub fn ffi_core_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}
