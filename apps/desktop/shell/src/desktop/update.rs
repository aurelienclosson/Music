//! Updates from the About page: looks for a newer signed version of this channel on
//! `https://cdn.seaow.com/updates/<channel>/latest.json` (and legacy alias `music.seaow.com`) and installs it.

use serde::Serialize;
#[cfg(not(target_os = "android"))]
use serde_json::json;
#[cfg(not(target_os = "android"))]
use tauri::Emitter;
use tauri::{AppHandle, WebviewWindow};
#[cfg(not(target_os = "android"))]
use tauri_plugin_updater::UpdaterExt;

#[cfg(any(not(target_os = "android"), test))]
const ALLOWED_UPDATE_HOSTS: &[&str] = &["cdn.seaow.com", "music.seaow.com"];

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// Ensures update download URLs are pinned exclusively to `https://{cdn,music}.seaow.com/updates/...`.
#[cfg(any(not(target_os = "android"), test))]
fn is_pinned_update_url(url: &tauri::Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|h| {
            ALLOWED_UPDATE_HOSTS
                .iter()
                .any(|allowed| h.eq_ignore_ascii_case(allowed))
        })
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with("/updates/")
}

/// Checks for a newer signed version with retries on transient network errors.
#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    caller: WebviewWindow,
) -> Result<Option<UpdateInfo>, String> {
    crate::require_main_window(&caller)?;
    #[cfg(target_os = "android")]
    {
        let _ = app;
        return Ok(None);
    }
    #[cfg(not(target_os = "android"))]
    {
        let updater = app.updater().map_err(|e| {
            log::warn!("updater unavailable: {e}");
            "update_unavailable".to_owned()
        })?;
        for attempt in 0..3 {
            match updater.check().await {
                Ok(found) => {
                    return Ok(found.and_then(|u| {
                        if !is_pinned_update_url(&u.download_url) {
                            log::warn!("refused unpinned update URL");
                            return None;
                        }
                        Some(UpdateInfo {
                            version: u.version.clone(),
                            notes: u.body.clone(),
                        })
                    }));
                }
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    let is_transient = err_str.contains("timeout")
                        || err_str.contains("connection reset")
                        || err_str.contains("connection closed")
                        || err_str.contains("503")
                        || err_str.contains("502")
                        || err_str.contains("504")
                        || err_str.contains("broken pipe");
                    if is_transient && attempt + 1 < 3 {
                        log::warn!(
                            "update check transient error (attempt {}): {e}; retrying...",
                            attempt + 1
                        );
                        tokio::time::sleep(std::time::Duration::from_millis(300 * (1 << attempt)))
                            .await;
                        continue;
                    }
                    log::warn!("update check failed: {e}");
                    break;
                }
            }
        }
        Err("update_check_failed".to_owned())
    }
}

/// Downloads the newer signed version and installs it (via signature-verified shadow binary in
/// `%LOCALAPPDATA%\Seaow\Seaow Music\bin\seaow-music.exe` or NSIS installer).
/// `seaow://update` carries `{type: "stage", stage}` and `{type: "progress", got, total, percent}`.
#[tauri::command]
pub async fn update_install(app: AppHandle, caller: WebviewWindow) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    #[cfg(target_os = "android")]
    {
        let _ = app;
        return Err("update_unavailable".to_owned());
    }
    #[cfg(not(target_os = "android"))]
    {
        crate::player::halt(&app);
        let _ = app.emit("seaow://update", json!({"type": "stage", "stage": "preparing"}));

        let updater = app
            .updater()
            .map_err(|_| "update_unavailable".to_owned())?;
        let update = updater
            .check()
            .await
            .map_err(|e| {
                log::warn!("update check failed: {e}");
                "update_check_failed".to_owned()
            })?
            .ok_or_else(|| "up_to_date".to_owned())?;

        if !is_pinned_update_url(&update.download_url) {
            return Err("update_unpinned_host".to_owned());
        }

        let events = app.clone();
        let mut got = 0u64;
        let mut last_pct = 0u64;
        let _ = events.emit("seaow://update", json!({"type": "stage", "stage": "downloading"}));

        let bytes = update
            .download(
                move |chunk, total| {
                    got += chunk as u64;
                    if let Some(t) = total.filter(|&t| t > 0) {
                        let pct = ((got * 100) / t).min(100);
                        if pct > last_pct || got >= t {
                            last_pct = pct;
                            let _ = events.emit(
                                "seaow://update",
                                json!({"type": "progress", "got": got, "total": t, "percent": pct}),
                            );
                        }
                    }
                },
                || {},
            )
            .await
            .map_err(|e| {
                log::warn!("update could not be downloaded: {e}");
                "update_install_failed".to_owned()
            })?;

        let _ = app.emit("seaow://update", json!({"type": "stage", "stage": "installing"}));
        tokio::time::sleep(std::time::Duration::from_millis(650)).await;

        let url_str = update.download_url.as_str().to_ascii_lowercase();
        if !url_str.ends_with("-setup.exe") {
            return crate::install_shadow_update(&update.version, &bytes, &update.signature);
        }

        update.install(bytes).map_err(|e| {
            log::warn!("update could not be installed: {e}");
            "update_install_failed".to_owned()
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_updater_pins_https_seaow_update_hosts() {
        assert!(is_pinned_update_url(
            &tauri::Url::parse("https://cdn.seaow.com/updates/release/1.0.5/app.exe").unwrap()
        ));
        assert!(is_pinned_update_url(
            &tauri::Url::parse("https://music.seaow.com/updates/release/1.0.0/app.exe").unwrap()
        ));
        for bad in [
            "http://cdn.seaow.com/updates/release/1.0.0/app.exe",
            "http://music.seaow.com/updates/release/1.0.0/app.exe",
            "https://evil.example/updates/release/1.0.0/app.exe",
            "https://cdn.seaow.com:8443/updates/release/1.0.0/app.exe",
            "https://user:pass@cdn.seaow.com/updates/release/1.0.0/app.exe",
            "https://cdn.seaow.com/other/app.exe",
        ] {
            assert!(!is_pinned_update_url(&tauri::Url::parse(bad).unwrap()), "{bad}");
        }
    }
}
