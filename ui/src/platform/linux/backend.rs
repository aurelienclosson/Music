//! Explicit [`mizu::platform::Backend`](crate::platform::Backend) implementation for Linux
//! powered by Cairo 1.18 + Pango 1.56 + GTK3 (also supports offscreen Cairo image surfaces for
//! deterministic headless testing on machines without `$DISPLAY`).

use std::collections::HashMap;
use std::ffi::{CStr, CString};

use crate::geometry::Size;
use crate::layout::{PointerCursor, TextMeasurer};
use crate::platform::linux::cairo_draw::{execute_display_list, CairoImage};
use crate::platform::linux::ffi;
use crate::platform::linux::pango::PangoEngine;
use crate::platform::{Backend, BackendError, WindowCommand, WindowConfig};
use crate::scene::{DisplayList, ImageData, ImageId};

/// Native Linux rendering and windowing backend implementing [`Backend`].
pub struct LinuxBackend {
    pango: PangoEngine,
    window: *mut ffi::GtkWidget,
    drawing_area: *mut ffi::GtkWidget,
    active_cr: *mut ffi::CairoT,
    offscreen_surface: *mut ffi::CairoSurfaceT,
    offscreen_cr: *mut ffi::CairoT,
    images: HashMap<ImageId, CairoImage>,
    cursor: PointerCursor,
    viewport: Size,
    scale_factor: f32,
    maximized: bool,
    minimized: bool,
    resizable: bool,
    last_root_x: i32,
    last_root_y: i32,
    last_event_time: u32,
    defer_commands: bool,
    pending_commands: Vec<WindowCommand>,
}

impl LinuxBackend {
    /// Creates a live GTK3 + Cairo + Pango backend attached to a `GtkWindow` and `GtkDrawingArea`.
    pub fn new_gtk(
        config: &WindowConfig,
        window: *mut ffi::GtkWidget,
        drawing_area: *mut ffi::GtkWidget,
    ) -> Self {
        Self {
            pango: PangoEngine::new(&config.fonts),
            window,
            drawing_area,
            active_cr: std::ptr::null_mut(),
            offscreen_surface: std::ptr::null_mut(),
            offscreen_cr: std::ptr::null_mut(),
            images: HashMap::new(),
            cursor: PointerCursor::Default,
            viewport: Size::new(config.width, config.height),
            scale_factor: 1.0,
            maximized: false,
            minimized: config.start_minimized,
            resizable: config.resizable,
            last_root_x: 0,
            last_root_y: 0,
            last_event_time: 0,
            defer_commands: false,
            pending_commands: Vec::new(),
        }
    }

    /// Creates an offscreen Cairo + Pango [`LinuxBackend`] with no display server required.
    pub fn new_offscreen(config: &WindowConfig) -> Self {
        let w = config.width.round().max(1.0) as i32;
        let h = config.height.round().max(1.0) as i32;
        let offscreen_surface =
            unsafe { ffi::cairo_image_surface_create(ffi::CAIRO_FORMAT_ARGB32, w, h) };
        let offscreen_cr = unsafe { ffi::cairo_create(offscreen_surface) };
        Self {
            pango: PangoEngine::new(&config.fonts),
            window: std::ptr::null_mut(),
            drawing_area: std::ptr::null_mut(),
            active_cr: std::ptr::null_mut(),
            offscreen_surface,
            offscreen_cr,
            images: HashMap::new(),
            cursor: PointerCursor::Default,
            viewport: Size::new(config.width, config.height),
            scale_factor: 1.0,
            maximized: false,
            minimized: false,
            resizable: config.resizable,
            last_root_x: 0,
            last_root_y: 0,
            last_event_time: 0,
            defer_commands: false,
            pending_commands: Vec::new(),
        }
    }

    #[inline]
    pub fn set_defer_commands(&mut self, defer: bool) {
        self.defer_commands = defer;
    }

    #[inline]
    pub fn take_deferred_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    #[inline]
    pub fn gtk_handles(&self) -> (*mut ffi::GtkWidget, *mut ffi::GtkWidget, bool, i32, i32, u32) {
        (
            self.window,
            self.drawing_area,
            self.maximized,
            self.last_root_x,
            self.last_root_y,
            self.last_event_time,
        )
    }

    #[inline]
    pub fn set_active_cairo(&mut self, cr: *mut ffi::CairoT) {
        self.active_cr = cr;
    }

    #[inline]
    pub fn set_viewport(&mut self, size: Size, scale_factor: f32) {
        self.viewport = size;
        self.scale_factor = scale_factor.max(1.0);
    }

    #[inline]
    pub fn set_window_flags(&mut self, maximized: bool, minimized: bool) {
        self.maximized = maximized;
        self.minimized = minimized;
    }

    #[inline]
    pub fn is_minimized(&self) -> bool {
        self.minimized
    }

    #[inline]
    pub fn is_resizable(&self) -> bool {
        self.resizable
    }

    #[inline]
    pub fn record_pointer_root(&mut self, root_x: f64, root_y: f64, time: u32) {
        self.last_root_x = root_x.round() as i32;
        self.last_root_y = root_y.round() as i32;
        self.last_event_time = time;
    }

    pub fn begin_resize_edge(&self, edge: i32) {
        if !self.window.is_null() {
            unsafe {
                ffi::gtk_window_begin_resize_drag(
                    self.window as *mut ffi::GtkWindow,
                    edge,
                    1,
                    self.last_root_x,
                    self.last_root_y,
                    self.last_event_time,
                );
            }
        }
    }

    pub fn uploaded_image_count(&self) -> usize {
        self.images.len()
    }
}

impl Backend for LinuxBackend {
    fn text_measurer(&self) -> &dyn TextMeasurer {
        &self.pango
    }

    fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    fn viewport_size(&self) -> Size {
        self.viewport
    }

    fn is_maximized(&self) -> bool {
        self.maximized
    }

    fn upload_image(&mut self, id: ImageId, data: &ImageData) {
        if let Some(img) = CairoImage::from_image_data(data) {
            self.images.insert(id, img);
        }
    }

    fn evict_image(&mut self, id: ImageId) {
        self.images.remove(&id);
    }

    fn render(&mut self, scene: &DisplayList) -> Result<(), BackendError> {
        let cr = if !self.active_cr.is_null() {
            self.active_cr
        } else {
            self.offscreen_cr
        };
        if cr.is_null() {
            return Err(BackendError::new("Cairo context is not initialized"));
        }
        execute_display_list(cr, &self.pango, &self.images, scene);
        if !self.offscreen_surface.is_null() && self.active_cr.is_null() {
            unsafe {
                ffi::cairo_surface_flush(self.offscreen_surface);
            }
        }
        Ok(())
    }

    fn apply_command(&mut self, cmd: WindowCommand) {
        if self.window.is_null() {
            if matches!(cmd, WindowCommand::ToggleMaximize) {
                self.maximized = !self.maximized;
            }
            return;
        }
        match cmd {
            WindowCommand::SetCursor(next) => {
                if self.cursor != next {
                    self.cursor = next;
                    apply_gdk_cursor(self.drawing_area, next);
                }
            }
            WindowCommand::CompactHeap => {}
            WindowCommand::RequestRedraw => {
                if !self.drawing_area.is_null() && !self.minimized {
                    unsafe {
                        ffi::gtk_widget_queue_draw(self.drawing_area);
                    }
                }
            }
            WindowCommand::RequestRedrawRect(rect) => {
                if !self.drawing_area.is_null() && !self.minimized {
                    let x0 = rect.x.floor() as i32;
                    let y0 = rect.y.floor() as i32;
                    let w = (rect.right().ceil() as i32 - x0).max(1);
                    let h = (rect.bottom().ceil() as i32 - y0).max(1);
                    unsafe {
                        ffi::gtk_widget_queue_draw_area(self.drawing_area, x0, y0, w, h);
                    }
                }
            }
            other => {
                if let WindowCommand::SetMode { resizable, .. } = &other {
                    self.resizable = *resizable;
                }
                if self.defer_commands {
                    self.pending_commands.push(other);
                } else {
                    execute_deferred_gtk_commands(
                        self.window,
                        self.drawing_area,
                        self.maximized,
                        self.last_root_x,
                        self.last_root_y,
                        self.last_event_time,
                        vec![other],
                    );
                }
            }
        }
    }

    fn read_clipboard_text(&self) -> Option<String> {
        if self.window.is_null() {
            return None;
        }
        unsafe {
            let atom = ffi::gdk_atom_intern_static_string(c"CLIPBOARD".as_ptr());
            let clip = ffi::gtk_clipboard_get(atom);
            if clip.is_null() {
                return None;
            }
            let ptr = ffi::gtk_clipboard_wait_for_text(clip);
            if ptr.is_null() {
                return None;
            }
            let text = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            ffi::g_free(ptr as ffi::gpointer);
            Some(text)
        }
    }
}

impl Drop for LinuxBackend {
    fn drop(&mut self) {
        self.images.clear();
        unsafe {
            if !self.offscreen_cr.is_null() {
                ffi::cairo_destroy(self.offscreen_cr);
            }
            if !self.offscreen_surface.is_null() {
                ffi::cairo_surface_destroy(self.offscreen_surface);
            }
        }
    }
}

/// Executes potentially re-entrant GTK3 window commands strictly outside any `RefCell` borrow.
pub(crate) fn execute_deferred_gtk_commands(
    window: *mut ffi::GtkWidget,
    drawing_area: *mut ffi::GtkWidget,
    maximized: bool,
    last_root_x: i32,
    last_root_y: i32,
    last_event_time: u32,
    commands: Vec<WindowCommand>,
) {
    if window.is_null() {
        return;
    }
    let win = window as *mut ffi::GtkWindow;
    for cmd in commands {
        match cmd {
            WindowCommand::Minimize => unsafe {
                ffi::gtk_window_iconify(win);
            },
            WindowCommand::ToggleMaximize => unsafe {
                if maximized {
                    ffi::gtk_window_unmaximize(win);
                } else {
                    ffi::gtk_window_maximize(win);
                }
            },
            WindowCommand::Close => {
                unsafe {
                    ffi::gtk_widget_destroy(window);
                }
                break;
            }
            WindowCommand::StartDrag => unsafe {
                ffi::gtk_window_begin_move_drag(win, 1, last_root_x, last_root_y, last_event_time);
            },
            WindowCommand::SetDarkMode(dark) => unsafe {
                let settings = ffi::gtk_settings_get_default();
                if !settings.is_null() {
                    ffi::g_object_set(
                        settings as ffi::gpointer,
                        c"gtk-application-prefer-dark-theme".as_ptr(),
                        i32::from(dark),
                        std::ptr::null::<std::ffi::c_void>(),
                    );
                }
            },
            WindowCommand::SetTitle(title) => {
                if let Ok(c_title) = CString::new(title) {
                    unsafe {
                        ffi::gtk_window_set_title(win, c_title.as_ptr());
                    }
                }
            }
            WindowCommand::SetAlwaysOnTop(top) => unsafe {
                ffi::gtk_window_set_keep_above(win, i32::from(top));
            },
            WindowCommand::SetVisible(visible) => unsafe {
                if visible {
                    ffi::gtk_widget_show(window);
                    ffi::gtk_window_present(win);
                } else {
                    ffi::gtk_widget_hide(window);
                }
            },
            WindowCommand::RestoreAndFocus => unsafe {
                ffi::gtk_widget_show(window);
                ffi::gtk_window_deiconify(win);
                ffi::gtk_window_present(win);
            },
            WindowCommand::SetMode {
                width,
                height,
                min_width,
                min_height,
                resizable,
                always_on_top,
            } => unsafe {
                if maximized {
                    ffi::gtk_window_unmaximize(win);
                }
                let geom = ffi::GdkGeometry {
                    min_width: min_width.round() as i32,
                    min_height: min_height.round() as i32,
                    max_width: 0,
                    max_height: 0,
                    base_width: 0,
                    base_height: 0,
                    width_inc: 0,
                    height_inc: 0,
                    min_aspect: 0.0,
                    max_aspect: 0.0,
                    win_gravity: 1,
                };
                ffi::gtk_window_set_geometry_hints(
                    win,
                    std::ptr::null_mut(),
                    &geom,
                    ffi::GDK_HINT_MIN_SIZE,
                );
                ffi::gtk_window_set_resizable(win, i32::from(resizable));
                ffi::gtk_window_set_keep_above(win, i32::from(always_on_top));
                ffi::gtk_window_resize(win, width.round() as i32, height.round() as i32);
                if !drawing_area.is_null() {
                    ffi::gtk_widget_queue_draw(drawing_area);
                }
            },
            WindowCommand::SetCursor(next) => apply_gdk_cursor(drawing_area, next),
            WindowCommand::CompactHeap => {}
            WindowCommand::RequestRedraw => {
                if !drawing_area.is_null() {
                    unsafe {
                        ffi::gtk_widget_queue_draw(drawing_area);
                    }
                }
            }
            WindowCommand::RequestRedrawRect(rect) => {
                if !drawing_area.is_null() {
                    let x0 = rect.x.floor() as i32;
                    let y0 = rect.y.floor() as i32;
                    let w = (rect.right().ceil() as i32 - x0).max(1);
                    let h = (rect.bottom().ceil() as i32 - y0).max(1);
                    unsafe {
                        ffi::gtk_widget_queue_draw_area(drawing_area, x0, y0, w, h);
                    }
                }
            }
        }
    }
}

fn apply_gdk_cursor(widget: *mut ffi::GtkWidget, cursor: PointerCursor) {
    if widget.is_null() {
        return;
    }
    let name = match cursor {
        PointerCursor::Default => c"default",
        PointerCursor::Pointer => c"pointer",
        PointerCursor::Grabbing => c"grabbing",
        PointerCursor::Text => c"text",
        PointerCursor::ResizeEW => c"ew-resize",
    };
    unsafe {
        let gdk_win = ffi::gtk_widget_get_window(widget);
        if gdk_win.is_null() {
            return;
        }
        let display = ffi::gdk_window_get_display(gdk_win);
        if display.is_null() {
            return;
        }
        let gdk_cur = ffi::gdk_cursor_new_from_name(display, name.as_ptr());
        ffi::gdk_window_set_cursor(gdk_win, gdk_cur);
        if !gdk_cur.is_null() {
            ffi::g_object_unref(gdk_cur as ffi::gpointer);
        }
    }
}

const _: fn() = || {
    fn assert_backend<B: Backend>() {}
    assert_backend::<LinuxBackend>();
};
