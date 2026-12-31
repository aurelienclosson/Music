//! Apple Music iOS 26.4-style aspect-adapted, HD-upscaled immersive hero banner shared by
//! Playlist, Album, Liked Songs, Downloads, and Artist detail pages.

use mizu::color::{Color, GradientStop, LinearGradient, RadialGradient};
use mizu::geometry::{Corners, Rect};
use mizu::scene::{ImageCache, ImageFit, SceneBuilder};
use mizu::widgets::card::draw_artwork;

use crate::covers::BUCKET_BANNER;
use crate::state::MusicApp;

/// Renders an iOS 26.4-style aspect-adapted, HD-upscaled immersive hero banner whose framing
/// adapts to the image's natural aspect ratio (full-bleed widescreen for `16:9` artist banners,
/// balanced portrait/square framing for `1:1` covers without zooming into one corner) and melts
/// seamlessly into the full-page cover-colored atmospheric canvas with zero hard edges.
#[allow(clippy::too_many_arguments)]
pub fn draw_immersive_banner(
    app: &mut MusicApp,
    banner_rect: Rect,
    scroll_y: f32,
    cover_url: Option<&str>,
    fallback_hue: u16,
    wide_artist: bool,
    scene: &mut SceneBuilder,
    images: &mut ImageCache,
) {
    let tokens = app.tokens();
    let banner_img = app.cover_for(images, cover_url, BUCKET_BANNER);
    let palette = app.sanctuary_palette(cover_url, fallback_hue);
    let canvas_base = if tokens.is_dark { palette.dark_canvas } else { palette.light_canvas };

    let img_aspect = banner_img
        .and_then(|id| images.dimensions(id))
        .map(|(iw, ih)| iw as f32 / ih.max(1) as f32)
        .unwrap_or(if wide_artist { 1.78 } else { 1.0 });

    scene.with_clip(banner_rect, Corners::ZERO, |scene| {
        let w = banner_rect.width;
        let h = banner_rect.height;
        let orb = |scene: &mut SceneBuilder, cx: f32, cy: f32, rad: f32, c: Color| {
            let r = Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0);
            scene.rounded_rect(
                r,
                Corners::FULL,
                Some(
                    RadialGradient::centered(vec![
                        GradientStop::new(0.0, c),
                        GradientStop::new(0.48, c.multiply_alpha(0.50)),
                        GradientStop::new(1.0, c.with_alpha(0.0)),
                    ])
                    .into(),
                ),
                None,
            );
        };
        let a_main = if tokens.is_dark { 0.34 } else { 0.22 };
        let a_sec = if tokens.is_dark { 0.26 } else { 0.16 };
        orb(
            scene,
            banner_rect.x + w * 0.18,
            banner_rect.y + h * 0.30,
            w.max(h) * 0.56,
            palette.vibrant_color.with_alpha(a_main),
        );
        orb(
            scene,
            banner_rect.x + w * 0.72,
            banner_rect.y + h * 0.22,
            w.max(h) * 0.52,
            palette.top_color.with_alpha(a_sec),
        );

        let is_wide_source = img_aspect >= 1.42;
        let art_w = if is_wide_source {
            (w * 0.86).max(380.0).min(w)
        } else {
            (h * img_aspect * 1.42).clamp(h * 1.10, w * 0.62).min(w)
        };
        let parallax = (scroll_y * 0.18).clamp(0.0, 56.0);
        let art_rect = Rect::new(
            banner_rect.right() - art_w,
            banner_rect.y + parallax * 0.45,
            art_w,
            (h - parallax * 0.45).max(1.0),
        );
        let h_mask = if is_wide_source {
            LinearGradient::horizontal(vec![
                GradientStop::new(0.00, Color::rgba(0, 0, 0, 0)),
                GradientStop::new(0.16, Color::rgba(0, 0, 0, 72)),
                GradientStop::new(0.42, Color::rgba(0, 0, 0, 215)),
                GradientStop::new(0.75, Color::rgba(0, 0, 0, 250)),
                GradientStop::new(1.00, Color::rgba(0, 0, 0, 236)),
            ])
        } else {
            LinearGradient::horizontal(vec![
                GradientStop::new(0.00, Color::rgba(0, 0, 0, 0)),
                GradientStop::new(0.22, Color::rgba(0, 0, 0, 96)),
                GradientStop::new(0.48, Color::rgba(0, 0, 0, 224)),
                GradientStop::new(0.84, Color::rgba(0, 0, 0, 248)),
                GradientStop::new(1.00, Color::rgba(0, 0, 0, 172)),
            ])
        };
        let v_mask = LinearGradient::vertical(vec![
            GradientStop::new(0.00, Color::rgba(0, 0, 0, 185)),
            GradientStop::new(0.09, Color::rgba(0, 0, 0, 255)),
            GradientStop::new(0.56, Color::rgba(0, 0, 0, 242)),
            GradientStop::new(0.82, Color::rgba(0, 0, 0, 118)),
            GradientStop::new(1.00, Color::rgba(0, 0, 0, 0)),
        ]);
        scene.with_alpha_mask(art_rect, h_mask, |scene| {
            scene.with_alpha_mask(art_rect, v_mask, |scene| {
                if let Some(img_id) = banner_img {
                    scene.image(art_rect, Corners::ZERO, img_id, ImageFit::Cover);
                } else {
                    draw_artwork(scene, art_rect, Corners::ZERO, None, f32::from(fallback_hue), &tokens);
                }
            });
        });

        scene.fill_rect(
            banner_rect,
            LinearGradient::vertical(vec![
                GradientStop::new(0.00, canvas_base.with_alpha(0.16)),
                GradientStop::new(0.56, canvas_base.with_alpha(0.22)),
                GradientStop::new(0.86, canvas_base.with_alpha(0.68)),
                GradientStop::new(1.00, canvas_base.with_alpha(0.95)),
            ]),
        );
        scene.fill_rect(
            banner_rect,
            LinearGradient::horizontal(vec![
                GradientStop::new(0.00, canvas_base.with_alpha(0.46)),
                GradientStop::new(0.46, canvas_base.with_alpha(0.14)),
                GradientStop::new(1.00, canvas_base.with_alpha(0.0)),
            ]),
        );
    });
}
