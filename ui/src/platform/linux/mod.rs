//! Native Linux event loop (`GTK3 + Cairo 1.18 + Pango 1.56 + FontConfig`) implementing `mizu`.
//!
//! Strictly event-driven with `0%` idle CPU:
//! - Sleeps inside `gtk_main()` until input or `g_idle_add` wakeup arrives.
//! - Arms `g_timeout_add` (`16 ms` visible, `250 ms` minimized) ONLY while animating or gliding.
//! - Supports frameless window dragging (`HitKind::WindowDrag`), 6-DIP resize borders, Mini-Player
//!   `372x128` always-on-top mode, HiDPI scaling, embedded `Google Sans` + CJK/emoji Pango shaping,
//!   and immediate post-upload CPU buffer release.

pub mod backend;
pub(crate) mod cairo_draw;
mod ffi;
pub(crate) mod pango;
mod signals;

pub use backend::LinuxBackend;

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::color::Color;
use crate::layout::{HitTester, ScrollRegistry};
use crate::platform::{
    AppContext, Application, Backend, BackendError, PlatformEvent, WakeupHandle, WindowCommand,
    WindowConfig,
};
use crate::scene::{AnimationClock, ImageCache, SceneBuilder};

/// Detects Linux dark theme preference via `GTK_THEME` (defaults to dark).
pub fn detect_linux_dark_mode() -> bool {
    if let Ok(theme) = std::env::var("GTK_THEME") {
        let lower = theme.to_ascii_lowercase();
        if lower.contains("light") {
            return false;
        }
        if lower.contains("dark") {
            return true;
        }
    }
    true
}

pub(super) struct GtkAppHost<A: Application> {
    pub(super) alive: Arc<AtomicBool>,
    pub(super) app: A,
    pub(super) backend: LinuxBackend,
    pub(super) hits: HitTester,
    pub(super) scrolls: ScrollRegistry,
    pub(super) images: ImageCache,
    pub(super) clock: AnimationClock,
    pub(super) wakeup: WakeupHandle,
    pub(super) timer_tag: Option<u32>,
    pub(super) tick_callback_id: Option<u32>,
    pub(super) timer_interval_ms: Option<u32>,
    pub(super) force_full_next_paint: bool,
    exited: bool,
}

pub(super) struct DeferredGtkBatch {
    pub(super) window: *mut ffi::GtkWidget,
    pub(super) drawing_area: *mut ffi::GtkWidget,
    pub(super) maximized: bool,
    pub(super) last_root_x: i32,
    pub(super) last_root_y: i32,
    pub(super) last_event_time: u32,
    pub(super) commands: Vec<WindowCommand>,
}

impl DeferredGtkBatch {
    pub(super) fn execute(self) {
        if !self.commands.is_empty() {
            backend::execute_deferred_gtk_commands(
                self.window,
                self.drawing_area,
                self.maximized,
                self.last_root_x,
                self.last_root_y,
                self.last_event_time,
                self.commands,
            );
        }
    }
}

impl<A: Application> GtkAppHost<A> {
    pub(super) fn dispatch_event(
        &mut self,
        host_ptr: *mut RefCell<Self>,
        event: PlatformEvent,
        read_clipboard: bool,
    ) -> (bool, DeferredGtkBatch) {
        let mut commands = Vec::new();
        let clipboard = if read_clipboard {
            self.backend.read_clipboard_text()
        } else {
            None
        };
        let needs_redraw = {
            let mut ctx = AppContext {
                viewport: self.backend.viewport_size(),
                scale_factor: self.backend.scale_factor(),
                maximized: self.backend.is_maximized(),
                hits: &mut self.hits,
                scrolls: &mut self.scrolls,
                images: &mut self.images,
                text_measurer: self.backend.text_measurer(),
                clipboard_text: clipboard,
                commands: &mut commands,
                wakeup: self.wakeup.clone(),
            };
            self.app.on_event(event, &mut ctx)
        };
        if needs_redraw
            && !commands.iter().any(|c| {
                matches!(
                    c,
                    WindowCommand::RequestRedraw | WindowCommand::RequestRedrawRect(_)
                )
            })
        {
            commands.push(WindowCommand::RequestRedraw);
        }
        for cmd in commands {
            if matches!(
                cmd,
                WindowCommand::RequestRedraw
                    | WindowCommand::SetMode { .. }
                    | WindowCommand::RestoreAndFocus
            ) {
                self.force_full_next_paint = true;
            }
            self.backend.apply_command(cmd);
        }
        let want = self.app.wants_animation() || self.scrolls.has_active_inertia();
        self.update_timer(host_ptr, want);
        let (window, drawing_area, maximized, last_root_x, last_root_y, last_event_time) =
            self.backend.gtk_handles();
        let batch = DeferredGtkBatch {
            window,
            drawing_area,
            maximized,
            last_root_x,
            last_root_y,
            last_event_time,
            commands: self.backend.take_deferred_commands(),
        };
        (needs_redraw, batch)
    }

    /// Switches between compositor-locked `GdkFrameClock` VSync (`60/120/144/240 Hz` when visible),
    /// low-power `250 ms` timer when minimized, and complete idle (`0%` CPU) when inactive.
    /// Returns `true` if a running `g_timeout_add` source was removed/replaced.
    pub(super) fn update_timer(&mut self, host_ptr: *mut RefCell<Self>, want_active: bool) -> bool {
        let desired = AnimationClock::desired_interval_ms(want_active, self.backend.is_minimized());
        let want_frame_clock = want_active && !self.backend.is_minimized();
        let drawing_area = self.backend.gtk_handles().1;

        if want_frame_clock && !drawing_area.is_null() {
            let replaced = self.timer_tag.is_some();
            if let Some(tag) = self.timer_tag.take() {
                unsafe {
                    ffi::g_source_remove(tag);
                }
            }
            self.timer_interval_ms = desired;
            if self.tick_callback_id.is_none() {
                let id = unsafe {
                    ffi::gtk_widget_add_tick_callback(
                        drawing_area,
                        signals::on_frame_tick::<A>,
                        host_ptr as ffi::gpointer,
                        None,
                    )
                };
                if id != 0 {
                    self.tick_callback_id = Some(id);
                }
            }
            return replaced;
        }

        if let Some(tick_id) = self.tick_callback_id.take() {
            if !drawing_area.is_null() {
                unsafe {
                    ffi::gtk_widget_remove_tick_callback(drawing_area, tick_id);
                }
            }
        }
        if desired == self.timer_interval_ms && self.timer_tag.is_some() == desired.is_some() {
            return false;
        }
        let replaced = self.timer_tag.is_some();
        if let Some(tag) = self.timer_tag.take() {
            unsafe {
                ffi::g_source_remove(tag);
            }
        }
        self.timer_interval_ms = desired;
        match desired {
            Some(ms) => {
                let tag = unsafe {
                    ffi::g_timeout_add(
                        ms,
                        signals::on_animation_timer::<A>,
                        host_ptr as ffi::gpointer,
                    )
                };
                self.timer_tag = Some(tag);
            }
            None => self.clock.mark_idle(),
        }
        replaced
    }

    pub(super) fn paint(&mut self, cr: *mut ffi::CairoT, host_ptr: *mut RefCell<Self>) -> DeferredGtkBatch {
        self.clock.begin_frame();
        let mut cx1 = 0.0f64;
        let mut cy1 = 0.0f64;
        let mut cx2 = 0.0f64;
        let mut cy2 = 0.0f64;
        unsafe {
            ffi::cairo_clip_extents(cr, &mut cx1, &mut cy1, &mut cx2, &mut cy2);
        }
        // Only authorize partial dirty-rect rendering when no full redraw is pending AND GTK3's
        // exposed clip fits cleanly within the integer-aligned dirty rect.
        let force_full = std::mem::replace(&mut self.force_full_next_paint, false);
        let partial = (!force_full)
            .then(|| self.app.dirty_rect_hint())
            .flatten()
            .filter(|r| {
                !r.is_empty()
                    && cx2 > cx1
                    && cy2 > cy1
                    && cx1 >= f64::from(r.x.floor()) - 0.5
                    && cy1 >= f64::from(r.y.floor()) - 0.5
                    && cx2 <= f64::from(r.right().ceil()) + 0.5
                    && cy2 <= f64::from(r.bottom().ceil()) + 0.5
            });
        if partial.is_none() {
            self.hits.clear();
        }
        let mut commands = Vec::new();
        let mut builder = SceneBuilder::new(Color::from_hex(0x161210));
        if let Some(dirty) = partial {
            builder.set_dirty_rect(dirty);
        }
        {
            let mut ctx = AppContext {
                viewport: self.backend.viewport_size(),
                scale_factor: self.backend.scale_factor(),
                maximized: self.backend.is_maximized(),
                hits: &mut self.hits,
                scrolls: &mut self.scrolls,
                images: &mut self.images,
                text_measurer: self.backend.text_measurer(),
                clipboard_text: None,
                commands: &mut commands,
                wakeup: self.wakeup.clone(),
            };
            self.app.render(&mut ctx, &mut builder);
        }
        let scene = builder.finish();
        let want_anim =
            scene.needs_animation || self.app.wants_animation() || self.scrolls.has_active_inertia();

        let (evictions, uploads) = self.images.drain_sync_release_cpu();
        for id in evictions {
            self.backend.evict_image(id);
        }
        for (id, data) in uploads {
            self.backend.upload_image(id, &data);
        }

        self.backend.set_active_cairo(cr);
        let _ = self.backend.render(&scene);
        self.backend.set_active_cairo(std::ptr::null_mut());

        for cmd in commands {
            if matches!(cmd, WindowCommand::RequestRedraw) {
                self.force_full_next_paint = true;
            }
            self.backend.apply_command(cmd);
        }
        self.update_timer(host_ptr, want_anim);
        let (window, drawing_area, maximized, last_root_x, last_root_y, last_event_time) =
            self.backend.gtk_handles();
        DeferredGtkBatch {
            window,
            drawing_area,
            maximized,
            last_root_x,
            last_root_y,
            last_event_time,
            commands: self.backend.take_deferred_commands(),
        }
    }

    pub(super) fn handle_exit(&mut self) {
        if self.exited {
            return;
        }
        self.exited = true;
        self.alive.store(false, Ordering::SeqCst);
        if let Some(tick_id) = self.tick_callback_id.take() {
            let drawing_area = self.backend.gtk_handles().1;
            if !drawing_area.is_null() {
                unsafe {
                    ffi::gtk_widget_remove_tick_callback(drawing_area, tick_id);
                }
            }
        }
        if let Some(tag) = self.timer_tag.take() {
            unsafe {
                ffi::g_source_remove(tag);
            }
        }
        self.timer_interval_ms = None;
        self.app.on_exit();
    }
}

unsafe extern "C" fn free_pixbuf_vec(_pixels: *mut u8, data: ffi::gpointer) {
    if !data.is_null() {
        let _ = Box::from_raw(data as *mut Vec<u8>);
    }
}

/// Launches `app` inside a native Linux GTK3 + Cairo 1.18 + Pango 1.56 window.
pub fn run<A: Application + 'static>(config: WindowConfig, app: A) -> Result<(), BackendError> {
    if let Ok(c_id) = CString::new(config.app_id.as_str()) {
        unsafe {
            ffi::g_set_prgname(c_id.as_ptr());
        }
    }
    if let Ok(c_title) = CString::new(config.title.as_str()) {
        unsafe {
            ffi::g_set_application_name(c_title.as_ptr());
        }
    }
    let mut argc: c_int = 0;
    let mut argv: *mut *mut c_char = std::ptr::null_mut();
    if unsafe { ffi::gtk_init_check(&mut argc, &mut argv) } == 0 {
        return Err(BackendError::new(
            "GTK3 display server unavailable (no DISPLAY or WAYLAND_DISPLAY)",
        ));
    }

    let window = unsafe { ffi::gtk_window_new(ffi::GTK_WINDOW_TOPLEVEL) };
    if window.is_null() {
        return Err(BackendError::new("gtk_window_new returned null"));
    }
    let drawing_area = unsafe { ffi::gtk_drawing_area_new() };
    unsafe {
        let win = window as *mut ffi::GtkWindow;
        if let Ok(c_title) = CString::new(config.title.as_str()) {
            ffi::gtk_window_set_title(win, c_title.as_ptr());
        }
        ffi::gtk_window_set_default_size(
            win,
            config.width.round() as i32,
            config.height.round() as i32,
        );
        ffi::gtk_window_set_decorated(win, i32::from(!config.frameless));
        ffi::gtk_window_set_resizable(win, i32::from(config.resizable));
        ffi::gtk_window_set_keep_above(win, i32::from(config.always_on_top));
        ffi::gtk_window_set_position(win, ffi::GTK_WIN_POS_CENTER);
        let geom = ffi::GdkGeometry {
            min_width: config.min_width.round() as i32,
            min_height: config.min_height.round() as i32,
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
        ffi::gtk_window_set_geometry_hints(win, std::ptr::null_mut(), &geom, ffi::GDK_HINT_MIN_SIZE);
        ffi::gtk_window_set_icon_name(win, c"SeaowMusic".as_ptr());
        if let Some((ref rgba, iw, ih)) = config.icon_rgba {
            if rgba.len() == (iw as usize) * (ih as usize) * 4 {
                let boxed = Box::into_raw(Box::new(rgba.clone()));
                let ptr = (*boxed).as_ptr();
                let pixbuf = ffi::gdk_pixbuf_new_from_data(
                    ptr,
                    ffi::GDK_COLORSPACE_RGB,
                    1,
                    8,
                    iw as c_int,
                    ih as c_int,
                    (iw * 4) as c_int,
                    Some(free_pixbuf_vec),
                    boxed as ffi::gpointer,
                );
                if !pixbuf.is_null() {
                    ffi::gtk_window_set_icon(win, pixbuf);
                    ffi::g_object_unref(pixbuf as ffi::gpointer);
                } else {
                    let _ = Box::from_raw(boxed);
                }
            }
        }
        let settings = ffi::gtk_settings_get_default();
        if !settings.is_null() {
            ffi::g_object_set(
                settings as ffi::gpointer,
                c"gtk-application-prefer-dark-theme".as_ptr(),
                i32::from(config.dark_mode),
                std::ptr::null::<c_void>(),
            );
        }

        ffi::gtk_widget_set_app_paintable(drawing_area, 1);
        ffi::gtk_widget_set_can_focus(drawing_area, 1);
        ffi::gtk_widget_add_events(
            drawing_area,
            ffi::GDK_EXPOSURE_MASK
                | ffi::GDK_POINTER_MOTION_MASK
                | ffi::GDK_BUTTON_PRESS_MASK
                | ffi::GDK_BUTTON_RELEASE_MASK
                | ffi::GDK_LEAVE_NOTIFY_MASK
                | ffi::GDK_SCROLL_MASK
                | ffi::GDK_SMOOTH_SCROLL_MASK,
        );
        ffi::gtk_widget_add_events(
            window,
            ffi::GDK_KEY_PRESS_MASK | ffi::GDK_FOCUS_CHANGE_MASK | ffi::GDK_STRUCTURE_MASK,
        );
        ffi::gtk_container_add(window as *mut ffi::GtkContainer, drawing_area);
    }

    let alive = Arc::new(AtomicBool::new(true));
    let mut backend = LinuxBackend::new_gtk(&config, window, drawing_area);
    backend.set_defer_commands(true);
    let host = Box::new(RefCell::new(GtkAppHost {
        alive: Arc::clone(&alive),
        app,
        backend,
        hits: HitTester::default(),
        scrolls: ScrollRegistry::default(),
        images: ImageCache::new(12 * 1024 * 1024, 160),
        clock: AnimationClock::new(),
        wakeup: WakeupHandle::noop(),
        timer_tag: None,
        tick_callback_id: None,
        timer_interval_ms: None,
        force_full_next_paint: true,
        exited: false,
    }));

    let host_ptr = (&*host) as *const RefCell<GtkAppHost<A>> as *mut RefCell<GtkAppHost<A>>;
    let host_addr = host_ptr as usize;
    let alive_wake = Arc::clone(&alive);
    let wakeup = WakeupHandle::new(move || {
        if alive_wake.load(Ordering::Acquire) {
            let payload = Box::new(signals::WakeupPayload::<A> {
                alive: Arc::clone(&alive_wake),
                host_ptr: host_addr,
                _marker: std::marker::PhantomData,
            });
            unsafe {
                ffi::g_idle_add(
                    signals::on_wakeup_idle::<A>,
                    Box::into_raw(payload) as ffi::gpointer,
                );
            }
        }
    });

    {
        let mut h = host.borrow_mut();
        h.wakeup = wakeup.clone();
        h.app.on_init(wakeup);
    }

    unsafe {
        signals::connect_all::<A>(window, drawing_area, host_ptr as ffi::gpointer);
        ffi::gtk_widget_show_all(window);
        if config.start_minimized {
            ffi::gtk_window_iconify(window as *mut ffi::GtkWindow);
        }
        ffi::gtk_main();
    }

    alive.store(false, Ordering::SeqCst);
    host.borrow_mut().handle_exit();
    drop(host);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Corners, Rect};
    use crate::scene::{
        FontWeight, ImageData, ImageFit, ImageId, TextAlign, TextStyle, VerticalAlign,
    };

    #[test]
    fn linux_backend_offscreen_cairo_and_pango_render_display_list_and_japanese_text() {
        let cfg = WindowConfig {
            width: 320.0,
            height: 180.0,
            ..WindowConfig::default()
        };
        let mut backend = LinuxBackend::new_offscreen(&cfg);
        let style = TextStyle::new("Sans", 16.0, FontWeight::Bold, Color::WHITE);
        let measured = backend
            .text_measurer()
            .measure("夜に駆ける (YOASOBI)", &style, None, 1);
        assert!(measured.width > 40.0, "Pango should measure Japanese text width");
        assert!(measured.height >= 14.0, "Pango should measure text height");

        let img_id = ImageId(99);
        let rgba = vec![180u8; 32 * 32 * 4];
        let img = ImageData::from_rgba8_as_bgra_premul(32, 32, &rgba).unwrap();
        backend.upload_image(img_id, &img);
        assert_eq!(backend.uploaded_image_count(), 1);

        let mut b = SceneBuilder::new(Color::from_hex(0x161210));
        b.rounded_rect(
            Rect::new(12.0, 12.0, 140.0, 60.0),
            Corners::all(12.0),
            Some(Color::from_hex(0xF2B880).into()),
            None,
        );
        b.image(Rect::new(160.0, 12.0, 48.0, 48.0), Corners::all(8.0), img_id, ImageFit::Cover);
        b.text(
            Rect::new(12.0, 88.0, 280.0, 32.0),
            "夜に駆ける — Seaow",
            style,
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let list = b.finish();
        assert!(backend.render(&list).is_ok());

        backend.evict_image(img_id);
        assert_eq!(backend.uploaded_image_count(), 0);
    }
}
