//! Real rounded corners for artwork (`src/ui/rounded.rs`).
//!
//! `iced` 0.13 cannot clip images to a rounded shape, so covers are pre-masked once at decode time
//! (anti-aliased alpha corners, circles for avatars) and wide banners get a corner mask painted in
//! the surrounding surface color.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Program};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};
use image::{imageops::FilterType, DynamicImage};

/// Multiplies the alpha channel of an RGBA8 buffer by an anti-aliased rounded-rectangle mask.
pub fn round_corners_rgba(rgba: &mut [u8], width: u32, height: u32, radius: f32) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let r = radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    if r < 0.5 {
        return;
    }
    let reach = r.ceil() as usize;
    for y in 0..h {
        let in_top = y < reach;
        let in_bottom = y >= h.saturating_sub(reach);
        if !in_top && !in_bottom {
            continue;
        }
        for x in (0..reach.min(w)).chain(w.saturating_sub(reach)..w) {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cx = if px < r {
                r
            } else if px > w as f32 - r {
                w as f32 - r
            } else {
                continue;
            };
            let cy = if py < r {
                r
            } else if py > h as f32 - r {
                h as f32 - r
            } else {
                continue;
            };
            let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let coverage = (r - dist + 0.5).clamp(0.0, 1.0);
            let a = &mut rgba[(y * w + x) * 4 + 3];
            *a = (f32::from(*a) * coverage).round() as u8;
        }
    }
}

/// Center-crops `img` to a square, first trimming black letterbox bars (video thumbnails).
pub fn square_crop(img: &DynamicImage) -> DynamicImage {
    let (mut x0, mut y0, mut w, mut h) = (0u32, 0u32, img.width(), img.height());
    if w > 8 && h > 8 && w != h {
        // Trim near-black rows at the top and bottom (letterboxed 16:9 inside 4:3).
        let luma = img.to_luma8();
        let row_dark = |y: u32| (0..w).step_by(4).all(|x| luma.get_pixel(x, y).0[0] < 18);
        while h > w / 2 && row_dark(y0) && row_dark(y0 + h - 1) {
            y0 += 1;
            h -= 2;
        }
    }
    if w > h {
        x0 += (w - h) / 2;
        w = h;
    } else if h > w {
        y0 += (h - w) / 2;
        h = w;
    }
    img.crop_imm(x0, y0, w, h)
}

/// Produces a square RGBA variant of `edge` pixels with corners rounded at `radius_frac * edge`
/// (`circle = true` yields a perfect circle for avatars).
pub fn square_variant(square: &DynamicImage, edge: u32, radius_frac: f32, circle: bool) -> Vec<u8> {
    let mut rgba = square
        .resize_exact(edge, edge, FilterType::Triangle)
        .to_rgba8()
        .into_raw();
    let radius = if circle {
        edge as f32 * 0.5
    } else {
        edge as f32 * radius_frac
    };
    round_corners_rgba(&mut rgba, edge, edge, radius);
    rgba
}

/// Paints the four outer corners of a rounded rectangle in `color`, hiding square image corners
/// of full-bleed banners sitting on a solid surface.
#[derive(Debug, Clone, Copy)]
pub struct CornerMask {
    pub radius: f32,
    pub color: Color,
}

impl<Message> Program<Message> for CornerMask {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let r = self.radius.min(w * 0.5).min(h * 0.5);
        if r <= 0.0 {
            return vec![frame.into_geometry()];
        }
        // Corner = (outer corner point, arc center, start angle).
        let corners = [
            (Point::ORIGIN, Point::new(r, r), std::f32::consts::PI),
            (Point::new(w, 0.0), Point::new(w - r, r), -std::f32::consts::FRAC_PI_2),
            (Point::new(w, h), Point::new(w - r, h - r), 0.0),
            (Point::new(0.0, h), Point::new(r, h - r), std::f32::consts::FRAC_PI_2),
        ];
        for (outer, center, start) in corners {
            let path = Path::new(|b| {
                b.move_to(outer);
                b.line_to(Point::new(
                    center.x + r * start.cos(),
                    center.y + r * start.sin(),
                ));
                b.arc(canvas::path::Arc {
                    center,
                    radius: r,
                    start_angle: iced::Radians(start),
                    end_angle: iced::Radians(start + std::f32::consts::FRAC_PI_2),
                });
                b.close();
            });
            frame.fill(&path, self.color);
        }
        vec![frame.into_geometry()]
    }
}

/// Full-size corner mask layer for a `stack!`.
pub fn corner_mask<'a, Message: 'a>(radius: f32, color: Color) -> Element<'a, Message> {
    Canvas::new(CornerMask { radius, color })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_mask_clears_corners_and_keeps_the_center() {
        let edge = 64u32;
        let mut rgba = vec![255u8; (edge * edge * 4) as usize];
        round_corners_rgba(&mut rgba, edge, edge, 16.0);
        let alpha = |x: u32, y: u32| rgba[((y * edge + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(edge - 1, edge - 1), 0);
        assert_eq!(alpha(32, 32), 255);
        assert_eq!(alpha(32, 0), 255);
        // Anti-aliased edge: some pixel along the diagonal is partially transparent.
        assert!((0..16).any(|i| (1..255).contains(&alpha(i, i))));
    }

    #[test]
    fn square_crop_trims_letterbox_bars_before_cropping() {
        let mut img = image::RgbaImage::from_pixel(480, 360, image::Rgba([200, 120, 60, 255]));
        for y in (0..45).chain(315..360) {
            for x in 0..480 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        let out = square_crop(&DynamicImage::ImageRgba8(img));
        assert_eq!(out.width(), out.height());
        assert_eq!(out.width(), 270);
        let px = out.to_rgba8().get_pixel(0, 0).0;
        assert_eq!(px, [200, 120, 60, 255]);
    }

    #[test]
    fn circle_variant_is_transparent_outside_the_circle() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            100,
            100,
            image::Rgba([10, 20, 30, 255]),
        ));
        let rgba = square_variant(&img, 40, 0.0, true);
        assert_eq!(rgba[3], 0);
        assert_eq!(rgba[((20 * 40 + 20) * 4 + 3) as usize], 255);
    }
}
