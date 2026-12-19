//! Tauri application shell entry point for Seaow Music (`seaow_music_lib`).
//!
//! Coordinates Desktop and Android plugin initialization, main-window capability guards,
//! window bounds persistence, OS device hostname discovery (`device_hostname`), and Tauri IPC
//! command registration while delegating Desktop shadow-binary updates to `desktop::shadow`.

pub mod desktop;
pub mod mobile;
pub mod shared;

pub use desktop::shadow::{
    install_shadow_update, saved_package_dir, verify_shadow_binary_signature,
};
pub(crate) use desktop::{mini, presence, preview, shadow, startup, tray, update, video};
pub(crate) use mobile::stream_proxy;
pub(crate) use shared::{
    audio, auth, diagnostics, fs_secure, lastfm, media, native, offline, paths, player, resolve,
    settings, ytm,
};

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};

const MAX_DEVICE_HOSTNAME_CHARS: usize = 64;
const FALLBACK_DEVICE_HOSTNAME: &str = "Desktop";

/// Canonical WebView2 browser arguments shared identically by `main` (in `tauri.conf.json`)
/// and every secondary WebView2 window on Windows so `CreateCoreWebView2EnvironmentWithOptions`
/// never fails with `ERROR_INVALID_STATE` (`0x8007139F`).
#[cfg(target_os = "windows")]
pub(crate) const WINDOWS_WEBVIEW_ARGS: &str =
    "--enable-gpu-rasterization --enable-zero-copy --disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required";

/// Applies platform-consistent WebView environment options to secondary windows.
#[cfg(not(target_os = "android"))]
pub(crate) fn configure_secondary_webview<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    #[cfg(target_os = "windows")]
    {
        builder.additional_browser_args(WINDOWS_WEBVIEW_ARGS)
    }
    #[cfg(not(target_os = "windows"))]
    {
        builder
    }
}

/// Verifies that a privileged Tauri command was invoked by the primary `main` window.
pub(crate) fn require_main_window(caller: &WebviewWindow) -> Result<(), String> {
    if caller.label() == "main" {
        Ok(())
    } else {
        Err("main_window_only".into())
    }
}

/// The name of this build: "Seaow Music", or "Seaow Music PTB" / "Seaow Music Canary".
pub fn app_name(app: &AppHandle) -> String {
    app.config()
        .product_name
        .clone()
        .unwrap_or_else(|| "Seaow Music".into())
}

pub fn local_app_dir() -> Option<PathBuf> {
    paths::local_app_dir()
}

pub fn config_app_dir() -> Option<PathBuf> {
    paths::config_app_dir()
}

mod hostname {
    use std::fs;
    use std::path::Path;

    use super::{FALLBACK_DEVICE_HOSTNAME, MAX_DEVICE_HOSTNAME_CHARS};

    pub(super) fn sanitize_device_hostname(raw: &str) -> Option<String> {
        let stripped: String = raw.chars().filter(|c| !c.is_control()).collect();
        let capped: String = stripped
            .trim()
            .chars()
            .take(MAX_DEVICE_HOSTNAME_CHARS)
            .collect();
        let trimmed = capped.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    fn read_etc_hostname(path: &Path) -> Option<String> {
        let contents = fs::read_to_string(path).ok()?;
        contents
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .find_map(sanitize_device_hostname)
    }

    #[cfg(target_os = "windows")]
    fn os_hostname_syscall() -> Option<String> {
        unsafe {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetComputerNameExW(NameType: i32, lpBuffer: *mut u16, nSize: *mut u32) -> i32;
            }
            const COMPUTER_NAME_PHYSICAL_DNS_HOSTNAME: i32 = 5;
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            if GetComputerNameExW(
                COMPUTER_NAME_PHYSICAL_DNS_HOSTNAME,
                buf.as_mut_ptr(),
                &mut len,
            ) != 0
                && len > 0
            {
                let slice = &buf[..(len as usize).min(buf.len())];
                return sanitize_device_hostname(&String::from_utf16_lossy(slice));
            }
        }
        None
    }

    #[cfg(unix)]
    fn os_hostname_syscall() -> Option<String> {
        unsafe {
            extern "C" {
                fn gethostname(name: *mut std::ffi::c_char, len: usize) -> std::ffi::c_int;
            }
            let mut buf = [0u8; 256];
            if gethostname(buf.as_mut_ptr().cast::<std::ffi::c_char>(), buf.len()) == 0 {
                let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                return sanitize_device_hostname(&String::from_utf8_lossy(&buf[..end]));
            }
        }
        None
    }

    #[cfg(not(any(target_os = "windows", unix)))]
    fn os_hostname_syscall() -> Option<String> {
        None
    }

    pub(super) fn resolve_device_hostname_with<E, S>(
        mut env_lookup: E,
        etc_hostname_path: Option<&Path>,
        syscall_lookup: S,
    ) -> String
    where
        E: FnMut(&str) -> Option<String>,
        S: FnOnce() -> Option<String>,
    {
        if let Some(val) = env_lookup("COMPUTERNAME").and_then(|v| sanitize_device_hostname(&v)) {
            return val;
        }
        if let Some(val) = env_lookup("HOSTNAME").and_then(|v| sanitize_device_hostname(&v)) {
            return val;
        }
        if let Some(val) = etc_hostname_path.and_then(read_etc_hostname) {
            return val;
        }
        if let Some(val) = syscall_lookup().and_then(|v| sanitize_device_hostname(&v)) {
            return val;
        }
        FALLBACK_DEVICE_HOSTNAME.to_owned()
    }

    /// Resolves the local OS device hostname (`COMPUTERNAME` -> `HOSTNAME` -> `/etc/hostname` ->
    /// OS hostname syscall -> `"Desktop"`), stripped of control characters and capped at 64 chars.
    #[tauri::command]
    pub fn device_hostname() -> String {
        resolve_device_hostname_with(
            |key| std::env::var(key).ok(),
            Some(Path::new("/etc/hostname")),
            os_hostname_syscall,
        )
    }
}

pub use hostname::device_hostname;

#[cfg(target_os = "windows")]
fn force_foreground_window(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_always_on_top(true);
    let _ = window.set_focus();
    if let Ok(hwnd) = window.hwnd() {
        let hwnd_raw = hwnd.0;
        unsafe {
            #[link(name = "user32")]
            extern "system" {
                fn GetForegroundWindow() -> *mut std::ffi::c_void;
                fn GetWindowThreadProcessId(
                    hWnd: *mut std::ffi::c_void,
                    lpdwProcessId: *mut u32,
                ) -> u32;
                fn AttachThreadInput(idAttach: u32, idAttachTo: u32, fAttach: i32) -> i32;
                fn BringWindowToTop(hWnd: *mut std::ffi::c_void) -> i32;
                fn SetForegroundWindow(hWnd: *mut std::ffi::c_void) -> i32;
                fn SwitchToThisWindow(hWnd: *mut std::ffi::c_void, fUnknown: i32);
            }
            #[link(name = "kernel32")]
            extern "system" {
                fn GetCurrentThreadId() -> u32;
            }
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.is_null() {
                GetWindowThreadProcessId(fg, std::ptr::null_mut())
            } else {
                0
            };
            let cur_tid = GetCurrentThreadId();
            if fg_tid != 0 && fg_tid != cur_tid {
                let _ = AttachThreadInput(cur_tid, fg_tid, 1);
                let _ = BringWindowToTop(hwnd_raw);
                let _ = SetForegroundWindow(hwnd_raw);
                SwitchToThisWindow(hwnd_raw, 1);
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            } else {
                let _ = BringWindowToTop(hwnd_raw);
                let _ = SetForegroundWindow(hwnd_raw);
                SwitchToThisWindow(hwnd_raw, 1);
            }
        }
    }
    let _ = window.set_always_on_top(false);
    let _ = window.set_focus();
}

#[cfg(not(target_os = "android"))]
static WINDOW_BOUNDS_READY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(target_os = "android"))]
fn restore_main_window_bounds(main: &tauri::WebviewWindow, bounds: &settings::WindowBounds) {
    let monitors = main.available_monitors().unwrap_or_default();
    let w = bounds.width.clamp(800, 16384);
    let h = bounds.height.clamp(600, 16384);
    let visible_on_any = monitors.is_empty()
        || monitors.iter().any(|m| {
            let mp = m.position();
            let ms = m.size();
            let mx2 = mp.x + ms.width as i32;
            let my2 = mp.y + ms.height as i32;
            let wx2 = bounds.x + w as i32;
            let wy2 = bounds.y + h as i32;
            let overlap_w = wx2.min(mx2) - bounds.x.max(mp.x);
            let overlap_h = wy2.min(my2) - bounds.y.max(mp.y);
            overlap_w >= 100 && overlap_h >= 100
        });
    if !visible_on_any {
        return;
    }
    if main.is_maximized().unwrap_or(false) && !bounds.maximized {
        let _ = main.unmaximize();
    }
    let _ = main.set_size(tauri::PhysicalSize::new(w, h));
    let _ = main.set_position(tauri::PhysicalPosition::new(bounds.x, bounds.y));
    if bounds.maximized {
        let _ = main.maximize();
    }
}

#[cfg(not(target_os = "android"))]
fn capture_main_window_bounds(window: &tauri::Window) {
    use std::sync::atomic::Ordering;
    if window.label() != "main" || !WINDOW_BOUNDS_READY.load(Ordering::SeqCst) {
        return;
    }
    if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let app = window.app_handle();
    if app
        .try_state::<video::Stage>()
        .is_some_and(|s| s.fullscreen.load(Ordering::SeqCst))
    {
        return;
    }
    let Some(store) = app.try_state::<settings::SettingsStore>() else {
        return;
    };
    let prev = store.get().window_bounds.unwrap_or_default();
    let maximized = window.is_maximized().unwrap_or(false);
    if !maximized {
        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
            if size.width >= 800 && size.height >= 600 {
                store.set_window_bounds(settings::WindowBounds {
                    x: pos.x,
                    y: pos.y,
                    width: size.width,
                    height: size.height,
                    maximized: false,
                });
            }
        }
    } else {
        let w = prev.width.max(800);
        let h = prev.height.max(600);
        let (x, y) = if let Ok(Some(mon)) = window.current_monitor() {
            let mp = mon.position();
            let ms = mon.size();
            let mx2 = mp.x + ms.width as i32;
            let my2 = mp.y + ms.height as i32;
            let cx = prev.x + 80;
            let cy = prev.y + 80;
            if cx >= mp.x && cx < mx2 && cy >= mp.y && cy < my2 {
                (prev.x, prev.y)
            } else {
                (
                    mp.x + ((ms.width as i32 - w as i32) / 2).max(40),
                    mp.y + ((ms.height as i32 - h as i32) / 2).max(40),
                )
            }
        } else {
            (prev.x, prev.y)
        };
        store.set_window_bounds(settings::WindowBounds {
            x,
            y,
            width: w,
            height: h,
            maximized: true,
        });
    }
}

/// Cleans up ephemeral sensitive files (such as `yt-cookies.txt`) and flushes settings on exit.
pub(crate) fn shutdown_cleanup(app: &AppHandle) {
    if let Some(store) = app.try_state::<settings::SettingsStore>() {
        store.flush();
    }
    if let Some(auth) = app.try_state::<std::sync::Arc<auth::Auth>>() {
        auth.cleanup_ephemeral_files();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    {
        shadow::wait_for_previous_instance();
        shadow::maybe_delegate_to_shadow_bin();

        if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
            if let Some(local_dir) = local_app_dir() {
                let wv_dir = local_dir.join("EBWebView");
                let _ = fs_secure::ensure_private_dir(&wv_dir);
                std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", wv_dir);
            }
        }

        if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", WINDOWS_WEBVIEW_ARGS);
        }
    }

    #[cfg(target_os = "linux")]
    {
        shadow::maybe_delegate_to_shadow_bin();
        if std::env::var_os("PULSE_PROP_application.name").is_none() {
            std::env::set_var("PULSE_PROP_application.name", "Seaow Music");
            std::env::set_var("PULSE_PROP_application.icon_name", "seaow-music");
            std::env::set_var("PULSE_PROP_media.role", "music");
        }
        // Use X11/XWayland by default so window positioning (MiniPlayer), always-on-top, and
        // libmpv embedded video (--wid) work reliably across GNOME, KDE, and tiling WMs.
        if std::env::var_os("GDK_BACKEND").is_none() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        // Prevent WebKitGTK 2.42+ DMABUF black-screen/crash on NVIDIA and hybrid GPU drivers.
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        video::sys::init_threads();
    }

    #[cfg(target_os = "android")]
    let mut context = tauri::generate_context!();
    #[cfg(not(target_os = "android"))]
    let context = tauri::generate_context!();
    #[cfg(target_os = "android")]
    let prepared_ui = mobile::ui_update::prepare_context(&mut context);

    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "android"))]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app)
        }))
        .plugin(tauri_plugin_updater::Builder::new().build());

    #[cfg(target_os = "android")]
    let builder = builder.plugin(mobile::security::navigation_guard());

    builder
        .setup(move |app| {
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.set_background_color(Some(tauri::window::Color(12, 13, 18, 255)));
                #[cfg(not(target_os = "android"))]
                let _ = main.set_theme(Some(tauri::Theme::Dark));
            }
            app.manage(diagnostics::init(app.handle()));
            let dir = paths::app_config_dir(app.handle())?;
            fs_secure::ensure_private_dir(&dir)?;
            let store = settings::SettingsStore::load(dir.join("settings.json"));
            let presence = presence::Presence::start();
            presence.set_enabled(store.get().discord_presence);
            presence.set_card(store.get().discord_card);
            app.manage(store);
            app.manage(presence);
            match tray::Tray::create(app.handle()) {
                Ok(t) => {
                    app.manage(t);
                }
                Err(e) => {
                    log::warn!("system tray unavailable: {e}");
                }
            }
            let saved = app.state::<settings::SettingsStore>().get();
            startup::apply(app.handle(), saved.launch_at_startup, saved.start_minimized);
            #[cfg(not(target_os = "android"))]
            {
                if let Some(window) = app.get_webview_window("main") {
                    if let Some(bounds) = &saved.window_bounds {
                        restore_main_window_bounds(&window, bounds);
                    }
                    if startup::started_minimized() {
                        let _ = window.hide();
                    } else {
                        #[cfg(target_os = "windows")]
                        force_foreground_window(&window);
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                }
                WINDOW_BOUNDS_READY.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            let local_data_dir = paths::app_local_data_dir(app.handle())?;
            fs_secure::ensure_private_dir(&local_data_dir)?;
            let auth = auth::Auth::new(local_data_dir.clone());
            app.manage(ytm::Ytm::new(auth.clone()));
            let native = std::sync::Arc::new(native::Native::new(
                auth.clone(),
                local_data_dir.join("native"),
            ));
            native.set_app(app.handle().clone());
            app.manage(native);
            app.manage(auth.clone());
            app.manage(std::sync::Arc::new(resolve::Resolver::new(
                app.state::<std::sync::Arc<native::Native>>().inner().clone(),
            )));
            app.manage(video::Stage::default());
            app.manage(player::Player::start(app.handle()));
            let offline_store = offline::OfflineStore::new(local_data_dir.join("offline"), auth);
            if let Some(proxy) = app.state::<player::Player>().proxy() {
                proxy.configure_offline(
                    offline_store.covers_dir(),
                    app.state::<std::sync::Arc<auth::Auth>>().inner().clone(),
                );
            }
            app.manage(offline_store);
            app.manage(media::Media::start(app.handle()));
            let audio = app.state::<settings::SettingsStore>().get().audio;
            app.state::<player::Player>().apply_audio(&audio);
            app.state::<std::sync::Arc<resolve::Resolver>>()
                .set_quality(audio.quality_level());
            #[cfg(target_os = "android")]
            mobile::ui_update::setup(app, &prepared_ui).map_err(std::io::Error::other)?;
            Ok(())
        })
        .on_window_event(|window, event| match event {
            #[cfg(not(target_os = "android"))]
            WindowEvent::Moved(_) => {
                capture_main_window_bounds(window);
            }
            WindowEvent::Resized(_) => {
                #[cfg(not(target_os = "android"))]
                capture_main_window_bounds(window);
                video::fit(window.app_handle(), window.label());
            }
            #[cfg(not(target_os = "android"))]
            WindowEvent::CloseRequested { api, .. } if window.label() != video::LABEL => {
                capture_main_window_bounds(window);
                if let Some(store) = window.app_handle().try_state::<settings::SettingsStore>() {
                    store.flush();
                }
                if tray::hide_instead_of_closing(window) {
                    api.prevent_close();
                }
            }
            #[cfg(not(target_os = "android"))]
            WindowEvent::Destroyed if window.label() == mini::LABEL => {
                let _ = window.app_handle().emit("seaow://mini-closed", ());
                if let Some(main) = window.app_handle().get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
            WindowEvent::Destroyed if window.label() == "main" => {
                shutdown_cleanup(window.app_handle());
                window.app_handle().exit(0);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_state,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_check,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_download,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_cancel,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_activate,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_boot_info,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_confirm_boot,
            #[cfg(any(target_os = "android", test))]
            mobile::ui_update::runtime::ui_update_bootstrap_ready,
            hostname::device_hostname,
            settings::settings_get,
            settings::settings_update,
            presence::presence_update,
            tray::tray_update,
            diagnostics::diag_log,
            diagnostics::diag_report,
            diagnostics::diag_open_folder,
            diagnostics::open_url,
            auth::auth_state,
            auth::auth_refresh,
            desktop::account_service::account_service_open,
            auth::auth_login,
            auth::auth_switch,
            auth::auth_logout,
            auth::auth_mobile_cookies,
            lastfm::lastfm_post,
            update::update_check,
            update::update_install,
            mobile::update::mobile_update_check,
            ytm::ytm_search,
            ytm::ytm_suggest,
            ytm::ytm_home,
            ytm::ytm_browse,
            ytm::ytm_library,
            ytm::ytm_playlist_create,
            ytm::ytm_playlist_delete,
            ytm::ytm_history,
            ytm::ytm_page,
            ytm::ytm_continue,
            ytm::ytm_lyrics,
            preview::css_preview_open,
            mini::mini_toggle,
            media::media_update,
            tray::app_show,
            ytm::ytm_playlists_for,
            ytm::ytm_playlist_ids,
            ytm::ytm_playlist_tracks,
            ytm::ytm_cancel,
            ytm::ytm_playlist_edit,
            ytm::ytm_playlist_add_tracks,
            ytm::ytm_playlist_update,
            ytm::ytm_innertube,
            ytm::ytm_playlist_set_cover,
            offline::offline_state,
            offline::offline_sync_collections,
            offline::offline_download_track,
            offline::offline_download_collection,
            offline::offline_remove_track,
            offline::offline_remove_collection,
            offline::offline_clear_all,
            native::solver_bundle,
            native::solver_respond,
            player::player_status,
            player::player_snapshot,
            player::player_load,
            player::player_prefetch,
            player::player_warm,
            player::player_pause,
            player::player_seek,
            player::player_volume,
            player::player_stop,
            player::player_crossfade,
            player::player_video_mode,
            player::player_video_quality,
            player::player_get_video_quality,
            player::player_has_clip,
            player::player_web_report,
            video::video_place,
            video::video_hide,
            video::video_float,
            video::video_fullscreen,
            player::audio_apply
        ])
        .run(context)
        .expect("error while running Seaow Music");
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::hostname::resolve_device_hostname_with;
    use super::*;

    #[test]
    fn device_hostname_follows_resolution_order_and_sanitizes_input() {
        let base =
            std::env::temp_dir().join(format!("seaow-hostname-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let etc_file = base.join("hostname");
        fs::write(&etc_file, "# comment\n  arch-workstation\r\n").unwrap();

        // 1. COMPUTERNAME takes precedence over HOSTNAME, /etc/hostname, and syscall.
        assert_eq!(
            resolve_device_hostname_with(
                |k| match k {
                    "COMPUTERNAME" => Some("  \r\nAURELIEN-PC\0 ".into()),
                    "HOSTNAME" => Some("linux-host".into()),
                    _ => None,
                },
                Some(&etc_file),
                || Some("syscall-host".into()),
            ),
            "AURELIEN-PC"
        );

        // 2. Empty/control-only COMPUTERNAME falls through to HOSTNAME.
        assert_eq!(
            resolve_device_hostname_with(
                |k| match k {
                    "COMPUTERNAME" => Some(" \r\n\t\0 ".into()),
                    "HOSTNAME" => Some("  fedora-box\n".into()),
                    _ => None,
                },
                Some(&etc_file),
                || Some("syscall-host".into()),
            ),
            "fedora-box"
        );

        // 3. Missing env vars fall through to /etc/hostname file read.
        assert_eq!(
            resolve_device_hostname_with(
                |_| None,
                Some(&etc_file),
                || Some("syscall-host".into()),
            ),
            "arch-workstation"
        );

        // 4. Missing /etc/hostname falls through to OS syscall and caps at 64 chars.
        let long_name = format!("  {}\x07  ", "H".repeat(90));
        let resolved_long =
            resolve_device_hostname_with(|_| None, Some(&base.join("missing")), || {
                Some(long_name)
            });
        assert_eq!(resolved_long.chars().count(), 64);
        assert_eq!(resolved_long, "H".repeat(64));

        // 5. Fallback "Desktop" only when every source is empty.
        assert_eq!(
            resolve_device_hostname_with(|_| None, Some(&base.join("missing")), || Some(
                " \n\0 ".into()
            )),
            "Desktop"
        );

        let live = device_hostname();
        assert!(!live.is_empty());
        assert!(live.chars().count() <= 64);
        assert!(!live.chars().any(char::is_control));

        let _ = fs::remove_dir_all(&base);
    }
}
