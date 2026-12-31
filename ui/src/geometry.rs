//! 2D geometry primitives (`Point`, `Size`, `Rect`, `Corners`, `Edges`) in logical DIPs.

/// A 2D point in logical device-independent pixels (DIPs).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }
}

/// A 2D extent in logical DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    #[inline]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// An axis-aligned rectangle in logical DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[inline]
    pub const fn from_origin_size(origin: Point, size: Size) -> Self {
        Self {
            x: origin.x,
            y: origin.y,
            width: size.width,
            height: size.height,
        }
    }

    #[inline]
    pub const fn origin(self) -> Point {
        Point::new(self.x, self.y)
    }

    #[inline]
    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[inline]
    pub fn center(self) -> Point {
        Point::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    #[inline]
    pub fn contains(self, p: Point) -> bool {
        !self.is_empty()
            && p.x >= self.x
            && p.x <= self.right()
            && p.y >= self.y
            && p.y <= self.bottom()
    }

    #[inline]
    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            width: self.width,
            height: self.height,
        }
    }

    #[inline]
    pub fn inset(self, edges: Edges) -> Self {
        let w = (self.width - edges.left - edges.right).max(0.0);
        let h = (self.height - edges.top - edges.bottom).max(0.0);
        Self {
            x: self.x + edges.left,
            y: self.y + edges.top,
            width: w,
            height: h,
        }
    }

    #[inline]
    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        Self {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }

    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        !self.intersect(other).is_empty()
    }
}

/// Corner radii for rounded rectangles (`top_left`, `top_right`, `bottom_right`, `bottom_left`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl Corners {
    pub const ZERO: Self = Self::all(0.0);
    pub const FULL: Self = Self::all(9999.0);

    #[inline]
    pub const fn all(radius: f32) -> Self {
        Self {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }

    #[inline]
    pub const fn new(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.top_left <= 0.0
            && self.top_right <= 0.0
            && self.bottom_right <= 0.0
            && self.bottom_left <= 0.0
    }

    #[inline]
    pub fn is_uniform(self) -> bool {
        (self.top_left - self.top_right).abs() < 1e-4
            && (self.top_left - self.bottom_right).abs() < 1e-4
            && (self.top_left - self.bottom_left).abs() < 1e-4
    }

    /// Returns the effective clamped uniform radius for `rect` (useful for pill/circle detection).
    #[inline]
    pub fn clamped_uniform(self, rect: Rect) -> f32 {
        let max_r = rect.width.min(rect.height) * 0.5;
        let avg = (self.top_left + self.top_right + self.bottom_right + self.bottom_left) * 0.25;
        avg.clamp(0.0, max_r.max(0.0))
    }

    /// Returns `true` when this corner spec rounds `rect` into a full circle / ellipse.
    #[inline]
    pub fn is_circle_for(self, rect: Rect) -> bool {
        if rect.is_empty() {
            return false;
        }
        let half_min = rect.width.min(rect.height) * 0.5;
        self.clamped_uniform(rect) >= half_min - 0.5
            && (rect.width - rect.height).abs() <= 0.5
    }
}

/// Edge insets (padding / margin) in logical DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const ZERO: Self = Self::all(0.0);

    #[inline]
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    #[inline]
    pub const fn symmetric(vertical: f32, horizontal: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    #[inline]
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_inset_and_intersection_behave_deterministically() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains(Point::new(10.0, 20.0)));
        assert!(r.contains(Point::new(110.0, 70.0)));
        assert!(!r.contains(Point::new(9.9, 25.0)));

        let inset = r.inset(Edges::symmetric(5.0, 10.0));
        assert_eq!(inset, Rect::new(20.0, 25.0, 80.0, 40.0));

        let other = Rect::new(60.0, 40.0, 80.0, 80.0);
        assert_eq!(r.intersect(other), Rect::new(60.0, 40.0, 50.0, 30.0));
        assert!(!r.intersects(Rect::new(200.0, 200.0, 10.0, 10.0)));
    }

    #[test]
    fn corners_detect_circle_and_clamp_pill_radii() {
        let sq = Rect::new(0.0, 0.0, 40.0, 40.0);
        assert!(Corners::FULL.is_circle_for(sq));
        assert!((Corners::FULL.clamped_uniform(sq) - 20.0).abs() < 1e-4);
        assert!(!Corners::all(8.0).is_circle_for(sq));
    }
}
