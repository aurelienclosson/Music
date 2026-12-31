//! Reusable scrollable viewport helper and borderless editorial track rows.

use crate::geometry::{Corners, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, ScrollOffset, WidgetId};
use crate::scene::{FontWeight, ImageId, SceneBuilder, TextAlign, VerticalAlign};
use crate::theme::ThemeTokens;
use crate::widgets::button::{draw_button, ButtonProps};
use crate::widgets::card::draw_artwork;
use crate::widgets::icons::{draw_icon, draw_playing_bars, IconKind};
use crate::widgets::InteractionState;

/// Draws a subtle thin vertical scrollbar thumb when content exceeds the viewport.
pub fn draw_vertical_scrollbar(
    scene: &mut SceneBuilder,
    viewport: Rect,
    scroll: ScrollOffset,
    tokens: &ThemeTokens,
) {
    if scroll.max_y() <= 1.0 || viewport.height <= 20.0 {
        return;
    }
    let ratio = (viewport.height / scroll.content_height.max(1.0)).clamp(0.08, 1.0);
    let thumb_h = (viewport.height * ratio).max(28.0);
    let travel = (viewport.height - thumb_h - 8.0).max(0.0);
    let frac = (scroll.y / scroll.max_y()).clamp(0.0, 1.0);
    let thumb_rect = Rect::new(viewport.right() - 7.0, viewport.y + 4.0 + travel * frac, 4.0, thumb_h);
    scene.rounded_rect(
        thumb_rect,
        Corners::FULL,
        Some(tokens.on_surface_variant.with_alpha(0.28).into()),
        None,
    );
}

/// Computes the visible `[start..end)` item index range for a uniform-height virtualized list.
pub fn visible_item_range(
    scroll_y: f32,
    viewport_height: f32,
    item_stride: f32,
    total_items: usize,
) -> std::ops::Range<usize> {
    if total_items == 0 || item_stride <= 0.0 || viewport_height <= 0.0 {
        return 0..0;
    }
    let first = ((scroll_y / item_stride).floor().max(0.0) as usize).saturating_sub(1);
    let last = (((scroll_y + viewport_height) / item_stride).ceil().max(0.0) as usize + 1)
        .min(total_items);
    first.min(last)..last
}

/// Props for a borderless editorial [`draw_track_row`].
#[derive(Debug, Clone, Copy)]
pub struct TrackRowProps<'a> {
    pub row_id: WidgetId,
    pub like_id: WidgetId,
    pub more_id: Option<WidgetId>,
    pub artist_link_id: Option<WidgetId>,
    pub album_link_id: Option<WidgetId>,
    pub rect: Rect,
    pub cover_size: f32,
    pub rank: Option<usize>,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a str>,
    pub duration_label: Option<&'a str>,
    pub image_id: Option<ImageId>,
    pub fallback_hue: f32,
    pub is_current: bool,
    pub is_playing: bool,
    pub wave_phase: f32,
    pub liked: bool,
    pub downloaded: bool,
    pub hovered: bool,
    pub like_hovered: bool,
    pub more_hovered: bool,
    pub artist_hovered: bool,
    pub album_hovered: bool,
}

/// Renders a borderless editorial track row with cover thumbnail, playing bars, ellipsis-truncated
/// title/artist/album, like toggle, and optional duration column.
pub fn draw_track_row(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    props: TrackRowProps<'_>,
) {
    let r = props.rect;
    if r.is_empty() {
        return;
    }

    let row_hot = props.hovered || props.artist_hovered || props.album_hovered;
    let bg = if props.is_current {
        Some(tokens.secondary_container.with_alpha(if tokens.is_dark { 0.85 } else { 0.92 }))
    } else if row_hot {
        Some(tokens.hover_overlay())
    } else {
        None
    };
    if let Some(fill) = bg {
        scene.rounded_rect(r, tokens.shapes.corners_md(), Some(fill.into()), None);
    }
    hits.register(props.row_id, r, HitKind::Interactive, PointerCursor::Pointer);

    let title_ink = if props.is_current {
        tokens.on_secondary_container
    } else {
        tokens.on_surface
    };
    let sub_ink = if props.is_current {
        tokens.on_secondary_container.with_alpha(0.86)
    } else {
        tokens.on_surface_variant
    };

    let mut x = r.x + 10.0;
    if let Some(rank) = props.rank {
        let rank_rect = Rect::new(x, r.y, 26.0, r.height);
        if props.is_current {
            draw_playing_bars(
                scene,
                Rect::new(x + 5.0, r.y + (r.height - 14.0) * 0.5, 14.0, 14.0),
                props.wave_phase,
                props.is_playing,
                tokens.primary,
            );
        } else {
            scene.text(
                rank_rect,
                format!("{rank}"),
                tokens.text_style(12.5, FontWeight::Medium, tokens.on_surface_variant),
                TextAlign::Center,
                VerticalAlign::Center,
                1,
                false,
            );
        }
        x += 32.0;
    }

    let art_rect = Rect::new(
        x,
        r.y + (r.height - props.cover_size) * 0.5,
        props.cover_size,
        props.cover_size,
    );
    draw_artwork(
        scene,
        art_rect,
        if props.cover_size <= 40.0 {
            tokens.shapes.corners_sm()
        } else {
            tokens.shapes.corners_md()
        },
        props.image_id,
        props.fallback_hue,
        tokens,
    );
    x = art_rect.right() + 12.0;

    // Trailing actions (`···` overflow + duration + like button).
    let mut right_edge = r.right() - 8.0;
    if let Some(more_id) = props.more_id {
        let more_rect = Rect::new(right_edge - 28.0, r.y + (r.height - 28.0) * 0.5, 28.0, 28.0);
        draw_button(
            scene,
            hits,
            tokens,
            ButtonProps {
                id: more_id,
                rect: more_rect,
                variant: crate::widgets::button::ButtonVariant::IconCircle,
                icon: Some(IconKind::MoreVert),
                icon_size: 15.0,
                label: None,
                badge_text: None,
                state: InteractionState {
                    hovered: props.more_hovered,
                    ..InteractionState::default()
                },
                icon_color_override: Some(if props.hovered || props.more_hovered {
                    tokens.on_surface
                } else {
                    sub_ink.with_alpha(0.72)
                }),
                collapsed: false,
            },
        );
        right_edge = more_rect.x - 4.0;
    }
    if let Some(dur) = props.duration_label {
        let dur_w = 44.0;
        scene.text(
            Rect::new(right_edge - dur_w, r.y, dur_w, r.height),
            dur,
            tokens.text_style(12.0, FontWeight::Medium, sub_ink),
            TextAlign::End,
            VerticalAlign::Center,
            1,
            false,
        );
        right_edge -= dur_w + 6.0;
    }

    let like_rect = Rect::new(right_edge - 30.0, r.y + (r.height - 30.0) * 0.5, 30.0, 30.0);
    draw_button(
        scene,
        hits,
        tokens,
        ButtonProps {
            id: props.like_id,
            rect: like_rect,
            variant: crate::widgets::button::ButtonVariant::IconCircle,
            icon: Some(if props.liked {
                IconKind::HeartFilled
            } else {
                IconKind::HeartOutline
            }),
            icon_size: 15.0,
            label: None,
            badge_text: None,
            state: InteractionState {
                hovered: props.like_hovered,
                ..InteractionState::default()
            },
            icon_color_override: Some(if props.liked { tokens.primary } else { sub_ink }),
            collapsed: false,
        },
    );
    right_edge = like_rect.x - 8.0;

    // Optional album column in wide table layouts (clickable when `album_link_id` is bound).
    if let Some(album) = props.album.filter(|a| !a.is_empty()) {
        let avail = right_edge - x;
        if avail > 360.0 {
            let album_w = (avail * 0.34).clamp(110.0, 240.0);
            let album_rect = Rect::new(right_edge - album_w, r.y, album_w, r.height);
            if let Some(aid) = props.album_link_id {
                let hit_w = ((album.chars().count() as f32 * 7.2) + 6.0).min(album_w);
                hits.register(
                    aid,
                    Rect::new(album_rect.x, r.center().y - 11.0, hit_w, 22.0),
                    HitKind::Interactive,
                    PointerCursor::Pointer,
                );
            }
            scene.text(
                album_rect,
                album,
                tokens.text_style(
                    12.5,
                    FontWeight::Regular,
                    if props.album_hovered { tokens.primary } else { sub_ink },
                ),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
            right_edge -= album_w + 14.0;
        }
    }

    let text_w = (right_edge - x).max(24.0);
    let mid_y = r.center().y;
    let mut title_x = x;
    let mut title_w = text_w;
    if props.is_current && props.rank.is_none() {
        draw_playing_bars(
            scene,
            Rect::new(x, mid_y - 16.0, 14.0, 14.0),
            props.wave_phase,
            props.is_playing,
            tokens.primary,
        );
        title_x += 20.0;
        title_w = (title_w - 20.0).max(16.0);
    }

    scene.text(
        Rect::new(title_x, mid_y - 19.0, title_w, 20.0),
        props.title,
        tokens.text_style(
            13.5,
            if props.is_current {
                FontWeight::Bold
            } else {
                FontWeight::SemiBold
            },
            title_ink,
        ),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    let mut sub_x = x;
    let mut sub_w = text_w;
    if props.downloaded {
        let dl_dot = Rect::new(x, mid_y + 3.0, 14.0, 14.0);
        scene.rounded_rect(dl_dot, Corners::FULL, Some(tokens.success.into()), None);
        draw_icon(
            scene,
            IconKind::Check,
            Rect::new(dl_dot.x + 2.5, dl_dot.y + 2.5, 9.0, 9.0),
            tokens.on_primary,
        );
        sub_x += 19.0;
        sub_w = (sub_w - 19.0).max(16.0);
    }
    let artist_rect = Rect::new(sub_x, mid_y + 1.0, sub_w, 18.0);
    if let Some(art_id) = props.artist_link_id {
        if !props.artist.trim().is_empty() {
            let hit_w = ((props.artist.chars().count() as f32 * 6.9) + 6.0).clamp(24.0, sub_w);
            hits.register(
                art_id,
                Rect::new(artist_rect.x, artist_rect.y, hit_w, artist_rect.height),
                HitKind::Interactive,
                PointerCursor::Pointer,
            );
        }
    }
    scene.text(
        artist_rect,
        props.artist,
        tokens.text_style(
            12.0,
            FontWeight::Medium,
            if props.artist_hovered { tokens.primary } else { sub_ink },
        ),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_item_range_culls_offscreen_rows_safely() {
        assert_eq!(visible_item_range(0.0, 400.0, 56.0, 200), 0..9);
        assert_eq!(visible_item_range(560.0, 400.0, 56.0, 200), 9..19);
        assert_eq!(visible_item_range(0.0, 400.0, 56.0, 0), 0..0);
    }
}
