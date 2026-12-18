//! Notification-area icon (system tray).
//!
//! - Click on the icon: shows and focuses the window.
//! - Right-click menu: show Seaow Music, play/pause, previous, next, quit.
//! - Playback entries emit `seaow://player` (`toggle`, `previous`, `next`).

#[cfg(not(target_os = "android"))]
use std::sync::Mutex;

use serde::Deserialize;
#[cfg(not(target_os = "android"))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    Emitter, Wry,
};
use tauri::{AppHandle, Manager, WebviewWindow, Window};

#[cfg(not(target_os = "android"))]
use crate::settings::SettingsStore;

const MAIN: &str = "main";
#[cfg(not(target_os = "android"))]
const EVENT: &str = "seaow://player";
/// Windows cuts tooltips at 127 characters.
#[cfg(not(target_os = "android"))]
const MAX_TOOLTIP: usize = 120;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayLabels {
    pub show: String,
    pub play: String,
    pub pause: String,
    pub previous: String,
    pub next: String,
    pub quit: String,
}

impl Default for TrayLabels {
    fn default() -> Self {
        Self {
            show: "Show Seaow Music".into(),
            play: "Play".into(),
            pause: "Pause".into(),
            previous: "Previous".into(),
            next: "Next".into(),
            quit: "Quit".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayState {
    pub labels: TrayLabels,
    pub playing: bool,
    pub tooltip: String,
}

#[cfg(not(target_os = "android"))]
pub struct Tray {
    icon: TrayIcon,
    shown: Mutex<(TrayLabels, bool, String)>,
}

#[cfg(target_os = "android")]
pub struct Tray;

#[cfg(not(target_os = "android"))]
fn build_menu(app: &AppHandle, labels: &TrayLabels, playing: bool) -> tauri::Result<Menu<Wry>> {
    let show = MenuItem::with_id(app, "show", &labels.show, true, None::<&str>)?;
    let toggle = MenuItem::with_id(
        app,
        "toggle",
        if playing { &labels.pause } else { &labels.play },
        true,
        None::<&str>,
    )?;
    let previous = MenuItem::with_id(app, "previous", &labels.previous, true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", &labels.next, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", &labels.quit, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&show, &separator, &toggle, &previous, &next, &separator, &quit])
}

/// Brings the main window back (also used when a second copy of Seaow Music is started).
#[cfg(not(target_os = "android"))]
pub fn show_main(app: &AppHandle) {
    if let Some(mini) = app.get_webview_window(crate::mini::LABEL) {
        let _ = mini.close();
    }
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg(target_os = "android")]
pub fn show_main(_app: &AppHandle) {}

/// The mini player or main window asks to bring the main window to the front.
#[tauri::command]
pub fn app_show(app: AppHandle, caller: WebviewWindow) -> Result<(), String> {
    if !matches!(caller.label(), "main" | "mini" | "video") {
        return Err("unauthorized_window".into());
    }
    show_main(&app);
    Ok(())
}

#[cfg(not(target_os = "android"))]
impl Tray {
    pub fn create(app: &AppHandle) -> tauri::Result<Self> {
        let labels = TrayLabels::default();
        let menu = build_menu(app, &labels, false)?;
        let app_title = crate::app_name(app);
        let mut builder = TrayIconBuilder::with_id("seaow-music")
            .tooltip(&app_title)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "show" => show_main(app),
                "toggle" | "previous" | "next" => {
                    let _ = app.emit(EVENT, event.id().as_ref());
                }
                "quit" => {
                    crate::shutdown_cleanup(app);
                    app.exit(0);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        Ok(Self {
            icon: builder.build(app)?,
            shown: Mutex::new((labels, false, app_title)),
        })
    }

    fn update(&self, app: &AppHandle, state: TrayState) -> tauri::Result<()> {
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.0 != state.labels || shown.1 != state.playing {
            if let Ok(menu) = build_menu(app, &state.labels, state.playing) {
                if self.icon.set_menu(Some(menu)).is_ok() {
                    shown.0 = state.labels;
                    shown.1 = state.playing;
                }
            }
        }
        let tooltip: String = state.tooltip.trim().chars().take(MAX_TOOLTIP).collect();
        let effective_tooltip = if tooltip.is_empty() {
            crate::app_name(app)
        } else {
            tooltip
        };
        if shown.2 != effective_tooltip
            && self.icon.set_tooltip(Some(effective_tooltip.as_str())).is_ok()
        {
            shown.2 = effective_tooltip;
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
impl Tray {
    pub fn create(_app: &AppHandle) -> Result<Self, String> {
        Ok(Self)
    }

    fn update(&self, _app: &AppHandle, _state: TrayState) -> Result<(), String> {
        Ok(())
    }
}

/// When "close to tray" is on and a system tray icon is active, a close request only hides the window.
#[cfg(not(target_os = "android"))]
pub fn hide_instead_of_closing(window: &Window) -> bool {
    if window.label() != MAIN
        || window.try_state::<Tray>().is_none()
        || !window.state::<SettingsStore>().get().close_to_tray
    {
        return false;
    }
    window.hide().is_ok()
}

#[cfg(target_os = "android")]
pub fn hide_instead_of_closing(_window: &Window) -> bool {
    false
}

#[tauri::command]
pub fn tray_update(app: AppHandle, caller: WebviewWindow, state: TrayState) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    let Some(tray) = app.try_state::<Tray>() else {
        return Ok(());
    };
    tray.update(&app, state).map_err(|e| e.to_string())
}
