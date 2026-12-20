//! Seaow Connect & Listen Together domain protocol boundary.
//!
//! - [`protocol`] & [`session`]: Strongly typed `api.seaow.com` Connect JSON wire frames, device
//!   hostname control-character & 64-char sanitization, remote transport commands, and deterministic
//!   [`ConnectSessionState`] playback handoff with monotonic timestamp watermarks.
//! - [`together_e2e`] & [`together_keys`]: Pure-Rust `AES-256-GCM` room encryption with room-bound
//!   AAD, `HKDF-SHA256` high-entropy room keys, 210,000-iteration `PBKDF2-HMAC-SHA256` short room
//!   code derivation, and monotonic [`ReplayWindow`] (`seq: u64`) anti-replay tracking.

pub mod protocol;
pub mod session;
pub mod together_e2e;
pub mod together_keys;
pub mod transport;

#[cfg(test)]
mod tests;

pub use protocol::*;
pub use together_e2e::*;
pub use transport::{
    build_together_ws_url, ConnectClient, ConnectCredentials, ConnectDevicesResponse,
    ConnectTransportError, ConnectWsEvent, ConnectWsHandle, PairClaimResult, PairCreateResult,
    TogetherTransport, TogetherWsEvent,
};
