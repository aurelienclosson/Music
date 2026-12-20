//! Seaow Connect & Listen Together domain protocol boundary.
//!
//! - [`protocol`] & [`session`]: Strongly typed `api.seaow.com` Connect wire frames, device
//!   hostname sanitization, remote transport commands, and deterministic [`ConnectSessionState`]
//!   playback handoff with monotonic timestamp watermarks.
//! - [`together_e2e`], [`together_keys`], [`together_state`], & [`together_transport`]: Pure-Rust
//!   Listen Together room encryption, `GF(32)`-checksummed `XXXX-XXXXX` invite codes, queue
//!   windowing, leader-authorized playback sync, and supervised WebSocket transport.

pub mod protocol;
pub mod session;
pub mod together_e2e;
pub mod together_keys;
pub mod together_state;
pub mod together_transport;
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
