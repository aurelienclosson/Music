//! Color, gradient, brush primitives, and WCAG 2.1 contrast utilities.

use crate::geometry::Point;

/// sRGB color with 8-bit channels (`r`, `g`, `b`, `a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 255,
        }
    }

    #[inline]
    pub fn with_alpha(self, alpha: f32) -> Self {
        let clamped = alpha.clamp(0.0, 1.0);
        Self {
            a: (clamped * 255.0).round() as u8,
            ..self
        }
    }

    #[inline]
    pub fn multiply_alpha(self, factor: f32) -> Self {
        let next = (f32::from(self.a) / 255.0) * factor.clamp(0.0, 1.0);
        self.with_alpha(next)
    }

    #[inline]
    pub fn to_rgba_f32(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Linearly blends `self` toward `other` by `t` in `[0.0, 1.0]`.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (f32::from(self.r) * inv + f32::from(other.r) * t).round() as u8,
            g: (f32::from(self.g) * inv + f32::from(other.g) * t).round() as u8,
            b: (f32::from(self.b) * inv + f32::from(other.b) * t).round() as u8,
            a: (f32::from(self.a) * inv + f32::from(other.a) * t).round() as u8,
        }
    }

    /// Converts an HSV hue (`0..360`), saturation (`0..=1`), and value (`0..=1`) to `Color`.
    pub fn from_hsv(hue: f32, sat: f32, val: f32) -> Self {
        let h = ((hue % 360.0) + 360.0) % 360.0;
        let s = sat.clamp(0.0, 1.0);
        let v = val.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;
        let (r1, g1, b1) = match h {
            h if h < 60.0 => (c, x, 0.0),
            h if h < 120.0 => (x, c, 0.0),
            h if h < 180.0 => (0.0, c, x),
            h if h < 240.0 => (0.0, x, c),
            h if h < 300.0 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Self::rgb(
            ((r1 + m) * 255.0).round() as u8,
            ((g1 + m) * 255.0).round() as u8,
            ((b1 + m) * 255.0).round() as u8,
        )
    }

    /// Relative luminance per WCAG 2.1 (`0.0` black .. `1.0` white).
    pub fn relative_luminance(self) -> f64 {
        fn channel(c: u8) -> f64 {
            let s = f64::from(c) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG 2.1 contrast ratio between `self` and `other` (`1.0` .. `21.0`).
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

/// One color stop along a linear gradient (`offset` in `0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    #[inline]
    pub const fn new(offset: f32, color: Color) -> Self {
        Self { offset, color }
    }
}

/// Linear gradient expressed in normalized `[0.0..=1.0]` coordinates relative to its target box.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    pub start: Point,
    pub end: Point,
    pub stops: Vec<GradientStop>,
}

impl LinearGradient {
    pub fn vertical(stops: Vec<GradientStop>) -> Self {
        Self {
            start: Point::new(0.0, 0.0),
            end: Point::new(0.0, 1.0),
            stops,
        }
    }

    pub fn horizontal(stops: Vec<GradientStop>) -> Self {
        Self {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
            stops,
        }
    }

    pub fn diagonal(stops: Vec<GradientStop>) -> Self {
        Self {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 1.0),
            stops,
        }
    }
}

/// Radial gradient expressed in normalized `[0.0..=1.0]` coordinates relative to its target box.
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGradient {
    pub center: Point,
    pub radius_x: f32,
    pub radius_y: f32,
    pub stops: Vec<GradientStop>,
}

impl RadialGradient {
    /// Creates a centered radial gradient filling its target bounding box (`center = 0.5, radius = 0.5`).
    pub fn centered(stops: Vec<GradientStop>) -> Self {
        Self {
            center: Point::new(0.5, 0.5),
            radius_x: 0.5,
            radius_y: 0.5,
            stops,
        }
    }
}

/// Fill or stroke paint source.
#[derive(Debug, Clone, PartialEq)]
pub enum Brush {
    Solid(Color),
    Linear(LinearGradient),
    Radial(RadialGradient),
}

impl From<Color> for Brush {
    #[inline]
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

impl From<LinearGradient> for Brush {
    #[inline]
    fn from(gradient: LinearGradient) -> Self {
        Self::Linear(gradient)
    }
}

impl From<RadialGradient> for Brush {
    #[inline]
    fn from(gradient: RadialGradient) -> Self {
        Self::Radial(gradient)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_ratio_matches_wcag_black_white_bounds() {
        let cr = Color::WHITE.contrast_ratio(Color::BLACK);
        assert!((cr - 21.0).abs() < 1e-3);
        let same = Color::from_hex(0x161210).contrast_ratio(Color::from_hex(0x161210));
        assert!((same - 1.0).abs() < 1e-6);
    }

    #[test]
    fn color_mix_and_alpha_clamp_cleanly() {
        let mid = Color::BLACK.mix(Color::WHITE, 0.5);
        assert_eq!(mid, Color::rgb(128, 128, 128));
        assert_eq!(Color::WHITE.with_alpha(1.5).a, 255);
        assert_eq!(Color::WHITE.with_alpha(-0.2).a, 0);
    }
}
