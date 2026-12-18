pub mod desktop;
pub mod mobile;
pub mod shared;

pub(crate) use desktop::{mini, presence, preview, startup, tray, update, video};
pub(crate) use mobile::stream_proxy;
pub(crate) use shared::{
    audio, auth, diagnostics, fs_secure, lastfm, media, native, offline, paths, player, resolve,
    settings, ytm,
};

use std::fs;
use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};

/// Desktop updater Minisign public key (matches `plugins.updater.pubkey` in `tauri.conf.json`).
const DESKTOP_UPDATER_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ4MURGQkU5NkFERURBM0YKUldRLzJ0NXE2ZnNkU1BOYWFEVU8raGRMdDlHcXpBSjBvK0lCcURPUEozck95ZkVJbWtLY1p5NGQK";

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

pub fn saved_package_dir() -> Option<PathBuf> {
    let txt = fs::read_to_string(local_app_dir()?.join("bin").join("package_dir.txt")).ok()?;
    let trimmed = txt.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.split(['-', '+']).next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn file_sha256(path: &Path) -> Option<[u8; 32]> {
    let bytes = fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).into())
}

fn decode_desktop_pubkey(pubkey_b64: &str) -> Result<PublicKey, String> {
    let decoded = STANDARD
        .decode(pubkey_b64.trim())
        .map_err(|_| "invalid_updater_pubkey".to_owned())?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| "invalid_updater_pubkey".to_owned())?;
    PublicKey::decode(ascii.trim()).map_err(|_| "invalid_updater_pubkey".to_owned())
}

/// Cryptographically verifies a shadow binary against a Minisign `.sig` signature before execution.
pub fn verify_shadow_binary_signature(bytes: &[u8], signature_text: &str) -> Result<(), String> {
    let key = decode_desktop_pubkey(DESKTOP_UPDATER_PUBKEY_B64)?;
    let trimmed = signature_text.trim();
    let sig = if trimmed.starts_with("untrusted comment:") {
        Signature::decode(trimmed).map_err(|_| "invalid_shadow_signature".to_owned())?
    } else {
        let decoded = STANDARD
            .decode(trimmed)
            .map_err(|_| "invalid_shadow_signature".to_owned())?;
        let ascii = std::str::from_utf8(&decoded)
            .map_err(|_| "invalid_shadow_signature".to_owned())?;
        Signature::decode(ascii.trim()).map_err(|_| "invalid_shadow_signature".to_owned())?
    };
    key.verify(bytes, &sig, true)
        .map_err(|_| "shadow_signature_mismatch".to_owned())
}

#[cfg(target_os = "windows")]
const BIN_NAME: &str = "seaow-music.exe";
#[cfg(not(target_os = "windows"))]
const BIN_NAME: &str = "seaow-music";

/// Copies runtime playback dependencies (`libmpv-2.dll`, `deno.exe`, `yt-dlp.exe`) into `bin_dir`
/// verifying exact SHA-256 integrity instead of file length alone.
fn sync_runtime_deps_to_bin(src_dir: &Path, bin_dir: &Path) {
    let _ = fs_secure::ensure_private_dir(bin_dir);
    for name in [
        "libmpv-2.dll",
        "libmpv.so.2",
        "deno.exe",
        "deno",
        "yt-dlp.exe",
        "yt-dlp",
    ] {
        let src = src_dir.join(name);
        if !src.is_file() {
            continue;
        }
        let dst = bin_dir.join(name);
        let need_copy = match (file_sha256(&src), file_sha256(&dst)) {
            (Some(src_hash), Some(dst_hash)) => src_hash != dst_hash,
            (Some(_), None) => true,
            _ => false,
        };
        if need_copy {
            let _ = fs::copy(&src, &dst);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o700));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn allow_any_foreground() {
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        }
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
}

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

/// If a newer cryptographically verified `seaow-music` binary was installed via the in-app updater into
/// `Seaow/<channel>/bin`, verify its Minisign signature before delegating execution to it.
fn maybe_delegate_to_shadow_bin() {
    use std::process::Command;

    let Some(local_dir) = local_app_dir() else {
        return;
    };
    let bin_dir = local_dir.join("bin");
    let _ = fs::remove_file(bin_dir.join(format!("{BIN_NAME}.old")));

    let Ok(cur_exe) = std::env::current_exe() else {
        return;
    };
    let shadow_exe = bin_dir.join(BIN_NAME);
    let shadow_sig = bin_dir.join(format!("{BIN_NAME}.sig"));
    let ver_file = bin_dir.join("version.txt");

    let is_running_shadow = cur_exe
        .to_str()
        .zip(shadow_exe.to_str())
        .map(|(a, b)| a.eq_ignore_ascii_case(b))
        .unwrap_or(false);

    if !is_running_shadow {
        if let Some(cur_dir) = cur_exe.parent() {
            if cur_dir.join("libmpv-2.dll").exists() || cur_dir.join("libmpv.so.2").exists() {
                let _ = fs_secure::ensure_private_dir(&bin_dir);
                let _ = fs_secure::write_private_atomic(
                    &bin_dir.join("package_dir.txt"),
                    cur_dir.to_string_lossy().as_bytes(),
                );
                sync_runtime_deps_to_bin(cur_dir, &bin_dir);
            }
        }
    }

    if is_running_shadow || std::env::var_os("SEAOW_NO_SHADOW").is_some() {
        return;
    }

    let Some(cur_ver) = parse_semver(env!("CARGO_PKG_VERSION")) else {
        return;
    };
    let shadow_ver = fs::read_to_string(&ver_file)
        .ok()
        .and_then(|s| parse_semver(&s));

    if let Some(sv) = shadow_ver {
        if sv > cur_ver && shadow_exe.is_file() && shadow_sig.is_file() {
            let verified = (|| -> Result<(), String> {
                let bytes = fs::read(&shadow_exe).map_err(|e| e.to_string())?;
                let sig = fs::read_to_string(&shadow_sig).map_err(|e| e.to_string())?;
                verify_shadow_binary_signature(&bytes, &sig)
            })();
            if verified.is_ok() {
                let mut cmd = Command::new(&shadow_exe);
                cmd.args(std::env::args_os().skip(1));
                cmd.env("SEAOW_NO_SHADOW", "1");
                if let Some(cur_dir) = cur_exe.parent() {
                    cmd.env("SEAOW_PACKAGE_DIR", cur_dir);
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    allow_any_foreground();
                    cmd.creation_flags(0x0800_0000);
                }
                if cmd.spawn().is_ok() {
                    std::process::exit(0);
                }
            } else {
                // Reject and purge any unsigned or tampered shadow binary.
                let _ = fs::remove_file(&shadow_exe);
                let _ = fs::remove_file(&shadow_sig);
                let _ = fs::remove_file(&ver_file);
            }
        }
    }
}

/// Installs a verified `seaow-music` update into `Seaow/<channel>/bin` together with its Minisign
/// detached signature and restarts into it only if spawning succeeds.
pub fn install_shadow_update(
    version: &str,
    bytes: &[u8],
    signature_text: &str,
) -> Result<(), String> {
    verify_shadow_binary_signature(bytes, signature_text)?;

    let local_dir = local_app_dir().ok_or_else(|| "local data directory unavailable".to_owned())?;
    let bin_dir = local_dir.join("bin");
    fs_secure::ensure_private_dir(&bin_dir).map_err(|e| e.to_string())?;

    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(cur_dir) = cur_exe.parent() {
            if cur_dir.join("libmpv-2.dll").exists() || cur_dir.join("libmpv.so.2").exists() {
                let _ = fs_secure::write_private_atomic(
                    &bin_dir.join("package_dir.txt"),
                    cur_dir.to_string_lossy().as_bytes(),
                );
                sync_runtime_deps_to_bin(cur_dir, &bin_dir);
            }
        }
    }

    let shadow_exe = bin_dir.join(BIN_NAME);
    let shadow_sig = bin_dir.join(format!("{BIN_NAME}.sig"));
    let new_exe = bin_dir.join(format!("{BIN_NAME}.new"));
    let old_exe = bin_dir.join(format!("{BIN_NAME}.old"));
    let ver_file = bin_dir.join("version.txt");

    fs::write(&new_exe, bytes).map_err(|e| format!("failed to write update: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&new_exe, fs::Permissions::from_mode(0o700));
    }
    if shadow_exe.exists() {
        let _ = fs::remove_file(&old_exe);
        let _ = fs::rename(&shadow_exe, &old_exe);
    }
    fs::rename(&new_exe, &shadow_exe).map_err(|e| format!("failed to activate update: {e}"))?;
    fs_secure::write_private_atomic(&shadow_sig, signature_text.trim().as_bytes())
        .map_err(|e| format!("failed to write signature: {e}"))?;
    fs_secure::write_private_atomic(&ver_file, version.trim().as_bytes())
        .map_err(|e| format!("failed to write version: {e}"))?;

    let pkg_dir = std::env::var_os("SEAOW_PACKAGE_DIR")
        .map(PathBuf::from)
        .or_else(saved_package_dir)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from))
        });

    if let Some(ref pkg) = pkg_dir {
        sync_runtime_deps_to_bin(pkg, &bin_dir);
    }

    {
        use std::process::Command;

        let mut cmd = Command::new(&shadow_exe);
        cmd.env("SEAOW_NO_SHADOW", "1");
        cmd.env("SEAOW_UPDATE_RESTART", std::process::id().to_string());
        if let Some(pkg) = pkg_dir {
            cmd.env("SEAOW_PACKAGE_DIR", pkg);
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            allow_any_foreground();
            cmd.creation_flags(0x0800_0000);
        }
        cmd.spawn()
            .map_err(|e| format!("failed to start updated binary: {e}"))?;
    }

    std::process::exit(0);
}

#[cfg(target_os = "windows")]
fn wait_for_previous_instance() {
    let Some(wait_val) = std::env::var_os("SEAOW_UPDATE_RESTART") else {
        return;
    };
    std::env::remove_var("SEAOW_UPDATE_RESTART");
    if let Some(pid) = wait_val.to_str().and_then(|s| s.parse::<u32>().ok()) {
        unsafe {
            #[link(name = "kernel32")]
            extern "system" {
                fn OpenProcess(
                    dwDesiredAccess: u32,
                    bInheritHandle: i32,
                    dwProcessId: u32,
                ) -> *mut std::ffi::c_void;
                fn WaitForSingleObject(
                    hHandle: *mut std::ffi::c_void,
                    dwMilliseconds: u32,
                ) -> u32;
                fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
            }
            const SYNCHRONIZE: u32 = 0x0010_0000;
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                let _ = WaitForSingleObject(handle, 5000);
                let _ = CloseHandle(handle);
            }
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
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
        wait_for_previous_instance();
        maybe_delegate_to_shadow_bin();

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
        maybe_delegate_to_shadow_bin();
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
            let native =
                std::sync::Arc::new(native::Native::new(auth.clone(), local_data_dir.join("native")));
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
    use super::*;

    #[test]
    fn runtime_deps_sync_checks_exact_sha256_not_only_file_size() {
        let base = std::env::temp_dir().join(format!("seaow-music-sync-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let pkg_dir = base.join("pkg");
        let bin_dir = base.join("Seaow").join("Music").join("bin");
        fs::create_dir_all(&pkg_dir).unwrap();
        fs::write(pkg_dir.join("libmpv-2.dll"), b"mpv-v1-a").unwrap();
        fs::write(pkg_dir.join("deno.exe"), b"deno-bin").unwrap();
        fs::write(pkg_dir.join("yt-dlp.exe"), b"ytdlp-bin").unwrap();
        sync_runtime_deps_to_bin(&pkg_dir, &bin_dir);
        assert_eq!(fs::read(bin_dir.join("libmpv-2.dll")).unwrap(), b"mpv-v1-a");

        // Same byte length, different content: SHA-256 comparison must refresh the copy.
        fs::write(pkg_dir.join("libmpv-2.dll"), b"mpv-v1-b").unwrap();
        sync_runtime_deps_to_bin(&pkg_dir, &bin_dir);
        assert_eq!(fs::read(bin_dir.join("libmpv-2.dll")).unwrap(), b"mpv-v1-b");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn shadow_binary_verification_rejects_unsigned_or_forged_signatures() {
        assert!(verify_shadow_binary_signature(b"fake-binary", "not-a-signature").is_err());
        assert!(verify_shadow_binary_signature(b"fake-binary", "").is_err());
    }
}
