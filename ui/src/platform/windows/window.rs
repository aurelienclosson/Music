//! Win32 frameless Windows 11 rounded window helpers (`WS_EX_NOREDIRECTIONBITMAP`), PerMonitorV2
//! HiDPI, DWM attributes, `WM_SETICON` real icon binding, `SetMode` (unmaximize-before-resize
//! Mini-Player), `HeapCompact`, system dark-mode detection, key translation, and clipboard access.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows_core::BOOL;
use windows::Win32::Foundation::{HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, ScreenToClient,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GetProcessHeap, GlobalLock, GlobalUnlock, HeapCompact, HEAP_FLAGS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, GetSystemMetrics, GetWindowLongW, GetWindowRect,
    IsIconic, IsZoomed, LoadCursorW, LoadImageW, PostMessageW, RegisterClassW, SendMessageW,
    SetCursor, SetForegroundWindow, SetWindowLongW, SetWindowPos, SetWindowTextW, ShowWindow,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWL_STYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_NOTOPMOST,
    HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZEWE, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, WM_NCLBUTTONDOWN, WM_SETICON,
    WNDCLASSW, WNDPROC, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST, WS_MAXIMIZEBOX,
    WS_OVERLAPPEDWINDOW, WS_THICKFRAME,
};

use crate::geometry::Point;
use crate::layout::PointerCursor;
use crate::platform::windows::dwrite::{as_pcwstr, to_wide_null};
use crate::platform::{BackendError, Key, Modifiers, WakeupHandle, WindowCommand, WindowConfig};

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
const CF_UNICODETEXT: u32 = 13;
const RESIZE_BORDER_LOGICAL: f32 = 6.0;

/// Enables Per-Monitor V2 DPI awareness before any Win32 window is created.
pub fn enable_per_monitor_v2_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Queries Windows' `AppsUseLightTheme` personalization registry key (`true` when Dark Mode).
pub fn detect_windows_dark_mode() -> bool {
    let subkey = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = to_wide_null("AppsUseLightTheme");
    let mut data: u32 = 0;
    let mut data_len = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            as_pcwstr(&subkey),
            as_pcwstr(&value_name),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut data_len),
        )
    };
    if status.is_ok() {
        data == 0
    } else {
        true
    }
}

/// Compacts the default Windows process heap and trims cold working-set pages after memory peaks
/// or when minimizing so Private Working Set reflects active resident memory only.
pub fn compact_process_heap() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut c_void,
            dw_min_working_set_size: usize,
            dw_max_working_set_size: usize,
        ) -> i32;
    }
    unsafe {
        if let Ok(heap) = GetProcessHeap() {
            let _ = HeapCompact(heap, HEAP_FLAGS(0));
        }
        let proc = GetCurrentProcess();
        if !proc.is_null() {
            let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
        }
    }
}

/// Returns the effective DPI for `hwnd` (defaults safely to `96.0`).
pub fn window_dpi(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        96.0
    } else {
        dpi as f32
    }
}

/// Applies Windows 11 native rounded corners, dark frame mode, and subtle DWM drop shadow.
pub fn apply_dwm_frame_attributes(hwnd: HWND, dark_mode: bool) {
    let dark_val = BOOL::from(dark_mode);
    let corner_pref: u32 = DWMWCP_ROUND;
    let margins = MARGINS {
        cxLeftWidth: 0,
        cxRightWidth: 0,
        cyTopHeight: 0,
        cyBottomHeight: 1,
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_USE_IMMERSIVE_DARK_MODE as i32),
            &dark_val as *const BOOL as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_WINDOW_CORNER_PREFERENCE as i32),
            &corner_pref as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Computes a centered initial physical window rectangle scaled to the primary monitor's DPI
/// and clamped cleanly to its work area.
pub fn compute_centered_window_rect(logical_w: f32, logical_h: f32) -> (i32, i32, i32, i32) {
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let scale = if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        .is_ok()
        && dpi_x >= 96
    {
        dpi_x as f32 / 96.0
    } else {
        1.0
    };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut w = (logical_w * scale).round() as i32;
    let mut h = (logical_h * scale).round() as i32;
    let mut x = 100;
    let mut y = 80;
    if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        let work_w = (mi.rcWork.right - mi.rcWork.left).max(320);
        let work_h = (mi.rcWork.bottom - mi.rcWork.top).max(120);
        let margin = (32.0 * scale).round() as i32;
        w = w.min((work_w - margin).max(320));
        h = h.min((work_h - margin).max(120));
        x = mi.rcWork.left + (work_w - w) / 2;
        y = mi.rcWork.top + (work_h - h) / 2;
    }
    (x, y, w, h)
}

/// Returns the monitor work area when `hwnd` is maximized so frameless windows never clip past the taskbar.
pub fn maximized_work_area(hwnd: HWND) -> Option<RECT> {
    if !unsafe { IsZoomed(hwnd) }.as_bool() {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        Some(mi.rcWork)
    } else {
        None
    }
}

/// Performs outer 6-DIP resize border hit-testing for frameless resizable windows.
pub fn hit_test_resize_border(hwnd: HWND, lparam: LPARAM, resizable: bool) -> LRESULT {
    if !resizable || unsafe { IsZoomed(hwnd) }.as_bool() {
        return LRESULT(HTCLIENT as isize);
    }
    let mut rc = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
        return LRESULT(HTCLIENT as isize);
    }
    let scale = window_dpi(hwnd) / 96.0;
    let border = (RESIZE_BORDER_LOGICAL * scale).round() as i32;
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

    let left = x >= rc.left && x < rc.left + border;
    let right = x <= rc.right && x > rc.right - border;
    let top = y >= rc.top && y < rc.top + border;
    let bottom = y <= rc.bottom && y > rc.bottom - border;

    let code = match (top, bottom, left, right) {
        (true, _, true, _) => HTTOPLEFT,
        (true, _, _, true) => HTTOPRIGHT,
        (_, true, true, _) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (_, _, true, _) => HTLEFT,
        (_, _, _, true) => HTRIGHT,
        (true, _, _, _) => HTTOP,
        (_, true, _, _) => HTBOTTOM,
        _ => HTCLIENT,
    };
    LRESULT(code as isize)
}

/// Converts a screen-space Win32 `LPARAM` (from `WM_NCHITTEST` / `WM_MOUSEWHEEL`) to client DIPs.
pub fn screen_lparam_to_client_dip(hwnd: HWND, lparam: LPARAM, scale: f32) -> Point {
    let mut pt = POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
    }
    let s = scale.max(1.0);
    Point::new(pt.x as f32 / s, pt.y as f32 / s)
}

/// Packs the current cursor screen coordinates into a Win32 `LPARAM` for `WM_NCLBUTTONDOWN`.
pub fn cursor_screen_lparam() -> LPARAM {
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
        let x = (pt.x as i16 as u16) as isize;
        let y = ((pt.y as i16 as u16) as isize) << 16;
        LPARAM(x | y)
    } else {
        LPARAM(0)
    }
}

/// Applies the requested Win32 cursor shape.
pub fn apply_cursor(cursor: PointerCursor) {
    let id = match cursor {
        PointerCursor::Default => IDC_ARROW,
        PointerCursor::Pointer | PointerCursor::Grabbing => IDC_HAND,
        PointerCursor::Text => IDC_IBEAM,
        PointerCursor::ResizeEW => IDC_SIZEWE,
    };
    unsafe {
        if let Ok(hcur) = LoadCursorW(None, id) {
            let _ = SetCursor(Some(hcur));
        }
    }
}

/// Samples current Ctrl/Shift/Alt modifier state.
pub fn current_modifiers() -> Modifiers {
    unsafe {
        Modifiers {
            ctrl: (GetKeyState(i32::from(VK_CONTROL.0)) & (1 << 15)) != 0,
            shift: (GetKeyState(i32::from(VK_SHIFT.0)) & (1 << 15)) != 0,
            alt: (GetKeyState(i32::from(VK_MENU.0)) & (1 << 15)) != 0,
        }
    }
}

/// Translates a Win32 `WM_KEYDOWN` virtual key code into a platform-neutral [`Key`].
pub fn translate_vk(wparam: WPARAM) -> Option<Key> {
    let vk = (wparam.0 & 0xFFFF) as u16;
    match vk {
        x if x == VK_BACK.0 => Some(Key::Backspace),
        x if x == VK_DELETE.0 => Some(Key::Delete),
        x if x == VK_RETURN.0 => Some(Key::Enter),
        x if x == VK_ESCAPE.0 => Some(Key::Escape),
        x if x == VK_TAB.0 => Some(Key::Tab),
        x if x == VK_SPACE.0 => Some(Key::Space),
        x if x == VK_LEFT.0 => Some(Key::Left),
        x if x == VK_RIGHT.0 => Some(Key::Right),
        x if x == VK_UP.0 => Some(Key::Up),
        x if x == VK_DOWN.0 => Some(Key::Down),
        x if x == VK_HOME.0 => Some(Key::Home),
        x if x == VK_END.0 => Some(Key::End),
        0x41..=0x5A => Some(Key::Char((vk as u8 as char).to_ascii_lowercase())),
        0x30..=0x39 => Some(Key::Char(vk as u8 as char)),
        0xBC => Some(Key::Char(',')),
        _ => None,
    }
}

/// Arms `WM_MOUSELEAVE` tracking for `hwnd`.
pub fn request_mouse_leave_tracking(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    let _ = unsafe { TrackMouseEvent(&mut tme) };
}

/// Converts a Win32 mouse wheel `WPARAM` + `Modifiers` into `(delta_x, delta_y)` DIP scroll deltas.
pub fn mouse_wheel_deltas(
    is_horizontal_msg: bool,
    wparam: WPARAM,
    modifiers: Modifiers,
) -> (f32, f32) {
    let raw = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
    if is_horizontal_msg {
        (raw * 96.0, 0.0)
    } else if modifiers.shift {
        (-raw * 96.0, 0.0)
    } else {
        (0.0, -raw * 96.0)
    }
}

/// Loads an embedded PE `RT_GROUP_ICON` trying `32512` (`tauri-winres` / `IDI_APPLICATION`) then `1`.
fn load_embedded_pe_icon(
    hinstance: windows::Win32::Foundation::HMODULE,
    width: i32,
    height: i32,
) -> Option<windows::Win32::Foundation::HANDLE> {
    for id in [32_512usize, 1usize] {
        let res_id = windows::core::PCWSTR(std::ptr::without_provenance::<u16>(id));
        if let Ok(handle) = unsafe {
            LoadImageW(
                Some(hinstance.into()),
                res_id,
                IMAGE_ICON,
                width,
                height,
                LR_DEFAULTCOLOR | LR_SHARED,
            )
        } {
            if !handle.0.is_null() {
                return Some(handle);
            }
        }
    }
    None
}

/// Applies the embedded PE icon (`32512` / `1`) to `ICON_BIG` and `ICON_SMALL` via `WM_SETICON`.
pub fn apply_window_icons(hwnd: HWND) {
    let Ok(hinstance) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    unsafe {
        let big_w = GetSystemMetrics(SM_CXICON).max(32);
        let big_h = GetSystemMetrics(SM_CYICON).max(32);
        let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
        let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
        if let Some(big) = load_embedded_pe_icon(hinstance, big_w, big_h) {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(big.0 as isize)),
            );
        }
        if let Some(small) = load_embedded_pe_icon(hinstance, sm_w, sm_h) {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(small.0 as isize)),
            );
        }
    }
}

/// Executes potentially re-entrant [`WindowCommand`]s strictly outside any `RefCell` borrow.
pub fn execute_deferred_commands(hwnd: HWND, commands: Vec<WindowCommand>) {
    for cmd in commands {
        match cmd {
            WindowCommand::Minimize => unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            },
            WindowCommand::ToggleMaximize => unsafe {
                let show = if IsZoomed(hwnd).as_bool() {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                let _ = ShowWindow(hwnd, show);
            },
            WindowCommand::Close => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                break;
            }
            WindowCommand::StartDrag => unsafe {
                let _ = ReleaseCapture();
                let pos_lparam = cursor_screen_lparam();
                let _ = SendMessageW(
                    hwnd,
                    WM_NCLBUTTONDOWN,
                    Some(WPARAM(HTCAPTION as usize)),
                    Some(pos_lparam),
                );
            },
            WindowCommand::SetDarkMode(dark) => {
                apply_dwm_frame_attributes(hwnd, dark);
            }
            WindowCommand::SetTitle(title) => {
                let wide = to_wide_null(&title);
                unsafe {
                    let _ = SetWindowTextW(hwnd, as_pcwstr(&wide));
                }
            }
            WindowCommand::SetAlwaysOnTop(topmost) => unsafe {
                let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(
                    hwnd,
                    Some(insert_after),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            },
            WindowCommand::SetVisible(visible) => unsafe {
                let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
                if visible {
                    let _ = SetForegroundWindow(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            },
            WindowCommand::RestoreAndFocus => unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                let _ = SetForegroundWindow(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
            },
            WindowCommand::SetMode {
                width,
                height,
                resizable,
                always_on_top,
                ..
            } => unsafe {
                // Always unmaximize BEFORE resizing (e.g. entering 372x128 Mini-Player).
                if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                if resizable {
                    style |= WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0;
                } else {
                    style &= !(WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0);
                }
                SetWindowLongW(hwnd, GWL_STYLE, style as i32);

                let scale = window_dpi(hwnd) / 96.0;
                let phys_w = (width * scale).round() as i32;
                let phys_h = (height * scale).round() as i32;
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let (x, y) = if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                    if !resizable && width <= 420.0 {
                        // Place Mini-Player neatly in the bottom-right corner of the work area.
                        let margin = (24.0 * scale).round() as i32;
                        (
                            (mi.rcWork.right - phys_w - margin).max(mi.rcWork.left),
                            (mi.rcWork.bottom - phys_h - margin).max(mi.rcWork.top),
                        )
                    } else {
                        let work_w = (mi.rcWork.right - mi.rcWork.left).max(320);
                        let work_h = (mi.rcWork.bottom - mi.rcWork.top).max(160);
                        (
                            mi.rcWork.left + (work_w - phys_w) / 2,
                            mi.rcWork.top + (work_h - phys_h) / 2,
                        )
                    }
                } else {
                    (100, 80)
                };
                let insert_after = if always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(hwnd, Some(insert_after), x, y, phys_w, phys_h, SWP_FRAMECHANGED);
                let _ = InvalidateRect(Some(hwnd), None, false);
            },
            WindowCommand::CompactHeap => compact_process_heap(),
            WindowCommand::RequestRedraw => {
                if !unsafe { IsIconic(hwnd) }.as_bool() {
                    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                }
            }
            WindowCommand::RequestRedrawRect(dip_rect) => {
                if !unsafe { IsIconic(hwnd) }.as_bool() {
                    let scale = window_dpi(hwnd) / 96.0;
                    let rc = RECT {
                        left: (dip_rect.x * scale).floor() as i32 - 1,
                        top: (dip_rect.y * scale).floor() as i32 - 1,
                        right: (dip_rect.right() * scale).ceil() as i32 + 1,
                        bottom: (dip_rect.bottom() * scale).ceil() as i32 + 1,
                    };
                    unsafe { let _ = InvalidateRect(Some(hwnd), Some(&rc), false); }
                }
            }
            WindowCommand::SetCursor(next) => apply_cursor(next),
        }
    }
}

/// Decodes a Win32 `WM_CHAR` UTF-16 code unit (joining high/low surrogate pairs into UTF-8).
pub fn decode_wm_char(unit: u16, pending_high_surrogate: &mut Option<u16>) -> Option<String> {
    if (0xD800..=0xDBFF).contains(&unit) {
        *pending_high_surrogate = Some(unit);
        None
    } else if (0xDC00..=0xDFFF).contains(&unit) {
        pending_high_surrogate
            .take()
            .map(|hi| String::from_utf16_lossy(&[hi, unit]))
    } else {
        *pending_high_surrogate = None;
        char::from_u32(u32::from(unit))
            .filter(|ch| !ch.is_control())
            .map(|ch| ch.to_string())
    }
}

/// Reads plain UTF-8 text from the Windows clipboard (`CF_UNICODETEXT`).
pub fn read_clipboard_unicode_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let ptr = GlobalLock(HGLOBAL(handle.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while len < 16_384 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(HGLOBAL(handle.0));
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Registers the `mizu` Win32 window class and creates a `WS_EX_NOREDIRECTIONBITMAP` native window
/// backed by DirectComposition (zero GDI redirection bitmap, real PE resource icon).
pub fn create_native_window(
    config: &WindowConfig,
    wnd_proc: WNDPROC,
    user_param: *const c_void,
) -> Result<HWND, BackendError> {
    let hinstance = unsafe { GetModuleHandleW(None) }
        .map_err(|e| BackendError::new(format!("GetModuleHandleW failed: {e}")))?;
    let class_name = to_wide_null("MizuNativeWindowClass");
    let title_wide = to_wide_null(&config.title);

    let hicon = load_embedded_pe_icon(hinstance, 0, 0)
        .map(|h| windows::Win32::UI::WindowsAndMessaging::HICON(h.0))
        .unwrap_or_default();
    let hcursor = unsafe { LoadCursorW(None, IDC_ARROW) }.ok().unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: wnd_proc,
        hInstance: hinstance.into(),
        hIcon: hicon,
        hCursor: hcursor,
        lpszClassName: as_pcwstr(&class_name),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc); }

    let (x, y, w, h) = compute_centered_window_rect(config.width, config.height);
    let mut ex_style = WS_EX_NOREDIRECTIONBITMAP;
    if config.always_on_top {
        ex_style |= WS_EX_TOPMOST;
    }
    let mut style = WS_OVERLAPPEDWINDOW;
    if !config.resizable {
        style = windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
            style.0 & !(WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0),
        );
    }

    let hwnd = unsafe {
        CreateWindowExW(
            ex_style, as_pcwstr(&class_name), as_pcwstr(&title_wide), style,
            x, y, w, h, None, None, Some(hinstance.into()), Some(user_param),
        )
    }
    .map_err(|e| BackendError::new(format!("CreateWindowExW failed: {e}")))?;

    apply_window_icons(hwnd);
    Ok(hwnd)
}

/// Applies frameless DWM rounded attributes if enabled, reveals `hwnd`, and schedules first paint.
pub fn show_native_window(hwnd: HWND, config: &WindowConfig) {
    if config.frameless {
        apply_dwm_frame_attributes(hwnd, config.dark_mode);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
    let cmd = if config.start_minimized {
        SW_SHOWMINNOACTIVE
    } else {
        SW_SHOWNORMAL
    };
    unsafe {
        let _ = ShowWindow(hwnd, cmd);
        if !config.start_minimized {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// Applies a suggested monitor DPI rectangle via `SetWindowPos` strictly outside `RefCell` borrows.
pub fn set_window_rect(hwnd: HWND, rect: RECT) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Builds a thread-safe [`WakeupHandle`] posting `wakeup_msg` while `alive` remains true.
pub fn make_wakeup_handle(hwnd: HWND, alive: Arc<AtomicBool>, wakeup_msg: u32) -> WakeupHandle {
    let raw_hwnd = hwnd.0 as usize;
    WakeupHandle::new(move || {
        if alive.load(Ordering::Acquire) {
            unsafe {
                let target = HWND(raw_hwnd as *mut c_void);
                let _ = PostMessageW(Some(target), wakeup_msg, WPARAM(0), LPARAM(0));
            }
        }
    })
}
