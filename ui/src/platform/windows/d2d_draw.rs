//! Direct2D 1.1 draw command execution (`RoundedRect`, hardware-clipped `Image`, `Text`, `Path`,
//! `Clip`, `Opacity`, `AlphaMask`, `Transform`) with cached `ID2D1StrokeStyle` objects and
//! reusable per-frame scratch stacks for zero heap allocations on steady-state frames.

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1, ID2D1Geometry,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BRUSH_PROPERTIES,
    D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_SQUARE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_BEVEL,
    D2D1_LINE_JOIN_MITER, D2D1_LINE_JOIN_ROUND, D2D1_QUADRATIC_BEZIER_SEGMENT,
    D2D1_STROKE_STYLE_PROPERTIES1,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::color::Brush;
use crate::geometry::{Corners, Rect};
use crate::platform::windows::d2d_brushes::{
    create_linear_gradient_brush, create_non_uniform_rounded_geometry, inset_corners, make_brush,
    to_d2d_color, to_d2d_rect, to_d2d_rounded, translation_matrix,
};
use crate::platform::windows::dwrite::DWriteEngine;
use crate::scene::{DisplayList, DrawCmd, ImageFit, ImageId, LineCap, LineJoin, PathCmd, VectorPath};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LayerEntry {
    AxisAlignedClip,
    ClipLayer,
    OpacityLayer,
    AlphaMaskLayer,
}

/// Reusable per-renderer COM caches and scratch stacks eliminating per-frame allocations.
pub(super) struct DrawCache {
    stroke_styles: HashMap<(u8, u8), ID2D1StrokeStyle>,
    layer_stack: Vec<LayerEntry>,
    transform_stack: Vec<(f32, f32)>,
}

impl DrawCache {
    pub(super) fn new() -> Self {
        Self {
            stroke_styles: HashMap::with_capacity(9),
            layer_stack: Vec::with_capacity(16),
            transform_stack: Vec::with_capacity(8),
        }
    }

    pub(super) fn clear_com_caches(&mut self) {
        self.stroke_styles.clear();
    }

    fn stroke_style(
        &mut self,
        factory: &ID2D1Factory1,
        cap: LineCap,
        join: LineJoin,
    ) -> Option<ID2D1StrokeStyle> {
        let key = (cap as u8, join as u8);
        if let Some(cached) = self.stroke_styles.get(&key) {
            return Some(cached.clone());
        }
        let d2d_cap = match cap {
            LineCap::Butt => D2D1_CAP_STYLE_FLAT,
            LineCap::Round => D2D1_CAP_STYLE_ROUND,
            LineCap::Square => D2D1_CAP_STYLE_SQUARE,
        };
        let d2d_join = match join {
            LineJoin::Miter => D2D1_LINE_JOIN_MITER,
            LineJoin::Round => D2D1_LINE_JOIN_ROUND,
            LineJoin::Bevel => D2D1_LINE_JOIN_BEVEL,
        };
        let props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: d2d_cap,
            endCap: d2d_cap,
            dashCap: d2d_cap,
            lineJoin: d2d_join,
            miterLimit: 10.0,
            ..Default::default()
        };
        let style: ID2D1StrokeStyle = unsafe { factory.CreateStrokeStyle(&props, None) }
            .ok()?
            .into();
        self.stroke_styles.insert(key, style.clone());
        Some(style)
    }
}

/// Executes an entire (or dirty-rect-clipped) [`DisplayList`] onto an active Direct2D 1.1
/// `ID2D1DeviceContext` with zero per-frame scratch Vec allocations.
#[allow(clippy::too_many_arguments)]
pub(super) fn execute_display_list(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    solid_brush: &ID2D1SolidColorBrush,
    dwrite: &DWriteEngine,
    bitmaps: &HashMap<ImageId, ID2D1Bitmap1>,
    cache: &mut DrawCache,
    scene: &DisplayList,
    dirty_clips: &[Rect],
) {
    cache.layer_stack.clear();
    cache.transform_stack.clear();
    cache.transform_stack.push((0.0, 0.0));

    let single_clip = dirty_clips.len() == 1;
    unsafe {
        dc.SetTransform(&translation_matrix(0.0, 0.0));
        if single_clip {
            dc.PushAxisAlignedClip(&to_d2d_rect(dirty_clips[0]), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc.Clear(Some(&to_d2d_color(scene.clear_color)));
        } else if !dirty_clips.is_empty() {
            for &clip_rect in dirty_clips {
                dc.PushAxisAlignedClip(&to_d2d_rect(clip_rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                dc.Clear(Some(&to_d2d_color(scene.clear_color)));
                dc.PopAxisAlignedClip();
            }
        } else {
            dc.Clear(Some(&to_d2d_color(scene.clear_color)));
        }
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
                    if let Some(brush) = make_brush(dc, solid_brush, *rect, brush_spec) {
                        unsafe {
                            if corners.is_zero() {
                                dc.FillRectangle(&to_d2d_rect(*rect), &brush);
                            } else if corners.is_circle_for(*rect) {
                                let el = D2D1_ELLIPSE {
                                    point: Vector2 {
                                        X: rect.center().x,
                                        Y: rect.center().y,
                                    },
                                    radiusX: rect.width * 0.5,
                                    radiusY: rect.height * 0.5,
                                };
                                dc.FillEllipse(&el, &brush);
                            } else if corners.is_uniform() {
                                dc.FillRoundedRectangle(&to_d2d_rounded(*rect, *corners), &brush);
                            } else if let Some(geo) =
                                create_non_uniform_rounded_geometry(factory, *rect, *corners)
                            {
                                dc.FillGeometry(&geo, &brush, None);
                            }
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
                        let inner_corners = inset_corners(*corners, inset);
                        unsafe {
                            solid_brush.SetColor(&to_d2d_color(stroke.color));
                            if corners.is_zero() {
                                dc.DrawRectangle(&to_d2d_rect(inner), solid_brush, stroke.width, None);
                            } else if corners.is_circle_for(*rect) {
                                let el = D2D1_ELLIPSE {
                                    point: Vector2 {
                                        X: rect.center().x,
                                        Y: rect.center().y,
                                    },
                                    radiusX: (rect.width - stroke.width).max(0.0) * 0.5,
                                    radiusY: (rect.height - stroke.width).max(0.0) * 0.5,
                                };
                                dc.DrawEllipse(&el, solid_brush, stroke.width, None);
                            } else if corners.is_uniform() {
                                dc.DrawRoundedRectangle(
                                    &to_d2d_rounded(inner, inner_corners),
                                    solid_brush,
                                    stroke.width,
                                    None,
                                );
                            } else if let Some(geo) =
                                create_non_uniform_rounded_geometry(factory, inner, inner_corners)
                            {
                                dc.DrawGeometry(&geo, solid_brush, stroke.width, None);
                            }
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
                if let Some(bmp) = bitmaps.get(image_id) {
                    draw_image_cmd(dc, factory, bmp, *rect, *corners, *fit, *opacity);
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
                if let Some(layout) = dwrite.create_layout(
                    text,
                    style,
                    rect.width,
                    rect.height,
                    *align,
                    *valign,
                    *max_lines,
                    *ellipsis,
                ) {
                    unsafe {
                        solid_brush.SetColor(&to_d2d_color(style.color));
                        dc.DrawTextLayout(
                            Vector2 {
                                X: rect.x,
                                Y: rect.y,
                            },
                            &layout,
                            solid_brush,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT
                                | D2D1_DRAW_TEXT_OPTIONS_CLIP
                                | D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                        );
                    }
                }
            }
            DrawCmd::Path { path, fill, stroke } => {
                draw_path_cmd(
                    dc,
                    factory,
                    solid_brush,
                    cache,
                    path,
                    fill.as_ref(),
                    stroke.as_ref(),
                );
            }
            DrawCmd::PushClip { rect, corners } => {
                if corners.is_zero() {
                    unsafe {
                        dc.PushAxisAlignedClip(
                            &to_d2d_rect(*rect),
                            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        );
                    }
                    cache.layer_stack.push(LayerEntry::AxisAlignedClip);
                } else {
                    let mask_geo: Option<ID2D1Geometry> = if corners.is_uniform() {
                        unsafe {
                            factory.CreateRoundedRectangleGeometry(&to_d2d_rounded(*rect, *corners))
                        }
                        .ok()
                        .map(Into::into)
                    } else {
                        create_non_uniform_rounded_geometry(factory, *rect, *corners).map(Into::into)
                    };
                    if let Some(geo) = mask_geo {
                        let mut params = D2D1_LAYER_PARAMETERS1 {
                            contentBounds: to_d2d_rect(*rect),
                            geometricMask: std::mem::ManuallyDrop::new(Some(geo)),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: translation_matrix(0.0, 0.0),
                            opacity: 1.0,
                            opacityBrush: std::mem::ManuallyDrop::new(None),
                            layerOptions: Default::default(),
                        };
                        unsafe {
                            dc.PushLayer(&params, None);
                            std::mem::ManuallyDrop::drop(&mut params.geometricMask);
                        }
                        cache.layer_stack.push(LayerEntry::ClipLayer);
                    } else {
                        unsafe {
                            dc.PushAxisAlignedClip(
                                &to_d2d_rect(*rect),
                                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            );
                        }
                        cache.layer_stack.push(LayerEntry::AxisAlignedClip);
                    }
                }
            }
            DrawCmd::PopClip => {
                if matches!(
                    cache.layer_stack.last(),
                    Some(LayerEntry::AxisAlignedClip | LayerEntry::ClipLayer)
                ) {
                    if let Some(kind) = cache.layer_stack.pop() {
                        unsafe {
                            match kind {
                                LayerEntry::AxisAlignedClip => dc.PopAxisAlignedClip(),
                                _ => dc.PopLayer(),
                            }
                        }
                    }
                }
            }
            DrawCmd::PushOpacity(alpha) => {
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F {
                        left: -1e6,
                        top: -1e6,
                        right: 1e6,
                        bottom: 1e6,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: translation_matrix(0.0, 0.0),
                    opacity: *alpha,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: Default::default(),
                };
                unsafe {
                    dc.PushLayer(&params, None);
                }
                cache.layer_stack.push(LayerEntry::OpacityLayer);
            }
            DrawCmd::PopOpacity => {
                if cache.layer_stack.last() == Some(&LayerEntry::OpacityLayer) {
                    cache.layer_stack.pop();
                    unsafe {
                        dc.PopLayer();
                    }
                }
            }
            DrawCmd::PushAlphaMask { rect, gradient } => {
                let mask_brush = create_linear_gradient_brush(dc, *rect, gradient);
                let mut params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(*rect),
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: translation_matrix(0.0, 0.0),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(mask_brush),
                    layerOptions: Default::default(),
                };
                unsafe {
                    dc.PushLayer(&params, None);
                    std::mem::ManuallyDrop::drop(&mut params.opacityBrush);
                }
                cache.layer_stack.push(LayerEntry::AlphaMaskLayer);
            }
            DrawCmd::PopAlphaMask => {
                if cache.layer_stack.last() == Some(&LayerEntry::AlphaMaskLayer) {
                    cache.layer_stack.pop();
                    unsafe {
                        dc.PopLayer();
                    }
                }
            }
            DrawCmd::PushTransform { offset_x, offset_y } => {
                let (px, py) = cache.transform_stack.last().copied().unwrap_or((0.0, 0.0));
                let next = (px + *offset_x, py + *offset_y);
                cache.transform_stack.push(next);
                unsafe {
                    dc.SetTransform(&translation_matrix(next.0, next.1));
                }
            }
            DrawCmd::PopTransform => {
                if cache.transform_stack.len() > 1 {
                    cache.transform_stack.pop();
                }
                let (tx, ty) = cache.transform_stack.last().copied().unwrap_or((0.0, 0.0));
                unsafe {
                    dc.SetTransform(&translation_matrix(tx, ty));
                }
            }
        }
    }

    while let Some(kind) = cache.layer_stack.pop() {
        unsafe {
            match kind {
                LayerEntry::AxisAlignedClip => dc.PopAxisAlignedClip(),
                LayerEntry::ClipLayer
                | LayerEntry::OpacityLayer
                | LayerEntry::AlphaMaskLayer => dc.PopLayer(),
            }
        }
    }

    if single_clip {
        unsafe {
            dc.PopAxisAlignedClip();
        }
    }
}

fn draw_image_cmd(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    bmp: &ID2D1Bitmap1,
    rect: Rect,
    corners: Corners,
    fit: ImageFit,
    opacity: f32,
) {
    let bmp_size = unsafe { bmp.GetSize() };
    if bmp_size.width <= 0.0 || bmp_size.height <= 0.0 || rect.is_empty() {
        return;
    }

    let (sx, sy, ox, oy, draw_rect) = match fit {
        ImageFit::Cover => {
            let scale = (rect.width / bmp_size.width).max(rect.height / bmp_size.height);
            let drawn_w = bmp_size.width * scale;
            let drawn_h = bmp_size.height * scale;
            (
                scale,
                scale,
                rect.x + (rect.width - drawn_w) * 0.5,
                rect.y + (rect.height - drawn_h) * 0.5,
                rect,
            )
        }
        ImageFit::Contain => {
            let scale = (rect.width / bmp_size.width).min(rect.height / bmp_size.height);
            let drawn_w = bmp_size.width * scale;
            let drawn_h = bmp_size.height * scale;
            let dx = rect.x + (rect.width - drawn_w) * 0.5;
            let dy = rect.y + (rect.height - drawn_h) * 0.5;
            (scale, scale, dx, dy, Rect::new(dx, dy, drawn_w, drawn_h))
        }
        ImageFit::Fill => (
            rect.width / bmp_size.width,
            rect.height / bmp_size.height,
            rect.x,
            rect.y,
            rect,
        ),
    };

    // Hardware bicubic interpolation (`D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC`) renders
    // razor-sharp upscaled banners and downscaled covers on GPU with zero bilinear blur.
    let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    };
    let brush_props = D2D1_BRUSH_PROPERTIES {
        opacity,
        transform: Matrix3x2 {
            M11: sx,
            M12: 0.0,
            M21: 0.0,
            M22: sy,
            M31: ox,
            M32: oy,
        },
    };
    let Ok(brush) = (unsafe { dc.CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props)) })
    else {
        return;
    };

    unsafe {
        if corners.is_circle_for(draw_rect) {
            let el = D2D1_ELLIPSE {
                point: Vector2 {
                    X: draw_rect.center().x,
                    Y: draw_rect.center().y,
                },
                radiusX: draw_rect.width * 0.5,
                radiusY: draw_rect.height * 0.5,
            };
            dc.FillEllipse(&el, &brush);
        } else if corners.is_zero() {
            dc.FillRectangle(&to_d2d_rect(draw_rect), &brush);
        } else if corners.is_uniform() {
            dc.FillRoundedRectangle(&to_d2d_rounded(draw_rect, corners), &brush);
        } else if let Some(geo) =
            create_non_uniform_rounded_geometry(factory, draw_rect, corners)
        {
            dc.FillGeometry(&geo, &brush, None);
        }
    }
}

fn draw_path_cmd(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    solid_brush: &ID2D1SolidColorBrush,
    cache: &mut DrawCache,
    path: &VectorPath,
    fill: Option<&Brush>,
    stroke: Option<&crate::scene::PathStroke>,
) {
    let Ok(geo) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { geo.Open() }) else {
        return;
    };

    let begin_mode = if fill.is_some() {
        D2D1_FIGURE_BEGIN_FILLED
    } else {
        D2D1_FIGURE_BEGIN_HOLLOW
    };

    let mut in_figure = false;
    unsafe {
        for cmd in &path.cmds {
            match *cmd {
                PathCmd::MoveTo(p) => {
                    if in_figure {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(Vector2 { X: p.x, Y: p.y }, begin_mode);
                    in_figure = true;
                }
                PathCmd::LineTo(p) => {
                    if in_figure {
                        sink.AddLine(Vector2 { X: p.x, Y: p.y });
                    }
                }
                PathCmd::QuadTo { ctrl, to } => {
                    if in_figure {
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: Vector2 { X: ctrl.x, Y: ctrl.y },
                            point2: Vector2 { X: to.x, Y: to.y },
                        });
                    }
                }
                PathCmd::CubicTo { ctrl1, ctrl2, to } => {
                    if in_figure {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 { X: ctrl1.x, Y: ctrl1.y },
                            point2: Vector2 { X: ctrl2.x, Y: ctrl2.y },
                            point3: Vector2 { X: to.x, Y: to.y },
                        });
                    }
                }
                PathCmd::Close => {
                    if in_figure {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        in_figure = false;
                    }
                }
            }
        }
        if in_figure {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        if sink.Close().is_err() {
            return;
        }
    }

    if let Some(fill_spec) = fill {
        let bounds = path.bounds();
        let grad_rect = if bounds.is_empty() {
            Rect::new(0.0, 0.0, 1.0, 1.0)
        } else {
            bounds
        };
        if let Some(brush) = make_brush(dc, solid_brush, grad_rect, fill_spec) {
            unsafe {
                dc.FillGeometry(&geo, &brush, None);
            }
        }
    }

    if let Some(st) = stroke {
        if st.width > 0.0 && st.color.a > 0 {
            let style = cache.stroke_style(factory, st.cap, st.join);
            unsafe {
                solid_brush.SetColor(&to_d2d_color(st.color));
                dc.DrawGeometry(&geo, solid_brush, st.width, style.as_ref());
            }
        }
    }
}
