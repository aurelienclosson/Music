//! Native OS shell integration layer for single-process Tier B Desktop (`seaowdesktop`).
//!
//! Coordinates OS media transport (`SMTC` on Windows, `MPRIS2` on Linux with deterministic headless
//! fallback), single-banner autostart & `close_to_tray` window close policy, pure-Rust binary
//! Discord Rich Presence IPC (`discord-ipc-0..9`), `372x128` Mini-Player window geometry, and
//! embedded `--wid` `libmpv` video surface binding.

pub mod autostart;
pub mod discord_ipc;
pub mod media_transport;
pub mod window_modes;
