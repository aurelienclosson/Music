//! Mobile-specific Rust modules (Android):
//! - Local loopback HTTP Range proxy (`stream_proxy`) feeding the WebAudio DSP engine.
//! - Over-the-Air APK update checker (`update`) against the Seaow update service.

pub mod stream_proxy;
pub mod security;
pub mod update;
pub mod ui_update;
