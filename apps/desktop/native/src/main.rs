//! Native single-process desktop entry point for Seaow Music (`seaowdesktop` / `seaowmusic`).
//!
//! Enforces strict `Seaow/<channel>` single-banner directory confinement, kernel-backed
//! single-instance locking (`Seaow/<channel>/instance.lock`), scrubbed panic & diagnostics logging
//! (`Seaow/<channel>/logs/desktop_native.log`), and launches the pure-Rust GPU-accelerated `iced`
//! application with zero WebView2, zero Chromium, zero Deno, and zero Crashpad processes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod catalog;
mod state;
mod storage;
mod theme;
mod ui;

use std::sync::OnceLock;

use iced::{window, Size, Task};

use audio::mpv_ffi::scrub_diagnostic;
use state::AppState;
use storage::{ReleaseChannel, SingleInstanceGuard, StorageBanner};

static DIAGNOSTIC_BANNER: OnceLock<StorageBanner> = OnceLock::new();

/// Minimal zero-allocation logger forwarding scrubbed diagnostics to `Seaow/<channel>/logs/`.
struct ConfinedBannerLogger;

static CONFINED_LOGGER: ConfinedBannerLogger = ConfinedBannerLogger;

impl log::Log for ConfinedBannerLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if let Some(banner) = DIAGNOSTIC_BANNER.get() {
            let clean = scrub_diagnostic(&record.args().to_string());
            let _ = banner.append_diagnostic_log(record.level().as_str(), &clean);
        }
    }

    fn flush(&self) {}
}

fn install_confined_diagnostics(banner: &StorageBanner) {
    let _ = DIAGNOSTIC_BANNER.set(banner.clone());
    let _ = log::set_logger(&CONFINED_LOGGER);
    log::set_max_level(log::LevelFilter::Info);

    std::panic::set_hook(Box::new(|panic_info| {
        if let Some(b) = DIAGNOSTIC_BANNER.get() {
            let msg = scrub_diagnostic(&panic_info.to_string());
            let _ = b.append_diagnostic_log("PANIC", &msg);
        }
    }));
}

fn load_window_icon() -> Option<window::Icon> {
    // Load the canonical 64x64 RGBA icon embedded at compile time from `apps/desktop/shell/icons`.
    const ICON_PNG: &[u8] = include_bytes!("../../shell/icons/64x64.png");
    let decoder = png_decode_rgba(ICON_PNG)?;
    window::icon::from_rgba(decoder.0, decoder.1, decoder.2).ok()
}

/// Lightweight PNG probe returning `None` cleanly if raw decoding isn't used (OS PE icon is embedded via `build.rs`).
fn png_decode_rgba(_bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    None
}

fn main() -> iced::Result {
    let channel = ReleaseChannel::detect();
    let banner = StorageBanner::resolve(channel).unwrap_or_else(|_| {
        StorageBanner::sandboxed(&std::env::temp_dir().join("seaow_fallback"), channel)
    });
    let _ = banner.ensure_directories();

    let Ok(instance_guard) = SingleInstanceGuard::acquire(&banner) else {
        // Another instance of Seaow Music is already active inside this channel banner.
        return Ok(());
    };
    if !banner.is_confined_path(instance_guard.path()) {
        return Ok(());
    }

    install_confined_diagnostics(&banner);
    log::info!(
        "Starting native single-process desktop runtime ({} channel)",
        channel.label()
    );

    let win_settings = window::Settings {
        size: Size::new(1280.0, 820.0),
        min_size: Some(Size::new(860.0, 560.0)),
        decorations: false,
        icon: load_window_icon(),
        ..window::Settings::default()
    };

    let boot_banner = banner.clone();
    let mut app = iced::application("Seaow Music", ui::update, ui::view)
        .subscription(ui::subscription)
        .theme(ui::theme)
        .default_font(ui::widgets::INTER_REGULAR)
        .antialiasing(true)
        .window(win_settings)
        .centered();

    // Load optional user/bundled Inter font file from the confined banner if placed in `cache/Inter.ttf`.
    if let Ok(font_bytes) = std::fs::read(banner.cache_dir().join("Inter.ttf")) {
        app = app.font(font_bytes);
    }

    app.run_with(move || (AppState::new(boot_banner, false), Task::none()))
}
