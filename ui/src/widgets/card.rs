//! Reusable borderless editorial media cards and full-bleed photographic Hero spotlight cards.

use crate::color::{Color, GradientStop, LinearGradient};
use crate::geometry::{Corners, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, WidgetId};
use crate::scene::{BorderStroke, FontWeight, ImageFit, ImageId, SceneBuilder, TextAlign, VerticalAlign};
use crate::theme::ThemeTokens;
use crate::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use crate::widgets::icons::{draw_icon, IconKind};
use crate::widgets::InteractionState;

/// Draws a deterministic warm tonal cover fallback gradient when artwork is still loading.
pub fn draw_artwork_fallback(
    scene: &mut SceneBuilder,
    rect: Rect,
    corners: Corners,
    hue: f32,
    tokens: &ThemeTokens,
) {
    let (top, bot) = if tokens.is_dark {
        let t = Color::from_hsv(hue, 0.42, 0.30);
        let b = Color::from_hsv(hue, 0.42, 0.16);
        (tokens.surface_container.mix(t, 0.55), tokens.surface_container_lowest.mix(b, 0.55))
    } else {
        let t = Color::from_hsv(hue, 0.28, 0.88);
        let b = Color::from_hsv(hue, 0.28, 0.78);
        (tokens.surface_container.mix(t, 0.45), tokens.surface_container_high.mix(b, 0.45))
    };
    let grad = LinearGradient::diagonal(vec![
        GradientStop::new(0.0, top),
        GradientStop::new(1.0, bot),
    ]);
    scene.rounded_rect(
        rect,
        corners,
        Some(grad.into()),
        Some(BorderStroke::new(tokens.on_surface.with_alpha(0.06), 1.0)),
    );
}

/// Draws a rounded or circular cover artwork slot, falling back cleanly when unloaded.
pub fn draw_artwork(
    scene: &mut SceneBuilder,
    rect: Rect,
    corners: Corners,
    image_id: Option<ImageId>,
    fallback_hue: f32,
    tokens: &ThemeTokens,
) {
    if let Some(id) = image_id {
        scene.image(rect, corners, id, ImageFit::Cover);
    } else {
        draw_artwork_fallback(scene, rect, corners, fallback_hue, tokens);
    }
}

/// Props for a borderless square/circular editorial [`draw_media_card`].
#[derive(Debug, Clone, Copy)]
pub struct MediaCardProps<'a> {
    pub card_id: WidgetId,
    pub play_id: WidgetId,
    pub rect: Rect,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub image_id: Option<ImageId>,
    pub fallback_hue: f32,
    pub circular: bool,
    pub offline: bool,
    pub hovered: bool,
    pub play_hovered: bool,
}

/// Renders a borderless editorial card (`width x width` cover + hover-only round Play FAB +
/// title & subtitle directly on the surface).
pub fn draw_media_card(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    props: MediaCardProps<'_>,
) {
    let art_size = props.rect.width;
    let art_rect = Rect::new(props.rect.x, props.rect.y, art_size, art_size);
    let art_corners = if props.circular {
        Corners::FULL
    } else {
        tokens.shapes.corners_lg()
    };

    hits.register(props.card_id, props.rect, HitKind::Interactive, PointerCursor::Pointer);
    draw_artwork(scene, art_rect, art_corners, props.image_id, props.fallback_hue, tokens);

    if props.offline {
        let badge_rect = Rect::new(art_rect.x + 9.0, art_rect.y + 9.0, 24.0, 24.0);
        scene.rounded_rect(badge_rect, Corners::FULL, Some(tokens.success.into()), None);
        draw_icon(
            scene,
            IconKind::Check,
            Rect::new(badge_rect.x + 5.0, badge_rect.y + 5.0, 14.0, 14.0),
            tokens.on_primary,
        );
    }

    if (props.hovered || props.play_hovered) && !props.circular {
        let fab_rect = Rect::new(art_rect.right() - 48.0, art_rect.bottom() - 48.0, 38.0, 38.0);
        draw_button(
            scene,
            hits,
            tokens,
            ButtonProps {
                id: props.play_id,
                rect: fab_rect,
                variant: ButtonVariant::PlayFab,
                icon: Some(IconKind::Play),
                icon_size: 16.0,
                label: None,
                badge_text: None,
                state: InteractionState {
                    hovered: props.play_hovered,
                    ..InteractionState::default()
                },
                icon_color_override: None,
                collapsed: false,
            },
        );
    }

    let align = if props.circular {
        TextAlign::Center
    } else {
        TextAlign::Start
    };
    let title_rect = Rect::new(props.rect.x, art_rect.bottom() + 8.0, props.rect.width, 20.0);
    scene.text(
        title_rect,
        props.title,
        tokens.text_style(14.0, FontWeight::Bold, tokens.on_surface),
        align,
        VerticalAlign::Center,
        1,
        true,
    );
    if !props.subtitle.is_empty() {
        let sub_rect = Rect::new(props.rect.x, title_rect.bottom() + 2.0, props.rect.width, 18.0);
        scene.text(
            sub_rect,
            props.subtitle,
            tokens.text_style(12.0, FontWeight::Medium, tokens.on_surface_variant),
            align,
            VerticalAlign::Center,
            1,
            true,
        );
    }
}

/// Props for the full-bleed photographic Home [`draw_hero_card`].
#[derive(Debug, Clone, Copy)]
pub struct HeroCardProps<'a> {
    pub open_id: WidgetId,
    pub play_id: WidgetId,
    pub shuffle_id: WidgetId,
    pub dot_id_prefix: &'a str,
    pub rect: Rect,
    pub kicker: &'a str,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub listen_cta: &'a str,
    pub image_id: Option<ImageId>,
    pub fallback_hue: f32,
    pub slide_count: usize,
    pub active_slide: usize,
    pub play_hovered: bool,
    pub shuffle_hovered: bool,
}

/// Draws the rounded `28px` full-bleed Hero spotlight card with cinematic dark readability scrim,
/// primary Listen CTA, frosted Shuffle button, and pagination dots.
pub fn draw_hero_card(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    props: HeroCardProps<'_>,
) {
    let r = props.rect;
    let corners = tokens.shapes.corners_xl();

    hits.register(props.open_id, r, HitKind::Interactive, PointerCursor::Pointer);

    scene.with_clip(r, corners, |scene| {
        draw_artwork(scene, r, corners, props.image_id, props.fallback_hue, tokens);

        let dark = Color::from_hex(0x161210);
        let vert = LinearGradient::vertical(vec![
            GradientStop::new(0.00, dark.with_alpha(0.10)),
            GradientStop::new(0.36, dark.with_alpha(0.24)),
            GradientStop::new(0.65, dark.with_alpha(0.64)),
            GradientStop::new(1.00, dark.with_alpha(0.90)),
        ]);
        scene.fill_rect(r, vert);

        let left_scrim = LinearGradient::horizontal(vec![
            GradientStop::new(0.00, dark.with_alpha(0.42)),
            GradientStop::new(0.55, dark.with_alpha(0.16)),
            GradientStop::new(1.00, dark.with_alpha(0.0)),
        ]);
        scene.fill_rect(Rect::new(r.x, r.y, r.width * 0.72, r.height), left_scrim);
    });

    scene.rounded_rect(
        r,
        corners,
        None,
        Some(BorderStroke::new(Color::WHITE.with_alpha(0.08), 1.0)),
    );

    let pad_x = 28.0;
    let pad_b = 24.0;
    let cta_y = r.bottom() - pad_b - 42.0;

    let play_rect = Rect::new(r.x + pad_x, cta_y, 124.0, 42.0);
    draw_button(
        scene,
        hits,
        tokens,
        ButtonProps::filled_cta(
            props.play_id,
            play_rect,
            Some(IconKind::Play),
            props.listen_cta,
            InteractionState {
                hovered: props.play_hovered,
                ..InteractionState::default()
            },
        ),
    );

    let shuf_rect = Rect::new(play_rect.right() + 10.0, cta_y, 42.0, 42.0);
    draw_button(
        scene,
        hits,
        tokens,
        ButtonProps {
            id: props.shuffle_id,
            rect: shuf_rect,
            variant: ButtonVariant::Frosted,
            icon: Some(IconKind::Shuffle),
            icon_size: 16.0,
            label: None,
            badge_text: None,
            state: InteractionState {
                hovered: props.shuffle_hovered,
                ..InteractionState::default()
            },
            icon_color_override: Some(Color::WHITE),
            collapsed: false,
        },
    );

    let text_w = (r.width - pad_x * 2.0 - 96.0).max(120.0);
    let sub_h = if props.subtitle.is_empty() { 0.0 } else { 24.0 };
    let title_h = 44.0;
    let title_y = cta_y - 12.0 - sub_h - title_h;

    scene.text(
        Rect::new(r.x + pad_x, title_y - 20.0, text_w, 18.0),
        props.kicker,
        tokens.text_style(11.0, FontWeight::Bold, Color::WHITE.with_alpha(0.84)),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(r.x + pad_x, title_y, text_w, title_h),
        props.title,
        tokens.text_style(30.0, FontWeight::Bold, Color::WHITE),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    if !props.subtitle.is_empty() {
        scene.text(
            Rect::new(r.x + pad_x, title_y + title_h, text_w, 22.0),
            props.subtitle,
            tokens.text_style(13.5, FontWeight::Medium, Color::WHITE.with_alpha(0.86)),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
    }

    if props.slide_count > 1 {
        let mut dots_w = 0.0f32;
        for i in 0..props.slide_count {
            dots_w += if i == props.active_slide { 20.0 } else { 6.0 };
            if i + 1 < props.slide_count {
                dots_w += 6.0;
            }
        }
        let mut dx = r.right() - pad_x - dots_w;
        let dy = r.bottom() - pad_b - 10.0;
        for i in 0..props.slide_count {
            let active = i == props.active_slide;
            let dw = if active { 20.0 } else { 6.0 };
            let dot_rect = Rect::new(dx, dy, dw, 6.0);
            let hit_rect = Rect::new(dx - 3.0, dy - 6.0, dw + 6.0, 18.0);
            hits.register(
                WidgetId::indexed(props.dot_id_prefix, i),
                hit_rect,
                HitKind::Interactive,
                PointerCursor::Pointer,
            );
            scene.rounded_rect(
                dot_rect,
                Corners::FULL,
                Some(Color::WHITE.with_alpha(if active { 1.0 } else { 0.42 }).into()),
                None,
            );
            dx += dw + 6.0;
        }
    }
}
