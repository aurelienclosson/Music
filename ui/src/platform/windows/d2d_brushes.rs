//! Direct2D 1.1 color/geometry converters and brush factories (`Solid`, `LinearGradient`,
//! `RadialGradient`, and hardware opacity-mask gradient brushes).

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP,
    D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::color::{Brush, Color, LinearGradient, RadialGradient};
use crate::geometry::{Corners, Rect};

#[inline]
pub(super) fn to_d2d_color(c: Color) -> D2D1_COLOR_F {
    let [r, g, b, a] = c.to_rgba_f32();
    D2D1_COLOR_F { r, g, b, a }
}

#[inline]
pub(super) fn to_d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

#[inline]
pub(super) fn to_d2d_rounded(r: Rect, corners: Corners) -> D2D1_ROUNDED_RECT {
    let rad = corners.clamped_uniform(r);
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: rad,
        radiusY: rad,
    }
}

#[inline]
pub(super) fn translation_matrix(tx: f32, ty: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: tx,
        M32: ty,
    }
}

#[inline]
pub(super) fn inset_corners(c: Corners, inset: f32) -> Corners {
    Corners::new(
        (c.top_left - inset).max(0.0),
        (c.top_right - inset).max(0.0),
        (c.bottom_right - inset).max(0.0),
        (c.bottom_left - inset).max(0.0),
    )
}

/// Builds an exact 4-corner `ID2D1PathGeometry` when corner radii are non-uniform.
pub(super) fn create_non_uniform_rounded_geometry(
    factory: &ID2D1Factory1,
    r: Rect,
    c: Corners,
) -> Option<ID2D1PathGeometry> {
    if r.is_empty() {
        return None;
    }
    let max_r = r.width.min(r.height) * 0.5;
    let tl = c.top_left.clamp(0.0, max_r);
    let tr = c.top_right.clamp(0.0, max_r);
    let br = c.bottom_right.clamp(0.0, max_r);
    let bl = c.bottom_left.clamp(0.0, max_r);

    let geo = unsafe { factory.CreatePathGeometry() }.ok()?;
    let sink = unsafe { geo.Open() }.ok()?;
    let arc = |to_x: f32, to_y: f32, rad: f32| D2D1_ARC_SEGMENT {
        point: Vector2 { X: to_x, Y: to_y },
        size: D2D_SIZE_F {
            width: rad,
            height: rad,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    unsafe {
        sink.BeginFigure(Vector2 { X: r.x + tl, Y: r.y }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(Vector2 {
            X: r.right() - tr,
            Y: r.y,
        });
        if tr > 0.0 {
            sink.AddArc(&arc(r.right(), r.y + tr, tr));
        }
        sink.AddLine(Vector2 {
            X: r.right(),
            Y: r.bottom() - br,
        });
        if br > 0.0 {
            sink.AddArc(&arc(r.right() - br, r.bottom(), br));
        }
        sink.AddLine(Vector2 {
            X: r.x + bl,
            Y: r.bottom(),
        });
        if bl > 0.0 {
            sink.AddArc(&arc(r.x, r.bottom() - bl, bl));
        }
        sink.AddLine(Vector2 {
            X: r.x,
            Y: r.y + tl,
        });
        if tl > 0.0 {
            sink.AddArc(&arc(r.x + tl, r.y, tl));
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
    }
    Some(geo.into())
}

/// Creates a hardware `ID2D1LinearGradientBrush` spanning `rect` (also used for `PushAlphaMask`).
pub(super) fn create_linear_gradient_brush(
    dc: &ID2D1DeviceContext,
    rect: Rect,
    grad: &LinearGradient,
) -> Option<ID2D1Brush> {
    if grad.stops.is_empty() || rect.is_empty() {
        return None;
    }
    let stops: Vec<D2D1_GRADIENT_STOP> = grad
        .stops
        .iter()
        .map(|s| D2D1_GRADIENT_STOP {
            position: s.offset.clamp(0.0, 1.0),
            color: to_d2d_color(s.color),
        })
        .collect();
    let stop_col = unsafe {
        ID2D1RenderTarget::CreateGradientStopCollection(
            dc,
            &stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
    }
    .ok()?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: Vector2 {
            X: rect.x + grad.start.x * rect.width,
            Y: rect.y + grad.start.y * rect.height,
        },
        endPoint: Vector2 {
            X: rect.x + grad.end.x * rect.width,
            Y: rect.y + grad.end.y * rect.height,
        },
    };
    let brush = unsafe { dc.CreateLinearGradientBrush(&props, None, &stop_col) }.ok()?;
    Some(brush.into())
}

/// Creates a hardware `ID2D1RadialGradientBrush` spanning `rect`.
pub(super) fn create_radial_gradient_brush(
    dc: &ID2D1DeviceContext,
    rect: Rect,
    grad: &RadialGradient,
) -> Option<ID2D1Brush> {
    if grad.stops.is_empty() || rect.is_empty() {
        return None;
    }
    let stops: Vec<D2D1_GRADIENT_STOP> = grad
        .stops
        .iter()
        .map(|s| D2D1_GRADIENT_STOP {
            position: s.offset.clamp(0.0, 1.0),
            color: to_d2d_color(s.color),
        })
        .collect();
    let stop_col = unsafe {
        ID2D1RenderTarget::CreateGradientStopCollection(
            dc,
            &stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
    }
    .ok()?;
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: Vector2 {
            X: rect.x + grad.center.x * rect.width,
            Y: rect.y + grad.center.y * rect.height,
        },
        gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
        radiusX: (grad.radius_x * rect.width).max(0.5),
        radiusY: (grad.radius_y * rect.height).max(0.5),
    };
    let brush = unsafe { dc.CreateRadialGradientBrush(&props, None, &stop_col) }.ok()?;
    Some(brush.into())
}

pub(super) fn make_brush(
    dc: &ID2D1DeviceContext,
    solid_brush: &ID2D1SolidColorBrush,
    rect: Rect,
    spec: &Brush,
) -> Option<ID2D1Brush> {
    match spec {
        Brush::Solid(c) => {
            if c.a == 0 {
                return None;
            }
            unsafe {
                solid_brush.SetColor(&to_d2d_color(*c));
            }
            Some(solid_brush.clone().into())
        }
        Brush::Linear(grad) => create_linear_gradient_brush(dc, rect, grad),
        Brush::Radial(grad) => create_radial_gradient_brush(dc, rect, grad),
    }
}
