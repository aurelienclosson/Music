//! Cairo 1.18 Display List execution (`RoundedRect`, hardware-clipped `Image`, `Text` via Pango,
//! `Path`, `Clip`, `Opacity`, `Transform`) with zero-copy `CAIRO_FORMAT_ARGB32` premultiplied BGRA
//! raster textures.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::color::{Brush, Color, LinearGradient};
use crate::geometry::{Corners, Point, Rect};
use crate::platform::linux::ffi;
use crate::platform::linux::pango::PangoEngine;
use crate::scene::{DisplayList, DrawCmd, ImageData, ImageFit, ImageId, LineCap, LineJoin, PathCmd, PixelFormat, VectorPath};

/// Owns a Cairo image surface backed directly by a heap-pinned premultiplied BGRA8 buffer
/// (`ARGB32` on little-endian) with sound raw-pointer provenance across moves.
pub struct CairoImage {
    pixels_raw: *mut [u8],
    surface: *mut ffi::CairoSurfaceT,
    pub width: f32,
    pub height: f32,
}

impl CairoImage {
    pub fn from_image_data(data: &ImageData) -> Option<Self> {
        if data.width == 0 || data.height == 0 {
            return None;
        }
        let bgra: Vec<u8> = match data.format {
            PixelFormat::Bgra8Premul => data.pixels.to_vec(),
            PixelFormat::Rgba8 => {
                let conv =
                    ImageData::from_rgba8_as_bgra_premul(data.width, data.height, &data.pixels)?;
                conv.pixels.to_vec()
            }
        };
        let stride = unsafe {
            ffi::cairo_format_stride_for_width(ffi::CAIRO_FORMAT_ARGB32, data.width as i32)
        };
        if stride <= 0 || bgra.len() < (stride as usize).saturating_mul(data.height as usize) {
            return None;
        }
        let pixels_raw = Box::into_raw(bgra.into_boxed_slice());
        let data_ptr = pixels_raw as *mut u8;
        let surface = unsafe {
            ffi::cairo_image_surface_create_for_data(
                data_ptr,
                ffi::CAIRO_FORMAT_ARGB32,
                data.width as i32,
                data.height as i32,
                stride,
            )
        };
        if surface.is_null() {
            unsafe {
                drop(Box::from_raw(pixels_raw));
            }
            return None;
        }
        Some(Self {
            pixels_raw,
            surface,
            width: data.width as f32,
            height: data.height as f32,
        })
    }
}

impl Drop for CairoImage {
    fn drop(&mut self) {
        if !self.surface.is_null() {
            unsafe {
                ffi::cairo_surface_destroy(self.surface);
            }
        }
        if !self.pixels_raw.is_null() {
            unsafe {
                drop(Box::from_raw(self.pixels_raw));
            }
        }
    }
}

enum ScopeEntry {
    Clip,
    Opacity(u32),
    AlphaMask(Rect, LinearGradient),
    Transform,
}

fn create_linear_pattern(rect: Rect, grad: &LinearGradient) -> Option<*mut ffi::CairoPatternT> {
    if grad.stops.is_empty() || rect.is_empty() {
        return None;
    }
    let x0 = f64::from(rect.x + grad.start.x * rect.width);
    let y0 = f64::from(rect.y + grad.start.y * rect.height);
    let x1 = f64::from(rect.x + grad.end.x * rect.width);
    let y1 = f64::from(rect.y + grad.end.y * rect.height);
    let pat = unsafe { ffi::cairo_pattern_create_linear(x0, y0, x1, y1) };
    for stop in &grad.stops {
        let [r, g, b, a] = stop.color.to_rgba_f32();
        unsafe {
            ffi::cairo_pattern_add_color_stop_rgba(
                pat,
                f64::from(stop.offset.clamp(0.0, 1.0)),
                f64::from(r),
                f64::from(g),
                f64::from(b),
                f64::from(a),
            );
        }
    }
    Some(pat)
}

fn set_color(cr: *mut ffi::CairoT, c: Color) {
    let [r, g, b, a] = c.to_rgba_f32();
    unsafe {
        ffi::cairo_set_source_rgba(cr, f64::from(r), f64::from(g), f64::from(b), f64::from(a));
    }
}

fn apply_brush(cr: *mut ffi::CairoT, rect: Rect, brush: &Brush) -> Option<*mut ffi::CairoPatternT> {
    match brush {
        Brush::Solid(c) => {
            set_color(cr, *c);
            None
        }
        Brush::Linear(grad) => {
            let pat = create_linear_pattern(rect, grad)?;
            unsafe {
                ffi::cairo_set_source(cr, pat);
            }
            Some(pat)
        }
        Brush::Radial(grad) => {
            if grad.stops.is_empty() || rect.is_empty() {
                return None;
            }
            let cx = f64::from(rect.x + grad.center.x * rect.width);
            let cy = f64::from(rect.y + grad.center.y * rect.height);
            let rad = f64::from((grad.radius_x * rect.width).max(grad.radius_y * rect.height).max(0.5));
            let pat = unsafe { ffi::cairo_pattern_create_radial(cx, cy, 0.0, cx, cy, rad) };
            for stop in &grad.stops {
                let [r, g, b, a] = stop.color.to_rgba_f32();
                unsafe {
                    ffi::cairo_pattern_add_color_stop_rgba(
                        pat,
                        f64::from(stop.offset.clamp(0.0, 1.0)),
                        f64::from(r),
                        f64::from(g),
                        f64::from(b),
                        f64::from(a),
                    );
                }
            }
            unsafe {
                ffi::cairo_set_source(cr, pat);
            }
            Some(pat)
        }
    }
}

fn trace_rounded_rect(cr: *mut ffi::CairoT, r: Rect, c: Corners) {
    unsafe {
        ffi::cairo_new_sub_path(cr);
    }
    if c.is_zero() {
        unsafe {
            ffi::cairo_rectangle(cr, f64::from(r.x), f64::from(r.y), f64::from(r.width), f64::from(r.height));
        }
        return;
    }
    if c.is_circle_for(r) {
        let rad = f64::from(r.width.min(r.height) * 0.5);
        unsafe {
            ffi::cairo_arc(
                cr,
                f64::from(r.center().x),
                f64::from(r.center().y),
                rad,
                0.0,
                TAU,
            );
            ffi::cairo_close_path(cr);
        }
        return;
    }
    let max_r = r.width.min(r.height) * 0.5;
    let tl = f64::from(c.top_left.clamp(0.0, max_r));
    let tr = f64::from(c.top_right.clamp(0.0, max_r));
    let br = f64::from(c.bottom_right.clamp(0.0, max_r));
    let bl = f64::from(c.bottom_left.clamp(0.0, max_r));
    let x = f64::from(r.x);
    let y = f64::from(r.y);
    let right = f64::from(r.right());
    let bottom = f64::from(r.bottom());

    unsafe {
        ffi::cairo_arc(cr, right - tr, y + tr, tr, -FRAC_PI_2, 0.0);
        ffi::cairo_arc(cr, right - br, bottom - br, br, 0.0, FRAC_PI_2);
        ffi::cairo_arc(cr, x + bl, bottom - bl, bl, FRAC_PI_2, PI);
        ffi::cairo_arc(cr, x + tl, y + tl, tl, PI, PI + FRAC_PI_2);
        ffi::cairo_close_path(cr);
    }
}

fn inset_corners(c: Corners, inset: f32) -> Corners {
    Corners::new(
        (c.top_left - inset).max(0.0),
        (c.top_right - inset).max(0.0),
        (c.bottom_right - inset).max(0.0),
        (c.bottom_left - inset).max(0.0),
    )
}

/// Executes an entire (or dirty-clipped) [`DisplayList`] onto an active Cairo context `cr`.
pub(crate) fn execute_display_list(
    cr: *mut ffi::CairoT,
    pango: &PangoEngine,
    images: &HashMap<ImageId, CairoImage>,
    scene: &DisplayList,
) {
    if cr.is_null() {
        return;
    }
    let mut scopes: Vec<ScopeEntry> = Vec::with_capacity(16);

    unsafe {
        ffi::cairo_save(cr);
        ffi::cairo_set_antialias(cr, ffi::CAIRO_ANTIALIAS_BEST);
        if let Some(dirty) = scene.dirty_rect {
            let x0 = f64::from(dirty.x.floor());
            let y0 = f64::from(dirty.y.floor());
            let x1 = f64::from(dirty.right().ceil());
            let y1 = f64::from(dirty.bottom().ceil());
            ffi::cairo_rectangle(cr, x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0));
            for &extra in &scene.extra_dirty_rects {
                let ex0 = f64::from(extra.x.floor());
                let ey0 = f64::from(extra.y.floor());
                let ex1 = f64::from(extra.right().ceil());
                let ey1 = f64::from(extra.bottom().ceil());
                ffi::cairo_rectangle(cr, ex0, ey0, (ex1 - ex0).max(0.0), (ey1 - ey0).max(0.0));
            }
            ffi::cairo_clip(cr);
        }
        set_color(cr, scene.clear_color);
        ffi::cairo_paint(cr);
    }

    for cmd in &scene.commands {
        match cmd {
            DrawCmd::RoundedRect {
                rect,
                corners,
                fill,
                border,
            } => {
                if let Some(brush_spec) = fill {
                    unsafe { ffi::cairo_new_path(cr) };
                    trace_rounded_rect(cr, *rect, *corners);
                    let pat = apply_brush(cr, *rect, brush_spec);
                    unsafe {
                        ffi::cairo_fill(cr);
                        if let Some(p) = pat {
                            ffi::cairo_pattern_destroy(p);
                        }
                    }
                }
                if let Some(stroke) = border {
                    if stroke.width > 0.0 && stroke.color.a > 0 {
                        let inset = stroke.width * 0.5;
                        let inner = Rect::new(
                            rect.x + inset,
                            rect.y + inset,
                            (rect.width - stroke.width).max(0.0),
                            (rect.height - stroke.width).max(0.0),
                        );
                        unsafe {
                            ffi::cairo_new_path(cr);
                        }
                        trace_rounded_rect(cr, inner, inset_corners(*corners, inset));
                        set_color(cr, stroke.color);
                        unsafe {
                            ffi::cairo_set_line_width(cr, f64::from(stroke.width));
                            ffi::cairo_stroke(cr);
                        }
                    }
                }
            }
            DrawCmd::Image {
                rect,
                corners,
                image_id,
                fit,
                opacity,
            } => {
                if let Some(img) = images.get(image_id) {
                    draw_image_cmd(cr, img, *rect, *corners, *fit, *opacity);
                }
            }
            DrawCmd::Text {
                rect,
                text,
                style,
                align,
                valign,
                max_lines,
                ellipsis,
            } => {
                pango.draw_text(
                    cr,
                    *rect,
                    text,
                    style,
                    *align,
                    *valign,
                    *max_lines,
                    *ellipsis,
                );
            }
            DrawCmd::Path { path, fill, stroke } => {
                draw_path_cmd(cr, path, fill.as_ref(), stroke.as_ref());
            }
            DrawCmd::PushClip { rect, corners } => {
                unsafe {
                    ffi::cairo_save(cr);
                    ffi::cairo_new_path(cr);
                }
                trace_rounded_rect(cr, *rect, *corners);
                unsafe {
                    ffi::cairo_clip(cr);
                }
                scopes.push(ScopeEntry::Clip);
            }
            DrawCmd::PopClip => {
                if matches!(scopes.last(), Some(ScopeEntry::Clip)) {
                    scopes.pop();
                    unsafe {
                        ffi::cairo_restore(cr);
                    }
                }
            }
            DrawCmd::PushOpacity(alpha) => {
                unsafe {
                    ffi::cairo_push_group(cr);
                }
                scopes.push(ScopeEntry::Opacity(alpha.to_bits()));
            }
            DrawCmd::PopOpacity => {
                if let Some(ScopeEntry::Opacity(bits)) = scopes.last() {
                    let alpha = f32::from_bits(*bits);
                    scopes.pop();
                    unsafe {
                        ffi::cairo_pop_group_to_source(cr);
                        ffi::cairo_paint_with_alpha(cr, f64::from(alpha));
                    }
                }
            }
            DrawCmd::PushAlphaMask { rect, gradient } => {
                unsafe {
                    ffi::cairo_push_group(cr);
                }
                scopes.push(ScopeEntry::AlphaMask(*rect, gradient.clone()));
            }
            DrawCmd::PopAlphaMask => {
                if matches!(scopes.last(), Some(ScopeEntry::AlphaMask(..))) {
                    if let Some(ScopeEntry::AlphaMask(rect, gradient)) = scopes.pop() {
                        unsafe {
                            ffi::cairo_pop_group_to_source(cr);
                            if let Some(pat) = create_linear_pattern(rect, &gradient) {
                                ffi::cairo_mask(cr, pat);
                                ffi::cairo_pattern_destroy(pat);
                            } else {
                                ffi::cairo_paint(cr);
                            }
                        }
                    }
                }
            }
            DrawCmd::PushTransform { offset_x, offset_y } => {
                unsafe {
                    ffi::cairo_save(cr);
                    ffi::cairo_translate(cr, f64::from(*offset_x), f64::from(*offset_y));
                }
                scopes.push(ScopeEntry::Transform);
            }
            DrawCmd::PopTransform => {
                if matches!(scopes.last(), Some(ScopeEntry::Transform)) {
                    scopes.pop();
                    unsafe {
                        ffi::cairo_restore(cr);
                    }
                }
            }
        }
    }

    while let Some(scope) = scopes.pop() {
        unsafe {
            match scope {
                ScopeEntry::Clip | ScopeEntry::Transform => ffi::cairo_restore(cr),
                ScopeEntry::Opacity(bits) => {
                    ffi::cairo_pop_group_to_source(cr);
                    ffi::cairo_paint_with_alpha(cr, f64::from(f32::from_bits(bits)));
                }
                ScopeEntry::AlphaMask(rect, gradient) => {
                    ffi::cairo_pop_group_to_source(cr);
                    if let Some(pat) = create_linear_pattern(rect, &gradient) {
                        ffi::cairo_mask(cr, pat);
                        ffi::cairo_pattern_destroy(pat);
                    } else {
                        ffi::cairo_paint(cr);
                    }
                }
            }
        }
    }

    unsafe {
        ffi::cairo_restore(cr);
    }
}

fn draw_image_cmd(
    cr: *mut ffi::CairoT,
    img: &CairoImage,
    rect: Rect,
    corners: Corners,
    fit: ImageFit,
    opacity: f32,
) {
    if img.width <= 0.0 || img.height <= 0.0 || rect.is_empty() || opacity <= 0.0 {
        return;
    }
    let (sx, sy, ox, oy, draw_rect) = match fit {
        ImageFit::Cover => {
            let scale = (rect.width / img.width).max(rect.height / img.height);
            let dw = img.width * scale;
            let dh = img.height * scale;
            (
                scale,
                scale,
                rect.x + (rect.width - dw) * 0.5,
                rect.y + (rect.height - dh) * 0.5,
                rect,
            )
        }
        ImageFit::Contain => {
            let scale = (rect.width / img.width).min(rect.height / img.height);
            let dw = img.width * scale;
            let dh = img.height * scale;
            let dx = rect.x + (rect.width - dw) * 0.5;
            let dy = rect.y + (rect.height - dh) * 0.5;
            (scale, scale, dx, dy, Rect::new(dx, dy, dw, dh))
        }
        ImageFit::Fill => (
            rect.width / img.width,
            rect.height / img.height,
            rect.x,
            rect.y,
            rect,
        ),
    };

    unsafe {
        ffi::cairo_save(cr);
        ffi::cairo_new_path(cr);
        trace_rounded_rect(cr, draw_rect, corners);
        ffi::cairo_clip(cr);
        ffi::cairo_translate(cr, f64::from(ox), f64::from(oy));
        ffi::cairo_scale(cr, f64::from(sx), f64::from(sy));
        ffi::cairo_set_source_surface(cr, img.surface, 0.0, 0.0);
        let pat = ffi::cairo_get_source(cr);
        if !pat.is_null() {
            ffi::cairo_pattern_set_extend(pat, ffi::CAIRO_EXTEND_PAD);
            ffi::cairo_pattern_set_filter(pat, ffi::CAIRO_FILTER_BEST);
        }
        if (opacity - 1.0).abs() < 1e-4 {
            ffi::cairo_paint(cr);
        } else {
            ffi::cairo_paint_with_alpha(cr, f64::from(opacity));
        }
        ffi::cairo_restore(cr);
    }
}

fn draw_path_cmd(
    cr: *mut ffi::CairoT,
    path: &VectorPath,
    fill: Option<&Brush>,
    stroke: Option<&crate::scene::PathStroke>,
) {
    let trace = || {
        unsafe { ffi::cairo_new_path(cr) };
        let mut cur = Point::ZERO;
        for cmd in &path.cmds {
            match *cmd {
                PathCmd::MoveTo(p) => {
                    unsafe { ffi::cairo_move_to(cr, f64::from(p.x), f64::from(p.y)) };
                    cur = p;
                }
                PathCmd::LineTo(p) => {
                    unsafe { ffi::cairo_line_to(cr, f64::from(p.x), f64::from(p.y)) };
                    cur = p;
                }
                PathCmd::QuadTo { ctrl, to } => {
                    let c1x = cur.x + (2.0 / 3.0) * (ctrl.x - cur.x);
                    let c1y = cur.y + (2.0 / 3.0) * (ctrl.y - cur.y);
                    let c2x = to.x + (2.0 / 3.0) * (ctrl.x - to.x);
                    let c2y = to.y + (2.0 / 3.0) * (ctrl.y - to.y);
                    unsafe {
                        ffi::cairo_curve_to(
                            cr,
                            f64::from(c1x),
                            f64::from(c1y),
                            f64::from(c2x),
                            f64::from(c2y),
                            f64::from(to.x),
                            f64::from(to.y),
                        );
                    }
                    cur = to;
                }
                PathCmd::CubicTo { ctrl1, ctrl2, to } => {
                    unsafe {
                        ffi::cairo_curve_to(
                            cr,
                            f64::from(ctrl1.x),
                            f64::from(ctrl1.y),
                            f64::from(ctrl2.x),
                            f64::from(ctrl2.y),
                            f64::from(to.x),
                            f64::from(to.y),
                        );
                    }
                    cur = to;
                }
                PathCmd::Close => unsafe {
                    ffi::cairo_close_path(cr);
                },
            }
        }
    };

    if let Some(fill_spec) = fill {
        trace();
        let bounds = path.bounds();
        let grad_rect = if bounds.is_empty() {
            Rect::new(0.0, 0.0, 1.0, 1.0)
        } else {
            bounds
        };
        let pat = apply_brush(cr, grad_rect, fill_spec);
        unsafe {
            ffi::cairo_fill(cr);
            if let Some(p) = pat {
                ffi::cairo_pattern_destroy(p);
            }
        }
    }

    if let Some(st) = stroke {
        if st.width > 0.0 && st.color.a > 0 {
            trace();
            set_color(cr, st.color);
            let cap = match st.cap {
                LineCap::Butt => ffi::CAIRO_LINE_CAP_BUTT,
                LineCap::Round => ffi::CAIRO_LINE_CAP_ROUND,
                LineCap::Square => ffi::CAIRO_LINE_CAP_SQUARE,
            };
            let join = match st.join {
                LineJoin::Miter => ffi::CAIRO_LINE_JOIN_MITER,
                LineJoin::Round => ffi::CAIRO_LINE_JOIN_ROUND,
                LineJoin::Bevel => ffi::CAIRO_LINE_JOIN_BEVEL,
            };
            unsafe {
                ffi::cairo_set_line_width(cr, f64::from(st.width));
                ffi::cairo_set_line_cap(cr, cap);
                ffi::cairo_set_line_join(cr, join);
                ffi::cairo_set_miter_limit(cr, 10.0);
                ffi::cairo_stroke(cr);
            }
        }
    }
}
