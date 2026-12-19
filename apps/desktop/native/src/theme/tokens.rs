//! Seaow Music Nocturne (Dark) & Daylight (Light) design tokens.
//!
//! Mirrors `apps/desktop/web/src/lib/design/tokens.css` ("Le Sanctuaire Sonore" Desktop UI v3)
//! with strict RGB/RGBA fidelity and zero hardcoded ad-hoc colors in UI widgets.

use iced::Color;
use serde::{Deserialize, Serialize};

/// 8-bit sRGB color triplet `[R, G, B]`.
pub type Rgb = [u8; 3];

/// User-selected theme preference.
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
            "daylight" | "light" => Self::Daylight,
            "system" | "auto" => Self::System,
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
            Self::Nocturne => "Nocturne",
            Self::Daylight => "Daylight",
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

/// Complete Desktop v3 semantic design token set matching `tokens.css`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignTokens {
    pub primary: Rgb,
    pub on_primary: Rgb,
    pub primary_container: RgbaToken,
    pub on_primary_container: Rgb,
    pub secondary: Rgb,
    pub tertiary: Rgb,
    pub success: Rgb,
    pub success_soft: RgbaToken,
    pub error: Rgb,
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

/// Nocturne (dark) token palette (`tokens.css` `.dark`).
pub const NOCTURNE_TOKENS: DesignTokens = DesignTokens {
    primary: [0xfa, 0x2d, 0x48],
    on_primary: [0xff, 0xff, 0xff],
    primary_container: RgbaToken::rgba(250, 45, 72, 0.14),
    on_primary_container: [0xff, 0x6b, 0x81],
    secondary: [0xa7, 0x8b, 0xfa],
    tertiary: [0x38, 0xbd, 0xf8],
    success: [0x22, 0xc5, 0x5e],
    success_soft: RgbaToken::rgba(34, 197, 94, 0.14),
    error: [0xff, 0x45, 0x3a],
    background: [0x09, 0x09, 0x0b],
    on_background: [0xf5, 0xf5, 0xf7],
    surface: [0x09, 0x09, 0x0b],
    on_surface: [0xf5, 0xf5, 0xf7],
    surface_variant: [0x18, 0x18, 0x22],
    on_surface_variant: [0xa1, 0xa1, 0xae],
    surface_dim: [0x07, 0x07, 0x0b],
    surface_bright: [0x23, 0x23, 0x30],
    surface_container_lowest: [0x07, 0x07, 0x0b],
    surface_container_low: [0x0c, 0x0c, 0x0f],
    surface_container: [0x14, 0x14, 0x19],
    surface_container_high: [0x18, 0x18, 0x20],
    surface_container_highest: [0x23, 0x23, 0x2e],
    outline: [0x78, 0x78, 0x87],
    outline_variant: [0x22, 0x22, 0x2c],
    play_cta_bg: [0xf5, 0xf5, 0xf7],
    play_cta_ink: [0x09, 0x09, 0x0b],
    v3_sidebar_bg: [0x0c, 0x0c, 0x0f],
    v3_sidebar_border: RgbaToken::rgba(255, 255, 255, 0.055),
    v3_search_bg: RgbaToken::rgba(24, 24, 31, 0.78),
    v3_search_border: RgbaToken::rgba(255, 255, 255, 0.075),
    v3_dock_bg: RgbaToken::rgba(20, 20, 25, 0.94),
    v3_dock_border: RgbaToken::rgba(255, 255, 255, 0.08),
    v3_pill_bg: RgbaToken::rgba(21, 21, 27, 0.88),
    v3_pill_border: RgbaToken::rgba(255, 255, 255, 0.085),
    v3_pill_thumb: RgbaToken::rgba(46, 46, 58, 0.92),
};

/// Daylight (light) token palette (`tokens.css` `:root`).
pub const DAYLIGHT_TOKENS: DesignTokens = DesignTokens {
    primary: [0xd6, 0x00, 0x2f],
    on_primary: [0xff, 0xff, 0xff],
    primary_container: RgbaToken::rgba(214, 0, 47, 0.11),
    on_primary_container: [0xb8, 0x00, 0x28],
    secondary: [0x7c, 0x3a, 0xed],
    tertiary: [0x02, 0x84, 0xc7],
    success: [0x16, 0xa3, 0x4a],
    success_soft: RgbaToken::rgba(22, 163, 74, 0.12),
    error: [0xdc, 0x26, 0x26],
    background: [0xf8, 0xf8, 0xfa],
    on_background: [0x11, 0x11, 0x16],
    surface: [0xf8, 0xf8, 0xfa],
    on_surface: [0x11, 0x11, 0x16],
    surface_variant: [0xef, 0xef, 0xf5],
    on_surface_variant: [0x57, 0x57, 0x62],
    surface_dim: [0xe8, 0xe8, 0xf0],
    surface_bright: [0xff, 0xff, 0xff],
    surface_container_lowest: [0xff, 0xff, 0xff],
    surface_container_low: [0xf3, 0xf3, 0xf6],
    surface_container: [0xf4, 0xf4, 0xf9],
    surface_container_high: [0xef, 0xef, 0xf5],
    surface_container_highest: [0xe4, 0xe4, 0xee],
    outline: [0x78, 0x78, 0x86],
    outline_variant: [0xe4, 0xe4, 0xec],
    play_cta_bg: [0x11, 0x11, 0x16],
    play_cta_ink: [0xff, 0xff, 0xff],
    v3_sidebar_bg: [0xf3, 0xf3, 0xf6],
    v3_sidebar_border: RgbaToken::rgba(17, 17, 22, 0.07),
    v3_search_bg: RgbaToken::rgba(235, 235, 242, 0.88),
    v3_search_border: RgbaToken::rgba(17, 17, 22, 0.07),
    v3_dock_bg: RgbaToken::rgba(255, 255, 255, 0.96),
    v3_dock_border: RgbaToken::rgba(17, 17, 22, 0.08),
    v3_pill_bg: RgbaToken::rgba(238, 238, 245, 0.90),
    v3_pill_border: RgbaToken::rgba(17, 17, 22, 0.08),
    v3_pill_thumb: RgbaToken::solid(0xff, 0xff, 0xff),
};
