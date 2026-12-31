//! OS-agnostic vector path geometry and stroke styles for crisp icons, waves, and shapes.

use crate::color::Color;
use crate::geometry::{Point, Rect};

/// Stroke line-cap termination style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// Stroke segment join style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// Stroke style applied to a [`VectorPath`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathStroke {
    pub color: Color,
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
}

impl PathStroke {
    #[inline]
    pub const fn new(color: Color, width: f32) -> Self {
        Self {
            color,
            width,
            cap: LineCap::Round,
            join: LineJoin::Round,
        }
    }

    #[inline]
    pub const fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    #[inline]
    pub const fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }
}

/// Individual vector path command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    MoveTo(Point),
    LineTo(Point),
    QuadTo {
        ctrl: Point,
        to: Point,
    },
    CubicTo {
        ctrl1: Point,
        ctrl2: Point,
        to: Point,
    },
    Close,
}

/// Immutable OS-agnostic vector path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VectorPath {
    pub cmds: Vec<PathCmd>,
}

impl VectorPath {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    /// Computes a conservative axis-aligned bounding box covering all path control points.
    pub fn bounds(&self) -> Rect {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut include = |p: Point| {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        };
        for cmd in &self.cmds {
            match *cmd {
                PathCmd::MoveTo(p) | PathCmd::LineTo(p) => include(p),
                PathCmd::QuadTo { ctrl, to } => {
                    include(ctrl);
                    include(to);
                }
                PathCmd::CubicTo { ctrl1, ctrl2, to } => {
                    include(ctrl1);
                    include(ctrl2);
                    include(to);
                }
                PathCmd::Close => {}
            }
        }
        if !min_x.is_finite() || !min_y.is_finite() {
            Rect::ZERO
        } else {
            Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
        }
    }

    /// Constructs a single line segment path.
    pub fn line(from: Point, to: Point) -> Self {
        Self {
            cmds: vec![PathCmd::MoveTo(from), PathCmd::LineTo(to)],
        }
    }

    /// Constructs a smooth cubic-Bezier circle approximation (4 kappa arcs, max error < 0.02%).
    pub fn circle(center: Point, radius: f32) -> Self {
        let mut b = PathBuilder::new();
        b.add_circle(center, radius);
        b.build()
    }

    /// Constructs an axis-aligned rectangle path.
    pub fn rect(rect: Rect) -> Self {
        let mut b = PathBuilder::new();
        b.add_rect(rect);
        b.build()
    }
}

/// Incremental builder for [`VectorPath`].
#[derive(Debug, Default)]
pub struct PathBuilder {
    cmds: Vec<PathCmd>,
}

impl PathBuilder {
    #[inline]
    pub fn new() -> Self {
        Self { cmds: Vec::new() }
    }

    #[inline]
    pub fn move_to(&mut self, p: Point) -> &mut Self {
        self.cmds.push(PathCmd::MoveTo(p));
        self
    }

    #[inline]
    pub fn line_to(&mut self, p: Point) -> &mut Self {
        self.cmds.push(PathCmd::LineTo(p));
        self
    }

    #[inline]
    pub fn quad_to(&mut self, ctrl: Point, to: Point) -> &mut Self {
        self.cmds.push(PathCmd::QuadTo { ctrl, to });
        self
    }

    #[inline]
    pub fn cubic_to(&mut self, ctrl1: Point, ctrl2: Point, to: Point) -> &mut Self {
        self.cmds.push(PathCmd::CubicTo { ctrl1, ctrl2, to });
        self
    }

    #[inline]
    pub fn close(&mut self) -> &mut Self {
        self.cmds.push(PathCmd::Close);
        self
    }

    pub fn add_polyline(&mut self, pts: &[Point], close: bool) -> &mut Self {
        if let Some((first, rest)) = pts.split_first() {
            self.move_to(*first);
            for &p in rest {
                self.line_to(p);
            }
            if close {
                self.close();
            }
        }
        self
    }

    pub fn add_rect(&mut self, r: Rect) -> &mut Self {
        self.move_to(Point::new(r.x, r.y))
            .line_to(Point::new(r.right(), r.y))
            .line_to(Point::new(r.right(), r.bottom()))
            .line_to(Point::new(r.x, r.bottom()))
            .close()
    }

    /// Appends a smooth closed circle using 4 cubic Bezier quadrants (`k = 0.55228475`).
    pub fn add_circle(&mut self, center: Point, radius: f32) -> &mut Self {
        if radius <= 0.0 {
            return self;
        }
        const KAPPA: f32 = 0.552_284_8;
        let k = radius * KAPPA;
        let cx = center.x;
        let cy = center.y;
        self.move_to(Point::new(cx + radius, cy))
            .cubic_to(
                Point::new(cx + radius, cy + k),
                Point::new(cx + k, cy + radius),
                Point::new(cx, cy + radius),
            )
            .cubic_to(
                Point::new(cx - k, cy + radius),
                Point::new(cx - radius, cy + k),
                Point::new(cx - radius, cy),
            )
            .cubic_to(
                Point::new(cx - radius, cy - k),
                Point::new(cx - k, cy - radius),
                Point::new(cx, cy - radius),
            )
            .cubic_to(
                Point::new(cx + k, cy - radius),
                Point::new(cx + radius, cy - k),
                Point::new(cx + radius, cy),
            )
            .close()
    }

    /// Appends a sampled circular arc from `start_rad` to `end_rad`.
    pub fn add_arc(
        &mut self,
        center: Point,
        radius: f32,
        start_rad: f32,
        end_rad: f32,
        segments: usize,
    ) -> &mut Self {
        if radius <= 0.0 || segments == 0 {
            return self;
        }
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let a = start_rad + (end_rad - start_rad) * t;
            let p = Point::new(center.x + radius * a.cos(), center.y + radius * a.sin());
            if i == 0 {
                self.move_to(p);
            } else {
                self.line_to(p);
            }
        }
        self
    }

    pub fn build(self) -> VectorPath {
        VectorPath { cmds: self.cmds }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_builder_emits_closed_circle_and_polylines() {
        let c = VectorPath::circle(Point::new(12.0, 12.0), 6.0);
        assert_eq!(c.cmds.len(), 6);
        assert!(matches!(c.cmds.first(), Some(PathCmd::MoveTo(_))));
        assert!(matches!(c.cmds.last(), Some(PathCmd::Close)));
    }
}
