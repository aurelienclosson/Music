//! Seaow Music Espresso (Dark) & Crema (Light) Material 3 Expressive design tokens.
//!
//! Defines the canonical v2.1.0 Espresso x Material 3 Expressive & Design Kit color roles,
//! tonal surface hierarchy, and WCAG 2.1 AA/AAA verified contrast pairs with zero hardcoded
//! ad-hoc colors in UI widgets.

use iced::Color;
use serde::{Deserialize, Serialize};

/// 8-bit sRGB color triplet `[R, G, B]`.
pub type Rgb = [u8; 3];

/// User-selected theme preference (serialized with backwards-compatible lowercase variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    Nocturne,
    Daylight,
    System,
}

impl ThemePreference {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "daylight" | "light" | "crema" => Self::Daylight,
            "system" | "auto" => Self::System,
            "nocturne" | "dark" | "espresso" => Self::Nocturne,
            _ => Self::Nocturne,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nocturne => "nocturne",
            Self::Daylight => "daylight",
            Self::System => "system",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Nocturne => "Espresso",
            Self::Daylight => "Crema",
            Self::System => "System",
        }
    }

    pub const fn resolve(self, system_prefers_dark: bool) -> ResolvedTheme {
        match self {
            Self::Nocturne => ResolvedTheme::Nocturne,
            Self::Daylight => ResolvedTheme::Daylight,
            Self::System => {
                if system_prefers_dark {
                    ResolvedTheme::Nocturne
                } else {
                    ResolvedTheme::Daylight
                }
            }
        }
    }
}

/// Active concrete theme after resolving `System`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResolvedTheme {
    #[default]
    Nocturne,
    Daylight,
}

impl ResolvedTheme {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Nocturne)
    }

    pub const fn tokens(self) -> &'static DesignTokens {
        match self {
            Self::Nocturne => &NOCTURNE_TOKENS,
            Self::Daylight => &DAYLIGHT_TOKENS,
        }
    }
}

/// RGBA color represented as 8-bit RGB + `[0.0..=1.0]` alpha so tokens remain `const`-constructible
/// and testable without GPU state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbaToken {
    pub rgb: Rgb,
    pub alpha: f32,
}

impl RgbaToken {
    pub const fn solid(r: u8, g: u8, b: u8) -> Self {
        Self {
            rgb: [r, g, b],
            alpha: 1.0,
        }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, alpha: f32) -> Self {
        Self {
            rgb: [r, g, b],
            alpha,
        }
    }

    pub fn to_iced(self) -> Color {
        Color::from_rgba(
            f32::from(self.rgb[0]) / 255.0,
            f32::from(self.rgb[1]) / 255.0,
            f32::from(self.rgb[2]) / 255.0,
            self.alpha,
        )
    }
}

/// Converts an `[R, G, B]` triplet + alpha into an `iced::Color`.
pub fn rgb_to_iced(rgb: Rgb, alpha: f32) -> Color {
    Color::from_rgba(
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
        alpha.clamp(0.0, 1.0),
    )
}

/// Complete Espresso x Material 3 Expressive semantic design token set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignTokens {
    pub primary: Rgb,
    pub on_primary: Rgb,
    pub primary_container: RgbaToken,
    pub primary_container_rgb: Rgb,
    pub primary_container_soft: RgbaToken,
    pub on_primary_container: Rgb,
    pub secondary: Rgb,
    pub on_secondary: Rgb,
    pub secondary_container: Rgb,
    pub on_secondary_container: Rgb,
    pub tertiary: Rgb,
    pub on_tertiary: Rgb,
    pub tertiary_container: Rgb,
    pub on_tertiary_container: Rgb,
    pub success: Rgb,
    pub success_soft: RgbaToken,
    pub error: Rgb,
    pub on_error: Rgb,
    pub error_container: Rgb,
    pub on_error_container: Rgb,
    pub background: Rgb,
    pub on_background: Rgb,
    pub surface: Rgb,
    pub on_surface: Rgb,
    pub surface_variant: Rgb,
    pub on_surface_variant: Rgb,
    pub surface_dim: Rgb,
    pub surface_bright: Rgb,
    pub surface_container_lowest: Rgb,
    pub surface_container_low: Rgb,
    pub surface_container: Rgb,
    pub surface_container_high: Rgb,
    pub surface_container_highest: Rgb,
    pub outline: Rgb,
    pub outline_variant: Rgb,
    pub play_cta_bg: Rgb,
    pub play_cta_ink: Rgb,
    pub v3_sidebar_bg: Rgb,
    pub v3_sidebar_border: RgbaToken,
    pub v3_search_bg: RgbaToken,
    pub v3_search_border: RgbaToken,
    pub v3_dock_bg: RgbaToken,
    pub v3_dock_border: RgbaToken,
    pub v3_pill_bg: RgbaToken,
    pub v3_pill_border: RgbaToken,
    pub v3_pill_thumb: RgbaToken,
}

impl DesignTokens {
    /// Returns true when the token set represents the dark Espresso palette.
    pub const fn is_dark(&self) -> bool {
        self.background[0] < 0x80
    }
}

/// Espresso Dark (Espresso Sombre) Material 3 Expressive token palette (Default).
pub const NOCTURNE_TOKENS: DesignTokens = DesignTokens {
    primary: [0xF2, 0xB8, 0x80],
    on_primary: [0x3A, 0x1D, 0x06],
    primary_container: RgbaToken::solid(0x62, 0x3B, 0x1B),
    primary_container_rgb: [0x62, 0x3B, 0x1B],
    primary_container_soft: RgbaToken::rgba(0xF2, 0xB8, 0x80, 0.24),
    on_primary_container: [0xFF, 0xDF, 0xC2],
    secondary: [0xDC, 0xC1, 0xAD],
    on_secondary: [0x3E, 0x2C, 0x1E],
    secondary_container: [0x55, 0x3F, 0x2F],
    on_secondary_container: [0xF9, 0xDE, 0xC9],
    tertiary: [0xC7, 0xCA, 0x95],
    on_tertiary: [0x30, 0x33, 0x0D],
    tertiary_container: [0x46, 0x49, 0x20],
    on_tertiary_container: [0xE3, 0xE6, 0xAF],
    success: [0x7C, 0xD6, 0x9B],
    success_soft: RgbaToken::rgba(124, 214, 155, 0.16),
    error: [0xFF, 0xB4, 0xAB],
    on_error: [0x69, 0x00, 0x05],
    error_container: [0x93, 0x00, 0x0A],
    on_error_container: [0xFF, 0xDA, 0xD6],
    background: [0x16, 0x12, 0x10],
    on_background: [0xF4, 0xEA, 0xE2],
    surface: [0x16, 0x12, 0x10],
    on_surface: [0xF4, 0xEA, 0xE2],
    surface_variant: [0x2C, 0x25, 0x21],
    on_surface_variant: [0xCE, 0xBE, 0xB3],
    surface_dim: [0x11, 0x0E, 0x0C],
    surface_bright: [0x3D, 0x34, 0x2E],
    surface_container_lowest: [0x10, 0x0D, 0x0B],
    surface_container_low: [0x1D, 0x18, 0x15],
    surface_container: [0x22, 0x1C, 0x19],
    surface_container_high: [0x2C, 0x25, 0x21],
    surface_container_highest: [0x37, 0x2F, 0x2A],
    outline: [0x9A, 0x8A, 0x7F],
    outline_variant: [0x4E, 0x42, 0x3B],
    play_cta_bg: [0xF2, 0xB8, 0x80],
    play_cta_ink: [0x3A, 0x1D, 0x06],
    v3_sidebar_bg: [0x1D, 0x18, 0x15],
    v3_sidebar_border: RgbaToken::rgba(244, 234, 226, 0.08),
    v3_search_bg: RgbaToken::rgba(44, 37, 33, 0.96),
    v3_search_border: RgbaToken::rgba(154, 138, 127, 0.24),
    v3_dock_bg: RgbaToken::rgba(34, 28, 25, 0.96),
    v3_dock_border: RgbaToken::rgba(244, 234, 226, 0.10),
    v3_pill_bg: RgbaToken::rgba(55, 47, 42, 0.92),
    v3_pill_border: RgbaToken::rgba(244, 234, 226, 0.10),
    v3_pill_thumb: RgbaToken::rgba(98, 59, 27, 0.96),
};

/// Espresso Light (Crema Clair) Material 3 Expressive token palette (Tone 30 on-container).
pub const DAYLIGHT_TOKENS: DesignTokens = DesignTokens {
    primary: [0x78, 0x49, 0x22],
    on_primary: [0xFF, 0xFF, 0xFF],
    primary_container: RgbaToken::solid(0xFF, 0xDF, 0xC2),
    primary_container_rgb: [0xFF, 0xDF, 0xC2],
    primary_container_soft: RgbaToken::rgba(0x78, 0x49, 0x22, 0.16),
    on_primary_container: [0x5B, 0x34, 0x11],
    secondary: [0x6F, 0x57, 0x46],
    on_secondary: [0xFF, 0xFF, 0xFF],
    secondary_container: [0xF9, 0xDE, 0xC9],
    on_secondary_container: [0x55, 0x3F, 0x2F],
    tertiary: [0x5D, 0x61, 0x36],
    on_tertiary: [0xFF, 0xFF, 0xFF],
    tertiary_container: [0xE3, 0xE6, 0xAF],
    on_tertiary_container: [0x46, 0x49, 0x20],
    success: [0x1F, 0x7A, 0x4C],
    success_soft: RgbaToken::rgba(31, 122, 76, 0.14),
    error: [0xBA, 0x1A, 0x1A],
    on_error: [0xFF, 0xFF, 0xFF],
    error_container: [0xFF, 0xDA, 0xD6],
    on_error_container: [0x93, 0x00, 0x0A],
    background: [0xFF, 0xF8, 0xF4],
    on_background: [0x21, 0x1A, 0x16],
    surface: [0xFF, 0xF8, 0xF4],
    on_surface: [0x21, 0x1A, 0x16],
    surface_variant: [0xEF, 0xE3, 0xDA],
    on_surface_variant: [0x53, 0x43, 0x3A],
    surface_dim: [0xE5, 0xD9, 0xD1],
    surface_bright: [0xFF, 0xF8, 0xF4],
    surface_container_lowest: [0xFF, 0xFF, 0xFF],
    surface_container_low: [0xFB, 0xF1, 0xEA],
    surface_container: [0xF5, 0xEA, 0xE2],
    surface_container_high: [0xEF, 0xE3, 0xDA],
    surface_container_highest: [0xE9, 0xDD, 0xD4],
    outline: [0x85, 0x73, 0x69],
    outline_variant: [0xD7, 0xC3, 0xB7],
    play_cta_bg: [0x78, 0x49, 0x22],
    play_cta_ink: [0xFF, 0xFF, 0xFF],
    v3_sidebar_bg: [0xFB, 0xF1, 0xEA],
    v3_sidebar_border: RgbaToken::rgba(33, 26, 22, 0.08),
    v3_search_bg: RgbaToken::rgba(239, 227, 218, 0.96),
    v3_search_border: RgbaToken::rgba(133, 115, 105, 0.24),
    v3_dock_bg: RgbaToken::rgba(245, 234, 226, 0.97),
    v3_dock_border: RgbaToken::rgba(33, 26, 22, 0.08),
    v3_pill_bg: RgbaToken::rgba(233, 221, 212, 0.94),
    v3_pill_border: RgbaToken::rgba(33, 26, 22, 0.08),
    v3_pill_thumb: RgbaToken::solid(0xFF, 0xFF, 0xFF),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast::{contrast_ratio, WCAG_AA_BODY_MIN};

    fn assert_palette_meets_wcag_aa(name: &str, t: &DesignTokens) {
        let pairs: [(&str, Rgb, Rgb); 22] = [
            ("on_background / background", t.on_background, t.background),
            ("on_surface / surface", t.on_surface, t.surface),
            (
                "on_surface / surface_container_lowest",
                t.on_surface,
                t.surface_container_lowest,
            ),
            (
                "on_surface / surface_container_low",
                t.on_surface,
                t.surface_container_low,
            ),
            (
                "on_surface / surface_container",
                t.on_surface,
                t.surface_container,
            ),
            (
                "on_surface / surface_container_high",
                t.on_surface,
                t.surface_container_high,
            ),
            (
                "on_surface / surface_container_highest",
                t.on_surface,
                t.surface_container_highest,
            ),
            (
                "on_surface_variant / surface",
                t.on_surface_variant,
                t.surface,
            ),
            (
                "on_surface_variant / surface_container",
                t.on_surface_variant,
                t.surface_container,
            ),
            (
                "on_surface_variant / surface_container_high",
                t.on_surface_variant,
                t.surface_container_high,
            ),
            ("primary / surface", t.primary, t.surface),
            ("primary / surface_container", t.primary, t.surface_container),
            ("on_primary / primary", t.on_primary, t.primary),
            (
                "on_primary_container / primary_container",
                t.on_primary_container,
                t.primary_container_rgb,
            ),
            ("secondary / surface", t.secondary, t.surface),
            ("on_secondary / secondary", t.on_secondary, t.secondary),
            (
                "on_secondary_container / secondary_container",
                t.on_secondary_container,
                t.secondary_container,
            ),
            ("tertiary / surface", t.tertiary, t.surface),
            ("on_tertiary / tertiary", t.on_tertiary, t.tertiary),
            (
                "on_tertiary_container / tertiary_container",
                t.on_tertiary_container,
                t.tertiary_container,
            ),
            ("error / surface", t.error, t.surface),
            ("on_error / error", t.on_error, t.error),
        ];

        for (pair_name, fg, bg) in pairs {
            let cr = contrast_ratio(fg, bg);
            assert!(
                cr >= WCAG_AA_BODY_MIN,
                "{name} token pair `{pair_name}` failed WCAG 2.1 AA: {cr:.2}:1 < {WCAG_AA_BODY_MIN:.1}:1"
            );
        }

        let err_container_cr = contrast_ratio(t.on_error_container, t.error_container);
        assert!(
            err_container_cr >= WCAG_AA_BODY_MIN,
            "{name} `on_error_container / error_container` failed WCAG AA: {err_container_cr:.2}:1"
        );
        let play_cta_cr = contrast_ratio(t.play_cta_ink, t.play_cta_bg);
        assert!(
            play_cta_cr >= WCAG_AA_BODY_MIN,
            "{name} `play_cta_ink / play_cta_bg` failed WCAG AA: {play_cta_cr:.2}:1"
        );
        let success_cr = contrast_ratio(t.success, t.surface);
        assert!(
            success_cr >= WCAG_AA_BODY_MIN,
            "{name} `success / surface` failed WCAG AA: {success_cr:.2}:1"
        );
    }

    #[test]
    fn espresso_dark_and_crema_light_all_semantic_pairs_pass_wcag_aa() {
        assert_palette_meets_wcag_aa("Espresso Dark", &NOCTURNE_TOKENS);
        assert_palette_meets_wcag_aa("Crema Light", &DAYLIGHT_TOKENS);
        assert!(NOCTURNE_TOKENS.is_dark());
        assert!(!DAYLIGHT_TOKENS.is_dark());
    }

    #[test]
    fn theme_preference_parse_preserves_backwards_compatibility_and_espresso_aliases() {
        for raw in ["nocturne", "dark", "espresso", "ESPRESSO", "unknown"] {
            assert_eq!(ThemePreference::parse(raw), ThemePreference::Nocturne);
        }
        for raw in ["daylight", "light", "crema", "CREMA"] {
            assert_eq!(ThemePreference::parse(raw), ThemePreference::Daylight);
        }
        for raw in ["system", "auto", "SYSTEM"] {
            assert_eq!(ThemePreference::parse(raw), ThemePreference::System);
        }
        assert_eq!(ThemePreference::Nocturne.label(), "Espresso");
        assert_eq!(ThemePreference::Daylight.label(), "Crema");
        assert_eq!(ThemePreference::System.label(), "System");
    }
}
