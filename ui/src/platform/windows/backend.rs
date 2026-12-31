//! Explicit [`mizu::platform::Backend`](crate::platform::Backend) implementation for Windows
//! wrapping DirectComposition + Direct2D 1.1 (`D2DRenderer`), DirectWrite (`DWriteEngine`), and
//! native Win32 state.

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, IsIconic, IsWindowVisible, IsZoomed, KillTimer, SetTimer,
};

use crate::geometry::{Point, Size};
use crate::layout::{PointerCursor, TextMeasurer};
use crate::platform::windows::d2d::D2DRenderer;
use crate::platform::windows::dwrite::DWriteEngine;
use crate::platform::windows::window::{
    apply_cursor, compact_process_heap, execute_deferred_commands, read_clipboard_unicode_text,
    window_dpi,
};
use crate::platform::{Backend, BackendError, WindowCommand, WindowConfig};
use crate::scene::{AnimationClock, DisplayList, ImageData, ImageId};

pub(crate) const TIMER_ANIMATION_ID: usize = 1;

/// Native Windows rendering and windowing backend implementing [`Backend`].
pub struct WindowsBackend {
    hwnd: HWND,
    dwrite: DWriteEngine,
    renderer: Option<D2DRenderer>,
    cursor: PointerCursor,
    dpi: f32,
    viewport_dip: Size,
    maximized: bool,
    dark_mode: bool,
    device_recovered: bool,
    defer_commands: bool,
    timer_interval_ms: Option<u32>,
    pending_commands: Vec<WindowCommand>,
}

impl WindowsBackend {
    /// Creates a new [`WindowsBackend`] before its `HWND` is attached during `WM_NCCREATE`.
    pub fn new(dwrite: DWriteEngine, config: &WindowConfig) -> Self {
        Self {
            hwnd: HWND::default(),
            dwrite,
            renderer: None,
            cursor: PointerCursor::Default,
            dpi: 96.0,
            viewport_dip: Size::new(config.width, config.height),
            maximized: false,
            dark_mode: config.dark_mode,
            device_recovered: false,
            defer_commands: false,
            timer_interval_ms: None,
            pending_commands: Vec::new(),
        }
    }

    #[inline]
    pub fn set_defer_commands(&mut self, defer: bool) {
        self.defer_commands = defer;
    }

    #[inline]
    pub fn is_iconic(&self) -> bool {
        !self.hwnd.0.is_null()
            && unsafe { IsIconic(self.hwnd).as_bool() || !IsWindowVisible(self.hwnd).as_bool() }
    }

    pub fn attach_hwnd(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
        self.sync_dpi();
    }

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    #[inline]
    pub fn dpi(&self) -> f32 {
        self.dpi
    }

    #[inline]
    pub fn set_dpi(&mut self, dpi: f32) {
        if dpi >= 96.0 {
            self.dpi = dpi;
        }
    }

    pub fn sync_dpi(&mut self) {
        if !self.hwnd.0.is_null() {
            self.dpi = window_dpi(self.hwnd);
        }
    }

    #[inline]
    pub fn cursor(&self) -> PointerCursor {
        self.cursor
    }

    #[inline]
    pub fn dark_mode(&self) -> bool {
        self.dark_mode
    }

    pub fn pointer_dip(&self, lparam: LPARAM) -> Point {
        let px = (lparam.0 & 0xFFFF) as i16 as f32;
        let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let s = self.scale_factor();
        Point::new(px / s, py / s)
    }

    /// Forces the next rendered frame to be a complete full-surface present.
    pub fn invalidate_full_frame(&mut self) {
        if let Some(ref mut renderer) = self.renderer {
            renderer.invalidate_full_frame();
        }
    }

    /// Returns `true` when the swap chain has enough primed full backbuffers for dirty-rect present.
    pub fn can_partial_present(&self) -> bool {
        self.renderer
            .as_ref()
            .is_some_and(D2DRenderer::can_partial_present)
    }

    /// Updates viewport metrics and swapchain buffers after a non-minimized `WM_SIZE`.
    pub fn handle_resize(&mut self, phys_w: u32, phys_h: u32) -> (Size, f32, bool) {
        self.sync_dpi();
        let scale = self.scale_factor();
        self.viewport_dip = Size::new(phys_w as f32 / scale, phys_h as f32 / scale);
        self.maximized = !self.hwnd.0.is_null() && unsafe { IsZoomed(self.hwnd) }.as_bool();
        if let Some(ref mut renderer) = self.renderer {
            if matches!(renderer.resize(phys_w, phys_h, self.dpi), Ok(true)) {
                self.device_recovered = true;
            }
        }
        (self.viewport_dip, scale, self.maximized)
    }

    /// Synchronizes client dimensions, DPI, and DirectComposition swapchain before rendering.
    pub fn prepare_frame(&mut self) -> bool {
        if self.hwnd.0.is_null() || self.is_iconic() {
            return false;
        }
        let mut rc = RECT::default();
        if unsafe { GetClientRect(self.hwnd, &mut rc) }.is_err() {
            return false;
        }
        let (raw_w, raw_h) = (rc.right - rc.left, rc.bottom - rc.top);
        if raw_w <= 0 || raw_h <= 0 {
            return false;
        }
        let (phys_w, phys_h) = (raw_w as u32, raw_h as u32);
        self.dpi = window_dpi(self.hwnd);
        let scale = self.scale_factor();
        self.viewport_dip = Size::new(phys_w as f32 / scale, phys_h as f32 / scale);
        self.maximized = unsafe { IsZoomed(self.hwnd) }.as_bool();

        if self.renderer.is_none() {
            match D2DRenderer::new(self.hwnd, phys_w, phys_h, self.dpi) {
                Ok(r) => self.renderer = Some(r),
                Err(_) => return false,
            }
        } else if let Some(ref mut renderer) = self.renderer {
            if matches!(renderer.resize(phys_w, phys_h, self.dpi), Ok(true)) {
                self.device_recovered = true;
            }
        }
        true
    }

    #[inline]
    pub fn take_device_recovered(&mut self) -> bool {
        std::mem::replace(&mut self.device_recovered, false)
    }

    #[inline]
    pub fn take_deferred_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.pending_commands)
    }

    pub fn flush_deferred_commands(&mut self) {
        if self.hwnd.0.is_null() {
            self.pending_commands.clear();
            return;
        }
        let cmds = self.take_deferred_commands();
        execute_deferred_commands(self.hwnd, cmds);
    }

    /// Returns the native DXGI VSync waitable object (`GetFrameLatencyWaitableObject`) when
    /// DirectComposition waitable flip-model is active (exact 60/120/144/240 Hz pacing).
    #[inline]
    pub fn frame_waitable_handle(&self) -> Option<HANDLE> {
        self.renderer
            .as_ref()
            .and_then(D2DRenderer::frame_waitable_handle)
    }

    pub fn release_gpu_resources(&mut self) {
        self.renderer = None;
    }

    /// Trims DXGI/D3D11 driver caches, drops transient DirectWrite layouts (if `drop_layouts`),
    /// and compacts/trims the Windows process working set.
    pub fn trim_memory(&mut self, drop_layouts: bool) {
        if drop_layouts {
            self.dwrite.clear_layout_cache();
        }
        if let Some(ref renderer) = self.renderer {
            renderer.trim_gpu_memory();
        }
        compact_process_heap();
    }

    #[inline]
    pub fn is_timer_armed(&self) -> bool {
        self.timer_interval_ms.is_some()
    }

    pub fn set_animation_timer_for(&mut self, want_active: bool, is_iconic: bool) -> bool {
        if self.hwnd.0.is_null() {
            return false;
        }
        let desired = AnimationClock::desired_interval_ms(want_active, is_iconic);
        if desired == self.timer_interval_ms {
            return false;
        }
        match desired {
            Some(ms) => {
                unsafe {
                    let _ = SetTimer(Some(self.hwnd), TIMER_ANIMATION_ID, ms, None);
                }
                self.timer_interval_ms = Some(ms);
                false
            }
            None => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_ANIMATION_ID);
                }
                self.timer_interval_ms = None;
                true
            }
        }
    }

    pub fn set_animation_timer(&mut self, want_active: bool) -> bool {
        let is_iconic = self.is_iconic();
        self.set_animation_timer_for(want_active, is_iconic)
    }
}

impl Backend for WindowsBackend {
    fn text_measurer(&self) -> &dyn TextMeasurer {
        &self.dwrite
    }

    fn scale_factor(&self) -> f32 {
        (self.dpi / 96.0).max(1.0)
    }

    fn viewport_size(&self) -> Size {
        self.viewport_dip
    }

    fn is_maximized(&self) -> bool {
        self.maximized
    }

    fn upload_image(&mut self, id: ImageId, data: &ImageData) {
        if let Some(ref mut renderer) = self.renderer {
            renderer.upload_image(id, data);
        }
    }

    fn evict_image(&mut self, id: ImageId) {
        if let Some(ref mut renderer) = self.renderer {
            renderer.evict_image(id);
        }
    }

    fn render(&mut self, scene: &DisplayList) -> Result<(), BackendError> {
        let Some(ref mut renderer) = self.renderer else {
            return Err(BackendError::new("Direct2D renderer is not initialized"));
        };
        let recovered = renderer.render(scene, &self.dwrite)?;
        if recovered {
            self.device_recovered = true;
        }
        Ok(())
    }

    fn apply_command(&mut self, cmd: WindowCommand) {
        match cmd {
            WindowCommand::SetCursor(next) => {
                if self.cursor != next {
                    self.cursor = next;
                    apply_cursor(next);
                }
            }
            WindowCommand::CompactHeap => {
                self.trim_memory(true);
            }
            WindowCommand::RequestRedraw => {
                // Any full redraw invalidates partial-present history so both DXGI FLIP_SEQUENTIAL
                // backbuffers receive the updated static scene before resuming dirty-rect Present1.
                self.invalidate_full_frame();
                if !self.hwnd.0.is_null() && !self.is_iconic() {
                    unsafe {
                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                    }
                }
            }
            WindowCommand::RequestRedrawRect(dip_rect) => {
                if !self.hwnd.0.is_null() && !self.is_iconic() {
                    if !self.can_partial_present() {
                        unsafe {
                            let _ = InvalidateRect(Some(self.hwnd), None, false);
                        }
                    } else {
                        let scale = self.scale_factor();
                        let rc = RECT {
                            left: (dip_rect.x * scale).floor().max(0.0) as i32,
                            top: (dip_rect.y * scale).floor().max(0.0) as i32,
                            right: (dip_rect.right() * scale).ceil().max(0.0) as i32,
                            bottom: (dip_rect.bottom() * scale).ceil().max(0.0) as i32,
                        };
                        unsafe {
                            let _ = InvalidateRect(Some(self.hwnd), Some(&rc), false);
                        }
                    }
                }
            }
            WindowCommand::SetDarkMode(dark) => {
                self.dark_mode = dark;
                if self.defer_commands {
                    self.pending_commands.push(WindowCommand::SetDarkMode(dark));
                } else if !self.hwnd.0.is_null() {
                    execute_deferred_commands(self.hwnd, vec![WindowCommand::SetDarkMode(dark)]);
                }
            }
            other => {
                if matches!(other, WindowCommand::SetMode { .. } | WindowCommand::RestoreAndFocus) {
                    self.invalidate_full_frame();
                }
                if self.defer_commands {
                    self.pending_commands.push(other);
                } else if !self.hwnd.0.is_null() {
                    execute_deferred_commands(self.hwnd, vec![other]);
                }
            }
        }
    }

    fn read_clipboard_text(&self) -> Option<String> {
        if self.hwnd.0.is_null() {
            None
        } else {
            read_clipboard_unicode_text(self.hwnd)
        }
    }
}

const _: fn() = || {
    fn assert_backend<B: Backend>() {}
    assert_backend::<WindowsBackend>();
};
