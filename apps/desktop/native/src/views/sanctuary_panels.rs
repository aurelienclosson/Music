//! Right-hand Sanctuary Lyrics & Queue panes (`draw_sanctuary_lyrics`, `draw_sanctuary_queue`).

use mizu::geometry::{Corners, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, WidgetId};
use mizu::scene::{FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::IconKind;
use mizu::widgets::list::{draw_vertical_scrollbar, visible_item_range};
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_THUMB;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{active_lyric_state, format_duration};
use crate::state::MusicApp;

fn panel_btn_state(app: &MusicApp, id: WidgetId) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active: false,
        disabled: false,
    }
}

/// Renders centered auto-scrolling synchronized lyrics with `• • •` interlude dots and seek lines.
pub fn draw_sanctuary_lyrics(
    app: &mut MusicApp,
    panel: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let lines = app.audio.active_lyrics.lines.clone();
    if lines.is_empty() {
        scene.text(
            panel,
            s.lyrics_none,
            tokens.text_style(16.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            3,
            false,
        );
        return;
    }

    let (active_idx, interlude) =
        active_lyric_state(&app.audio.active_lyrics, app.audio.position_secs);
    let stride = 54.0;
    let lead_pad = panel.height * 0.34;
    let total_h = lead_pad + lines.len() as f32 * stride + panel.height * 0.4;

    let scroll_y = if let Some(idx) = active_idx {
        let target = (lead_pad + idx as f32 * stride - panel.height * 0.38).max(0.0);
        app.lyrics_scroll_smooth.set_target(target);
        let cur = app.lyrics_scroll_smooth.value();
        let _ = scrolls.set_bounds(
            ids::SANCTUARY_SCROLL,
            panel.size(),
            Size::new(panel.width, total_h),
        );
        cur
    } else {
        scrolls
            .set_bounds(
                ids::SANCTUARY_SCROLL,
                panel.size(),
                Size::new(panel.width, total_h),
            )
            .y
    };

    hits.push_clip(panel);
    scene.with_clip(panel, Corners::ZERO, |scene| {
        if interlude {
            scene.text(
                Rect::new(panel.x, panel.y + 8.0, panel.width, 24.0),
                "\u{2022}   \u{2022}   \u{2022}",
                tokens.text_style(18.0, FontWeight::Bold, tokens.primary),
                TextAlign::Center,
                VerticalAlign::Center,
                1,
                false,
            );
        }

        for (idx, line) in lines.iter().enumerate() {
            let ly = panel.y + lead_pad + idx as f32 * stride - scroll_y;
            if ly + stride < panel.y - 20.0 || ly > panel.bottom() + 20.0 {
                continue;
            }
            let lrect = Rect::new(panel.x + 24.0, ly, (panel.width - 48.0).max(80.0), stride);
            let is_active = active_idx == Some(idx);
            let is_past = active_idx.is_some_and(|a| idx < a);
            let color = if is_active {
                tokens.on_surface
            } else if is_past {
                tokens.on_surface_variant.with_alpha(0.45)
            } else {
                tokens.on_surface_variant.with_alpha(0.75)
            };
            if let Some(ms) = line.start_ms {
                let lid = ids::lyric_line_id(idx);
                hits.register(lid, lrect, HitKind::Interactive, PointerCursor::Pointer);
                actions.bind(lid, UiAction::SeekToSecs(ms as f64 / 1000.0));
            }
            let text_str = if line.text.trim().is_empty() {
                "\u{2022}  \u{2022}  \u{2022}"
            } else {
                line.text.as_str()
            };
            scene.text(
                lrect,
                text_str,
                tokens.text_style(
                    if is_active { 23.0 } else { 17.5 },
                    if is_active {
                        FontWeight::Bold
                    } else {
                        FontWeight::Medium
                    },
                    color,
                ),
                TextAlign::Center,
                VerticalAlign::Center,
                2,
                true,
            );
        }
    });
    hits.pop_clip();
}

/// Renders the live Sanctuary Queue pane with eyebrow heading, clear CTA, and scrollable rows.
pub fn draw_sanctuary_queue(
    app: &mut MusicApp,
    panel: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    if app.audio.queue.is_empty() {
        scene.text(
            panel,
            s.queue_empty,
            tokens.text_style(14.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            2,
            false,
        );
        return;
    }

    let hdr_h = 34.0;
    scene.text(
        Rect::new(panel.x, panel.y, panel.width - 120.0, hdr_h),
        s.queue_heading_upper,
        tokens.text_style(11.5, FontWeight::Bold, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    if app.audio.queue.len() > 1 {
        let clear_rect = Rect::new(panel.right() - 108.0, panel.y + 2.0, 104.0, 30.0);
        actions.bind(ids::QUEUE_CLEAR, UiAction::ClearQueue);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::QUEUE_CLEAR,
                rect: clear_rect,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::Trash),
                icon_size: 13.0,
                label: Some(s.queue_clear_cta),
                badge_text: None,
                state: panel_btn_state(app, ids::QUEUE_CLEAR),
                icon_color_override: None,
                collapsed: false,
            },
        );
    }

    let list = Rect::new(
        panel.x,
        panel.y + hdr_h + 8.0,
        panel.width,
        (panel.height - hdr_h - 8.0).max(40.0),
    );
    let stride = 58.0;
    let total_h = app.audio.queue.len() as f32 * stride + 20.0;
    let scroll = scrolls.set_bounds(
        ids::SANCTUARY_SCROLL,
        list.size(),
        Size::new(list.width, total_h),
    );
    let visible = visible_item_range(scroll.y, list.height, stride, app.audio.queue.len());
    let cur_idx = app.audio.current_index;
    let rows: Vec<_> = visible.map(|i| (i, app.audio.queue[i].clone())).collect();

    hits.push_clip(list);
    scene.with_clip(list, Corners::ZERO, |scene| {
        for (idx, trk) in rows {
            let ry = list.y + idx as f32 * stride - scroll.y;
            let row_rect = Rect::new(list.x, ry, list.width - 14.0, 54.0);
            let wid = WidgetId::indexed("sanc_q", idx);
            let is_cur = idx == cur_idx;
            if is_cur {
                scene.rounded_rect(
                    row_rect,
                    tokens.shapes.corners_md(),
                    Some(tokens.secondary_container.into()),
                    None,
                );
            } else if app.hovered == Some(wid) {
                scene.rounded_rect(
                    row_rect,
                    tokens.shapes.corners_md(),
                    Some(tokens.hover_overlay().into()),
                    None,
                );
            }
            hits.register(wid, row_rect, HitKind::Interactive, PointerCursor::Pointer);
            actions.bind(wid, UiAction::SelectQueueIndex(idx));

            let art = Rect::new(row_rect.x + 8.0, row_rect.y + 7.0, 40.0, 40.0);
            let img = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
            draw_artwork(
                scene,
                art,
                tokens.shapes.corners_sm(),
                img,
                f32::from(trk.hue),
                &tokens,
            );

            let tx = art.right() + 12.0;
            let tw = (row_rect.right() - tx - 54.0).max(60.0);
            scene.text(
                Rect::new(tx, row_rect.y + 7.0, tw, 20.0),
                &trk.title,
                tokens.text_style(
                    13.5,
                    FontWeight::SemiBold,
                    if is_cur {
                        tokens.primary
                    } else {
                        tokens.on_surface
                    },
                ),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
            scene.text(
                Rect::new(tx, row_rect.y + 28.0, tw, 18.0),
                &trk.artist,
                tokens.text_style(12.0, FontWeight::Regular, tokens.on_surface_variant),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
            if trk.duration_secs > 0 {
                scene.text(
                    Rect::new(row_rect.right() - 48.0, row_rect.y, 40.0, row_rect.height),
                    format_duration(trk.duration_secs),
                    tokens.text_style(11.5, FontWeight::Regular, tokens.on_surface_variant),
                    TextAlign::End,
                    VerticalAlign::Center,
                    1,
                    false,
                );
            }
        }
        draw_vertical_scrollbar(scene, list, scroll, &tokens);
    });
    hits.pop_clip();
}
