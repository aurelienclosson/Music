//! Tauri `AppHandle` storage path wrappers layered on top of `seaowcore::library::paths`.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

pub use seaowcore::library::paths::*;

/// Channel folder resolved from the active Tauri configuration (`productName` / `identifier`).
pub fn channel_for_app(app: &AppHandle) -> &'static str {
    let product = app.config().product_name.as_deref().unwrap_or("");
    let id = app.config().identifier.as_str();
    if !product.is_empty() {
        channel_folder_name(product)
    } else {
        channel_folder_name(id)
    }
}

/// Application config directory (`settings.json`) obeying `Seaow/Music` on all platforms.
pub fn app_config_dir(app: &AppHandle) -> std::io::Result<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let base = app
            .path()
            .app_config_dir()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, e.to_string()))?;
        Ok(resolve_android_scoped_dir(&base))
    }
    #[cfg(not(target_os = "android"))]
    {
        let channel = channel_for_app(app);
        desktop_config_dir_for_channel(channel)
            .or_else(|| app.path().app_config_dir().ok().map(|b| seaow_app_path(&b, channel)))
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "config dir unavailable"))
    }
}

/// Application local data directory (`identity.json`, `offline/`, `native/`, `bin/`, `covers/`, `EBWebView/`).
pub fn app_local_data_dir(app: &AppHandle) -> std::io::Result<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let base = app
            .path()
            .app_local_data_dir()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, e.to_string()))?;
        Ok(resolve_android_scoped_dir(&base))
    }
    #[cfg(not(target_os = "android"))]
    {
        let channel = channel_for_app(app);
        desktop_local_dir_for_channel(channel)
            .or_else(|| app.path().app_local_data_dir().ok().map(|b| seaow_app_path(&b, channel)))
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "local data dir unavailable"))
    }
}

/// Application logs directory obeying `Seaow/<channel>/logs` across Desktop and Android.
pub fn app_logs_dir(app: &AppHandle) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        app.path()
            .app_log_dir()
            .or_else(|_| app.path().app_local_data_dir())
            .map(|base| resolve_android_scoped_dir(&base).join("logs"))
            .unwrap_or_else(|_| seaow_app_path(&std::env::temp_dir(), APP_DIR_RELEASE).join("logs"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let channel = channel_for_app(app);
        desktop_local_dir_for_channel(channel)
            .map(|dir| dir.join("logs"))
            .or_else(|| app.path().app_log_dir().ok().map(|b| seaow_app_path(&b, channel).join("logs")))
            .unwrap_or_else(|| seaow_app_path(&std::env::temp_dir(), channel).join("logs"))
    }
}
