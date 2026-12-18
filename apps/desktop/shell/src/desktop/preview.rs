//! The CSS preview window: renders demo data so the user can preview custom CSS safely.

#[cfg(not(target_os = "android"))]
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, WebviewWindow};

#[cfg(not(target_os = "android"))]
const LABEL: &str = "css-preview";
#[cfg(not(target_os = "android"))]
const MARKER: &str = "window.__SEAOW_PREVIEW__ = true;";
#[cfg(not(target_os = "android"))]
const MAX_TITLE: usize = 80;

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn css_preview_open(
    _app: AppHandle,
    caller: WebviewWindow,
    _title: String,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    Ok(())
}

/// Opens the preview window, or brings the open one to the front.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn css_preview_open(
    app: AppHandle,
    caller: WebviewWindow,
    title: String,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let title: String = title
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TITLE)
        .collect();
    crate::configure_secondary_webview(
        WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html".into())),
    )
        .title(if title.trim().is_empty() {
            "Seaow Music"
        } else {
            title.trim()
        })
        .inner_size(1180.0, 760.0)
        .min_inner_size(800.0, 560.0)
        .decorations(false)
        .shadow(true)
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(12, 13, 18, 255))
        .center()
        .initialization_script(MARKER)
        .build()
        .map(|_| ())
        .map_err(|e| {
            log::warn!("the CSS preview window could not be opened: {e}");
            "preview_failed".to_owned()
        })
}
