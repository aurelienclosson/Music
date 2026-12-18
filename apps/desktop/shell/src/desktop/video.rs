//! State and window management for video clips.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
#[cfg(not(target_os = "android"))]
use tauri::{WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Label of the window that holds the picture when it floats.
pub const LABEL: &str = "video";
const EVENT: &str = "seaow://video";
#[cfg(not(target_os = "android"))]
const MARKER: &str = "window.__SEAOW_VIDEO__ = true;";

#[derive(Default)]
pub struct Stage {
    pub(crate) floating: AtomicBool,
    pub(crate) fullscreen: AtomicBool,
    was_maximized: AtomicBool,
}

#[cfg(target_os = "linux")]
pub mod sys {
    use libloading::Library;
    use std::ffi::c_int;

    /// Must be called before GTK initializes on Linux so Xlib allows libmpv and GTK to use X11 concurrently.
    pub fn init_threads() {
        unsafe {
            if let Ok(lib) = Library::new("libX11.so.6").or_else(|_| Library::new("libX11.so")) {
                if let Ok(f) = lib.get::<unsafe extern "C" fn() -> c_int>(b"XInitThreads\0") {
                    let _ = f();
                }
                std::mem::forget(lib);
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
fn main_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "no main window".to_owned())
}

fn say(app: &AppHandle, payload: serde_json::Value) {
    let _ = app.emit(EVENT, payload);
}

#[tauri::command]
pub async fn video_place(
    _app: AppHandle,
    caller: WebviewWindow,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<(), String> {
    if !matches!(caller.label(), "main" | LABEL) {
        return Err("unauthorized_window".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn video_hide(app: AppHandle, caller: WebviewWindow) -> Result<(), String> {
    if !matches!(caller.label(), "main" | LABEL) {
        return Err("unauthorized_window".into());
    }
    let state = app.state::<Stage>();
    if state.floating.load(Ordering::SeqCst) {
        return float(&app, false).await;
    }
    Ok(())
}

pub fn reset(app: &AppHandle) {
    let state = app.state::<Stage>();
    let (was_floating, was_fullscreen, _was_max) = (
        state.floating.swap(false, Ordering::SeqCst),
        state.fullscreen.swap(false, Ordering::SeqCst),
        state.was_maximized.swap(false, Ordering::SeqCst),
    );
    #[cfg(not(target_os = "android"))]
    {
        if let Some(popup) = app.get_webview_window(LABEL) {
            let _ = popup.set_fullscreen(false);
            let _ = popup.set_shadow(true);
            let _ = popup.hide();
        }
        if was_fullscreen {
            if let Ok(main) = main_window(app) {
                let _ = main.set_fullscreen(false);
                let _ = main.set_shadow(true);
                if _was_max && !was_floating {
                    let _ = main.maximize();
                }
            }
        }
    }
    if was_floating {
        say(app, json!({"type": "floating", "on": false}));
    }
    if was_fullscreen {
        crate::player::mirror_fullscreen(app, false);
        say(app, json!({"type": "fullscreen", "on": false}));
    }
}

#[tauri::command]
pub async fn video_float(app: AppHandle, caller: WebviewWindow, on: bool) -> Result<(), String> {
    if !matches!(caller.label(), "main" | LABEL) {
        return Err("unauthorized_window".into());
    }
    float(&app, on).await
}

#[cfg(target_os = "android")]
async fn float(_app: &AppHandle, _on: bool) -> Result<(), String> {
    Err("floating video requires desktop".to_owned())
}

#[cfg(not(target_os = "android"))]
async fn float(app: &AppHandle, on: bool) -> Result<(), String> {
    let state = app.state::<Stage>();
    if on {
        if state.floating.swap(true, Ordering::SeqCst) {
            if let Some(popup) = app.get_webview_window(LABEL) {
                let _ = popup.show();
                let _ = popup.set_focus();
            }
            return Ok(());
        }
        let popup = match app.get_webview_window(LABEL) {
            Some(popup) => popup,
            None => {
                let built = crate::configure_secondary_webview(
                    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into())),
                )
                    .title(crate::app_name(app))
                    .inner_size(720.0, 405.0)
                    .min_inner_size(360.0, 202.0)
                    .decorations(false)
                    .shadow(true)
                    .theme(Some(tauri::Theme::Dark))
                    .background_color(tauri::window::Color(0, 0, 0, 255))
                    .always_on_top(true)
                    .visible(false)
                    .center()
                    .initialization_script(MARKER)
                    .build()
                    .map_err(|e| {
                        state.floating.store(false, Ordering::SeqCst);
                        e.to_string()
                    })?;
                let app_for_close = app.clone();
                built.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        unfloat(&app_for_close);
                    }
                });
                built
            }
        };
        if state.fullscreen.swap(false, Ordering::SeqCst) {
            let was_max = state.was_maximized.swap(false, Ordering::SeqCst);
            if let Ok(main) = main_window(app) {
                let _ = main.set_fullscreen(false);
                let _ = main.set_shadow(true);
                if was_max {
                    let _ = main.maximize();
                }
            }
            crate::player::mirror_fullscreen(app, false);
            say(app, json!({"type": "fullscreen", "on": false}));
        }
        let _ = popup.show();
        let _ = popup.set_focus();
        say(app, json!({"type": "floating", "on": true}));
    } else {
        unfloat(app);
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn unfloat(app: &AppHandle) {
    let state = app.state::<Stage>();
    if !state.floating.swap(false, Ordering::SeqCst) {
        return;
    }
    let was_fullscreen = state.fullscreen.swap(false, Ordering::SeqCst);
    let was_max = state.was_maximized.swap(false, Ordering::SeqCst);
    if let Some(popup) = app.get_webview_window(LABEL) {
        let _ = popup.set_fullscreen(false);
        let _ = popup.set_shadow(true);
        if was_max {
            let _ = popup.unmaximize();
        }
        let _ = popup.hide();
    }
    if was_fullscreen {
        crate::player::mirror_fullscreen(app, false);
        say(app, json!({"type": "fullscreen", "on": false}));
    }
    say(app, json!({"type": "floating", "on": false}));
}

#[tauri::command]
pub async fn video_fullscreen(
    app: AppHandle,
    caller: WebviewWindow,
    on: bool,
) -> Result<(), String> {
    if !matches!(caller.label(), "main" | LABEL) {
        return Err("unauthorized_window".into());
    }
    fullscreen(app, on).await
}

pub async fn fullscreen(app: AppHandle, on: bool) -> Result<(), String> {
    let state = app.state::<Stage>();
    // Atomic swap prevents TOCTOU fullscreen races across concurrent callers.
    if state.fullscreen.swap(on, Ordering::SeqCst) == on {
        return Ok(());
    }
    #[cfg(not(target_os = "android"))]
    {
        let window = match if state.floating.load(Ordering::SeqCst) {
            app.get_webview_window(LABEL)
                .ok_or_else(|| "no video window".to_owned())
        } else {
            main_window(&app)
        } {
            Ok(w) => w,
            Err(e) => {
                state.fullscreen.store(!on, Ordering::SeqCst);
                return Err(e);
            }
        };
        if on {
            let was_max = window.is_maximized().unwrap_or(false);
            state.was_maximized.store(was_max, Ordering::SeqCst);
            if was_max {
                let target_mon = window.current_monitor().ok().flatten();
                let _ = window.unmaximize();
                if let Some(mon) = target_mon {
                    let mp = mon.position();
                    let ms = mon.size();
                    let mx2 = mp.x + ms.width as i32;
                    let my2 = mp.y + ms.height as i32;
                    let on_same_mon = window.outer_position().is_ok_and(|p| {
                        let cx = p.x + 80;
                        let cy = p.y + 80;
                        cx >= mp.x && cx < mx2 && cy >= mp.y && cy < my2
                    });
                    if !on_same_mon {
                        let sz = window
                            .inner_size()
                            .unwrap_or(tauri::PhysicalSize::new(1280, 820));
                        let nx = mp.x + ((ms.width as i32 - sz.width as i32) / 2).max(40);
                        let ny = mp.y + ((ms.height as i32 - sz.height as i32) / 2).max(40);
                        let _ = window.set_position(tauri::PhysicalPosition::new(nx, ny));
                    }
                }
            }
            let _ = window.set_shadow(false);
            if let Err(e) = window.set_fullscreen(true) {
                let _ = window.set_shadow(true);
                if was_max {
                    let _ = window.maximize();
                }
                state.fullscreen.store(false, Ordering::SeqCst);
                return Err(e.to_string());
            }
        } else {
            let was_max = state.was_maximized.swap(false, Ordering::SeqCst);
            if let Err(e) = window.set_fullscreen(false) {
                state.fullscreen.store(true, Ordering::SeqCst);
                return Err(e.to_string());
            }
            let _ = window.set_shadow(true);
            if was_max {
                let _ = window.maximize();
            }
        }
    }
    crate::player::mirror_fullscreen(&app, on);
    say(&app, json!({"type": "fullscreen", "on": on}));
    Ok(())
}

pub fn fit(_app: &AppHandle, _label: &str) {}
