//! WCAG 2.1 relative luminance, contrast ratio math, and adaptive cover stage palette derivation.
//!
//! Ensures Expanded Sanctuary Player and immersive collection/hero headers dynamically adapt body
//! ink (`>= 4.5:1`), muted/secondary ink (`>= 3.0:1`), capsule pills, active queue/lyric rows, and
//! atmospheric scrims across any cover palette (`top`, `right`, `bottom`) — including bright silver
//! covers such as `[205, 208, 212]` where fixed white Nocturne text would fail legibility.

use super::tokens::{ResolvedTheme, Rgb, RgbaToken, DAYLIGHT_TOKENS, NOCTURNE_TOKENS};

/// Minimum WCAG AA contrast ratio required for primary body/title typography.
pub const WCAG_AA_BODY_MIN: f64 = 4.5;

/// Minimum WCAG AA contrast ratio required for muted metadata, icons, and pill chrome.
pub const WCAG_AA_MUTED_MIN: f64 = 3.0;

/// Sampled 4-zone RGB palette from an album or playlist cover (`top`, `right`, `bottom`, `overall`, plus `vibrant`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverPaletteSamples {
    pub top: Rgb,
    pub right: Rgb,
    pub bottom: Rgb,
    pub overall: Rgb,
    pub vibrant: Rgb,
}

impl CoverPaletteSamples {
    /// Creates a uniform cover palette where all zones share the same RGB color (e.g., solid silver cover).
    #[cfg(test)]
    pub const fn uniform(rgb: Rgb) -> Self {
        Self {
            top: rgb,
            right: rgb,
            bottom: rgb,
            overall: rgb,
            vibrant: rgb,
        }
    }

    /// Generates an atmospheric cover palette deterministically from a `[0..360)` hue angle,
    /// matching `fallbackCoverPalette` in `coverPalette.ts`.
    pub fn from_hue(hue: u16) -> Self {
        let h = hue % 360;
        let top = hsl_to_rgb(h, 52, 26);
        let right = hsl_to_rgb((h + 9) % 360, 50, 21);
        let bottom = hsl_to_rgb((h + 18) % 360, 48, 16);
        let overall = hsl_to_rgb((h + 9) % 360, 50, 21);
        let vibrant = hsl_to_rgb((h + 12) % 360, 74, 52);
        Self {
            top,
            right,
            bottom,
            overall,
            vibrant,
        }
    }
}

/// Contrast-verified palette for the Expanded Sanctuary Player and immersive stage headers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptiveStagePalette {
    /// True when the cover stage is bright enough that crisp dark slate ink is used instead of white.
    pub uses_dark_ink: bool,
    /// Atmospheric veil blended over the living cover canvas (`scrim_rgb` at `scrim_alpha`).
    pub scrim: RgbaToken,
    /// Composited top-zone background after applying `scrim`.
    pub effective_top: Rgb,
    /// Composited right-zone background (lyrics & queue stage) after applying `scrim`.
    pub effective_right: Rgb,
    /// Composited bottom-zone background (transport & scrubber stage) after applying `scrim`.
    pub effective_bottom: Rgb,
    /// Primary title/lyric ink guaranteed `>= 4.5:1` over `effective_top`, `effective_right`, and `effective_bottom`.
    pub body_ink: Rgb,
    /// Secondary metadata/inactive lyric ink guaranteed `>= 3.0:1` over all three effective zones.
    pub muted_ink: Rgb,
    /// Accent highlight ink guaranteed `>= 3.0:1` over all three effective zones.
    pub accent_ink: Rgb,
    /// Translucent capsule pill surface (`Titre | Clip`, `Lyrics | Queue`).
    pub pill_bg: RgbaToken,
    /// Subtle capsule border.
    pub pill_border: RgbaToken,
    /// Active sliding capsule thumb inside `Titre | Clip` and `Lyrics | Queue`.
    pub pill_thumb: RgbaToken,
    /// Ink inside active capsule thumb (`>= 4.5:1` over composited thumb).
    pub pill_active_ink: Rgb,
    /// Ink inside inactive capsule half (`>= 3.0:1` over composited pill background).
    pub pill_inactive_ink: Rgb,
    /// Translucent highlight surface for the active queue row / active karaoke line.
    pub active_row_bg: RgbaToken,
    /// Text ink on `active_row_bg` (`>= 4.5:1` across the right stage).
    pub active_row_ink: Rgb,
}

/// Converts an 8-bit sRGB channel `[0..=255]` into linear-light `[0.0..=1.0]` per WCAG 2.1.
pub fn srgb_channel_to_linear(channel: u8) -> f64 {
    let s = f64::from(channel) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes WCAG 2.1 relative luminance `L` in `[0.0..=1.0]`.
pub fn relative_luminance(rgb: Rgb) -> f64 {
    let r = srgb_channel_to_linear(rgb[0]);
    let g = srgb_channel_to_linear(rgb[1]);
    let b = srgb_channel_to_linear(rgb[2]);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Computes WCAG 2.1 contrast ratio in `[1.0..=21.0]` between two opaque sRGB colors.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Alpha-composites `fg` (with `alpha` in `[0.0..=1.0]`) over opaque `bg` in sRGB space.
pub fn composite_over(fg: Rgb, alpha: f32, bg: Rgb) -> Rgb {
    let a = f64::from(alpha.clamp(0.0, 1.0));
    let inv = 1.0 - a;
    let blend = |f: u8, b: u8| -> u8 {
        (f64::from(f) * a + f64::from(b) * inv)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        blend(fg[0], bg[0]),
        blend(fg[1], bg[1]),
        blend(fg[2], bg[2]),
    ]
}

/// Linearly interpolates between two sRGB colors.
pub fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    composite_over(b, t, a)
}

/// Converts HSL (`hue` in `0..360`, `sat_pct` in `0..=100`, `light_pct` in `0..=100`) to 8-bit sRGB.
pub fn hsl_to_rgb(hue: u16, sat_pct: u8, light_pct: u8) -> Rgb {
    let h = f64::from(hue % 360) / 360.0;
    let s = f64::from(sat_pct.min(100)) / 100.0;
    let l = f64::from(light_pct.min(100)) / 100.0;
    if s == 0.0 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue_to_channel = |mut t: f64| -> u8 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let val = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (val * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [
        hue_to_channel(h + 1.0 / 3.0),
        hue_to_channel(h),
        hue_to_channel(h - 1.0 / 3.0),
    ]
}

fn min_contrast_across_zones(ink: Rgb, zones: &[Rgb; 3]) -> f64 {
    zones
        .iter()
        .map(|z| contrast_ratio(ink, *z))
        .fold(f64::INFINITY, f64::min)
}

/// Computes a WCAG AA-compliant adaptive stage palette from `samples` (`top`, `right`, `bottom`)
/// and the user's active theme (`Nocturne` or `Daylight`).
///
/// Even in `Nocturne` mode, bright or metallic silver covers (e.g. `[205, 208, 212]`) automatically
/// switch to high-contrast dark slate ink over a subtle luminous veil rather than crushing the
/// artwork under an opaque black curtain or rendering illegible white-on-silver text.
pub fn adaptive_stage_palette(
    samples: CoverPaletteSamples,
    theme: ResolvedTheme,
) -> AdaptiveStagePalette {
    let l_top = relative_luminance(samples.top);
    let l_right = relative_luminance(samples.right);
    let l_bottom = relative_luminance(samples.bottom);
    let l_overall = relative_luminance(samples.overall);
    // Weight the right stage (lyrics & queue) highest, balanced across top, bottom, and overall cover luminance.
    let weighted_lum = 0.20 * l_top + 0.40 * l_right + 0.25 * l_bottom + 0.15 * l_overall;

    let uses_dark_ink = match theme {
        ResolvedTheme::Daylight => weighted_lum >= 0.22,
        ResolvedTheme::Nocturne => weighted_lum >= 0.36,
    };

    let scrim_rgb = if uses_dark_ink {
        mix_rgb(DAYLIGHT_TOKENS.background, samples.vibrant, 0.08)
    } else {
        mix_rgb(NOCTURNE_TOKENS.background, samples.vibrant, 0.08)
    };

    let mut body_ink = if uses_dark_ink {
        DAYLIGHT_TOKENS.on_surface
    } else {
        NOCTURNE_TOKENS.on_surface
    };

    let mut muted_ink = if uses_dark_ink {
        DAYLIGHT_TOKENS.on_surface_variant
    } else {
        NOCTURNE_TOKENS.on_surface_variant
    };

    let base_alpha = if uses_dark_ink {
        if theme.is_dark() {
            0.16
        } else {
            0.22
        }
    } else {
        0.28
    };

    let mut scrim_alpha = base_alpha;
    let mut zones = [
        composite_over(scrim_rgb, scrim_alpha, samples.top),
        composite_over(scrim_rgb, scrim_alpha, samples.right),
        composite_over(scrim_rgb, scrim_alpha, samples.bottom),
    ];

    // Step scrim alpha smoothly only as much as required so every zone (`top`, `right`, `bottom`)
    // simultaneously clears WCAG AA body (>= 4.5:1) and muted (>= 3.0:1) contrast thresholds.
    while (min_contrast_across_zones(body_ink, &zones) < 4.65
        || min_contrast_across_zones(muted_ink, &zones) < 3.15)
        && scrim_alpha < 0.88
    {
        scrim_alpha = (scrim_alpha + 0.04).min(0.88);
        zones = [
            composite_over(scrim_rgb, scrim_alpha, samples.top),
            composite_over(scrim_rgb, scrim_alpha, samples.right),
            composite_over(scrim_rgb, scrim_alpha, samples.bottom),
        ];
    }

    // Final ink tightening pass for extreme split-luminance artwork using warm Espresso extremes.
    if min_contrast_across_zones(body_ink, &zones) < WCAG_AA_BODY_MIN {
        body_ink = if uses_dark_ink {
            [0x10, 0x0D, 0x0B]
        } else {
            [0xFF, 0xF8, 0xF4]
        };
    }
    if min_contrast_across_zones(muted_ink, &zones) < WCAG_AA_MUTED_MIN {
        muted_ink = if uses_dark_ink {
            [0x3B, 0x2F, 0x28]
        } else {
            [0xE4, 0xD8, 0xCE]
        };
    }

    let accent_candidates: [Rgb; 4] = if uses_dark_ink {
        [
            DAYLIGHT_TOKENS.primary,
            [0x5B, 0x34, 0x11],
            [0x46, 0x26, 0x0B],
            [0x3A, 0x1D, 0x06],
        ]
    } else {
        [
            NOCTURNE_TOKENS.primary,
            [0xF8, 0xCB, 0x9E],
            [0xFF, 0xDF, 0xC2],
            [0xFF, 0xEF, 0xE0],
        ]
    };
    let accent_ink = accent_candidates
        .into_iter()
        .find(|cand| min_contrast_across_zones(*cand, &zones) >= WCAG_AA_MUTED_MIN)
        .unwrap_or(body_ink);

    let (pill_bg, pill_border, pill_thumb, pill_active_ink, pill_inactive_ink) = if uses_dark_ink {
        (
            RgbaToken::rgba(0xFF, 0xF8, 0xF4, 0.82),
            RgbaToken::rgba(0x21, 0x1A, 0x16, 0.14),
            RgbaToken::rgba(0xFF, 0xFF, 0xFF, 0.96),
            DAYLIGHT_TOKENS.on_surface,
            DAYLIGHT_TOKENS.on_surface_variant,
        )
    } else {
        (
            RgbaToken::rgba(0x1D, 0x18, 0x15, 0.82),
            RgbaToken::rgba(0xF4, 0xEA, 0xE2, 0.14),
            RgbaToken::rgba(0x55, 0x3F, 0x2F, 0.96),
            NOCTURNE_TOKENS.on_secondary_container,
            NOCTURNE_TOKENS.on_surface_variant,
        )
    };

    let (mut active_row_bg, mut active_row_ink) = if uses_dark_ink {
        (RgbaToken::rgba(0x21, 0x1A, 0x16, 0.11), [0x1A, 0x13, 0x0F])
    } else {
        (RgbaToken::rgba(0xF4, 0xEA, 0xE2, 0.13), [0xF4, 0xEA, 0xE2])
    };
    let composited_row = composite_over(active_row_bg.rgb, active_row_bg.alpha, zones[1]);
    if contrast_ratio(active_row_ink, composited_row) < WCAG_AA_BODY_MIN {
        active_row_bg = if uses_dark_ink {
            RgbaToken::rgba(0xFF, 0xF8, 0xF4, 0.88)
        } else {
            RgbaToken::rgba(0x16, 0x12, 0x10, 0.88)
        };
        active_row_ink = if uses_dark_ink {
            DAYLIGHT_TOKENS.on_surface
        } else {
            NOCTURNE_TOKENS.on_surface
        };
    }

    AdaptiveStagePalette {
        uses_dark_ink,
        scrim: RgbaToken {
            rgb: scrim_rgb,
            alpha: scrim_alpha,
        },
        effective_top: zones[0],
        effective_right: zones[1],
        effective_bottom: zones[2],
        body_ink,
        muted_ink,
        accent_ink,
        pill_bg,
        pill_border,
        pill_thumb,
        pill_active_ink,
        pill_inactive_ink,
        active_row_bg,
        active_row_ink,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_stage_meets_wcag(stage: &AdaptiveStagePalette, label: &str) {
        for (zone_name, zone_rgb) in [
            ("top", stage.effective_top),
            ("right", stage.effective_right),
            ("bottom", stage.effective_bottom),
        ] {
            let body_cr = contrast_ratio(stage.body_ink, zone_rgb);
            assert!(
                body_cr >= WCAG_AA_BODY_MIN,
                "{label} ({zone_name}): body contrast {body_cr:.2} < 4.5"
            );
            let muted_cr = contrast_ratio(stage.muted_ink, zone_rgb);
            assert!(
                muted_cr >= WCAG_AA_MUTED_MIN,
                "{label} ({zone_name}): muted contrast {muted_cr:.2} < 3.0"
            );
            let accent_cr = contrast_ratio(stage.accent_ink, zone_rgb);
            assert!(
                accent_cr >= WCAG_AA_MUTED_MIN,
                "{label} ({zone_name}): accent contrast {accent_cr:.2} < 3.0"
            );

            let pill_surface = composite_over(stage.pill_bg.rgb, stage.pill_bg.alpha, zone_rgb);
            let pill_thumb_surface =
                composite_over(stage.pill_thumb.rgb, stage.pill_thumb.alpha, pill_surface);
            assert!(
                contrast_ratio(stage.pill_active_ink, pill_thumb_surface) >= WCAG_AA_BODY_MIN,
                "{label} ({zone_name}): active pill ink failed 4.5:1"
            );
            assert!(
                contrast_ratio(stage.pill_inactive_ink, pill_surface) >= WCAG_AA_MUTED_MIN,
                "{label} ({zone_name}): inactive pill ink failed 3.0:1"
            );
        }

        let right_row_surface = composite_over(
            stage.active_row_bg.rgb,
            stage.active_row_bg.alpha,
            stage.effective_right,
        );
        let row_cr = contrast_ratio(stage.active_row_ink, right_row_surface);
        assert!(
            row_cr >= WCAG_AA_BODY_MIN,
            "{label}: active queue/lyric row contrast {row_cr:.2} < 4.5"
        );
    }

    #[test]
    fn wcag_relative_luminance_and_contrast_extremes_are_exact() {
        assert!((relative_luminance([0, 0, 0]) - 0.0).abs() < 1e-9);
        assert!((relative_luminance([255, 255, 255]) - 1.0).abs() < 1e-9);
        assert!((contrast_ratio([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 1e-6);

        // Verify Nocturne & Daylight base surface contrasts exceed WCAG AAA (> 14:1).
        assert!(
            contrast_ratio(NOCTURNE_TOKENS.on_background, NOCTURNE_TOKENS.background) >= 15.0
        );
        assert!(
            contrast_ratio(DAYLIGHT_TOKENS.on_background, DAYLIGHT_TOKENS.background) >= 15.0
        );
    }

    #[test]
    fn bright_silver_cover_switches_to_dark_ink_even_in_nocturne() {
        let silver = CoverPaletteSamples::uniform([205, 208, 212]);
        for theme in [ResolvedTheme::Nocturne, ResolvedTheme::Daylight] {
            let stage = adaptive_stage_palette(silver, theme);
            assert!(
                stage.uses_dark_ink,
                "bright silver cover [205, 208, 212] must switch to dark ink in {theme:?}"
            );
            assert_stage_meets_wcag(&stage, "silver_[205,208,212]");
        }
    }

    #[test]
    fn sweep_across_dark_bright_neon_and_split_covers_always_clears_wcag_aa() {
        let cases = [
            ("pure_white", CoverPaletteSamples::uniform([255, 255, 255])),
            ("pure_black", CoverPaletteSamples::uniform([0, 0, 0])),
            ("mid_grey", CoverPaletteSamples::uniform([126, 128, 132])),
            ("neon_gold", CoverPaletteSamples::uniform([248, 232, 64])),
            ("deep_crimson", CoverPaletteSamples::uniform([138, 14, 38])),
            (
                "split_sky_and_shadow",
                CoverPaletteSamples {
                    top: [238, 242, 248],
                    right: [144, 150, 162],
                    bottom: [14, 16, 22],
                    overall: [132, 136, 144],
                    vibrant: [56, 189, 248],
                },
            ),
        ];

        for (name, sample) in cases {
            for theme in [ResolvedTheme::Nocturne, ResolvedTheme::Daylight] {
                let stage = adaptive_stage_palette(sample, theme);
                assert_stage_meets_wcag(&stage, &format!("{name}_{theme:?}"));
            }
        }

        for hue in (0..360).step_by(15) {
            let sample = CoverPaletteSamples::from_hue(hue);
            let stage_dark = adaptive_stage_palette(sample, ResolvedTheme::Nocturne);
            let stage_light = adaptive_stage_palette(sample, ResolvedTheme::Daylight);
            assert_stage_meets_wcag(&stage_dark, &format!("hue_{hue}_nocturne"));
            assert_stage_meets_wcag(&stage_light, &format!("hue_{hue}_daylight"));
        }
    }
}
