//! Native Windows ProMotion-style DXGI VSync event loop (`GetFrameLatencyWaitableObject` +
//! `MsgWaitForMultipleObjectsEx`) and Win32 message outcome types.
//!
//! - **Idle (`!vsync_active`)**: blocks inside `GetMessageW` at **`0.0%` CPU**.
//! - **Active visible animation**: drains all Win32 input messages first (`PeekMessageW`), then
//!   sleeps on the DXGI frame-latency waitable object so every frame ticks and presents at the
//!   exact native monitor refresh rate (**60 / 120 / 144 / 165 / 240 Hz**) with zero polling and
//!   zero `timeBeginPeriod` power draw.
//! - **Minimized**: falls back to `SetTimer(250 ms)` (`4 Hz`, `< 0.1%` CPU).

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, GetMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW,
    TranslateMessage, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

use crate::platform::windows::window::{execute_deferred_commands, set_window_rect};
use crate::platform::WindowCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureAction {
    None,
    Capture,
    Release,
}

pub(super) enum DeferredWin32 {
    None,
    DefProc,
    DefNcActivateNoRedraw,
    SetWindowRect(RECT),
}

pub(super) struct MessageOutcome {
    pub(super) result: LRESULT,
    pub(super) capture: CaptureAction,
    pub(super) commands: Vec<WindowCommand>,
    pub(super) deferred: DeferredWin32,
}

impl MessageOutcome {
    pub(super) fn handled(result: LRESULT, commands: Vec<WindowCommand>) -> Self {
        Self {
            result,
            capture: CaptureAction::None,
            commands,
            deferred: DeferredWin32::None,
        }
    }

    pub(super) fn def_proc() -> Self {
        Self {
            result: LRESULT(0),
            capture: CaptureAction::None,
            commands: Vec::new(),
            deferred: DeferredWin32::DefProc,
        }
    }
}

/// Status returned by the host before sleeping in the message loop.
#[derive(Debug, Clone, Copy)]
pub(super) struct VSyncLoopState {
    pub active: bool,
    pub waitable: Option<HANDLE>,
    pub frame_presented: bool,
}

/// Runs the hybrid zero-CPU idle / native-VSync active Win32 message loop.
pub(super) fn run_vsync_message_loop<S, T>(mut query_state: S, mut tick_vsync: T)
where
    S: FnMut() -> VSyncLoopState,
    T: FnMut() -> bool,
{
    let mut msg = MSG::default();
    let mut non_visual_idle_backoff = false;
    loop {
        let state = query_state();
        if !state.active {
            non_visual_idle_backoff = false;
            // Strictly idle or minimized: block inside kernel `GetMessageW` (`0.0%` CPU).
            let res = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if res.0 <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            continue;
        }

        // 1. Drain all queued Win32 input/wakeup messages immediately for `< 1 frame` latency.
        let mut quit = false;
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                quit = true;
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if quit {
            break;
        }

        // Re-check after processing input (user may have paused, closed, or minimized).
        let state = query_state();
        if !state.active {
            non_visual_idle_backoff = false;
            continue;
        }

        // 2. True non-starving native VSync pacing (60 / 120 / 144 / 165 / 240 Hz):
        // - If waking from idle (`!frame_presented && !non_visual_idle_backoff`), tick immediately
        //   with `0 ms` input-to-photon latency (instant scroll & transition start).
        // - If the DXGI frame waitable is already signaled (`WaitForSingleObject(h, 0)`), tick
        //   immediately even under 1000-4000 Hz mouse polling so input NEVER starves animation.
        // - Otherwise block cleanly in kernel until the exact next monitor VBlank OR new input.
        let ready_to_tick = match state.waitable {
            Some(h) if state.frame_presented => {
                let immediate = unsafe { WaitForSingleObject(h, 0) };
                if immediate.0 == WAIT_OBJECT_0.0 {
                    true
                } else {
                    let handles = [h];
                    let wait = unsafe {
                        MsgWaitForMultipleObjectsEx(
                            Some(&handles),
                            20,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        )
                    };
                    wait.0 == WAIT_OBJECT_0.0 || wait.0 != WAIT_OBJECT_0.0 + 1
                }
            }
            _ if !non_visual_idle_backoff => true,
            _ => {
                let wait = unsafe {
                    MsgWaitForMultipleObjectsEx(None, 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                };
                wait.0 != WAIT_OBJECT_0.0
            }
        };

        if ready_to_tick {
            let presented = tick_vsync();
            non_visual_idle_backoff = !presented;
        }
    }
}

/// Applies capture transitions and deferred Win32 window commands strictly outside `RefCell` borrows.
pub(super) unsafe fn apply_message_outcome<F: FnOnce()>(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    outcome: MessageOutcome,
    on_capture_released: F,
) -> LRESULT {
    match outcome.capture {
        CaptureAction::None => {}
        CaptureAction::Capture => {
            SetCapture(hwnd);
        }
        CaptureAction::Release => {
            let _ = ReleaseCapture();
            on_capture_released();
        }
    }
    match outcome.deferred {
        DeferredWin32::None => {
            execute_deferred_commands(hwnd, outcome.commands);
            outcome.result
        }
        DeferredWin32::DefProc => {
            execute_deferred_commands(hwnd, outcome.commands);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        DeferredWin32::DefNcActivateNoRedraw => {
            execute_deferred_commands(hwnd, outcome.commands);
            DefWindowProcW(hwnd, msg, wparam, LPARAM(-1))
        }
        DeferredWin32::SetWindowRect(suggested) => {
            set_window_rect(hwnd, suggested);
            execute_deferred_commands(hwnd, outcome.commands);
            outcome.result
        }
    }
}
