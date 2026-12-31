//! OS-agnostic 2D Display List (`DisplayList`, `DrawCmd`, `SceneBuilder`).
//!
//! All widgets emit pure platform-independent draw commands into [`SceneBuilder`]. OS backends
//! (Direct2D 1.1 + DirectWrite on Windows, Headless in tests, future Metal/Skia/Cairo) consume
//! the resulting [`DisplayList`] with zero knowledge of widgets or domain state.

pub mod animation;
pub mod image;
pub mod path;

pub use animation::AnimationClock;
pub use image::{ImageCache, ImageData, ImageFit, ImageId, PixelFormat};
pub use path::{LineCap, LineJoin, PathBuilder, PathCmd, PathStroke, VectorPath};

use crate::color::{Brush, Color, LinearGradient};
use crate::geometry::{Corners, Rect};

/// Border stroke around a rounded rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderStroke {
    pub color: Color,
    pub width: f32,
}

impl BorderStroke {
    #[inline]
    pub const fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

/// Font weight aligned with OpenType / DirectWrite numeric weights (`400..=700`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontWeight {
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl FontWeight {
    #[inline]
    pub const fn numeric(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::SemiBold => 600,
            Self::Bold => 700,
        }
    }
}

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Vertical text alignment inside its layout box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VerticalAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

/// Platform-agnostic text rendering style.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub family: String,
    pub size: f32,
    pub weight: FontWeight,
    pub color: Color,
    pub line_height: f32,
    pub letter_spacing: f32,
}

impl TextStyle {
    pub fn new(family: impl Into<String>, size: f32, weight: FontWeight, color: Color) -> Self {
        Self {
            family: family.into(),
            size,
            weight,
            color,
            line_height: size * 1.25,
            letter_spacing: 0.0,
        }
    }

    pub fn with_line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }
}

/// Atomic OS-agnostic drawing command.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    /// Filled and/or stroked rounded rectangle (solid or linear gradient).
    RoundedRect {
        rect: Rect,
        corners: Corners,
        fill: Option<Brush>,
        border: Option<BorderStroke>,
    },
    /// Cached raster image clipped cleanly to `corners` (supports rounded squares and circles).
    Image {
        rect: Rect,
        corners: Corners,
        image_id: ImageId,
        fit: ImageFit,
        opacity: f32,
    },
    /// Shaped text with native script fallback and optional `…` ellipsis truncation.
    Text {
        rect: Rect,
        text: String,
        style: TextStyle,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u16,
        ellipsis: bool,
    },
    /// Vector path (solid/gradient fill and/or anti-aliased stroke).
    Path {
        path: VectorPath,
        fill: Option<Brush>,
        stroke: Option<PathStroke>,
    },
    /// Pushes an axis-aligned or rounded clip region.
    PushClip { rect: Rect, corners: Corners },
    /// Pops the most recent clip region.
    PopClip,
    /// Pushes a multiplicative opacity layer (`0.0..=1.0`).
    PushOpacity(f32),
    /// Pops the most recent opacity layer.
    PopOpacity,
    /// Pushes a hardware-composited linear gradient alpha mask over `rect` (`DstIn` opacity brush).
    PushAlphaMask {
        rect: Rect,
        gradient: LinearGradient,
    },
    /// Pops the most recent gradient alpha mask layer.
    PopAlphaMask,
    /// Pushes a 2D translation offset (used by scroll containers).
    PushTransform { offset_x: f32, offset_y: f32 },
    /// Pops the most recent translation offset.
    PopTransform,
}

/// Ordered sequence of draw commands representing one complete frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    pub clear_color: Color,
    pub commands: Vec<DrawCmd>,
    pub needs_animation: bool,
    /// Optional dirty sub-rectangle in DIPs when only a bounded region (such as the animated
    /// `PixelWave` player bar) changed since the preceding full frame.
    pub dirty_rect: Option<Rect>,
    /// Optional secondary dirty sub-rectangles (e.g. visible 3-bar playing spectrum icons on stage)
    /// updated alongside `dirty_rect` in one multi-rect DXGI `Present1` pass.
    pub extra_dirty_rects: Vec<Rect>,
}

impl DisplayList {
    pub fn new(clear_color: Color) -> Self {
        Self {
            clear_color,
            commands: Vec::new(),
            needs_animation: false,
            dirty_rect: None,
            extra_dirty_rects: Vec::new(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopeKind {
    Clip,
    Opacity,
    AlphaMask,
    Transform,
}

/// Ergonomic builder producing a strictly LIFO-balanced [`DisplayList`].
#[derive(Debug)]
pub struct SceneBuilder {
    list: DisplayList,
    scopes: Vec<ScopeKind>,
}

impl SceneBuilder {
    pub fn new(clear_color: Color) -> Self {
        Self {
            list: DisplayList::new(clear_color),
            scopes: Vec::new(),
        }
    }

    /// Requests a follow-up animation frame (leaves idle CPU at 0% when uncalled).
    #[inline]
    pub fn request_animation(&mut self) {
        self.list.needs_animation = true;
    }

    /// Marks this frame as a bounded partial redraw strictly clipped to `rect` in DIPs.
    #[inline]
    pub fn set_dirty_rect(&mut self, rect: Rect) {
        if !rect.is_empty() {
            self.list.dirty_rect = Some(rect);
        }
    }

    /// Registers a secondary dirty sub-rectangle updated in the same partial present pass.
    #[inline]
    pub fn add_extra_dirty_rect(&mut self, rect: Rect) {
        if !rect.is_empty() && self.list.extra_dirty_rects.len() < 4 {
            self.list.extra_dirty_rects.push(rect);
        }
    }

    /// Clears any active dirty clip rectangles so the frame presents a complete surface.
    #[inline]
    pub fn clear_dirty_rect(&mut self) {
        self.list.dirty_rect = None;
        self.list.extra_dirty_rects.clear();
    }

    /// Returns the active dirty clip rectangle if the host authorized a partial redraw this frame.
    #[inline]
    pub fn dirty_rect(&self) -> Option<Rect> {
        self.list.dirty_rect
    }

    #[inline]
    pub fn clear_color(&mut self, color: Color) {
        self.list.clear_color = color;
    }

    pub fn fill_rect(&mut self, rect: Rect, fill: impl Into<Brush>) {
        self.rounded_rect(rect, Corners::ZERO, Some(fill.into()), None);
    }

    pub fn rounded_rect(
        &mut self,
        rect: Rect,
        corners: Corners,
        fill: Option<Brush>,
        border: Option<BorderStroke>,
    ) {
        if rect.is_empty() || (fill.is_none() && border.is_none()) {
            return;
        }
        self.list.commands.push(DrawCmd::RoundedRect {
            rect,
            corners,
            fill,
            border,
        });
    }

    pub fn image(&mut self, rect: Rect, corners: Corners, image_id: ImageId, fit: ImageFit) {
        self.image_with_opacity(rect, corners, image_id, fit, 1.0);
    }

    pub fn image_with_opacity(
        &mut self,
        rect: Rect,
        corners: Corners,
        image_id: ImageId,
        fit: ImageFit,
        opacity: f32,
    ) {
        if rect.is_empty() || opacity <= 0.0 {
            return;
        }
        self.list.commands.push(DrawCmd::Image {
            rect,
            corners,
            image_id,
            fit,
            opacity: opacity.clamp(0.0, 1.0),
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        rect: Rect,
        text: impl Into<String>,
        style: TextStyle,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u16,
        ellipsis: bool,
    ) {
        let text = text.into();
        if rect.is_empty() || text.is_empty() {
            return;
        }
        self.list.commands.push(DrawCmd::Text {
            rect,
            text,
            style,
            align,
            valign,
            max_lines: max_lines.max(1),
            ellipsis,
        });
    }

    pub fn path(
        &mut self,
        path: VectorPath,
        fill: Option<Brush>,
        stroke: Option<PathStroke>,
    ) {
        if path.is_empty() || (fill.is_none() && stroke.is_none()) {
            return;
        }
        self.list.commands.push(DrawCmd::Path { path, fill, stroke });
    }

    pub fn push_clip(&mut self, rect: Rect, corners: Corners) {
        self.scopes.push(ScopeKind::Clip);
        self.list.commands.push(DrawCmd::PushClip { rect, corners });
    }

    pub fn pop_clip(&mut self) {
        if self.scopes.last() == Some(&ScopeKind::Clip) {
            self.scopes.pop();
            self.list.commands.push(DrawCmd::PopClip);
        }
    }

    pub fn with_clip<F: FnOnce(&mut Self)>(&mut self, rect: Rect, corners: Corners, f: F) {
        self.push_clip(rect, corners);
        f(self);
        self.pop_clip();
    }

    pub fn push_opacity(&mut self, opacity: f32) {
        self.scopes.push(ScopeKind::Opacity);
        self.list
            .commands
            .push(DrawCmd::PushOpacity(opacity.clamp(0.0, 1.0)));
    }

    pub fn pop_opacity(&mut self) {
        if self.scopes.last() == Some(&ScopeKind::Opacity) {
            self.scopes.pop();
            self.list.commands.push(DrawCmd::PopOpacity);
        }
    }

    pub fn with_opacity<F: FnOnce(&mut Self)>(&mut self, opacity: f32, f: F) {
        self.push_opacity(opacity);
        f(self);
        self.pop_opacity();
    }

    pub fn push_alpha_mask(&mut self, rect: Rect, gradient: LinearGradient) {
        self.scopes.push(ScopeKind::AlphaMask);
        self.list
            .commands
            .push(DrawCmd::PushAlphaMask { rect, gradient });
    }

    pub fn pop_alpha_mask(&mut self) {
        if self.scopes.last() == Some(&ScopeKind::AlphaMask) {
            self.scopes.pop();
            self.list.commands.push(DrawCmd::PopAlphaMask);
        }
    }

    pub fn with_alpha_mask<F: FnOnce(&mut Self)>(
        &mut self,
        rect: Rect,
        gradient: LinearGradient,
        f: F,
    ) {
        self.push_alpha_mask(rect, gradient);
        f(self);
        self.pop_alpha_mask();
    }

    pub fn push_transform(&mut self, offset_x: f32, offset_y: f32) {
        self.scopes.push(ScopeKind::Transform);
        self.list
            .commands
            .push(DrawCmd::PushTransform { offset_x, offset_y });
    }

    pub fn pop_transform(&mut self) {
        if self.scopes.last() == Some(&ScopeKind::Transform) {
            self.scopes.pop();
            self.list.commands.push(DrawCmd::PopTransform);
        }
    }

    pub fn with_transform<F: FnOnce(&mut Self)>(&mut self, offset_x: f32, offset_y: f32, f: F) {
        self.push_transform(offset_x, offset_y);
        f(self);
        self.pop_transform();
    }

    /// Finalizes the scene, automatically closing any unclosed scopes in strict LIFO order.
    pub fn finish(mut self) -> DisplayList {
        while let Some(kind) = self.scopes.pop() {
            let cmd = match kind {
                ScopeKind::Clip => DrawCmd::PopClip,
                ScopeKind::Opacity => DrawCmd::PopOpacity,
                ScopeKind::AlphaMask => DrawCmd::PopAlphaMask,
                ScopeKind::Transform => DrawCmd::PopTransform,
            };
            self.list.commands.push(cmd);
        }
        self.list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_builder_balances_nested_clips_opacity_and_transforms() {
        let mut b = SceneBuilder::new(Color::from_hex(0x161210));
        b.push_clip(Rect::new(0.0, 0.0, 200.0, 100.0), Corners::all(12.0));
        b.push_opacity(0.8);
        b.push_transform(0.0, -24.0);
        b.rounded_rect(
            Rect::new(0.0, 0.0, 50.0, 50.0),
            Corners::all(8.0),
            Some(Color::WHITE.into()),
            None,
        );
        let list = b.finish();
        assert_eq!(list.len(), 7);
        assert!(matches!(list.commands[4], DrawCmd::PopTransform));
        assert!(matches!(list.commands[5], DrawCmd::PopOpacity));
        assert!(matches!(list.commands[6], DrawCmd::PopClip));
        assert!(!list.needs_animation);
    }

    #[test]
    fn scene_builder_unwinds_interleaved_opacity_then_clip_in_strict_lifo_order() {
        let mut b = SceneBuilder::new(Color::BLACK);
        b.push_opacity(0.5);
        b.push_alpha_mask(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            LinearGradient::vertical(vec![]),
        );
        b.push_clip(Rect::new(0.0, 0.0, 100.0, 100.0), Corners::ZERO);
        let list = b.finish();
        assert_eq!(list.len(), 6);
        assert!(matches!(list.commands[3], DrawCmd::PopClip));
        assert!(matches!(list.commands[4], DrawCmd::PopAlphaMask));
        assert!(matches!(list.commands[5], DrawCmd::PopOpacity));
    }
}
