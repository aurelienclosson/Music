//! The mini player: a small always-on-top window with cover, title, and controls.

#[cfg(not(target_os = "android"))]
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, WebviewWindow};

pub const LABEL: &str = "mini";
#[cfg(not(target_os = "android"))]
const MARKER: &str = "window.__SEAOW_MINI__ = true;";
#[cfg(not(target_os = "android"))]
const WIDTH: f64 = 372.0;
#[cfg(not(target_os = "android"))]
const HEIGHT: f64 = 128.0;
#[cfg(not(target_os = "android"))]
const MARGIN: f64 = 16.0;

/// Opens the mini player, or closes the open one. Returns whether it is open now.
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn mini_toggle(_app: AppHandle, caller: WebviewWindow) -> Result<bool, String> {
    crate::require_main_window(&caller)?;
    Ok(false)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn mini_toggle(app: AppHandle, caller: WebviewWindow) -> Result<bool, String> {
    if !matches!(caller.label(), "main" | "mini") {
        return Err("unauthorized_window".into());
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        window.close().map_err(|e| e.to_string())?;
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
        return Ok(false);
    }
    let mut builder = crate::configure_secondary_webview(
        WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html".into())),
    )
        .title(crate::app_name(&app))
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .shadow(true)
        .theme(Some(tauri::Theme::Dark))
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .always_on_top(true)
        .skip_taskbar(true)
        .initialization_script(MARKER);
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let min_x = f64::from(area.position.x) / scale;
        let min_y = f64::from(area.position.y) / scale;
        let x = (f64::from(area.position.x) + f64::from(area.size.width)) / scale - WIDTH - MARGIN;
        let y = (f64::from(area.position.y) + f64::from(area.size.height)) / scale - HEIGHT - MARGIN;
        builder = builder.position(x.max(min_x), y.max(min_y));
    }
    builder
        .build()
        .map(|_| {
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.hide();
            }
            true
        })
        .map_err(|e| {
            log::warn!("the mini player could not be opened: {e}");
            "mini_failed".to_owned()
        })
}
