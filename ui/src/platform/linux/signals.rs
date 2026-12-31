//! GTK3 / GDK3 signal callbacks and key/edge translation for the Linux `mizu` event loop.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::geometry::{Point, Size};
use crate::platform::{Application, Backend, Key, Modifiers, MouseButton, PlatformEvent, WindowCommand};

use super::{ffi, GtkAppHost};

pub(super) struct WakeupPayload<A: Application> {
    pub(super) alive: Arc<AtomicBool>,
    pub(super) host_ptr: usize,
    pub(super) _marker: std::marker::PhantomData<A>,
}

fn modifiers_from_gdk(state: u32) -> Modifiers {
    Modifiers {
        ctrl: (state & ffi::GDK_CONTROL_MASK) != 0,
        shift: (state & ffi::GDK_SHIFT_MASK) != 0,
        alt: (state & ffi::GDK_MOD1_MASK) != 0,
    }
}

fn translate_gdk_keyval(keyval: u32) -> Option<Key> {
    match keyval {
        0xFF08 => Some(Key::Backspace),
        0xFFFF => Some(Key::Delete),
        0xFF0D | 0xFF8D => Some(Key::Enter),
        0xFF1B => Some(Key::Escape),
        0xFF09 => Some(Key::Tab),
        0x0020 => Some(Key::Space),
        0xFF51 => Some(Key::Left),
        0xFF52 => Some(Key::Up),
        0xFF53 => Some(Key::Right),
        0xFF54 => Some(Key::Down),
        0xFF50 => Some(Key::Home),
        0xFF57 => Some(Key::End),
        0x002C => Some(Key::Char(',')),
        0x0030..=0x0039 => Some(Key::Char(keyval as u8 as char)),
        0x0041..=0x005A => Some(Key::Char((keyval as u8 as char).to_ascii_lowercase())),
        0x0061..=0x007A => Some(Key::Char(keyval as u8 as char)),
        _ => None,
    }
}

fn resize_edge_at(pos: Point, size: Size) -> Option<i32> {
    let b = 6.0;
    let left = pos.x < b;
    let right = pos.x > size.width - b;
    let top = pos.y < b;
    let bottom = pos.y > size.height - b;
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(ffi::GDK_WINDOW_EDGE_NORTH_WEST),
        (true, _, _, true) => Some(ffi::GDK_WINDOW_EDGE_NORTH_EAST),
        (_, true, true, _) => Some(ffi::GDK_WINDOW_EDGE_SOUTH_WEST),
        (_, true, _, true) => Some(ffi::GDK_WINDOW_EDGE_SOUTH_EAST),
        (_, _, true, _) => Some(ffi::GDK_WINDOW_EDGE_WEST),
        (_, _, _, true) => Some(ffi::GDK_WINDOW_EDGE_EAST),
        (true, _, _, _) => Some(ffi::GDK_WINDOW_EDGE_NORTH),
        (_, true, _, _) => Some(ffi::GDK_WINDOW_EDGE_SOUTH),
        _ => None,
    }
}

pub(super) unsafe extern "C" fn on_wakeup_idle<A: Application>(data: ffi::gpointer) -> ffi::gboolean {
    let payload = Box::from_raw(data as *mut WakeupPayload<A>);
    if !payload.alive.load(Ordering::Acquire) {
        return 0;
    }
    let host_ptr = payload.host_ptr as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        Some(host.dispatch_event(host_ptr, PlatformEvent::Wakeup, false).1)
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    0 // G_SOURCE_REMOVE
}

pub(super) unsafe extern "C" fn on_frame_tick<A: Application>(
    _widget: *mut ffi::GtkWidget,
    _frame_clock: *mut ffi::GdkFrameClock,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    if host_ptr.is_null() {
        return 0;
    }
    let (ret, batch) = {
        let Ok(mut host) = (*host_ptr).try_borrow_mut() else {
            return 1;
        };
        if !host.alive.load(Ordering::Acquire) {
            host.tick_callback_id = None;
            return 0;
        }
        let dt = host.clock.tick(Instant::now());
        let (moved, scroll_active) = host.scrolls.step_inertia(dt);
        let (keep, batch) =
            host.dispatch_event(host_ptr, PlatformEvent::AnimationFrame { dt_secs: dt }, false);
        if moved {
            host.force_full_next_paint = true;
            host.backend.apply_command(WindowCommand::RequestRedraw);
        }
        let want = keep || scroll_active || host.app.wants_animation();
        if !want {
            host.tick_callback_id = None;
            host.timer_interval_ms = None;
            host.clock.mark_idle();
            (0, batch)
        } else if host.backend.is_minimized() {
            host.tick_callback_id = None;
            host.update_timer(host_ptr, true);
            (0, batch)
        } else {
            (1, batch)
        }
    };
    batch.execute();
    ret
}

pub(super) unsafe extern "C" fn on_animation_timer<A: Application>(
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    if host_ptr.is_null() {
        return 0;
    }
    let (ret, batch) = {
        let Ok(mut host) = (*host_ptr).try_borrow_mut() else {
            return 1;
        };
        if !host.alive.load(Ordering::Acquire) {
            return 0;
        }
        let dt = host.clock.tick(Instant::now());
        let (moved, scroll_active) = host.scrolls.step_inertia(dt);
        let (keep, batch) =
            host.dispatch_event(host_ptr, PlatformEvent::AnimationFrame { dt_secs: dt }, false);
        if moved {
            host.force_full_next_paint = true;
            host.backend.apply_command(WindowCommand::RequestRedraw);
        }
        let want = keep || scroll_active || host.app.wants_animation();
        if !want {
            host.timer_tag = None;
            host.timer_interval_ms = None;
            host.clock.mark_idle();
            (0, batch)
        } else if !host.backend.is_minimized() {
            // Window was restored: let GLib retire this timeout via return 0, then attach VSync.
            host.timer_tag = None;
            host.update_timer(host_ptr, true);
            (0, batch)
        } else {
            (1, batch)
        }
    };
    batch.execute();
    ret
}

pub(super) unsafe extern "C" fn on_draw<A: Application>(
    widget: *mut ffi::GtkWidget,
    cr: *mut ffi::CairoT,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let w = ffi::gtk_widget_get_allocated_width(widget).max(1) as f32;
        let h = ffi::gtk_widget_get_allocated_height(widget).max(1) as f32;
        let scale = ffi::gtk_widget_get_scale_factor(widget).max(1) as f32;
        host.backend.set_viewport(Size::new(w, h), scale);
        Some(host.paint(cr, host_ptr))
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_configure<A: Application>(
    widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventConfigure,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let size = Size::new((*ev).width.max(1) as f32, (*ev).height.max(1) as f32);
        let scale = ffi::gtk_widget_get_scale_factor(widget).max(1) as f32;
        host.backend.set_viewport(size, scale);
        host.force_full_next_paint = true;
        let maximized = host.backend.is_maximized();
        Some(
            host.dispatch_event(
                host_ptr,
                PlatformEvent::Resized { size, scale_factor: scale, maximized },
                false,
            )
            .1,
        )
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    0
}

pub(super) unsafe extern "C" fn on_window_state<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventWindowState,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let state = (*ev).new_window_state;
        let maximized = (state & ffi::GDK_WINDOW_STATE_MAXIMIZED) != 0;
        let minimized = (state & ffi::GDK_WINDOW_STATE_ICONIFIED) != 0;
        host.backend.set_window_flags(maximized, minimized);
        let want = host.app.wants_animation() || host.scrolls.has_active_inertia();
        host.update_timer(host_ptr, want);
        if !minimized {
            host.force_full_next_paint = true;
            host.backend.apply_command(WindowCommand::RequestRedraw);
        }
    }
    0
}

pub(super) unsafe extern "C" fn on_motion<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventMotion,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        host.backend.record_pointer_root((*ev).x_root, (*ev).y_root, (*ev).time);
        Some(
            host.dispatch_event(
                host_ptr,
                PlatformEvent::PointerMoved { pos: Point::new((*ev).x as f32, (*ev).y as f32) },
                false,
            )
            .1,
        )
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_button_press<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventButton,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        host.backend.record_pointer_root((*ev).x_root, (*ev).y_root, (*ev).time);
        let pos = Point::new((*ev).x as f32, (*ev).y as f32);
        let button = match (*ev).button {
            1 => MouseButton::Left,
            2 => MouseButton::Middle,
            3 => MouseButton::Right,
            _ => return 0,
        };
        if button == MouseButton::Left && host.backend.is_resizable() && !host.backend.is_maximized() {
            if let Some(edge) = resize_edge_at(pos, host.backend.viewport_size()) {
                host.backend.begin_resize_edge(edge);
                return 1;
            }
        }
        let click_count = if (*ev).event_type == ffi::GDK_2BUTTON_PRESS { 2 } else { 1 };
        Some(
            host.dispatch_event(
                host_ptr,
                PlatformEvent::PointerDown { pos, button, click_count },
                false,
            )
            .1,
        )
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_button_release<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventButton,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let button = match (*ev).button {
            1 => MouseButton::Left,
            2 => MouseButton::Middle,
            3 => MouseButton::Right,
            _ => return 0,
        };
        Some(
            host.dispatch_event(
                host_ptr,
                PlatformEvent::PointerUp { pos: Point::new((*ev).x as f32, (*ev).y as f32), button },
                false,
            )
            .1,
        )
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_leave<A: Application>(
    _widget: *mut ffi::GtkWidget,
    _ev: *mut c_void,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        Some(host.dispatch_event(host_ptr, PlatformEvent::PointerLeft, false).1)
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    0
}

pub(super) unsafe extern "C" fn on_scroll<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventScroll,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let modifiers = modifiers_from_gdk((*ev).state);
        let (dx, dy) = match (*ev).direction {
            ffi::GDK_SCROLL_UP => (0.0, -72.0),
            ffi::GDK_SCROLL_DOWN => (0.0, 72.0),
            ffi::GDK_SCROLL_LEFT => (-72.0, 0.0),
            ffi::GDK_SCROLL_RIGHT => (72.0, 0.0),
            ffi::GDK_SCROLL_SMOOTH => (((*ev).delta_x * 64.0) as f32, ((*ev).delta_y * 64.0) as f32),
            _ => (0.0, 0.0),
        };
        Some(
            host.dispatch_event(
                host_ptr,
                PlatformEvent::MouseWheel {
                    pos: Point::new((*ev).x as f32, (*ev).y as f32),
                    delta_x: dx,
                    delta_y: dy,
                    modifiers,
                },
                false,
            )
            .1,
        )
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_key_press<A: Application>(
    _widget: *mut ffi::GtkWidget,
    ev: *mut ffi::GdkEventKey,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let mut batches = Vec::new();
    if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        let modifiers = modifiers_from_gdk((*ev).state);
        if let Some(key) = translate_gdk_keyval((*ev).keyval) {
            let want_paste = modifiers.ctrl && !modifiers.alt && matches!(key, Key::Char('v'));
            batches.push(host.dispatch_event(host_ptr, PlatformEvent::KeyDown { key, modifiers }, want_paste).1);
        }
        if !modifiers.ctrl && !modifiers.alt {
            let cp = ffi::gdk_keyval_to_unicode((*ev).keyval);
            if let Some(ch) = char::from_u32(cp).filter(|c| !c.is_control()) {
                batches.push(
                    host.dispatch_event(host_ptr, PlatformEvent::TextInput(ch.to_string()), false).1,
                );
            }
        }
    }
    for b in batches {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_focus_in<A: Application>(
    _widget: *mut ffi::GtkWidget,
    _ev: *mut c_void,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        Some(host.dispatch_event(host_ptr, PlatformEvent::FocusChanged(true), false).1)
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    0
}

pub(super) unsafe extern "C" fn on_focus_out<A: Application>(
    _widget: *mut ffi::GtkWidget,
    _ev: *mut c_void,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        Some(host.dispatch_event(host_ptr, PlatformEvent::FocusChanged(false), false).1)
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    0
}

pub(super) unsafe extern "C" fn on_delete_event<A: Application>(
    _widget: *mut ffi::GtkWidget,
    _ev: *mut c_void,
    data: ffi::gpointer,
) -> ffi::gboolean {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    let batch = if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        Some(host.dispatch_event(host_ptr, PlatformEvent::CloseRequested, false).1)
    } else {
        None
    };
    if let Some(b) = batch {
        b.execute();
    }
    1
}

pub(super) unsafe extern "C" fn on_destroy<A: Application>(
    _widget: *mut ffi::GtkWidget,
    data: ffi::gpointer,
) {
    let host_ptr = data as *mut RefCell<GtkAppHost<A>>;
    if let Ok(mut host) = (*host_ptr).try_borrow_mut() {
        host.handle_exit();
    }
    ffi::gtk_main_quit();
}

pub(super) unsafe fn connect_all<A: Application>(
    window: *mut ffi::GtkWidget,
    drawing_area: *mut ffi::GtkWidget,
    data: ffi::gpointer,
) {
    unsafe fn wire(
        instance: *mut ffi::GtkWidget,
        signal: &std::ffi::CStr,
        cb: ffi::GCallback,
        data: ffi::gpointer,
    ) {
        ffi::g_signal_connect_data(
            instance as ffi::gpointer,
            signal.as_ptr(),
            cb,
            data,
            std::ptr::null_mut(),
            0,
        );
    }

    macro_rules! cb {
        ($fn_name:expr, $sig:ty) => {
            std::mem::transmute::<$sig, ffi::GCallback>($fn_name)
        };
    }

    wire(drawing_area, c"draw", cb!(on_draw::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::CairoT, ffi::gpointer) -> ffi::gboolean), data);
    wire(drawing_area, c"motion-notify-event", cb!(on_motion::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventMotion, ffi::gpointer) -> ffi::gboolean), data);
    wire(drawing_area, c"button-press-event", cb!(on_button_press::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventButton, ffi::gpointer) -> ffi::gboolean), data);
    wire(drawing_area, c"button-release-event", cb!(on_button_release::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventButton, ffi::gpointer) -> ffi::gboolean), data);
    wire(drawing_area, c"leave-notify-event", cb!(on_leave::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut c_void, ffi::gpointer) -> ffi::gboolean), data);
    wire(drawing_area, c"scroll-event", cb!(on_scroll::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventScroll, ffi::gpointer) -> ffi::gboolean), data);

    wire(window, c"configure-event", cb!(on_configure::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventConfigure, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"window-state-event", cb!(on_window_state::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventWindowState, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"key-press-event", cb!(on_key_press::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut ffi::GdkEventKey, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"focus-in-event", cb!(on_focus_in::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut c_void, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"focus-out-event", cb!(on_focus_out::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut c_void, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"delete-event", cb!(on_delete_event::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, *mut c_void, ffi::gpointer) -> ffi::gboolean), data);
    wire(window, c"destroy", cb!(on_destroy::<A>, unsafe extern "C" fn(*mut ffi::GtkWidget, ffi::gpointer)), data);
}
