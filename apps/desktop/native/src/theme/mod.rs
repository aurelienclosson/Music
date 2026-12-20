//! Theme facade exposing Seaow Music's Espresso (Dark) & Crema (Light) Material 3 Expressive
//! tokens and WCAG 2.1 dynamic 4-zone cover contrast engine.

pub mod contrast;
pub mod tokens;

pub use contrast::{
    adaptive_stage_palette, mix_rgb, AdaptiveStagePalette, CoverPaletteSamples,
};
pub use tokens::{rgb_to_iced, DesignTokens, ResolvedTheme, Rgb, ThemePreference};
