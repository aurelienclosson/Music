//! Desktop-specific Rust modules (Windows & Linux):
//! - Always-on-top MiniPlayer window (`mini`)
//! - Discord Rich Presence IPC (`presence`)
//! - Custom CSS secondary preview window (`preview`)
//! - Launch at OS startup (`startup`)
//! - System tray / notification area (`tray`)
//! - Signed Tauri auto-updater & shadow binary installer (`update`)
//! - Detached floating video window & X11 thread initialization (`video`)

pub mod account_service;
pub mod mini;
pub mod presence;
pub mod preview;
pub mod shadow;
pub mod startup;
pub mod tray;
pub mod update;
pub mod video;
