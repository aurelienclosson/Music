//! Shared Core Rust modules used across both Desktop (Windows / Linux) and Mobile (Android):
//! - Audio DSP configuration (`audio`)
//! - Google / YouTube Music authentication & YouTube Premium gate (`auth`)
//! - Privacy-safe rotating logs & diagnostic report (`diagnostics`)
//! - Owner-only atomic filesystem helpers (`fs_secure`)
//! - Last.fm scrobbling & Now Playing (`lastfm`)
//! - OS media session controller (`media`)
//! - Direct InnerTube stream extractor & JS challenge solver (`native`)
//! - Authenticated encrypted offline storage (`offline`)
//! - Cross-platform `Seaow/Seaow Music` path hierarchy (`paths`)
//! - Playback engine orchestrator (`player`)
//! - Stream URL resolver, cache & prefetcher (`resolve`)
//! - Atomic settings persistence (`settings`)
//! - YouTube Music InnerTube API client (`ytm`)

pub mod audio;
pub mod auth;
pub mod diagnostics;
pub mod fs_secure;
pub mod lastfm;
pub mod media;
pub mod native;
pub mod offline;
pub mod paths;
pub mod player;
pub mod resolve;
pub mod settings;
pub mod ytm;
