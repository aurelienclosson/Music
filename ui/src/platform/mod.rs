//! Platform abstraction (`trait Backend`, `trait Application`, events, commands, wakeup handles)
//! plus the deterministic headless backend, native Windows (`Win32 + DirectComposition + Direct2D
//! 1.1 + DirectWrite`), and native Linux (`GTK3 + Cairo 1.18 + Pango 1.56`) backends.

pub mod headless;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

use std::fmt;
use std::sync::Arc;

use crate::geometry::{Point, Rect, Size};
use crate::layout::{HitTester, PointerCursor, ScrollRegistry, TextMeasurer};
use crate::scene::{DisplayList, ImageCache, ImageData, ImageId, SceneBuilder};

/// Embedded static font face data registered with the OS text engine at startup.
#[derive(Debug, Clone, Copy)]
pub struct FontFaceData {
    pub family: &'static str,
    pub weight: u16,
    pub bytes: &'static [u8],
}

/// Top-level window creation parameters.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub app_id: String,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    pub frameless: bool,
    pub resizable: bool,
    pub always_on_top: bool,
    pub start_minimized: bool,
    pub dark_mode: bool,
    pub fonts: Vec<FontFaceData>,
    pub icon_rgba: Option<(Vec<u8>, u32, u32)>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "mizu".to_owned(),
            app_id: "mizu".to_owned(),
            width: 1280.0,
            height: 800.0,
            min_width: 860.0,
            min_height: 540.0,
            frameless: true,
            resizable: true,
            always_on_top: false,
            start_minimized: false,
            dark_mode: true,
            fonts: Vec::new(),
            icon_rgba: None,
        }
    }
}

/// Mouse button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Active keyboard modifier state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Platform-neutral logical keyboard keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Char(char),
}

/// Events delivered from the OS backend to the application.
#[derive(Debug, Clone, PartialEq)]
pub enum PlatformEvent {
    Resized {
        size: Size,
        scale_factor: f32,
        maximized: bool,
    },
    PointerMoved {
        pos: Point,
    },
    PointerDown {
        pos: Point,
        button: MouseButton,
        click_count: u8,
    },
    PointerUp {
        pos: Point,
        button: MouseButton,
    },
    PointerLeft,
    MouseWheel {
        pos: Point,
        delta_x: f32,
        delta_y: f32,
        modifiers: Modifiers,
    },
    KeyDown {
        key: Key,
        modifiers: Modifiers,
    },
    TextInput(String),
    FocusChanged(bool),
    /// Sent by a background worker via [`WakeupHandle::wake`] to notify of async state changes.
    Wakeup,
    /// Sent only while the previous frame requested animation (`0%` CPU when idle).
    AnimationFrame {
        dt_secs: f32,
    },
    CloseRequested,
}

/// Commands issued by the application to the OS windowing backend.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowCommand {
    Minimize,
    ToggleMaximize,
    Close,
    StartDrag,
    SetCursor(PointerCursor),
    SetDarkMode(bool),
    SetTitle(String),
    SetAlwaysOnTop(bool),
    SetVisible(bool),
    RestoreAndFocus,
    /// Unmaximizes if needed and resizes/pins the window (used for `372x128` Mini-Player).
    SetMode {
        width: f32,
        height: f32,
        min_width: f32,
        min_height: f32,
        resizable: bool,
        always_on_top: bool,
    },
    /// Requests OS process heap compaction after memory peaks (no-op on platforms without it).
    CompactHeap,
    RequestRedraw,
    /// Requests a partial dirty-rect redraw clipped to `Rect` in DIPs.
    RequestRedrawRect(Rect),
}

/// Detects whether the host OS currently prefers dark appearance (`true` by default).
pub fn detect_system_dark_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::detect_windows_dark_mode()
    }
    #[cfg(target_os = "linux")]
    {
        linux::detect_linux_dark_mode()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        true
    }
}

/// Error returned by an OS rendering or windowing backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError {
    pub message: String,
}

impl BackendError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}

/// Thread-safe handle allowing background threads (async I/O, cover decoders, audio clock) to
/// wake an idle OS event loop immediately without busy-polling.
#[derive(Clone)]
pub struct WakeupHandle {
    callback: Arc<dyn Fn() + Send + Sync>,
}

impl fmt::Debug for WakeupHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WakeupHandle").finish_non_exhaustive()
    }
}

impl WakeupHandle {
    pub fn new(callback: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            callback: Arc::new(callback),
        }
    }

    pub fn noop() -> Self {
        Self::new(|| {})
    }

    #[inline]
    pub fn wake(&self) {
        (self.callback)();
    }
}

/// Core OS rendering & windowing backend abstraction.
pub trait Backend {
    fn text_measurer(&self) -> &dyn TextMeasurer;
    fn scale_factor(&self) -> f32;
    fn viewport_size(&self) -> Size;
    fn is_maximized(&self) -> bool;
    fn upload_image(&mut self, id: ImageId, data: &ImageData);
    fn evict_image(&mut self, id: ImageId);
    fn render(&mut self, scene: &DisplayList) -> Result<(), BackendError>;
    fn apply_command(&mut self, cmd: WindowCommand);
    fn read_clipboard_text(&self) -> Option<String> {
        None
    }
}

/// Mutable context exposed to [`Application::on_event`] and [`Application::render`].
pub struct AppContext<'a> {
    pub viewport: Size,
    pub scale_factor: f32,
    pub maximized: bool,
    pub hits: &'a mut HitTester,
    pub scrolls: &'a mut ScrollRegistry,
    pub images: &'a mut ImageCache,
    pub text_measurer: &'a dyn TextMeasurer,
    pub clipboard_text: Option<String>,
    pub commands: &'a mut Vec<WindowCommand>,
    pub wakeup: WakeupHandle,
}

impl AppContext<'_> {
    #[inline]
    pub fn emit(&mut self, cmd: WindowCommand) {
        self.commands.push(cmd);
    }
}

/// Application lifecycle trait driven by any `mizu` backend (Headless, Windows, Linux).
pub trait Application {
    /// Called once when the OS event loop has initialized and a thread-safe [`WakeupHandle`] is ready.
    fn on_init(&mut self, _wakeup: WakeupHandle) {}

    /// Called once the native OS window handle (`HWND` on Windows, X11/Wayland ID on Linux) is ready.
    fn on_native_window_handle(&mut self, _handle: u64) {}

    /// Handles a platform event. Returns `true` if the UI should be re-rendered.
    fn on_event(&mut self, event: PlatformEvent, ctx: &mut AppContext<'_>) -> bool;

    /// Builds the current frame's [`DisplayList`] and registers hit-test regions into `ctx.hits`.
    fn render(&mut self, ctx: &mut AppContext<'_>, scene: &mut SceneBuilder);

    /// Returns `true` when the application currently requires periodic `AnimationFrame` ticks
    /// (for active UI animations or minimized background playback monitoring).
    ///
    /// Returning `false` guarantees `0%` idle CPU with zero armed OS timers.
    fn wants_animation(&self) -> bool {
        false
    }

    /// Optional dirty-rect hint in DIPs: when `Some(rect)`, the backend preserves the previous
    /// frame's hit-test regions and asks [`Self::render`] to emit only the updated sub-region
    /// (skipping full layout and full-screen redraws during `PixelWave`-only animation ticks).
    fn dirty_rect_hint(&self) -> Option<Rect> {
        None
    }

    /// Called once when the OS window is being destroyed so the application can cleanly stop
    /// audio decks and background workers before process exit.
    fn on_exit(&mut self) {}
}
