//! Centralized storage path hierarchy for Seaow Music across Windows, Linux, and Android.
//!
//! All user data, configuration, caches, offline encrypted containers, diagnostics logs,
//! and Shadow Updater binaries live under a parent `Seaow` folder so future Seaow
//! applications share a clean, predictable directory layout:
//!
//! - Windows:
//!   - Config (Roaming): `%APPDATA%\Seaow\Music` (or `Music PTB` / `Music Canary`)
//!   - Data (Local): `%LOCALAPPDATA%\Seaow\Music` (and PTB / Canary variants)
//! - Linux:
//!   - Config: `$XDG_CONFIG_HOME/Seaow/Music` or `~/.config/Seaow/Music`
//!   - Data: `$XDG_DATA_HOME/Seaow/Music` or `~/.local/share/Seaow/Music`
//! - Android (within Scoped Storage app directories):
//!   - `<app_config_dir>/Seaow/Music`
//!   - `<app_local_data_dir>/Seaow/Music`
//!   - `<app_data_dir>/Seaow/Music/ui-bundles`
//!   - `<app_log_dir>/Seaow/Music/logs`

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub const VENDOR_DIR: &str = "Seaow";
pub const APP_DIR_RELEASE: &str = "Music";
pub const APP_DIR_BETA: &str = "Music Beta";
pub const APP_DIR_NIGHTLY: &str = "Music Nightly";
pub const APP_DIR_PTB: &str = "Music PTB";
pub const APP_DIR_CANARY: &str = "Music Canary";

/// Resolves the channel-specific folder name inside the parent `Seaow` directory.
pub fn channel_folder_name(product_or_identifier: &str) -> &'static str {
    let lower = product_or_identifier.to_ascii_lowercase();
    if lower.contains("nightly") {
        APP_DIR_NIGHTLY
    } else if lower.contains("beta") {
        APP_DIR_BETA
    } else if lower.contains("canary") {
        APP_DIR_CANARY
    } else if lower.contains("ptb") {
        APP_DIR_PTB
    } else {
        APP_DIR_RELEASE
    }
}

/// Infers the channel folder name from an executable file stem before Tauri initializes.
pub fn channel_from_current_exe() -> &'static str {
    let exe_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    channel_folder_name(&exe_name)
}

/// Builds `<base>/Seaow/<channel>`.
pub fn seaow_app_path(base: &Path, channel_folder: &str) -> PathBuf {
    base.join(VENDOR_DIR).join(channel_folder)
}

/// Resolves the Windows roaming config path (`%APPDATA%\Seaow\<channel>`).
pub fn resolve_windows_roaming_dir(appdata: Option<&OsStr>, channel_folder: &str) -> Option<PathBuf> {
    let base = appdata.filter(|v| !v.is_empty()).map(PathBuf::from)?;
    Some(seaow_app_path(&base, channel_folder))
}

/// Resolves the Windows local data path (`%LOCALAPPDATA%\Seaow\<channel>`).
pub fn resolve_windows_local_dir(localappdata: Option<&OsStr>, channel_folder: &str) -> Option<PathBuf> {
    let base = localappdata.filter(|v| !v.is_empty()).map(PathBuf::from)?;
    Some(seaow_app_path(&base, channel_folder))
}

/// Resolves the Linux config path (`$XDG_CONFIG_HOME/Seaow/<channel>` or `~/.config/Seaow/<channel>`).
pub fn resolve_linux_config_dir(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    channel_folder: &str,
) -> Option<PathBuf> {
    let base = xdg_config_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
    Some(seaow_app_path(&base, channel_folder))
}

/// Resolves the Linux local data path (`$XDG_DATA_HOME/Seaow/<channel>` or `~/.local/share/Seaow/<channel>`).
pub fn resolve_linux_data_dir(
    xdg_data_home: Option<&OsStr>,
    home: Option<&OsStr>,
    channel_folder: &str,
) -> Option<PathBuf> {
    let base = xdg_data_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(seaow_app_path(&base, channel_folder))
}

/// Resolves a Scoped Storage Android path (`<android_base>/Seaow/Music`).
pub fn resolve_android_scoped_dir(android_base: &Path) -> PathBuf {
    seaow_app_path(android_base, APP_DIR_RELEASE)
}

/// Local data directory for Desktop (or pre-init contexts) using the `Seaow/<channel>` layout.
pub fn desktop_local_dir_for_channel(channel_folder: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        resolve_windows_local_dir(std::env::var_os("LOCALAPPDATA").as_deref(), channel_folder)
    }
    #[cfg(not(target_os = "windows"))]
    {
        resolve_linux_data_dir(
            std::env::var_os("XDG_DATA_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
            channel_folder,
        )
    }
}

/// Roaming / config directory for Desktop using the `Seaow/<channel>` layout.
pub fn desktop_config_dir_for_channel(channel_folder: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        resolve_windows_roaming_dir(std::env::var_os("APPDATA").as_deref(), channel_folder)
    }
    #[cfg(not(target_os = "windows"))]
    {
        resolve_linux_config_dir(
            std::env::var_os("XDG_CONFIG_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
            channel_folder,
        )
    }
}

/// Local data directory inferred from the running executable (used early before Tauri setup).
pub fn local_app_dir() -> Option<PathBuf> {
    desktop_local_dir_for_channel(channel_from_current_exe())
}

/// Config directory inferred from the running executable.
pub fn config_app_dir() -> Option<PathBuf> {
    desktop_config_dir_for_channel(channel_from_current_exe())
}

/// Android OTA UI bundle storage directory obeying `<app_data_dir>/Seaow/Music/ui-bundles`.
pub fn android_ui_bundles_dir(app_data_dir: &Path) -> PathBuf {
    resolve_android_scoped_dir(app_data_dir).join("ui-bundles")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn channel_folder_names_isolate_release_ptb_and_canary() {
        assert_eq!(channel_folder_name("Seaow Music"), "Music");
        assert_eq!(channel_folder_name("com.seaow.music"), "Music");
        assert_eq!(channel_folder_name("seaow-music"), "Music");
        assert_eq!(channel_folder_name("Seaow Music PTB"), "Music PTB");
        assert_eq!(channel_folder_name("com.seaow.music.ptb"), "Music PTB");
        assert_eq!(channel_folder_name("seaow-music-ptb"), "Music PTB");
        assert_eq!(channel_folder_name("Seaow Music Canary"), "Music Canary");
        assert_eq!(channel_folder_name("com.seaow.music.canary"), "Music Canary");
        assert_eq!(channel_folder_name("seaow-music-canary"), "Music Canary");
        assert_eq!(channel_folder_name("Seaow Music Beta"), "Music Beta");
        assert_eq!(channel_folder_name("com.seaow.music.beta"), "Music Beta");
        assert_eq!(channel_folder_name("seaow-music-beta"), "Music Beta");
        assert_eq!(channel_folder_name("Seaow Music Nightly"), "Music Nightly");
        assert_eq!(channel_folder_name("com.seaow.music.nightly"), "Music Nightly");
        assert_eq!(channel_folder_name("seaow-music-nightly"), "Music Nightly");
    }

    #[test]
    fn windows_paths_nest_all_channels_under_seaow_parent() {
        let roaming = OsString::from(r"C:\Users\Alex\AppData\Roaming");
        let local = OsString::from(r"C:\Users\Alex\AppData\Local");

        assert_eq!(
            resolve_windows_roaming_dir(Some(&roaming), APP_DIR_RELEASE).unwrap(),
            PathBuf::from(r"C:\Users\Alex\AppData\Roaming").join("Seaow").join("Music")
        );
        assert_eq!(
            resolve_windows_local_dir(Some(&local), APP_DIR_RELEASE).unwrap().join("bin"),
            PathBuf::from(r"C:\Users\Alex\AppData\Local").join("Seaow").join("Music").join("bin")
        );
        assert_eq!(
            resolve_windows_local_dir(Some(&local), APP_DIR_PTB).unwrap().join("offline"),
            PathBuf::from(r"C:\Users\Alex\AppData\Local").join("Seaow").join("Music PTB").join("offline")
        );
        assert_eq!(
            resolve_windows_roaming_dir(Some(&roaming), APP_DIR_CANARY).unwrap().join("settings.json"),
            PathBuf::from(r"C:\Users\Alex\AppData\Roaming").join("Seaow").join("Music Canary").join("settings.json")
        );
        assert!(resolve_windows_roaming_dir(None, APP_DIR_RELEASE).is_none());
        assert!(resolve_windows_local_dir(Some(OsStr::new("")), APP_DIR_RELEASE).is_none());
    }

    #[test]
    fn linux_paths_respect_xdg_and_home_fallbacks_under_seaow_parent() {
        let home = OsString::from("/home/alex");
        let xdg_cfg = OsString::from("/home/alex/.custom-config");
        let xdg_data = OsString::from("/home/alex/.custom-share");

        assert_eq!(
            resolve_linux_config_dir(None, Some(&home), APP_DIR_RELEASE).unwrap(),
            PathBuf::from("/home/alex/.config/Seaow/Music")
        );
        assert_eq!(
            resolve_linux_data_dir(None, Some(&home), APP_DIR_RELEASE).unwrap(),
            PathBuf::from("/home/alex/.local/share/Seaow/Music")
        );
        assert_eq!(
            resolve_linux_config_dir(Some(&xdg_cfg), Some(&home), APP_DIR_PTB).unwrap(),
            PathBuf::from("/home/alex/.custom-config/Seaow/Music PTB")
        );
        assert_eq!(
            resolve_linux_data_dir(Some(&xdg_data), Some(&home), APP_DIR_CANARY).unwrap(),
            PathBuf::from("/home/alex/.custom-share/Seaow/Music Canary")
        );
    }

    #[test]
    fn android_scoped_storage_paths_nest_under_seaow_music() {
        let files_dir = Path::new("/data/user/0/com.seaow.music/files");
        assert_eq!(
            resolve_android_scoped_dir(files_dir),
            PathBuf::from("/data/user/0/com.seaow.music/files/Seaow/Music")
        );
        assert_eq!(
            resolve_android_scoped_dir(files_dir).join("offline"),
            PathBuf::from("/data/user/0/com.seaow.music/files/Seaow/Music/offline")
        );
        assert_eq!(
            android_ui_bundles_dir(files_dir),
            PathBuf::from("/data/user/0/com.seaow.music/files/Seaow/Music/ui-bundles")
        );
    }
}
