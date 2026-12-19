//! Theme facade exposing Seaow Music's Nocturne & Daylight tokens and WCAG 2.1 cover contrast engine.

pub mod contrast;
pub mod tokens;

pub use contrast::{
    adaptive_stage_palette, mix_rgb, AdaptiveStagePalette, CoverPaletteSamples,
};
pub use tokens::{
    rgb_to_iced, DesignTokens, ResolvedTheme, Rgb, ThemePreference, NOCTURNE_TOKENS,
};
