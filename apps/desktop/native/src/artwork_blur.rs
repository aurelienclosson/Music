//! CPU blur helpers for the precomputed soft cover aura behind Mini-Player & Sanctuary, plus
//! fast 16x16 cover-extracted atmospheric palettes (`CoverPalette`) matching Figma & Flutter
//! `SeaowCoverPaletteExtractor`.

use image::imageops::FilterType;
use mizu::color::Color;

/// Cover-extracted atmospheric color palette driving the living Sanctuary immersion backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverPalette {
    pub dark_canvas: Color,
    pub light_canvas: Color,
    pub top_color: Color,
    pub vibrant_color: Color,
    pub bottom_color: Color,
    pub is_light_top: bool,
}

impl CoverPalette {
    /// Deterministic warm Espresso/Crema palette derived from a track hue before cover pixels load.
    pub fn from_hue(hue: f32) -> Self {
        let safe_hue = if hue.is_finite() {
            ((hue % 360.0) + 360.0) % 360.0
        } else {
            28.0
        };
        let secondary_hue = (safe_hue + 34.0) % 360.0;
        let top = hsl_to_color(safe_hue, 0.56, 0.44);
        let vibrant = hsl_to_color(safe_hue, 0.68, 0.50);
        let bottom = hsl_to_color(secondary_hue, 0.54, 0.38);
        let dark_canvas = Color::from_hex(0x161210).mix(bottom, 0.16);
        let light_canvas = Color::from_hex(0xFBF7F4).mix(top, 0.10);
        Self {
            dark_canvas,
            light_canvas,
            top_color: top,
            vibrant_color: vibrant,
            bottom_color: bottom,
            is_light_top: false,
        }
    }

    /// Quantizes a `16x16` RGBA cover thumbnail into a balanced 3-zone atmospheric palette.
    pub fn extract_from_rgba(rgba: &[u8], width: usize, height: usize, fallback_hue: f32) -> Self {
        let fallback = Self::from_hue(fallback_hue);
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return fallback;
        }
        let (mut top_r, mut top_g, mut top_b, mut top_w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let (mut bot_r, mut bot_g, mut bot_b, mut bot_w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut best_score = -1.0f32;
        let mut best_vibrant: Option<Color> = None;

        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) * 4;
                if rgba[idx + 3] < 128 {
                    continue;
                }
                let (r, g, b) = (rgba[idx], rgba[idx + 1], rgba[idx + 2]);
                if y < height / 2 {
                    top_r += f32::from(r);
                    top_g += f32::from(g);
                    top_b += f32::from(b);
                    top_w += 1.0;
                } else {
                    bot_r += f32::from(r);
                    bot_g += f32::from(g);
                    bot_b += f32::from(b);
                    bot_w += 1.0;
                }
                let (h, s, l) = rgb_to_hsl(r, g, b);
                let midness = 1.0 - (l - 0.50).abs() * 1.6;
                let score = s * midness.max(0.05);
                if score > best_score && s > 0.16 {
                    best_score = score;
                    best_vibrant = Some(hsl_to_color(h, s.clamp(0.42, 0.82), l.clamp(0.36, 0.58)));
                }
            }
        }

        if top_w <= 0.0 || bot_w <= 0.0 {
            return fallback;
        }

        let avg_top = Color::rgb(
            (top_r / top_w).round().clamp(0.0, 255.0) as u8,
            (top_g / top_w).round().clamp(0.0, 255.0) as u8,
            (top_b / top_w).round().clamp(0.0, 255.0) as u8,
        );
        let avg_bot = Color::rgb(
            (bot_r / bot_w).round().clamp(0.0, 255.0) as u8,
            (bot_g / bot_w).round().clamp(0.0, 255.0) as u8,
            (bot_b / bot_w).round().clamp(0.0, 255.0) as u8,
        );
        let (th, _, _) = rgb_to_hsl(avg_top.r, avg_top.g, avg_top.b);
        let (bh, bs, bl) = rgb_to_hsl(avg_bot.r, avg_bot.g, avg_bot.b);
        let vibrant = best_vibrant.unwrap_or_else(|| hsl_to_color(th, 0.55, 0.48));
        let secondary = hsl_to_color(bh, bs.max(0.36).clamp(0.36, 0.78), bl.clamp(0.30, 0.52));

        let dark_canvas = Color::from_hex(0x161210).mix(avg_bot, 0.22);
        let light_canvas = Color::from_hex(0xFBF7F4).mix(avg_top, 0.12);

        Self {
            dark_canvas,
            light_canvas,
            top_color: avg_top,
            vibrant_color: vibrant,
            bottom_color: secondary,
            is_light_top: avg_top.relative_luminance() > 0.40,
        }
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gf).abs() < 1e-5 {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h % 360.0, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_color(h: f32, s: f32, l: f32) -> Color {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color::rgb(
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Fast 3-pass separable box blur approximating a Gaussian soft aura on a square RGBA buffer.
pub fn box_blur_rgba_3pass(src: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if width == 0 || height == 0 || radius == 0 || src.len() < width * height * 4 {
        return src.to_vec();
    }
    let mut cur = src.to_vec();
    let mut tmp = vec![0u8; width * height * 4];
    for _ in 0..3 {
        box_blur_horizontal(&cur, &mut tmp, width, height, radius);
        box_blur_vertical(&tmp, &mut cur, width, height, radius);
    }
    for px in cur.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    cur
}

fn box_blur_horizontal(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for y in 0..h {
        let row_off = y * w * 4;
        let mut sums = [0u32; 3];
        for dx in -(r as isize)..=(r as isize) {
            let sx = dx.clamp(0, (w - 1) as isize) as usize;
            let i = row_off + sx * 4;
            sums[0] += u32::from(src[i]);
            sums[1] += u32::from(src[i + 1]);
            sums[2] += u32::from(src[i + 2]);
        }
        for x in 0..w {
            let out = row_off + x * 4;
            dst[out] = (sums[0] / win) as u8;
            dst[out + 1] = (sums[1] / win) as u8;
            dst[out + 2] = (sums[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
            let add_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
            let ri = row_off + rem_x * 4;
            let ai = row_off + add_x * 4;
            for c in 0..3 {
                sums[c] = sums[c] + u32::from(src[ai + c]) - u32::from(src[ri + c]);
            }
        }
    }
}

fn box_blur_vertical(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for x in 0..w {
        let mut sums = [0u32; 3];
        for dy in -(r as isize)..=(r as isize) {
            let sy = dy.clamp(0, (h - 1) as isize) as usize;
            let i = (sy * w + x) * 4;
            sums[0] += u32::from(src[i]);
            sums[1] += u32::from(src[i + 1]);
            sums[2] += u32::from(src[i + 2]);
        }
        for y in 0..h {
            let out = (y * w + x) * 4;
            dst[out] = (sums[0] / win) as u8;
            dst[out + 1] = (sums[1] / win) as u8;
            dst[out + 2] = (sums[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
            let add_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
            let ri = (rem_y * w + x) * 4;
            let ai = (add_y * w + x) * 4;
            for c in 0..3 {
                sums[c] = sums[c] + u32::from(src[ai + c]) - u32::from(src[ri + c]);
            }
        }
    }
}

/// Upscales the blurred `size x size` aura to `out_edge x out_edge` with a Gaussian filter,
/// applies a second soft pass, and adds ordered blue-noise dither to prevent dark gradient banding.
pub fn smooth_aura(small: Vec<u8>, size: u32, out_edge: u32) -> Vec<u8> {
    let Some(buf) = image::RgbaImage::from_raw(size, size, small) else {
        return vec![0; (out_edge * out_edge * 4) as usize];
    };
    let up = image::imageops::resize(&buf, out_edge, out_edge, FilterType::Gaussian).into_raw();
    let mut out = box_blur_rgba_3pass(&up, out_edge as usize, out_edge as usize, 6);
    for (i, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32) % out_edge, (i as u32) / out_edge);
        let n = (52.982_918 * ((0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract())).fract();
        let d = (n - 0.5) * 2.0;
        for c in px.iter_mut().take(3) {
            *c = (f32::from(*c) + d).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_pass_box_blur_preserves_dimensions_and_smooths_edges() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                let v = if x < 32 { 240 } else { 20 };
                rgba[i] = v;
                rgba[i + 1] = v;
                rgba[i + 2] = v;
                rgba[i + 3] = 255;
            }
        }
        let blurred = box_blur_rgba_3pass(&rgba, 64, 64, 6);
        assert_eq!(blurred.len(), 64 * 64 * 4);
        let mid_idx = (32 * 64 + 32) * 4;
        assert!((80..=180).contains(&blurred[mid_idx]));
        assert_eq!(blurred[mid_idx + 3], 255);
    }

    #[test]
    fn cover_palette_extracts_vibrant_color_from_saturated_artwork() {
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for y in 0..16 {
            for x in 0..16 {
                let i = (y * 16 + x) * 4;
                if y < 8 {
                    rgba[i..i + 4].copy_from_slice(&[220, 40, 160, 255]); // Vibrant magenta top
                } else {
                    rgba[i..i + 4].copy_from_slice(&[25, 18, 42, 255]); // Deep indigo bottom
                }
            }
        }
        let pal = CoverPalette::extract_from_rgba(&rgba, 16, 16, 28.0);
        assert!(pal.vibrant_color.r > 150 && pal.vibrant_color.b > 100);
        assert!(!pal.is_light_top);
    }
}
