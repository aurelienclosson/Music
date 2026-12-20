//! Banding-free GPU-filtered ambient radial light renderer (`src/ui/glow.rs`).
//!
//! Replaces discrete concentric Canvas circles with a cached `512x320` RGBA8 Gaussian ellipsoid
//! spotlight texture using Interleaved Gradient Noise (IGN) triangular dithering (`±0.75 / 255`)
//! and hardware bilinear filtering (`FilterMethod::Linear`), eliminating all concentric rings
//! and 8-bit color banding on dark Espresso and light Crema displays.

use std::sync::OnceLock;

use iced::widget::image as iced_image;
use iced::{ContentFit, Element, Length};

use crate::state::Message;
use crate::theme::{DesignTokens, Rgb};

const GLOW_WIDTH: u32 = 512;
const GLOW_HEIGHT: u32 = 320;

static DARK_GLOW_HANDLE: OnceLock<iced_image::Handle> = OnceLock::new();
static LIGHT_GLOW_HANDLE: OnceLock<iced_image::Handle> = OnceLock::new();

/// Interleaved Gradient Noise (`[0.0, 1.0)`) for visually invisible high-frequency dithering.
#[inline]
fn interleaved_gradient_noise(x: u32, y: u32) -> f32 {
    let v = 52.982_918 * ((0.067_110_56 * (x as f32) + 0.005_837_15 * (y as f32)).fract());
    v.fract()
}

/// Generates a `512x320` RGBA8 top-center Gaussian radial glow texture that smoothly decays to
/// exact `0` alpha well before every texture edge (zero seam, zero concentric rings, zero banding).
fn generate_radial_glow_rgba(primary: Rgb, peak_alpha: f32) -> Vec<u8> {
    let mut pixels = vec![0u8; (GLOW_WIDTH * GLOW_HEIGHT * 4) as usize];
    let w = GLOW_WIDTH as f32;
    let h = GLOW_HEIGHT as f32;
    let cx = 0.50_f32;
    let cy = 0.02_f32;
    let rx = 0.44_f32;
    let ry = 0.78_f32;
    let [pr, pg, pb] = primary;

    for y in 0..GLOW_HEIGHT {
        let ny = ((y as f32 + 0.5) / h - cy) / ry;
        let ny2 = ny * ny;
        for x in 0..GLOW_WIDTH {
            let nx = ((x as f32 + 0.5) / w - cx) / rx;
            let d2 = nx * nx + ny2;
            let idx = ((y * GLOW_WIDTH + x) * 4) as usize;
            if d2 >= 1.0 {
                continue;
            }
            // Smooth Gaussian core multiplied by a cubic window `(1 - d^2)^2` so alpha hits 0.0
            // with zero derivative at `d = 1.0` (eliminating any bounding-edge step).
            let window = (1.0 - d2) * (1.0 - d2);
            let falloff = (-d2 * 2.6).exp() * window;
            let raw_alpha = (peak_alpha * falloff).clamp(0.0, 1.0);
            if raw_alpha <= 0.0005 {
                continue;
            }

            // Triangular-PDF IGN dithering (±0.75/255) breaks 8-bit dark-monitor banding cleanly.
            let n1 = interleaved_gradient_noise(x, y);
            let n2 = interleaved_gradient_noise(x.wrapping_add(17), y.wrapping_add(31));
            let dither = (n1 - n2) * 0.75;
            let a_u8 = (raw_alpha * 255.0 + dither).round().clamp(0.0, 255.0) as u8;
            if a_u8 == 0 {
                continue;
            }
            pixels[idx] = pr;
            pixels[idx + 1] = pg;
            pixels[idx + 2] = pb;
            pixels[idx + 3] = a_u8;
        }
    }
    pixels
}

/// Renders the cached subtle top-center Espresso/Crema ambient spotlight for frameless Onboarding.
pub fn onboarding_ambient_glow<'a>(tokens: &DesignTokens) -> Element<'a, Message> {
    let handle = if tokens.is_dark() {
        DARK_GLOW_HANDLE.get_or_init(|| {
            iced_image::Handle::from_rgba(
                GLOW_WIDTH,
                GLOW_HEIGHT,
                generate_radial_glow_rgba(tokens.primary, 0.16),
            )
        })
    } else {
        LIGHT_GLOW_HANDLE.get_or_init(|| {
            iced_image::Handle::from_rgba(
                GLOW_WIDTH,
                GLOW_HEIGHT,
                generate_radial_glow_rgba(tokens.primary, 0.13),
            )
        })
    };

    iced_image::Image::new(handle.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::Fill)
        .filter_method(iced_image::FilterMethod::Linear)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::{DAYLIGHT_TOKENS, NOCTURNE_TOKENS};

    #[test]
    fn radial_glow_texture_has_soft_peak_and_zero_edge_seams() {
        let rgba = generate_radial_glow_rgba(NOCTURNE_TOKENS.primary, 0.16);
        assert_eq!(rgba.len(), (GLOW_WIDTH * GLOW_HEIGHT * 4) as usize);

        let alpha_at = |x: u32, y: u32| rgba[((y * GLOW_WIDTH + x) * 4 + 3) as usize];
        let peak = alpha_at(GLOW_WIDTH / 2, 6);
        let mid = alpha_at(GLOW_WIDTH / 2, GLOW_HEIGHT / 3);
        let bottom = alpha_at(GLOW_WIDTH / 2, GLOW_HEIGHT - 1);
        let left_edge = alpha_at(0, GLOW_HEIGHT / 4);
        let right_edge = alpha_at(GLOW_WIDTH - 1, GLOW_HEIGHT / 4);

        assert!((32..=46).contains(&peak), "subtle dark glow peak expected, got {peak}");
        assert!(mid < peak, "glow must decay smoothly downward ({mid} < {peak})");
        assert_eq!(bottom, 0, "bottom edge must taper to exact zero alpha");
        assert_eq!(left_edge, 0, "left edge must taper to exact zero alpha");
        assert_eq!(right_edge, 0, "right edge must taper to exact zero alpha");
    }

    #[test]
    fn onboarding_ambient_glow_builds_for_both_espresso_and_crema() {
        let _ = onboarding_ambient_glow(&NOCTURNE_TOKENS);
        let _ = onboarding_ambient_glow(&DAYLIGHT_TOKENS);
    }
}
