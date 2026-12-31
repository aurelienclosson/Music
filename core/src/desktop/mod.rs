//! Desktop-only (`windows` / `linux`) pure-Rust audio engine (`symphonia` + `symphonia-opus` +
//! `cpal`, opt-in legacy `libmpv`, RAM-only `seao://` AEAD, lazy dual-deck equal-power crossfade,
//! and `SimulatedDeck`), OS integration services, and streaming Minisign + SHA-256 updater.

pub mod audio;
mod audio_deck;
pub mod audio_symphonia;
pub mod autostart;
pub mod browser_auth;
mod browser_detect;
pub mod crossfade;
pub mod discord_ipc;
pub mod dispatch;
mod dispatch_audio;
pub mod instance;
pub mod media_transport;
pub mod mpv_ffi;
pub mod seao_stream;
pub mod storage;
pub mod updater;
mod updater_semver;
mod updater_switch;
pub mod updater_verify;

#[cfg(test)]
pub(crate) fn test_singleton_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_audio;
#[cfg(test)]
mod tests_updater;
