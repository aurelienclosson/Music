//! Thin zero-crate C FFI bindings to GTK 3.24, GDK 3, GLib/GObject, Cairo 1.18, Pango 1.56,
//! PangoCairo, and FontConfig on Linux x86_64.

#![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_double, c_int, c_uint, c_ulong, c_void};

pub type gboolean = c_int;
pub type gint = c_int;
pub type guint = c_uint;
pub type guint32 = u32;
pub type guint16 = u16;
pub type gint16 = i16;
pub type gint8 = i8;
pub type guint8 = u8;
pub type gdouble = c_double;
pub type gulong = c_ulong;
pub type gpointer = *mut c_void;

pub enum GtkWidget {}
pub enum GtkWindow {}
pub enum GtkContainer {}
pub enum GtkClipboard {}
pub enum GtkSettings {}
pub enum GdkWindow {}
pub enum GdkDisplay {}
pub enum GdkCursor {}
pub enum GdkDevice {}
pub enum GdkFrameClock {}
pub enum GdkPixbuf {}
pub enum CairoT {}
pub enum CairoSurfaceT {}
pub enum CairoPatternT {}
pub enum PangoLayout {}
pub enum PangoFontDescription {}
pub enum PangoFontMap {}
pub enum FcConfig {}

pub const CAIRO_FORMAT_ARGB32: c_int = 0;
pub const CAIRO_ANTIALIAS_BEST: c_int = 6;
pub const CAIRO_LINE_CAP_BUTT: c_int = 0;
pub const CAIRO_LINE_CAP_ROUND: c_int = 1;
pub const CAIRO_LINE_CAP_SQUARE: c_int = 2;
pub const CAIRO_LINE_JOIN_MITER: c_int = 0;
pub const CAIRO_LINE_JOIN_ROUND: c_int = 1;
pub const CAIRO_LINE_JOIN_BEVEL: c_int = 2;
pub const CAIRO_EXTEND_PAD: c_int = 3;
pub const CAIRO_FILTER_BEST: c_int = 2;

pub const PANGO_ALIGN_LEFT: c_int = 0;
pub const PANGO_ALIGN_CENTER: c_int = 1;
pub const PANGO_ALIGN_RIGHT: c_int = 2;
pub const PANGO_WRAP_WORD_CHAR: c_int = 2;
pub const PANGO_ELLIPSIZE_NONE: c_int = 0;
pub const PANGO_ELLIPSIZE_END: c_int = 3;
pub const PANGO_SCALE: c_int = 1024;

pub const GTK_WINDOW_TOPLEVEL: c_int = 0;
pub const GTK_WIN_POS_CENTER: c_int = 1;
pub const GDK_COLORSPACE_RGB: c_int = 0;

pub const GDK_EXPOSURE_MASK: c_int = 1 << 1;
pub const GDK_POINTER_MOTION_MASK: c_int = 1 << 2;
pub const GDK_BUTTON_PRESS_MASK: c_int = 1 << 8;
pub const GDK_BUTTON_RELEASE_MASK: c_int = 1 << 9;
pub const GDK_KEY_PRESS_MASK: c_int = 1 << 10;
pub const GDK_LEAVE_NOTIFY_MASK: c_int = 1 << 13;
pub const GDK_FOCUS_CHANGE_MASK: c_int = 1 << 14;
pub const GDK_STRUCTURE_MASK: c_int = 1 << 15;
pub const GDK_SCROLL_MASK: c_int = 1 << 21;
pub const GDK_SMOOTH_SCROLL_MASK: c_int = 1 << 23;

pub const GDK_SHIFT_MASK: guint = 1 << 0;
pub const GDK_CONTROL_MASK: guint = 1 << 2;
pub const GDK_MOD1_MASK: guint = 1 << 3;

pub const GDK_BUTTON_PRESS: c_int = 4;
pub const GDK_2BUTTON_PRESS: c_int = 5;

pub const GDK_SCROLL_UP: c_int = 0;
pub const GDK_SCROLL_DOWN: c_int = 1;
pub const GDK_SCROLL_LEFT: c_int = 2;
pub const GDK_SCROLL_RIGHT: c_int = 3;
pub const GDK_SCROLL_SMOOTH: c_int = 4;

pub const GDK_WINDOW_STATE_ICONIFIED: c_int = 1 << 1;
pub const GDK_WINDOW_STATE_MAXIMIZED: c_int = 1 << 2;

pub const GDK_HINT_MIN_SIZE: c_int = 1 << 1;

pub const GDK_WINDOW_EDGE_NORTH_WEST: c_int = 0;
pub const GDK_WINDOW_EDGE_NORTH: c_int = 1;
pub const GDK_WINDOW_EDGE_NORTH_EAST: c_int = 2;
pub const GDK_WINDOW_EDGE_WEST: c_int = 3;
pub const GDK_WINDOW_EDGE_EAST: c_int = 4;
pub const GDK_WINDOW_EDGE_SOUTH_WEST: c_int = 5;
pub const GDK_WINDOW_EDGE_SOUTH: c_int = 6;
pub const GDK_WINDOW_EDGE_SOUTH_EAST: c_int = 7;

#[repr(C)]
pub struct GdkEventMotion {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub time: guint32,
    pub x: gdouble,
    pub y: gdouble,
    pub axes: *mut gdouble,
    pub state: guint,
    pub is_hint: gint16,
    pub device: *mut GdkDevice,
    pub x_root: gdouble,
    pub y_root: gdouble,
}

#[repr(C)]
pub struct GdkEventButton {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub time: guint32,
    pub x: gdouble,
    pub y: gdouble,
    pub axes: *mut gdouble,
    pub state: guint,
    pub button: guint,
    pub device: *mut GdkDevice,
    pub x_root: gdouble,
    pub y_root: gdouble,
}

#[repr(C)]
pub struct GdkEventScroll {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub time: guint32,
    pub x: gdouble,
    pub y: gdouble,
    pub state: guint,
    pub direction: c_int,
    pub device: *mut GdkDevice,
    pub x_root: gdouble,
    pub y_root: gdouble,
    pub delta_x: gdouble,
    pub delta_y: gdouble,
    pub is_stop: guint,
}

#[repr(C)]
pub struct GdkEventKey {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub time: guint32,
    pub state: guint,
    pub keyval: guint,
    pub length: gint,
    pub string: *mut c_char,
    pub hardware_keycode: guint16,
    pub group: guint8,
    pub is_modifier: guint,
}

#[repr(C)]
pub struct GdkEventConfigure {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub x: gint,
    pub y: gint,
    pub width: gint,
    pub height: gint,
}

#[repr(C)]
pub struct GdkEventWindowState {
    pub event_type: c_int,
    pub window: *mut GdkWindow,
    pub send_event: gint8,
    pub changed_mask: c_int,
    pub new_window_state: c_int,
}

#[repr(C)]
pub struct GdkGeometry {
    pub min_width: gint,
    pub min_height: gint,
    pub max_width: gint,
    pub max_height: gint,
    pub base_width: gint,
    pub base_height: gint,
    pub width_inc: gint,
    pub height_inc: gint,
    pub min_aspect: gdouble,
    pub max_aspect: gdouble,
    pub win_gravity: c_int,
}

pub type GCallback = unsafe extern "C" fn();
pub type GSourceFunc = unsafe extern "C" fn(gpointer) -> gboolean;
pub type GtkTickCallback =
    unsafe extern "C" fn(*mut GtkWidget, *mut GdkFrameClock, gpointer) -> gboolean;
pub type GdkPixbufDestroyNotify = Option<unsafe extern "C" fn(*mut u8, gpointer)>;

extern "C" {
    // --- Cairo ---
    pub fn cairo_image_surface_create(format: c_int, width: c_int, height: c_int) -> *mut CairoSurfaceT;
    pub fn cairo_image_surface_create_for_data(
        data: *mut u8,
        format: c_int,
        width: c_int,
        height: c_int,
        stride: c_int,
    ) -> *mut CairoSurfaceT;
    pub fn cairo_format_stride_for_width(format: c_int, width: c_int) -> c_int;
    pub fn cairo_surface_destroy(surface: *mut CairoSurfaceT);
    pub fn cairo_surface_flush(surface: *mut CairoSurfaceT);
    pub fn cairo_create(target: *mut CairoSurfaceT) -> *mut CairoT;
    pub fn cairo_destroy(cr: *mut CairoT);
    pub fn cairo_save(cr: *mut CairoT);
    pub fn cairo_restore(cr: *mut CairoT);
    pub fn cairo_set_antialias(cr: *mut CairoT, antialias: c_int);
    pub fn cairo_set_source_rgba(cr: *mut CairoT, r: c_double, g: c_double, b: c_double, a: c_double);
    pub fn cairo_set_source_surface(cr: *mut CairoT, surface: *mut CairoSurfaceT, x: c_double, y: c_double);
    pub fn cairo_set_source(cr: *mut CairoT, source: *mut CairoPatternT);
    pub fn cairo_get_source(cr: *mut CairoT) -> *mut CairoPatternT;
    pub fn cairo_pattern_set_extend(pattern: *mut CairoPatternT, extend: c_int);
    pub fn cairo_pattern_set_filter(pattern: *mut CairoPatternT, filter: c_int);
    pub fn cairo_paint(cr: *mut CairoT);
    pub fn cairo_paint_with_alpha(cr: *mut CairoT, alpha: c_double);
    pub fn cairo_rectangle(cr: *mut CairoT, x: c_double, y: c_double, w: c_double, h: c_double);
    pub fn cairo_new_path(cr: *mut CairoT);
    pub fn cairo_new_sub_path(cr: *mut CairoT);
    pub fn cairo_move_to(cr: *mut CairoT, x: c_double, y: c_double);
    pub fn cairo_line_to(cr: *mut CairoT, x: c_double, y: c_double);
    pub fn cairo_curve_to(
        cr: *mut CairoT,
        x1: c_double,
        y1: c_double,
        x2: c_double,
        y2: c_double,
        x3: c_double,
        y3: c_double,
    );
    pub fn cairo_arc(
        cr: *mut CairoT,
        xc: c_double,
        yc: c_double,
        radius: c_double,
        angle1: c_double,
        angle2: c_double,
    );
    pub fn cairo_close_path(cr: *mut CairoT);
    pub fn cairo_fill(cr: *mut CairoT);
    pub fn cairo_stroke(cr: *mut CairoT);
    pub fn cairo_clip(cr: *mut CairoT);
    pub fn cairo_clip_extents(
        cr: *mut CairoT,
        x1: *mut c_double,
        y1: *mut c_double,
        x2: *mut c_double,
        y2: *mut c_double,
    );
    pub fn cairo_set_line_width(cr: *mut CairoT, width: c_double);
    pub fn cairo_set_line_cap(cr: *mut CairoT, cap: c_int);
    pub fn cairo_set_line_join(cr: *mut CairoT, join: c_int);
    pub fn cairo_set_miter_limit(cr: *mut CairoT, limit: c_double);
    pub fn cairo_translate(cr: *mut CairoT, tx: c_double, ty: c_double);
    pub fn cairo_scale(cr: *mut CairoT, sx: c_double, sy: c_double);
    pub fn cairo_push_group(cr: *mut CairoT);
    pub fn cairo_pop_group_to_source(cr: *mut CairoT);
    pub fn cairo_mask(cr: *mut CairoT, pattern: *mut CairoPatternT);
    pub fn cairo_pattern_create_linear(
        x0: c_double,
        y0: c_double,
        x1: c_double,
        y1: c_double,
    ) -> *mut CairoPatternT;
    pub fn cairo_pattern_create_radial(
        cx0: c_double,
        cy0: c_double,
        radius0: c_double,
        cx1: c_double,
        cy1: c_double,
        radius1: c_double,
    ) -> *mut CairoPatternT;
    pub fn cairo_pattern_add_color_stop_rgba(
        pattern: *mut CairoPatternT,
        offset: c_double,
        r: c_double,
        g: c_double,
        b: c_double,
        a: c_double,
    );
    pub fn cairo_pattern_destroy(pattern: *mut CairoPatternT);

    // --- Pango & PangoCairo ---
    pub fn pango_cairo_create_layout(cr: *mut CairoT) -> *mut PangoLayout;
    pub fn pango_cairo_show_layout(cr: *mut CairoT, layout: *mut PangoLayout);
    pub fn pango_layout_set_text(layout: *mut PangoLayout, text: *const c_char, length: c_int);
    pub fn pango_layout_set_font_description(
        layout: *mut PangoLayout,
        desc: *const PangoFontDescription,
    );
    pub fn pango_layout_set_width(layout: *mut PangoLayout, width: c_int);
    pub fn pango_layout_set_height(layout: *mut PangoLayout, height: c_int);
    pub fn pango_layout_set_wrap(layout: *mut PangoLayout, wrap: c_int);
    pub fn pango_layout_set_ellipsize(layout: *mut PangoLayout, ellipsize: c_int);
    pub fn pango_layout_set_alignment(layout: *mut PangoLayout, alignment: c_int);
    pub fn pango_layout_get_pixel_size(
        layout: *mut PangoLayout,
        width: *mut c_int,
        height: *mut c_int,
    );
    pub fn pango_font_description_new() -> *mut PangoFontDescription;
    pub fn pango_font_description_set_family(
        desc: *mut PangoFontDescription,
        family: *const c_char,
    );
    pub fn pango_font_description_set_weight(desc: *mut PangoFontDescription, weight: c_int);
    pub fn pango_font_description_set_absolute_size(
        desc: *mut PangoFontDescription,
        size: c_double,
    );
    pub fn pango_font_description_free(desc: *mut PangoFontDescription);

    // --- FontConfig ---
    pub fn FcInit() -> c_int;
    pub fn FcConfigGetCurrent() -> *mut FcConfig;
    pub fn FcConfigAppFontAddFile(config: *mut FcConfig, file: *const u8) -> c_int;

    // --- GTK3 / GDK3 / GLib / GObject ---
    pub fn gtk_init_check(argc: *mut c_int, argv: *mut *mut *mut c_char) -> gboolean;
    pub fn gtk_window_new(window_type: c_int) -> *mut GtkWidget;
    pub fn gtk_window_set_title(window: *mut GtkWindow, title: *const c_char);
    pub fn gtk_window_set_default_size(window: *mut GtkWindow, width: gint, height: gint);
    pub fn gtk_window_set_decorated(window: *mut GtkWindow, setting: gboolean);
    pub fn gtk_window_set_resizable(window: *mut GtkWindow, resizable: gboolean);
    pub fn gtk_window_set_keep_above(window: *mut GtkWindow, setting: gboolean);
    pub fn gtk_window_set_position(window: *mut GtkWindow, position: c_int);
    pub fn gtk_window_set_geometry_hints(
        window: *mut GtkWindow,
        geometry_widget: *mut GtkWidget,
        geometry: *const GdkGeometry,
        geom_mask: c_int,
    );
    pub fn gtk_window_set_icon(window: *mut GtkWindow, icon: *mut GdkPixbuf);
    pub fn gtk_window_set_icon_name(window: *mut GtkWindow, name: *const c_char);
    pub fn gtk_window_iconify(window: *mut GtkWindow);
    pub fn gtk_window_deiconify(window: *mut GtkWindow);
    pub fn gtk_window_maximize(window: *mut GtkWindow);
    pub fn gtk_window_unmaximize(window: *mut GtkWindow);
    pub fn gtk_window_present(window: *mut GtkWindow);
    pub fn gtk_window_resize(window: *mut GtkWindow, width: gint, height: gint);
    pub fn gtk_window_begin_move_drag(
        window: *mut GtkWindow,
        button: gint,
        root_x: gint,
        root_y: gint,
        timestamp: guint32,
    );
    pub fn gtk_window_begin_resize_drag(
        window: *mut GtkWindow,
        edge: c_int,
        button: gint,
        root_x: gint,
        root_y: gint,
        timestamp: guint32,
    );
    pub fn gtk_drawing_area_new() -> *mut GtkWidget;
    pub fn gtk_container_add(container: *mut GtkContainer, widget: *mut GtkWidget);
    pub fn gtk_widget_set_app_paintable(widget: *mut GtkWidget, app_paintable: gboolean);
    pub fn gtk_widget_set_can_focus(widget: *mut GtkWidget, can_focus: gboolean);
    pub fn gtk_widget_add_events(widget: *mut GtkWidget, events: gint);
    pub fn gtk_widget_show_all(widget: *mut GtkWidget);
    pub fn gtk_widget_show(widget: *mut GtkWidget);
    pub fn gtk_widget_hide(widget: *mut GtkWidget);
    pub fn gtk_widget_destroy(widget: *mut GtkWidget);
    pub fn gtk_widget_queue_draw(widget: *mut GtkWidget);
    pub fn gtk_widget_queue_draw_area(
        widget: *mut GtkWidget,
        x: gint,
        y: gint,
        width: gint,
        height: gint,
    );
    pub fn gtk_widget_get_window(widget: *mut GtkWidget) -> *mut GdkWindow;
    pub fn gtk_widget_get_scale_factor(widget: *mut GtkWidget) -> gint;
    pub fn gtk_widget_get_allocated_width(widget: *mut GtkWidget) -> gint;
    pub fn gtk_widget_get_allocated_height(widget: *mut GtkWidget) -> gint;
    pub fn gtk_widget_add_tick_callback(
        widget: *mut GtkWidget,
        callback: GtkTickCallback,
        user_data: gpointer,
        notify: Option<unsafe extern "C" fn(gpointer)>,
    ) -> guint;
    pub fn gtk_widget_remove_tick_callback(widget: *mut GtkWidget, id: guint);
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_clipboard_get(selection: gpointer) -> *mut GtkClipboard;
    pub fn gtk_clipboard_wait_for_text(clipboard: *mut GtkClipboard) -> *mut c_char;
    pub fn gtk_settings_get_default() -> *mut GtkSettings;
    pub fn gdk_atom_intern_static_string(atom_name: *const c_char) -> gpointer;
    pub fn gdk_window_get_display(window: *mut GdkWindow) -> *mut GdkDisplay;
    pub fn gdk_cursor_new_from_name(
        display: *mut GdkDisplay,
        name: *const c_char,
    ) -> *mut GdkCursor;
    pub fn gdk_window_set_cursor(window: *mut GdkWindow, cursor: *mut GdkCursor);
    pub fn gdk_keyval_to_unicode(keyval: guint) -> guint32;
    pub fn gdk_pixbuf_new_from_data(
        data: *const u8,
        colorspace: c_int,
        has_alpha: gboolean,
        bits_per_sample: c_int,
        width: c_int,
        height: c_int,
        rowstride: c_int,
        destroy_fn: GdkPixbufDestroyNotify,
        destroy_fn_data: gpointer,
    ) -> *mut GdkPixbuf;
    pub fn g_set_prgname(prgname: *const c_char);
    pub fn g_set_application_name(application_name: *const c_char);
    pub fn g_signal_connect_data(
        instance: gpointer,
        detailed_signal: *const c_char,
        c_handler: GCallback,
        data: gpointer,
        destroy_data: gpointer,
        connect_flags: c_int,
    ) -> gulong;
    pub fn g_object_unref(object: gpointer);
    pub fn g_object_set(object: gpointer, first_property_name: *const c_char, ...);
    pub fn g_object_get(object: gpointer, first_property_name: *const c_char, ...);
    pub fn g_idle_add(function: GSourceFunc, data: gpointer) -> guint;
    pub fn g_timeout_add(interval: guint, function: GSourceFunc, data: gpointer) -> guint;
    pub fn g_source_remove(tag: guint) -> gboolean;
    pub fn g_free(mem: gpointer);
}
