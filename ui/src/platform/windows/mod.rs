//! Native Windows event loop (`Win32 + DirectComposition + Direct2D 1.1 + DirectWrite`).
//!
//! Uses DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) + DXGI waitable VSync (`60/120/144/240 Hz`
//! active, `0.0%` CPU idle in `GetMessageW`, `4 Hz` minimized) with immediate CPU cover buffer
//! release and deferred working-set trimming so scrolling never stutters.

pub mod backend;
pub mod d2d;
mod d2d_brushes;
mod d2d_draw;
pub mod dwrite;
mod vsync;
mod window;

pub use backend::WindowsBackend;
pub use window::{compact_process_heap, detect_windows_dark_mode};

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, ValidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetWindowLongPtrW, IsIconic, PostQuitMessage, SetWindowLongPtrW,
    CREATESTRUCTW, GWLP_USERDATA, HTCAPTION, HTCLIENT, MINMAXINFO, NCCALCSIZE_PARAMS,
    SIZE_MAXIMIZED, SIZE_MINIMIZED, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCMOUSEMOVE,
    WM_NCPAINT, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SIZE,
    WM_TIMER,
};

use crate::color::Color;
use crate::layout::{HitKind, HitTester, ScrollRegistry};
use crate::platform::windows::backend::TIMER_ANIMATION_ID;
use crate::platform::windows::dwrite::DWriteEngine;
use crate::platform::windows::vsync::{
    apply_message_outcome, run_vsync_message_loop, CaptureAction, DeferredWin32, MessageOutcome,
    VSyncLoopState,
};
use crate::platform::windows::window::{
    apply_cursor, apply_dwm_frame_attributes, create_native_window, current_modifiers,
    decode_wm_char, enable_per_monitor_v2_dpi, execute_deferred_commands, hit_test_resize_border,
    make_wakeup_handle, maximized_work_area, mouse_wheel_deltas, request_mouse_leave_tracking,
    screen_lparam_to_client_dip, show_native_window, translate_vk,
};
use crate::platform::{
    AppContext, Application, Backend, BackendError, Key, MouseButton, PlatformEvent, WakeupHandle,
    WindowCommand, WindowConfig,
};
use crate::scene::{AnimationClock, ImageCache, SceneBuilder};

const WM_APP_WAKEUP: u32 = WM_APP + 10;

struct Win32AppHost<A: Application> {
    alive: Arc<AtomicBool>,
    app: A,
    config: WindowConfig,
    backend: WindowsBackend,
    hits: HitTester,
    scrolls: ScrollRegistry,
    images: ImageCache,
    clock: AnimationClock,
    wakeup: WakeupHandle,
    tracking_mouse: bool,
    mouse_captured: bool,
    ignoring_capture_changed: bool,
    was_minimized: bool,
    vsync_active: bool,
    vsync_presented: bool,
    uploads_since_compact: u32,
    pending_high_surrogate: Option<u16>,
}

impl<A: Application> Win32AppHost<A> {
    fn dispatch_event_status(
        &mut self,
        event: PlatformEvent,
        read_clipboard: bool,
    ) -> (bool, MessageOutcome) {
        let mut commands = Vec::new();
        let clipboard = if read_clipboard {
            self.backend.read_clipboard_text()
        } else {
            None
        };
        let is_wheel = matches!(event, PlatformEvent::MouseWheel { .. });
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
        let want = self.app.wants_animation() || self.scrolls.has_active_inertia();
        let is_iconic = self.backend.is_iconic()
            || commands
                .iter()
                .any(|c| matches!(c, WindowCommand::SetVisible(false) | WindowCommand::Minimize));
        self.update_timer_for(want, is_iconic);
        // When DXGI VSync drives active smooth scrolling, skip pre-inertia `InvalidateRect` on
        // `WM_MOUSEWHEEL` so the immediate VSync tick steps inertia and presents without wasting a
        // VBlank painting the old scroll offset.
        let defer_to_vsync = is_wheel && self.vsync_active && self.scrolls.has_active_inertia();
        let had_redraw_cmd = commands
            .iter()
            .any(|c| matches!(c, WindowCommand::RequestRedraw | WindowCommand::RequestRedrawRect(_)));
        if needs_redraw && !had_redraw_cmd && !defer_to_vsync {
            commands.push(WindowCommand::RequestRedraw);
        }
        let any_redraw = needs_redraw || had_redraw_cmd;
        let deferred = self.apply_and_drain_commands(commands);
        (any_redraw, MessageOutcome::handled(LRESULT(0), deferred))
    }

    fn dispatch_event(&mut self, event: PlatformEvent, read_clipboard: bool) -> MessageOutcome {
        self.dispatch_event_status(event, read_clipboard).1
    }

    fn apply_and_drain_commands(&mut self, commands: Vec<WindowCommand>) -> Vec<WindowCommand> {
        for cmd in commands {
            if let WindowCommand::SetMode {
                min_width,
                min_height,
                resizable,
                ..
            } = &cmd
            {
                self.config.min_width = *min_width;
                self.config.min_height = *min_height;
                self.config.resizable = *resizable;
            }
            self.backend.apply_command(cmd);
        }
        self.backend.take_deferred_commands()
    }

    fn update_timer_for(&mut self, want_active: bool, is_iconic: bool) {
        let was_vsync = self.vsync_active;
        let use_vsync = want_active
            && !is_iconic
            && self.backend.frame_waitable_handle().is_some();
        self.vsync_active = use_vsync;
        if use_vsync && !was_vsync {
            self.clock.mark_idle();
            self.vsync_presented = false;
        }
        if use_vsync {
            // Native DXGI VSync drives active visible frames at 60/120/144/240 Hz; disarm Win32 timer.
            let _ = self.backend.set_animation_timer_for(false, false);
        } else if self.backend.set_animation_timer_for(want_active, is_iconic) {
            self.clock.mark_idle();
        }
    }

    fn update_timer(&mut self, want_active: bool) {
        let is_iconic = self.backend.is_iconic();
        self.update_timer_for(want_active, is_iconic);
    }

    fn vsync_loop_state(&self) -> VSyncLoopState {
        VSyncLoopState {
            active: self.vsync_active && self.alive.load(Ordering::Acquire),
            waitable: self.backend.frame_waitable_handle(),
            frame_presented: self.vsync_presented,
        }
    }

    /// Steps one native-refresh VSync animation frame (scroll inertia + app animation + present).
    fn tick_vsync_frame(&mut self) -> (bool, Vec<WindowCommand>) {
        if self.backend.is_iconic() {
            self.update_timer_for(self.app.wants_animation(), true);
            return (false, Vec::new());
        }
        let dt = self.clock.tick(Instant::now());
        let (scroll_moved, scroll_active) = self.scrolls.step_inertia(dt);
        let (any_redraw, mut outcome) =
            self.dispatch_event_status(PlatformEvent::AnimationFrame { dt_secs: dt }, false);
        let should_paint = any_redraw || scroll_moved;
        let presented = if should_paint {
            let paint_cmds = self.paint_frame(scroll_moved);
            let hwnd = self.backend.hwnd();
            if !hwnd.0.is_null() {
                // Mark client rect valid so `WM_PAINT` does not double-render the exact same frame.
                unsafe {
                    let _ = ValidateRect(Some(hwnd), None);
                }
            }
            let deferred = self.apply_and_drain_commands(paint_cmds);
            outcome.commands.extend(deferred);
            self.vsync_presented = true;
            true
        } else {
            self.vsync_presented = false;
            false
        };
        let keep = any_redraw || scroll_active || self.app.wants_animation();
        self.update_timer_for(keep, false);
        (presented, outcome.commands)
    }

    /// Renders one frame. Uses immediate CPU BGRA release after GPU upload (`ID2D1Bitmap1`).
    fn paint_frame(&mut self, force_full: bool) -> Vec<WindowCommand> {
        if !self.backend.prepare_frame() {
            return Vec::new();
        }
        if force_full {
            self.backend.invalidate_full_frame();
        }

        self.clock.begin_frame();
        let partial_dirty = (!force_full && self.backend.can_partial_present())
            .then(|| self.app.dirty_rect_hint())
            .flatten()
            .filter(|r| !r.is_empty());
        if partial_dirty.is_none() {
            self.hits.clear();
        }
        let mut commands = Vec::new();
        let mut builder = SceneBuilder::new(Color::from_hex(0x161210));
        if let Some(dirty) = partial_dirty {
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
        let mut scene = builder.finish();
        if force_full {
            scene.dirty_rect = None;
            scene.extra_dirty_rects.clear();
        }
        let want_anim =
            scene.needs_animation || self.app.wants_animation() || self.scrolls.has_active_inertia();

        let (evictions, uploads) = self.images.drain_sync_release_cpu();
        let uploaded_count = uploads.len() as u32;
        if self.backend.take_device_recovered() {
            let retained = self.images.recover_after_device_loss();
            for (id, data) in retained {
                self.backend.upload_image(id, &data);
            }
            commands.push(WindowCommand::RequestRedraw);
        } else {
            for id in evictions {
                self.backend.evict_image(id);
            }
            for (id, data) in uploads {
                self.backend.upload_image(id, &data);
            }
            if uploaded_count > 0 {
                self.uploads_since_compact = self.uploads_since_compact.saturating_add(uploaded_count);
            }
            // Defer working-set trim until inertial scrolling settles so list scroll never hitches.
            if self.uploads_since_compact >= 10 && !self.scrolls.has_active_inertia() {
                self.uploads_since_compact = 0;
                self.backend.trim_memory(false);
            }
        }
        if self.backend.render(&scene).is_ok() {
            self.vsync_presented = true;
            if self.backend.take_device_recovered() {
                let retained = self.images.recover_after_device_loss();
                for (id, data) in retained {
                    self.backend.upload_image(id, &data);
                }
                commands.push(WindowCommand::RequestRedraw);
            }
        }

        self.update_timer_for(want_anim, false);
        commands
    }

    fn handle_left_button_down(&mut self, msg: u32, lparam: LPARAM) -> MessageOutcome {
        let pos = self.backend.pointer_dip(lparam);
        let click_count = if msg == WM_LBUTTONDBLCLK { 2 } else { 1 };
        let mut out = self.dispatch_event(
            PlatformEvent::PointerDown {
                pos,
                button: MouseButton::Left,
                click_count,
            },
            false,
        );
        let suppresses_capture = out.commands.iter().any(|cmd| {
            matches!(
                cmd,
                WindowCommand::StartDrag
                    | WindowCommand::Close
                    | WindowCommand::Minimize
                    | WindowCommand::ToggleMaximize
                    | WindowCommand::SetMode { .. }
            )
        });
        if suppresses_capture {
            if self.mouse_captured {
                self.mouse_captured = false;
                self.ignoring_capture_changed = true;
                out.capture = CaptureAction::Release;
            }
        } else if !self.mouse_captured {
            self.mouse_captured = true;
            out.capture = CaptureAction::Capture;
        }
        out
    }

    fn handle_left_button_up(&mut self, lparam: LPARAM) -> MessageOutcome {
        let should_release = self.mouse_captured;
        if should_release {
            self.mouse_captured = false;
            self.ignoring_capture_changed = true;
        }
        let pos = self.backend.pointer_dip(lparam);
        let mut out = self.dispatch_event(
            PlatformEvent::PointerUp {
                pos,
                button: MouseButton::Left,
            },
            false,
        );
        if should_release {
            out.capture = CaptureAction::Release;
        }
        out
    }

    fn handle_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> MessageOutcome {
        let hwnd = self.backend.hwnd();
        match msg {
            WM_ERASEBKGND => MessageOutcome::handled(LRESULT(1), Vec::new()),
            // Permanently prevents Win32 from ever painting a classic titlebar frame on restore.
            WM_NCPAINT if self.config.frameless => MessageOutcome::handled(LRESULT(0), Vec::new()),
            WM_NCCALCSIZE if self.config.frameless => {
                if wparam.0 != 0 {
                    let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
                    if let Some(work) = maximized_work_area(hwnd) {
                        params.rgrc[0] = work;
                    }
                }
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            WM_NCACTIVATE if self.config.frameless => {
                if !unsafe { IsIconic(hwnd) }.as_bool() {
                    return MessageOutcome {
                        result: LRESULT(0),
                        capture: CaptureAction::None,
                        commands: Vec::new(),
                        deferred: DeferredWin32::DefNcActivateNoRedraw,
                    };
                }
                MessageOutcome::def_proc()
            }
            WM_NCHITTEST if self.config.frameless => {
                let border = hit_test_resize_border(hwnd, lparam, self.config.resizable);
                if border.0 != HTCLIENT as isize {
                    return MessageOutcome::handled(border, Vec::new());
                }
                self.backend.sync_dpi();
                let pos = screen_lparam_to_client_dip(hwnd, lparam, self.backend.scale_factor());
                if self
                    .hits
                    .hit_test(pos)
                    .is_some_and(|h| h.kind == HitKind::WindowDrag)
                {
                    return MessageOutcome::handled(LRESULT(HTCAPTION as isize), Vec::new());
                }
                MessageOutcome::handled(LRESULT(HTCLIENT as isize), Vec::new())
            }
            WM_NCMOUSEMOVE => {
                if self.tracking_mouse {
                    self.tracking_mouse = false;
                    let mut out = self.dispatch_event(PlatformEvent::PointerLeft, false);
                    out.deferred = DeferredWin32::DefProc;
                    return out;
                }
                MessageOutcome::def_proc()
            }
            WM_GETMINMAXINFO => {
                self.backend.sync_dpi();
                let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                let s = self.backend.scale_factor();
                mmi.ptMinTrackSize.x = (self.config.min_width * s).round() as i32;
                mmi.ptMinTrackSize.y = (self.config.min_height * s).round() as i32;
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            WM_DPICHANGED => {
                self.backend.set_dpi(((wparam.0 >> 16) & 0xFFFF) as f32);
                self.backend.invalidate_full_frame();
                let suggested = unsafe { *(lparam.0 as *const RECT) };
                MessageOutcome {
                    result: LRESULT(0),
                    capture: CaptureAction::None,
                    commands: vec![WindowCommand::RequestRedraw],
                    deferred: DeferredWin32::SetWindowRect(suggested),
                }
            }
            WM_SIZE => {
                let phys_w = (lparam.0 & 0xFFFF) as u32;
                let phys_h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                let is_minimized = wparam.0 == SIZE_MINIMIZED as usize
                    || phys_w == 0
                    || phys_h == 0
                    || self.backend.is_iconic();
                let want_anim = self.backend.is_timer_armed()
                    || self.app.wants_animation()
                    || self.scrolls.has_active_inertia();
                if is_minimized {
                    self.was_minimized = true;
                    self.update_timer_for(want_anim, true);
                    self.backend.trim_memory(true);
                    return MessageOutcome::handled(LRESULT(0), Vec::new());
                }
                let restored_from_minimized = std::mem::replace(&mut self.was_minimized, false);
                if restored_from_minimized && self.config.frameless {
                    apply_dwm_frame_attributes(hwnd, self.backend.dark_mode());
                }
                self.update_timer_for(want_anim, false);
                let (size, scale_factor, maximized) = self.backend.handle_resize(phys_w, phys_h);
                let mut out = self.dispatch_event(
                    PlatformEvent::Resized {
                        size,
                        scale_factor,
                        maximized,
                    },
                    false,
                );
                let paint_cmds = self.paint_frame(true);
                let deferred_paint = self.apply_and_drain_commands(paint_cmds);
                out.commands.extend(deferred_paint);
                if restored_from_minimized || wparam.0 == SIZE_MAXIMIZED as usize {
                    self.backend.trim_memory(true);
                }
                out
            }
            WM_EXITSIZEMOVE => {
                self.backend.trim_memory(true);
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                }
                let cmds = self.paint_frame(false);
                unsafe {
                    let _ = EndPaint(hwnd, &ps);
                }
                let deferred = self.apply_and_drain_commands(cmds);
                MessageOutcome::handled(LRESULT(0), deferred)
            }
            WM_MOUSEMOVE => {
                if !self.tracking_mouse {
                    request_mouse_leave_tracking(hwnd);
                    self.tracking_mouse = true;
                }
                let pos = self.backend.pointer_dip(lparam);
                self.dispatch_event(PlatformEvent::PointerMoved { pos }, false)
            }
            WM_MOUSELEAVE => {
                self.tracking_mouse = false;
                self.dispatch_event(PlatformEvent::PointerLeft, false)
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.handle_left_button_down(msg, lparam),
            WM_LBUTTONUP => self.handle_left_button_up(lparam),
            WM_CAPTURECHANGED => {
                self.mouse_captured = false;
                if self.ignoring_capture_changed {
                    self.ignoring_capture_changed = false;
                    return MessageOutcome::handled(LRESULT(0), Vec::new());
                }
                self.dispatch_event(PlatformEvent::FocusChanged(false), false)
            }
            WM_RBUTTONDOWN => {
                let pos = self.backend.pointer_dip(lparam);
                self.dispatch_event(PlatformEvent::PointerDown { pos, button: MouseButton::Right, click_count: 1 }, false)
            }
            WM_RBUTTONUP => {
                let pos = self.backend.pointer_dip(lparam);
                self.dispatch_event(PlatformEvent::PointerUp { pos, button: MouseButton::Right }, false)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let pos = screen_lparam_to_client_dip(hwnd, lparam, self.backend.scale_factor());
                let modifiers = current_modifiers();
                let (delta_x, delta_y) = mouse_wheel_deltas(msg == WM_MOUSEHWHEEL, wparam, modifiers);
                self.dispatch_event(PlatformEvent::MouseWheel { pos, delta_x, delta_y, modifiers }, false)
            }
            WM_KEYDOWN => {
                if let Some(key) = translate_vk(wparam) {
                    let modifiers = current_modifiers();
                    let want_paste =
                        modifiers.ctrl && !modifiers.alt && matches!(key, Key::Char('v' | 'V'));
                    return self.dispatch_event(PlatformEvent::KeyDown { key, modifiers }, want_paste);
                }
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            WM_CHAR => {
                let unit = (wparam.0 & 0xFFFF) as u16;
                if let Some(s) = decode_wm_char(unit, &mut self.pending_high_surrogate) {
                    return self.dispatch_event(PlatformEvent::TextInput(s), false);
                }
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            WM_SETFOCUS => self.dispatch_event(PlatformEvent::FocusChanged(true), false),
            WM_KILLFOCUS => self.dispatch_event(PlatformEvent::FocusChanged(false), false),
            WM_SETCURSOR => {
                let hit_code = (lparam.0 & 0xFFFF) as u32;
                if hit_code == HTCLIENT {
                    apply_cursor(self.backend.cursor());
                    return MessageOutcome::handled(LRESULT(1), Vec::new());
                }
                MessageOutcome::def_proc()
            }
            WM_APP_WAKEUP => self.dispatch_event(PlatformEvent::Wakeup, false),
            WM_TIMER if wparam.0 == TIMER_ANIMATION_ID => {
                let dt = self.clock.tick(Instant::now());
                let (scroll_moved, scroll_active) = self.scrolls.step_inertia(dt);
                let (keep_anim, outcome) = self
                    .dispatch_event_status(PlatformEvent::AnimationFrame { dt_secs: dt }, false);
                if scroll_moved {
                    // Go through `apply_command` so partial-present history invalidates cleanly.
                    self.backend.apply_command(WindowCommand::RequestRedraw);
                }
                let is_iconic = self.backend.is_iconic();
                self.update_timer_for(
                    keep_anim || scroll_active || self.app.wants_animation(),
                    is_iconic,
                );
                outcome
            }
            WM_CLOSE => self.dispatch_event(PlatformEvent::CloseRequested, false),
            WM_DESTROY => {
                self.alive.store(false, Ordering::SeqCst);
                self.update_timer(false);
                self.app.on_exit();
                self.backend.release_gpu_resources();
                unsafe {
                    PostQuitMessage(0);
                }
                MessageOutcome::handled(LRESULT(0), Vec::new())
            }
            _ => MessageOutcome::def_proc(),
        }
    }
}

unsafe extern "system" fn wnd_proc<A: Application>(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as isize;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr);
        if !cs.lpCreateParams.is_null() {
            let cell = &*(cs.lpCreateParams as *const RefCell<Win32AppHost<A>>);
            if let Ok(mut host) = cell.try_borrow_mut() {
                host.backend.attach_hwnd(hwnd);
            }
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Win32AppHost<A>>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let outcome = match (*ptr).try_borrow_mut() {
        Ok(mut host) => host.handle_message(msg, wparam, lparam),
        Err(_) => return DefWindowProcW(hwnd, msg, wparam, lparam),
    };

    apply_message_outcome(hwnd, msg, wparam, lparam, outcome, || {
        let live_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Win32AppHost<A>>;
        if !live_ptr.is_null() {
            if let Ok(mut host) = (*live_ptr).try_borrow_mut() {
                host.ignoring_capture_changed = false;
            }
        }
    })
}

/// Launches `app` inside a native Win32 + DirectComposition + Direct2D 1.1 + DirectWrite window.
pub fn run<A: Application + 'static>(config: WindowConfig, app: A) -> Result<(), BackendError> {
    enable_per_monitor_v2_dpi();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let dwrite = DWriteEngine::new(&config.fonts)?;
    let mut backend = WindowsBackend::new(dwrite, &config);
    backend.set_defer_commands(true);
    let alive = Arc::new(AtomicBool::new(true));
    let host = Box::new(RefCell::new(Win32AppHost {
        alive: Arc::clone(&alive),
        app,
        config: config.clone(),
        backend,
        hits: HitTester::default(),
        scrolls: ScrollRegistry::default(),
        images: ImageCache::new(12 * 1024 * 1024, 96),
        clock: AnimationClock::new(),
        wakeup: WakeupHandle::noop(),
        tracking_mouse: false,
        mouse_captured: false,
        ignoring_capture_changed: false,
        was_minimized: config.start_minimized,
        vsync_active: false,
        vsync_presented: false,
        uploads_since_compact: 0,
        pending_high_surrogate: None,
    }));

    let host_ptr: *const RefCell<Win32AppHost<A>> = &*host;
    let hwnd = create_native_window(&config, Some(wnd_proc::<A>), host_ptr as *const c_void)?;
    let wakeup = make_wakeup_handle(hwnd, Arc::clone(&alive), WM_APP_WAKEUP);
    {
        let mut h = host.borrow_mut();
        h.backend.attach_hwnd(hwnd);
        h.wakeup = wakeup.clone();
        h.app.on_native_window_handle(hwnd.0 as usize as u64);
        h.app.on_init(wakeup);
    }

    show_native_window(hwnd, &config);
    run_vsync_message_loop(
        || {
            host.try_borrow()
                .map(|h| h.vsync_loop_state())
                .unwrap_or(VSyncLoopState {
                    active: false,
                    waitable: None,
                    frame_presented: false,
                })
        },
        || {
            let (presented, deferred) = match host.try_borrow_mut() {
                Ok(mut h) => h.tick_vsync_frame(),
                Err(_) => return false,
            };
            execute_deferred_commands(hwnd, deferred);
            presented
        },
    );

    alive.store(false, Ordering::SeqCst);
    drop(host);
    unsafe {
        CoUninitialize();
    }
    Ok(())
}
