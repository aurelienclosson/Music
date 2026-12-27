//! Native single-process desktop entry point for Seaow Music (`seaowdesktop` / `seaowmusic`).
//!
//! Enforces strict `Seaow/<channel>` single-banner directory confinement, Minisign-verified shadow
//! binary boot delegation (`updater::maybe_delegate_to_shadow_bin`), kernel-backed single-instance
//! locking (`Seaow/<channel>/instance.lock`), bundled static `Google Sans` typography, decoded OS
//! window icon, scrubbed diagnostics logging, and launches the pure-Rust GPU-accelerated `iced` app
//! with zero WebView2, zero Chromium, zero Deno, and zero yt-dlp processes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod catalog;
mod network;
mod platform;
mod state;
mod storage;
mod theme;
mod ui;
mod updater;

use std::sync::OnceLock;

use iced::{window, Size, Task};

use audio::mpv_ffi::scrub_diagnostic;
use platform::autostart::StartupArgs;
#[cfg(target_os = "linux")]
use platform::media_transport::OsMediaIdentity;
use platform::window_modes::WindowMode;
use state::AppState;
use storage::{ReleaseChannel, StorageBanner};

const GOOGLE_SANS_REGULAR_TTF: &[u8] = include_bytes!("../assets/fonts/google_sans_regular.ttf");
const GOOGLE_SANS_MEDIUM_TTF: &[u8] = include_bytes!("../assets/fonts/google_sans_medium.ttf");
const GOOGLE_SANS_SEMIBOLD_TTF: &[u8] = include_bytes!("../assets/fonts/google_sans_semibold.ttf");
const GOOGLE_SANS_BOLD_TTF: &[u8] = include_bytes!("../assets/fonts/google_sans_bold.ttf");

static DIAGNOSTIC_BANNER: OnceLock<StorageBanner> = OnceLock::new();

/// Minimal logger forwarding scrubbed diagnostics to `Seaow/<channel>/logs/desktop_native.log`.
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

const ICON_RELEASE_PNG: &[u8] = include_bytes!("../../../flutter/assets/icons/channels/release/64x64.png");
const ICON_BETA_PNG: &[u8] = include_bytes!("../../../flutter/assets/icons/channels/beta/64x64.png");
const ICON_NIGHTLY_PNG: &[u8] = include_bytes!("../../../flutter/assets/icons/channels/nightly/64x64.png");

fn channel_window_icon_bytes(channel: ReleaseChannel) -> &'static [u8] {
    match channel {
        ReleaseChannel::Beta | ReleaseChannel::Ptb => ICON_BETA_PNG,
        ReleaseChannel::Nightly | ReleaseChannel::Canary => ICON_NIGHTLY_PNG,
        ReleaseChannel::Release => ICON_RELEASE_PNG,
    }
}

fn load_window_icon(channel: ReleaseChannel) -> Option<window::Icon> {
    let (rgba, width, height) = png_decode_rgba(channel_window_icon_bytes(channel))?;
    window::icon::from_rgba(rgba, width, height).ok()
}

/// Decodes the compile-time embedded PNG window icon into raw RGBA8 pixels via the `image` crate.
fn png_decode_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = decoded.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((rgba.into_raw(), w, h))
}

fn main() -> iced::Result {
    // Prefer low-power integrated GPU adapter to minimize VRAM and host RAM footprint.
    if std::env::var_os("WGPU_POWER_PREFERENCE").is_none() {
        std::env::set_var("WGPU_POWER_PREFERENCE", "low");
    }
    let restarting_after_update = updater::wait_for_previous_instance();
    let startup_args = StartupArgs::from_env();
    let channel = ReleaseChannel::detect();
    let banner = StorageBanner::resolve(channel).unwrap_or_else(|_| {
        StorageBanner::sandboxed(&std::env::temp_dir().join("seaow_fallback"), channel)
    });
    let _ = banner.ensure_directories();
    platform::browser_auth::cleanup_ephemeral_auth_dirs(&banner.cache_dir());

    // Delegate transparently to any Minisign-verified newer shadow binary before locking.
    updater::maybe_delegate_to_shadow_bin(&banner);

    let patience = if restarting_after_update {
        std::time::Duration::from_secs(10)
    } else {
        std::time::Duration::from_millis(600)
    };
    let Ok(instance_guard) = platform::instance_wakeup::acquire_with_patience(&banner, patience)
    else {
        // Already running: bring the existing window to front instead of doing nothing.
        platform::instance_wakeup::request_existing_instance_wakeup(&banner);
        return Ok(());
    };
    if !banner.is_confined_path(instance_guard.path()) {
        return Ok(());
    }
    platform::instance_wakeup::record_primary_pid(&banner);

    install_confined_diagnostics(&banner);
    log::info!(
        "Starting native single-process desktop runtime ({} channel, minimized={})",
        channel.label(),
        startup_args.start_minimized
    );

    let initial_mode = if startup_args.start_mini_player {
        WindowMode::MiniPlayer {
            always_on_top: true,
        }
    } else {
        WindowMode::Standard
    };
    let geo = initial_mode.geometry();

    #[allow(unused_mut)]
    let mut win_settings = window::Settings {
        size: Size::new(geo.width, geo.height),
        min_size: Some(Size::new(geo.min_width, geo.min_height)),
        // Never start hidden: a hidden window without a tray icon is an unreachable process.
        visible: true,
        resizable: geo.resizable,
        decorations: false,
        level: if geo.always_on_top {
            window::Level::AlwaysOnTop
        } else {
            window::Level::Normal
        },
        icon: load_window_icon(channel),
        exit_on_close_request: false,
        ..window::Settings::default()
    };

    #[cfg(target_os = "linux")]
    {
        win_settings.platform_specific.application_id =
            OsMediaIdentity::for_channel(channel).desktop_entry.to_owned();
    }

    let boot_banner = banner.clone();
    let start_minimized = startup_args.start_minimized;
    iced::application("Seaow Music", ui::update, ui::view)
        .subscription(ui::subscription)
        .theme(ui::theme)
        .font(GOOGLE_SANS_REGULAR_TTF)
        .font(GOOGLE_SANS_MEDIUM_TTF)
        .font(GOOGLE_SANS_SEMIBOLD_TTF)
        .font(GOOGLE_SANS_BOLD_TTF)
        .default_font(ui::widgets::GOOGLE_SANS_REGULAR)
        .antialiasing(true)
        .window(win_settings)
        .centered()
        .run_with(move || {
            let mut initial_state = AppState::new_with_startup(boot_banner, false, startup_args);
            let probe_task = window::get_latest().and_then(ui::probe_native_window_handle);
            let boot_task = ui::bootstrap_signed_in_tasks(&mut initial_state);
            let minimize_task = if start_minimized {
                window::get_latest().and_then(|id| window::minimize(id, true))
            } else {
                Task::none()
            };
            let update_task = ui::lifecycle_tasks::delayed_update_check();
            (
                initial_state,
                Task::batch([probe_task, boot_task, minimize_task, update_task]),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_window_icons_for_all_channels_decode_to_64x64_rgba() {
        for ch in [
            ReleaseChannel::Release,
            ReleaseChannel::Beta,
            ReleaseChannel::Nightly,
        ] {
            let (rgba, w, h) = png_decode_rgba(channel_window_icon_bytes(ch))
                .expect("channel 64x64 PNG icon must decode");
            assert_eq!((w, h), (64, 64));
            assert_eq!(rgba.len(), 64 * 64 * 4);
        }
    }

    #[test]
    fn all_four_bundled_google_sans_static_fonts_are_embedded() {
        for font in [
            GOOGLE_SANS_REGULAR_TTF,
            GOOGLE_SANS_MEDIUM_TTF,
            GOOGLE_SANS_SEMIBOLD_TTF,
            GOOGLE_SANS_BOLD_TTF,
        ] {
            assert!(
                font.len() > 100_000,
                "bundled Google Sans TTF must be non-empty"
            );
        }
    }
}
