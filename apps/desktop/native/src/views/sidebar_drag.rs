//! iPhone SpringBoard-style elevated floating playlist card & recessed drop pocket rendered
//! during sidebar playlist hold-and-drag reordering.

use mizu::color::Color;
use mizu::geometry::{Corners, Rect};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::theme::ThemeTokens;
use mizu::widgets::card::draw_artwork;

use crate::covers::BUCKET_THUMB;
use crate::state::MusicApp;

/// Visual metadata of the sidebar playlist currently lifted during drag-and-drop.
pub struct LiftedPlaylistCard {
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    pub hue: u16,
}

/// Computes the smoothly displaced visual slot index (`0.0..len`) for a non-dragged sidebar row
/// so sibling playlists glide smoothly apart around the dragged card like iOS home screen icons.
#[inline]
pub fn displaced_row_slot(row_idx: usize, from_idx: usize, dest_smooth: f32) -> f32 {
    let compacted = if row_idx > from_idx {
        (row_idx - 1) as f32
    } else {
        row_idx as f32
    };
    let gap = (compacted - dest_smooth + 1.0).clamp(0.0, 1.0);
    compacted + gap
}

/// Renders the recessed empty drop pocket where the lifted playlist will snap upon release.
#[allow(clippy::too_many_arguments)]
pub fn draw_recessed_drop_pocket(
    scene: &mut SceneBuilder,
    sidebar_rect: Rect,
    list_rect: Rect,
    dest_smooth: f32,
    stride: f32,
    scroll_y: f32,
    lift: f32,
    tokens: &ThemeTokens,
) {
    let pocket_y = list_rect.y + dest_smooth * stride - scroll_y;
    let pocket_rect = Rect::new(sidebar_rect.x + 12.0, pocket_y + 1.0, sidebar_rect.width - 24.0, 42.0);
    if pocket_rect.bottom() < list_rect.y || pocket_rect.y > list_rect.bottom() {
        return;
    }
    let alpha = lift.clamp(0.0, 1.0);
    scene.rounded_rect(
        pocket_rect,
        tokens.shapes.corners_md(),
        Some(tokens.primary.with_alpha(0.09 * alpha).into()),
        Some(BorderStroke::new(tokens.primary.with_alpha(0.45 * alpha), 1.5)),
    );
}

/// Renders the dramatically lifted iPhone-style floating playlist card following the cursor Y
/// with a 4-layer soft drop shadow, scaled surface, luminous accent rim, and 6-dot drag grip.
#[allow(clippy::too_many_arguments)]
pub fn draw_lifted_playlist_card(
    app: &mut MusicApp,
    sidebar_rect: Rect,
    list_rect: Rect,
    card: &LiftedPlaylistCard,
    current_y: f32,
    grab_offset_y: f32,
    lift: f32,
    collapsed: bool,
    scene: &mut SceneBuilder,
    images: &mut ImageCache,
) {
    let tokens = app.tokens();
    let t = lift.clamp(0.0, 1.0);
    let base_w = (sidebar_rect.width - 20.0).max(40.0);
    let expand_x = 8.0 * t;
    let expand_y = 6.0 * t;
    let card_w = (base_w + expand_x).min(sidebar_rect.width - 8.0);
    let card_h = 44.0 + expand_y;
    let card_x = sidebar_rect.x + (sidebar_rect.width - card_w) * 0.5;
    let raw_y = current_y - grab_offset_y - expand_y * 0.5;
    let card_y = raw_y.clamp(list_rect.y - 6.0, (list_rect.bottom() - card_h + 6.0).max(list_rect.y - 6.0));
    let card_rect = Rect::new(card_x, card_y, card_w, card_h);
    let corners = Corners::all(12.0 + 2.0 * t);

    // 4-layer realistic SpringBoard elevation shadow underneath the lifted card.
    let shadow_layers: [(f32, f32, f32); 4] = [
        (3.0, 2.0, 0.36),
        (7.0, 4.0, 0.24),
        (12.0, 6.0, 0.14),
        (17.0, 9.0, 0.07),
    ];
    for (dy, spread, base_a) in shadow_layers {
        let s = spread * t;
        let off_y = dy * t;
        let sr = Rect::new(
            card_rect.x - s * 0.5,
            card_rect.y + off_y,
            card_rect.width + s,
            card_rect.height + s * 0.5,
        );
        scene.rounded_rect(
            sr,
            Corners::all(13.0 + s * 0.4),
            Some(Color::rgba(0, 0, 0, (255.0 * base_a * t).round() as u8).into()),
            None,
        );
    }

    // Elevated bright surface + crisp luminous accent border.
    let surface = if tokens.is_dark {
        tokens.surface_container_highest
    } else {
        tokens.surface_container_low
    };
    scene.rounded_rect(
        card_rect,
        corners,
        Some(surface.into()),
        Some(BorderStroke::new(tokens.primary.with_alpha(0.85 * t + 0.15), 1.5)),
    );

    let img_id = app.cover_for(images, card.cover_url.as_deref(), BUCKET_THUMB);
    let art_sz = 34.0 + 4.0 * t;
    if collapsed {
        let art = Rect::new(
            card_rect.x + (card_rect.width - art_sz) * 0.5,
            card_rect.y + (card_rect.height - art_sz) * 0.5,
            art_sz,
            art_sz,
        );
        draw_artwork(scene, art, tokens.shapes.corners_sm(), img_id, f32::from(card.hue), &tokens);
        return;
    }

    let art = Rect::new(
        card_rect.x + 8.0,
        card_rect.y + (card_rect.height - art_sz) * 0.5,
        art_sz,
        art_sz,
    );
    draw_artwork(scene, art, tokens.shapes.corners_sm(), img_id, f32::from(card.hue), &tokens);

    let grip_w = 22.0;
    let tx = art.right() + 10.0;
    let tw = (card_rect.right() - tx - grip_w - 6.0).max(20.0);
    let text_top = card_rect.y + (card_rect.height - 34.0) * 0.5;
    scene.text(
        Rect::new(tx, text_top, tw, 18.0),
        &card.title,
        tokens.text_style(13.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(tx, text_top + 18.0, tw, 16.0),
        &card.subtitle,
        tokens.text_style(11.0, FontWeight::Medium, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    // Subtle 6-dot tactile grip indicator on the right edge of the elevated card.
    let gx = card_rect.right() - 16.0;
    let gy = card_rect.center().y - 6.0;
    let dot_col = tokens.primary.with_alpha(0.75 * t);
    for row in 0..3 {
        for col in 0..2 {
            let dr = Rect::new(gx + col as f32 * 5.0, gy + row as f32 * 5.0, 2.4, 2.4);
            scene.rounded_rect(dr, Corners::FULL, Some(dot_col.into()), None);
        }
    }
}
