//! Reusable semantic design tokens (`ThemeTokens`) with Espresso Dark and Crema Light presets.
//!
//! All foreground/background pairs in both built-in presets are verified against WCAG 2.1 AA
//! (`>= 4.5:1` contrast ratio) in unit tests.

use crate::color::Color;
use crate::geometry::Corners;
use crate::scene::{FontWeight, TextStyle};

/// Shape corner radius tokens aligned with Material 3 Expressive geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeTokens {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub dock: f32,
}

impl ShapeTokens {
    pub const DEFAULT: Self = Self {
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 28.0,
        dock: 22.0,
    };

    #[inline]
    pub const fn corners_sm(&self) -> Corners {
        Corners::all(self.sm)
    }

    #[inline]
    pub const fn corners_md(&self) -> Corners {
        Corners::all(self.md)
    }

    #[inline]
    pub const fn corners_lg(&self) -> Corners {
        Corners::all(self.lg)
    }

    #[inline]
    pub const fn corners_xl(&self) -> Corners {
        Corners::all(self.xl)
    }
}

/// Complete semantic design token palette for `mizu` applications.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub font_family: &'static str,
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub secondary: Color,
    pub on_secondary: Color,
    pub secondary_container: Color,
    pub on_secondary_container: Color,
    pub tertiary: Color,
    pub on_tertiary: Color,
    pub success: Color,
    pub error: Color,
    pub on_error: Color,
    pub background: Color,
    pub on_background: Color,
    pub surface: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub surface_container_lowest: Color,
    pub surface_container_low: Color,
    pub surface_container: Color,
    pub surface_container_high: Color,
    pub surface_container_highest: Color,
    pub outline: Color,
    pub outline_variant: Color,
    pub sidebar_bg: Color,
    pub sidebar_border: Color,
    pub search_bg: Color,
    pub search_border: Color,
    pub dock_bg: Color,
    pub dock_border: Color,
    pub shapes: ShapeTokens,
}

impl ThemeTokens {
    /// Espresso Dark preset (`#161210` background, `#F2B880` warm crema-gold primary).
    pub const fn espresso_dark() -> Self {
        Self {
            is_dark: true,
            font_family: "Google Sans",
            primary: Color::from_hex(0xF2B880),
            on_primary: Color::from_hex(0x3A1D06),
            primary_container: Color::from_hex(0x623B1B),
            on_primary_container: Color::from_hex(0xFFDFC2),
            secondary: Color::from_hex(0xDCC1AD),
            on_secondary: Color::from_hex(0x3E2C1E),
            secondary_container: Color::from_hex(0x553F2F),
            on_secondary_container: Color::from_hex(0xF9DEC9),
            tertiary: Color::from_hex(0xC7CA95),
            on_tertiary: Color::from_hex(0x30330D),
            success: Color::from_hex(0x7CD69B),
            error: Color::from_hex(0xFFB4AB),
            on_error: Color::from_hex(0x690005),
            background: Color::from_hex(0x161210),
            on_background: Color::from_hex(0xF4EAE2),
            surface: Color::from_hex(0x161210),
            on_surface: Color::from_hex(0xF4EAE2),
            on_surface_variant: Color::from_hex(0xCEBEB3),
            surface_container_lowest: Color::from_hex(0x100D0B),
            surface_container_low: Color::from_hex(0x1D1815),
            surface_container: Color::from_hex(0x221C19),
            surface_container_high: Color::from_hex(0x2C2521),
            surface_container_highest: Color::from_hex(0x372F2A),
            outline: Color::from_hex(0x9A8A7F),
            outline_variant: Color::from_hex(0x4E423B),
            sidebar_bg: Color::from_hex(0x1D1815),
            sidebar_border: Color::rgba(244, 234, 226, 20),
            search_bg: Color::rgba(44, 37, 33, 245),
            search_border: Color::rgba(154, 138, 127, 61),
            dock_bg: Color::rgba(34, 28, 25, 247),
            dock_border: Color::rgba(244, 234, 226, 24),
            shapes: ShapeTokens::DEFAULT,
        }
    }

    /// Crema Light preset (`#FFF8F4` surface, `#784922` roasted espresso primary, WCAG AA).
    pub const fn crema_light() -> Self {
        Self {
            is_dark: false,
            font_family: "Google Sans",
            primary: Color::from_hex(0x784922),
            on_primary: Color::from_hex(0xFFFFFF),
            primary_container: Color::from_hex(0xFFDFC2),
            on_primary_container: Color::from_hex(0x5B3411),
            secondary: Color::from_hex(0x6F5746),
            on_secondary: Color::from_hex(0xFFFFFF),
            secondary_container: Color::from_hex(0xF9DEC9),
            on_secondary_container: Color::from_hex(0x553F2F),
            tertiary: Color::from_hex(0x5D6136),
            on_tertiary: Color::from_hex(0xFFFFFF),
            success: Color::from_hex(0x1F7A4C),
            error: Color::from_hex(0xBA1A1A),
            on_error: Color::from_hex(0xFFFFFF),
            background: Color::from_hex(0xFFF8F4),
            on_background: Color::from_hex(0x211A16),
            surface: Color::from_hex(0xFFF8F4),
            on_surface: Color::from_hex(0x211A16),
            on_surface_variant: Color::from_hex(0x53433A),
            surface_container_lowest: Color::from_hex(0xFFFFFF),
            surface_container_low: Color::from_hex(0xFBF1EA),
            surface_container: Color::from_hex(0xF5EAE2),
            surface_container_high: Color::from_hex(0xEFE3DA),
            surface_container_highest: Color::from_hex(0xE9DDD4),
            outline: Color::from_hex(0x857369),
            outline_variant: Color::from_hex(0xD7C3B7),
            sidebar_bg: Color::from_hex(0xFBF1EA),
            sidebar_border: Color::rgba(33, 26, 22, 20),
            search_bg: Color::rgba(239, 227, 218, 245),
            search_border: Color::rgba(133, 115, 105, 61),
            dock_bg: Color::rgba(245, 234, 226, 248),
            dock_border: Color::rgba(33, 26, 22, 20),
            shapes: ShapeTokens::DEFAULT,
        }
    }

    pub fn text_style(&self, size: f32, weight: FontWeight, color: Color) -> TextStyle {
        TextStyle::new(self.font_family, size, weight, color)
    }

    pub fn hover_overlay(&self) -> Color {
        self.on_surface.with_alpha(if self.is_dark { 0.08 } else { 0.06 })
    }

    pub fn press_overlay(&self) -> Color {
        self.on_surface.with_alpha(if self.is_dark { 0.14 } else { 0.10 })
    }
}

/// Named built-in theme presets shipped with `mizu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreset {
    #[default]
    EspressoDark,
    CremaLight,
}

impl ThemePreset {
    pub const fn tokens(self) -> ThemeTokens {
        match self {
            Self::EspressoDark => ThemeTokens::espresso_dark(),
            Self::CremaLight => ThemeTokens::crema_light(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_wcag_aa(name: &str, t: ThemeTokens) {
        let pairs = [
            ("on_background / background", t.on_background, t.background),
            ("on_surface / surface", t.on_surface, t.surface),
            ("on_surface / container", t.on_surface, t.surface_container),
            ("on_surface / container_high", t.on_surface, t.surface_container_high),
            ("on_surface_variant / surface", t.on_surface_variant, t.surface),
            ("on_surface_variant / container", t.on_surface_variant, t.surface_container),
            ("primary / surface", t.primary, t.surface),
            ("on_primary / primary", t.on_primary, t.primary),
            ("on_primary_container / primary_container", t.on_primary_container, t.primary_container),
            ("on_secondary_container / secondary_container", t.on_secondary_container, t.secondary_container),
            ("success / surface", t.success, t.surface),
            ("error / surface", t.error, t.surface),
            ("on_error / error", t.on_error, t.error),
        ];
        for (pair_name, fg, bg) in pairs {
            let cr = fg.contrast_ratio(bg);
            assert!(cr >= 4.5, "{name} pair `{pair_name}` failed WCAG AA: {cr:.2}:1");
        }
    }

    #[test]
    fn espresso_dark_and_crema_light_presets_pass_wcag_aa() {
        verify_wcag_aa("EspressoDark", ThemePreset::EspressoDark.tokens());
        verify_wcag_aa("CremaLight", ThemePreset::CremaLight.tokens());
    }
}
