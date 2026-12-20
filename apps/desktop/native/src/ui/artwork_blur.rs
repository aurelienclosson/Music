//! CPU blur helpers for the soft cover light behind the Expanded Player (`src/ui/artwork_blur.rs`).

use image::imageops::FilterType;

/// Fast 3-pass separable box blur approximating a Gaussian soft aura on a `64x64` RGBA buffer.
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

/// Upscales the blurred aura to `out_edge` with a Gaussian filter, blurs again, and adds a tiny
/// ordered dither so large dark gradients never band.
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
}
