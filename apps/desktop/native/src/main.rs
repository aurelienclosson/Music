//! Seaow Music Native Desktop Application (`SeaowMusic` / `SeaowMusic.exe`) powered by `mizu`.
//!
//! Zero-WebView, zero-`iced`, zero-`wgpu` single-process native client:
//! - Windows 11: Native DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) + Direct2D 1.1 + DirectWrite
//! - Linux: Native GTK3 + Cairo 1.18 + Pango 1.56 + FontConfig
//! - Audio: Pure-Rust `Symphonia` + `CPAL` dual-deck engine (`engine::desktop::audio`)
//! - OS: Single-instance lock + `SEAOW_UPDATE_RESTART` + SMTC/MPRIS2 + Discord RPC + Minisign OTA.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod artwork_blur;
mod audio;
mod backend_io;
mod backend_io_ops;
mod covers;
mod events;
mod events_actions;
mod events_drag;
mod file_picker;
mod ids;
mod linux_desktop;
mod model;
mod os_bridge;
mod state;
mod state_anim;
mod state_events;
mod strings;
mod system_tray;
mod views;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine::desktop::instance::{acquire_and_register, wait_for_previous_instance};
use engine::library::fs_secure;
use mizu::platform::{FontFaceData, WindowConfig};

use crate::backend_io::resolve_seaow_music_dirs;
use crate::events::SeaowDesktopApp;
use crate::state::MusicApp;

static FONT_REGULAR: &[u8] =
    include_bytes!("../../../flutter/assets/fonts/google_sans_regular.ttf");
static FONT_MEDIUM: &[u8] =
    include_bytes!("../../../flutter/assets/fonts/google_sans_medium.ttf");
static FONT_SEMIBOLD: &[u8] =
    include_bytes!("../../../flutter/assets/fonts/google_sans_semibold.ttf");
static FONT_BOLD: &[u8] =
    include_bytes!("../../../flutter/assets/fonts/google_sans_bold.ttf");
static ICON_PNG_128: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_128.png"));

const MAX_LOG_BYTES: u64 = 512 * 1024;

struct FileLogger {
    file: Mutex<fs::File>,
}

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Ok(mut f) = self.file.lock() {
            let _ = writeln!(f, "[{secs}] [{}] {}", record.level(), record.args());
        }
    }

    fn flush(&self) {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
    }
}

fn init_confined_logger(local_dir: &std::path::Path) {
    let logs_dir = local_dir.join("logs");
    if fs_secure::ensure_private_dir(&logs_dir).is_err() {
        return;
    }
    let path: PathBuf = logs_dir.join("seaow_desktop.log");
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::remove_file(&path);
        }
    }
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = fs_secure::set_private_file_permissions(&path);
    let logger = Box::leak(Box::new(FileLogger {
        file: Mutex::new(file),
    }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[derive(Debug, Default)]
struct StartupArgs {
    minimized: bool,
    mini: bool,
    install_desktop: bool,
}

impl StartupArgs {
    fn parse() -> Self {
        let mut out = Self::default();
        for arg in std::env::args().skip(1) {
            match arg.as_str() {
                "--minimized" => out.minimized = true,
                "--mini" => out.mini = true,
                "--install-desktop" => out.install_desktop = true,
                _ => {}
            }
        }
        out
    }
}

fn decode_window_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(ICON_PNG_128, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

fn main() {
    let is_update_restart = wait_for_previous_instance();
    let args = StartupArgs::parse();
    linux_desktop::ensure_linux_desktop_integration(args.install_desktop);
    if args.install_desktop {
        return;
    }
    let (local_dir, _) = resolve_seaow_music_dirs();
    init_confined_logger(&local_dir);

    let patience = if is_update_restart {
        Duration::from_secs(6)
    } else {
        Duration::ZERO
    };
    let (acquired, _) = acquire_and_register(&local_dir, patience);
    if !acquired {
        log::info!("SeaowMusic already running; signaled existing window to focus.");
        return;
    }

    log::info!(
        "Launching SeaowMusic {} (mizu native engine)",
        env!("CARGO_PKG_VERSION")
    );

    let music_app = MusicApp::new_live(args.mini);
    let dark_mode = music_app.tokens().is_dark;
    let app = SeaowDesktopApp::new(music_app);
    let (width, height, min_w, min_h, resizable, always_on_top) = if args.mini {
        (372.0, 128.0, 372.0, 128.0, false, true)
    } else {
        (1340.0, 840.0, 960.0, 620.0, true, false)
    };

    #[cfg(target_os = "linux")]
    let app_id = "com.seaow.music".to_owned();
    #[cfg(not(target_os = "linux"))]
    let app_id = "SeaowMusic".to_owned();

    let config = WindowConfig {
        title: "Seaow Music".to_owned(),
        app_id,
        width,
        height,
        min_width: min_w,
        min_height: min_h,
        frameless: true,
        dark_mode,
        resizable,
        always_on_top,
        start_minimized: args.minimized,
        fonts: vec![
            FontFaceData { family: "Google Sans", weight: 400, bytes: FONT_REGULAR },
            FontFaceData { family: "Google Sans", weight: 500, bytes: FONT_MEDIUM },
            FontFaceData { family: "Google Sans", weight: 600, bytes: FONT_SEMIBOLD },
            FontFaceData { family: "Google Sans", weight: 700, bytes: FONT_BOLD },
        ],
        icon_rgba: decode_window_icon_rgba(),
    };

    #[cfg(target_os = "windows")]
    {
        if let Err(err) = mizu::platform::windows::run(config, app) {
            log::error!("mizu Windows native backend exited with error: {err}");
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Err(err) = mizu::platform::linux::run(config, app) {
            log::error!("mizu Linux GTK3/Cairo backend exited with error: {err}");
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (config, app);
        log::error!("Unsupported target OS for SeaowMusic desktop binary.");
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
