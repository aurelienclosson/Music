//! Desktop WebView user-data directory confinement and shared browser environment options.
//!
//! Enforces single-banner `Seaow/<channel>` storage isolation (`Seaow/<channel>/EBWebView` on
//! Windows, `Seaow/<channel>/webview` on Linux) across both startup and secondary WebView windows
//! so Tauri never falls back to creating `%LOCALAPPDATA%\com.seaow.music` or
//! `~/.local/share/com.seaow.music`.

use std::path::{Path, PathBuf};

#[cfg(not(target_os = "android"))]
use tauri::{utils::config::WindowConfig, Context, Manager, Runtime, WebviewWindowBuilder, Wry};

/// Canonical WebView2 browser arguments shared identically by `main` (in `tauri.conf.json`)
/// and every secondary WebView2 window on Windows so `CreateCoreWebView2EnvironmentWithOptions`
/// never fails with `ERROR_INVALID_STATE` (`0x8007139F`).
#[cfg(target_os = "windows")]
pub(crate) const WINDOWS_WEBVIEW_ARGS: &str =
    "--enable-gpu-rasterization --enable-zero-copy --disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required";

/// Computes the confined WebView data subdirectory inside a `Seaow/<channel>` local directory.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn webview_data_dir_for_os(local_dir: &Path, is_windows: bool) -> PathBuf {
    local_dir.join(if is_windows { "EBWebView" } else { "webview" })
}

/// Resolves the active process's confined WebView user-data folder inside `local_app_dir()`.
#[cfg(not(target_os = "android"))]
pub(crate) fn secondary_webview_data_dir() -> Option<PathBuf> {
    crate::local_app_dir().map(|dir| webview_data_dir_for_os(&dir, cfg!(target_os = "windows")))
}

/// Applies platform-consistent WebView environment options and `Seaow/<channel>` `data_directory`
/// confinement to Desktop WebView windows.
#[cfg(not(target_os = "android"))]
pub(crate) fn configure_secondary_webview<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    let builder = if let Some(wv_dir) = secondary_webview_data_dir() {
        let _ = crate::fs_secure::ensure_private_dir(&wv_dir);
        builder.data_directory(wv_dir)
    } else {
        builder
    };
    #[cfg(target_os = "windows")]
    {
        builder.additional_browser_args(WINDOWS_WEBVIEW_ARGS)
    }
    #[cfg(not(target_os = "windows"))]
    {
        builder
    }
}

/// Extracts `create = true` startup window configs before `Builder::run` so `setup` can build
/// them through [`configure_secondary_webview`] with identical `Seaow/<channel>` confinement.
#[cfg(not(target_os = "android"))]
pub(crate) fn take_startup_windows(context: &mut Context<Wry>) -> Vec<WindowConfig> {
    let startup: Vec<WindowConfig> = context
        .config()
        .app
        .windows
        .iter()
        .filter(|window| window.create)
        .cloned()
        .collect();
    for window in &mut context.config_mut().app.windows {
        window.create = false;
    }
    startup
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Component;

    use super::*;
    use crate::paths::{
        resolve_linux_data_dir, resolve_windows_local_dir, APP_DIR_CANARY, APP_DIR_PTB,
        APP_DIR_RELEASE, VENDOR_DIR,
    };

    fn has_component(path: &Path, expected: &str) -> bool {
        path.components()
            .any(|c| matches!(c, Component::Normal(part) if part == expected))
    }

    #[test]
    fn secondary_webview_data_directory_stays_confined_inside_seaow_channel() {
        let win_base = OsString::from(r"C:\Users\Alex\AppData\Local");
        let linux_home = OsString::from("/home/alex");

        for channel in [APP_DIR_RELEASE, APP_DIR_PTB, APP_DIR_CANARY] {
            let win_local = resolve_windows_local_dir(Some(&win_base), channel).unwrap();
            let win_wv = webview_data_dir_for_os(&win_local, true);
            assert_eq!(win_wv, win_local.join("EBWebView"));
            assert!(win_wv.starts_with(&win_local));
            assert!(has_component(&win_wv, VENDOR_DIR));
            assert!(has_component(&win_wv, channel));
            assert!(!win_wv.to_string_lossy().contains("com.seaow.music"));

            let linux_local = resolve_linux_data_dir(None, Some(&linux_home), channel).unwrap();
            let linux_wv = webview_data_dir_for_os(&linux_local, false);
            assert_eq!(linux_wv, linux_local.join("webview"));
            assert!(linux_wv.starts_with(&linux_local));
            assert!(has_component(&linux_wv, VENDOR_DIR));
            assert!(has_component(&linux_wv, channel));
            assert!(!linux_wv.to_string_lossy().contains("com.seaow.music"));
        }

        if let Some(live_local) = crate::local_app_dir() {
            let live_wv = secondary_webview_data_dir().expect("live webview data dir");
            let expected_leaf = if cfg!(target_os = "windows") {
                "EBWebView"
            } else {
                "webview"
            };
            assert!(live_wv.starts_with(&live_local));
            assert!(has_component(&live_wv, VENDOR_DIR));
            assert_eq!(
                live_wv.file_name().and_then(|n| n.to_str()),
                Some(expected_leaf)
            );
            assert!(!live_wv.to_string_lossy().contains("com.seaow.music"));
        }
    }
}
