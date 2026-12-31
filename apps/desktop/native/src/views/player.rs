//! Floating `84px` Espresso/Crema `PlayerBar` (with cover-click & Expand-button Sanctuary launch,
//! `PixelWave` scrubber, zero-relayout dirty-rect partial render fast path, 100% round Play/Pause
//! FAB, and optional `320px` right 2-tab `Paroles | File d'attente` dock).

use mizu::geometry::{Corners, Point, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::{draw_waveform_emblem, IconKind};
use mizu::widgets::list::{draw_vertical_scrollbar, visible_item_range};
use mizu::widgets::scrubber::{draw_linear_slider, draw_pixel_wave_scrubber, PixelWaveProps};
use mizu::widgets::tabs::draw_segmented_tabs;
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_THUMB;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{active_lyric_state, format_duration, PlayerTab, RepeatMode};
use crate::state::{ActiveDrag, MusicApp};

fn btn_state(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

/// Zero-relayout, zero-main-redraw partial frame strictly redrawing the floating `PlayerBar`
/// when only the `PixelWave` scrubber ticked (DXGI `Present1` dirty rect).
pub fn render_player_bar_partial(
    app: &mut MusicApp,
    player_rect: Rect,
    scene: &mut SceneBuilder,
    images: &mut ImageCache,
) {
    let tokens = app.tokens();
    scene.clear_color(tokens.background);
    // Keep existing hit-tester & action map untouched (only visual pixels inside `player_rect` update).
    let mut scratch_hits = HitTester::default();
    let mut scratch_actions = ActionMap::default();
    draw_player_bar(app, player_rect, scene, &mut scratch_hits, images, &mut scratch_actions);
}

/// Renders the floating bottom `PlayerBar` (`84px` height, `22px` rounded corners).
pub fn draw_player_bar(
    app: &mut MusicApp,
    outer: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let bar = Rect::new(
        outer.x + 12.0,
        outer.y + 4.0,
        (outer.width - 24.0).max(200.0),
        (outer.height - 14.0).max(64.0),
    );
    let bar_corners = Corners::all(tokens.shapes.dock);

    scene.rounded_rect(
        bar,
        bar_corners,
        Some(tokens.dock_bg.into()),
        Some(BorderStroke::new(tokens.dock_border, 1.0)),
    );

    let pad_x = 18.0;
    let inner_x = bar.x + pad_x;
    let inner_w = (bar.width - pad_x * 2.0).max(200.0);
    let left_w = (inner_w * 0.28).clamp(180.0, 320.0);
    let right_w = (inner_w * 0.29).clamp(210.0, 330.0);
    let center_x = inner_x + left_w + 14.0;
    let center_w = (inner_w - left_w - right_w - 28.0).max(160.0);
    let cy = bar.center().y;

    // 1. Left cluster: clickable 48x48 rounded cover (opens Sanctuary) + title/artist + Like + `···`.
    let current = app.audio.current_track().cloned();
    let has_track = current.is_some();
    let cover_rect = Rect::new(inner_x, cy - 24.0, 48.0, 48.0);
    if let Some(ref trk) = current {
        let img = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
        draw_artwork(scene, cover_rect, tokens.shapes.corners_md(), img, f32::from(trk.hue), &tokens);
        hits.register(ids::PLAYER_COVER_EXPAND, cover_rect, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(ids::PLAYER_COVER_EXPAND, UiAction::ToggleExpandedPlayer);

        let more_rect = Rect::new(inner_x + left_w - 30.0, cy - 15.0, 30.0, 30.0);
        actions.bind(ids::PLAYER_MORE, UiAction::OpenTrackMenu { track: trk.clone(), anchor: Point::new(more_rect.x, bar.y - 8.0) });
        draw_button(scene, hits, &tokens, ButtonProps::icon_circle(ids::PLAYER_MORE, more_rect, IconKind::MoreVert, btn_state(app, ids::PLAYER_MORE, false, false)));

        let like_rect = Rect::new(more_rect.x - 32.0, cy - 15.0, 30.0, 30.0);
        let liked = app.liked_ids.contains(&trk.id);
        actions.bind(ids::PLAYER_LIKE, UiAction::ToggleLike(trk.clone()));
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::PLAYER_LIKE,
                rect: like_rect,
                variant: ButtonVariant::IconCircle,
                icon: Some(if liked { IconKind::HeartFilled } else { IconKind::HeartOutline }),
                icon_size: 15.5,
                label: None,
                badge_text: None,
                state: btn_state(app, ids::PLAYER_LIKE, false, false),
                icon_color_override: Some(if liked { tokens.primary } else { tokens.on_surface_variant }),
                collapsed: false,
            },
        );

        let tx = cover_rect.right() + 12.0;
        let tw = (like_rect.x - tx - 8.0).max(40.0);
        scene.text(
            Rect::new(tx, cy - 20.0, tw, 20.0),
            &trk.title,
            tokens.text_style(13.5, FontWeight::SemiBold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let artist_rect = Rect::new(tx, cy + 1.0, tw, 18.0);
        if !trk.artist.trim().is_empty() {
            let hit_w = ((trk.artist.chars().count() as f32 * 6.9) + 6.0).clamp(24.0, tw);
            hits.register(ids::PLAYER_ARTIST_LINK, Rect::new(artist_rect.x, artist_rect.y, hit_w, artist_rect.height), HitKind::Interactive, PointerCursor::Pointer);
            actions.bind(
                ids::PLAYER_ARTIST_LINK,
                UiAction::OpenArtist {
                    id: trk.artist_id.clone(),
                    name: trk.artist.clone(),
                },
            );
        }
        let artist_fg = if app.hovered == Some(ids::PLAYER_ARTIST_LINK) { tokens.primary } else { tokens.on_surface_variant };
        scene.text(artist_rect, &trk.artist, tokens.text_style(12.0, FontWeight::Regular, artist_fg), TextAlign::Start, VerticalAlign::Center, 1, true);
    } else {
        scene.rounded_rect(
            cover_rect,
            tokens.shapes.corners_md(),
            Some(tokens.surface_container_high.into()),
            None,
        );
        draw_waveform_emblem(
            scene,
            Rect::new(cover_rect.x + 11.0, cover_rect.y + 11.0, 26.0, 26.0),
            &tokens,
        );
        scene.text(
            Rect::new(cover_rect.right() + 12.0, cy - 10.0, left_w - 64.0, 20.0),
            s.player_no_track,
            tokens.text_style(12.5, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
    }

    // 2. Center cluster: Transport controls + PixelWave scrubber.
    let cx = center_x + center_w * 0.5;
    let trans_y = bar.y + 8.0;
    let play_rect = Rect::new(cx - 20.0, trans_y, 40.0, 40.0);
    let prev_rect = Rect::new(play_rect.x - 42.0, trans_y + 4.0, 32.0, 32.0);
    let shuf_rect = Rect::new(prev_rect.x - 38.0, trans_y + 4.0, 32.0, 32.0);
    let next_rect = Rect::new(play_rect.right() + 10.0, trans_y + 4.0, 32.0, 32.0);
    let rep_rect = Rect::new(next_rect.right() + 6.0, trans_y + 4.0, 32.0, 32.0);

    actions.bind(ids::PLAYER_SHUFFLE, UiAction::ToggleShuffle);
    actions.bind(ids::PLAYER_PREV, UiAction::PrevTrack);
    actions.bind(ids::PLAYER_PLAY_PAUSE, UiAction::TogglePlayPause);
    actions.bind(ids::PLAYER_NEXT, UiAction::NextTrack);
    actions.bind(ids::PLAYER_REPEAT, UiAction::CycleRepeat);

    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_SHUFFLE,
            shuf_rect,
            IconKind::Shuffle,
            btn_state(app, ids::PLAYER_SHUFFLE, app.audio.shuffle, !has_track),
        ),
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_PREV,
            prev_rect,
            IconKind::SkipPrev,
            btn_state(app, ids::PLAYER_PREV, false, !has_track),
        ),
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::PLAYER_PLAY_PAUSE,
            rect: play_rect,
            variant: ButtonVariant::PlayFab,
            icon: Some(if app.audio.playing {
                IconKind::Pause
            } else {
                IconKind::Play
            }),
            icon_size: 16.5,
            label: None,
            badge_text: None,
            state: btn_state(app, ids::PLAYER_PLAY_PAUSE, app.audio.playing, !has_track),
            icon_color_override: None,
            collapsed: false,
        },
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_NEXT,
            next_rect,
            IconKind::SkipNext,
            btn_state(app, ids::PLAYER_NEXT, false, !has_track),
        ),
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_REPEAT,
            rep_rect,
            if app.audio.repeat == RepeatMode::One {
                IconKind::RepeatOne
            } else {
                IconKind::Repeat
            },
            btn_state(
                app,
                ids::PLAYER_REPEAT,
                app.audio.repeat != RepeatMode::Off,
                !has_track,
            ),
        ),
    );

    let wave_y = bar.y + 52.0;
    let time_w = 40.0;
    let ts_style = tokens.text_style(11.0, FontWeight::Medium, tokens.on_surface_variant);
    scene.text(
        Rect::new(center_x, wave_y, time_w, 20.0),
        format_duration(app.audio.position_secs.round().max(0.0) as u32),
        ts_style.clone(),
        TextAlign::End,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(center_x + center_w - time_w, wave_y, time_w, 20.0),
        format_duration(app.audio.duration_secs.round().max(0.0) as u32),
        ts_style,
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );

    let wave_rect = Rect::new(
        center_x + time_w + 10.0,
        wave_y,
        (center_w - (time_w + 10.0) * 2.0).max(40.0),
        20.0,
    );
    draw_pixel_wave_scrubber(
        scene,
        hits,
        &tokens,
        PixelWaveProps {
            id: ids::PLAYER_SCRUBBER,
            rect: wave_rect,
            progress: app.audio.progress_ratio(),
            playing: app.audio.playing,
            phase: app.audio.wave_phase,
            hovered: app.hovered == Some(ids::PLAYER_SCRUBBER),
            dragging: app.active_drag == Some(ActiveDrag::Scrubber),
        },
    );

    // 3. Right cluster: Expand (Sanctuary) + Lyrics & Queue dock triggers + Mute + Volume slider.
    let mut rx = bar.right() - pad_x;
    let exp_rect = Rect::new(rx - 32.0, cy - 16.0, 32.0, 32.0);
    actions.bind(ids::PLAYER_EXPAND, UiAction::ToggleExpandedPlayer);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_EXPAND,
            exp_rect,
            IconKind::Expand,
            btn_state(app, ids::PLAYER_EXPAND, app.expanded_player, !has_track),
        ),
    );
    rx = exp_rect.x - 8.0;

    let vol_w = 78.0;
    let vol_rect = Rect::new(rx - vol_w, cy - 11.0, vol_w, 22.0);
    draw_linear_slider(
        scene,
        hits,
        &tokens,
        ids::PLAYER_VOLUME,
        vol_rect,
        f32::from(app.audio.effective_volume()) / 100.0,
        app.hovered == Some(ids::PLAYER_VOLUME),
        app.active_drag == Some(ActiveDrag::Volume),
    );
    rx = vol_rect.x - 4.0;

    let mute_rect = Rect::new(rx - 32.0, cy - 16.0, 32.0, 32.0);
    actions.bind(ids::PLAYER_MUTE, UiAction::ToggleMute);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_MUTE,
            mute_rect,
            if app.audio.effective_volume() == 0 {
                IconKind::VolumeMuted
            } else {
                IconKind::VolumeHigh
            },
            btn_state(app, ids::PLAYER_MUTE, app.audio.muted, false),
        ),
    );
    rx = mute_rect.x - 6.0;

    let q_rect = Rect::new(rx - 32.0, cy - 16.0, 32.0, 32.0);
    actions.bind(ids::PLAYER_TAB_QUEUE, UiAction::ToggleDock(PlayerTab::Queue));
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_TAB_QUEUE,
            q_rect,
            IconKind::Queue,
            btn_state(
                app,
                ids::PLAYER_TAB_QUEUE,
                app.right_dock_open && app.right_dock_tab == PlayerTab::Queue,
                false,
            ),
        ),
    );
    rx = q_rect.x - 4.0;

    let l_rect = Rect::new(rx - 32.0, cy - 16.0, 32.0, 32.0);
    actions.bind(ids::PLAYER_TAB_LYRICS, UiAction::ToggleDock(PlayerTab::Lyrics));
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_TAB_LYRICS,
            l_rect,
            IconKind::Lyrics,
            btn_state(
                app,
                ids::PLAYER_TAB_LYRICS,
                app.right_dock_open && app.right_dock_tab == PlayerTab::Lyrics,
                false,
            ),
        ),
    );
}

/// Renders the optional `320px` right dock with strictly 2 tabs (`Paroles | File d'attente`).
pub fn draw_right_dock(
    app: &mut MusicApp,
    rect: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    scene.fill_rect(rect, tokens.surface_container_low);
    scene.fill_rect(Rect::new(rect.x, rect.y, 1.0, rect.height), tokens.sidebar_border);

    let pad = 16.0;
    let tab_w = (rect.width - pad * 2.0 - 38.0).max(160.0);
    let tab_rect = Rect::new(rect.x + pad, rect.y + 12.0, tab_w, 34.0);
    let active_tab = usize::from(app.right_dock_tab == PlayerTab::Queue);
    let hovered_tab = if app.hovered == Some(WidgetId::indexed(ids::DOCK_TAB_PREFIX, 0)) {
        Some(0)
    } else if app.hovered == Some(WidgetId::indexed(ids::DOCK_TAB_PREFIX, 1)) {
        Some(1)
    } else {
        None
    };
    actions.bind(
        WidgetId::indexed(ids::DOCK_TAB_PREFIX, 0),
        UiAction::SelectDockTab(PlayerTab::Lyrics),
    );
    actions.bind(
        WidgetId::indexed(ids::DOCK_TAB_PREFIX, 1),
        UiAction::SelectDockTab(PlayerTab::Queue),
    );
    draw_segmented_tabs(
        scene,
        hits,
        &tokens,
        tab_rect,
        ids::DOCK_TAB_PREFIX,
        &[s.tab_lyrics, s.tab_queue],
        active_tab,
        hovered_tab,
    );

    let close_rect = Rect::new(rect.right() - pad - 30.0, rect.y + 14.0, 30.0, 30.0);
    actions.bind(ids::DOCK_CLOSE, UiAction::CloseDock);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::DOCK_CLOSE,
            close_rect,
            IconKind::Close,
            btn_state(app, ids::DOCK_CLOSE, false, false),
        ),
    );

    let body = Rect::new(
        rect.x + pad,
        tab_rect.bottom() + 14.0,
        (rect.width - pad * 2.0).max(80.0),
        (rect.bottom() - tab_rect.bottom() - 24.0).max(40.0),
    );
    hits.register(ids::DOCK_SCROLL, body, HitKind::ScrollVertical, PointerCursor::Default);

    match app.right_dock_tab {
        PlayerTab::Lyrics => draw_dock_lyrics(app, body, scene, hits, scrolls, actions),
        PlayerTab::Queue => draw_dock_queue(app, body, scene, hits, scrolls, images, actions),
    }
}

fn draw_dock_lyrics(
    app: &mut MusicApp,
    body: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    if app.audio.current_track().is_none() {
        scene.text(
            body,
            s.lyrics_empty_prompt,
            tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            3,
            false,
        );
        return;
    }
    let lines = app.audio.active_lyrics.lines.clone();
    if lines.is_empty() {
        scene.text(
            body,
            s.lyrics_none,
            tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            3,
            false,
        );
        return;
    }

    let (active_idx, _) = active_lyric_state(&app.audio.active_lyrics, app.audio.position_secs);
    let stride = 36.0;
    let total_h = lines.len() as f32 * stride + 40.0;
    let mut scroll = scrolls.set_bounds(ids::DOCK_SCROLL, body.size(), Size::new(body.width, total_h));
    if active_idx != app.dock_synced_lyric_idx {
        app.dock_synced_lyric_idx = active_idx;
        if let Some(idx) = active_idx {
            let target = (idx as f32 * stride - body.height * 0.34).max(0.0);
            let _ = scrolls.scroll_to_smooth(ids::DOCK_SCROLL, 0.0, target);
            scroll = scrolls.get(ids::DOCK_SCROLL);
        }
    }
    let visible = visible_item_range(scroll.y, body.height, stride, lines.len());

    hits.push_clip(body);
    scene.with_clip(body, Corners::ZERO, |scene| {
        for idx in visible {
            let line = &lines[idx];
            let ly = body.y + idx as f32 * stride - scroll.y;
            let lrect = Rect::new(body.x, ly, body.width - 6.0, stride);
            let is_active = active_idx == Some(idx);
            let color = if is_active {
                tokens.primary
            } else if active_idx.is_some_and(|a| idx < a) {
                tokens.on_surface_variant.with_alpha(0.65)
            } else {
                tokens.on_surface.with_alpha(0.85)
            };
            if let Some(ms) = line.start_ms {
                let lid = ids::lyric_line_id(idx);
                hits.register(lid, lrect, HitKind::Interactive, PointerCursor::Pointer);
                actions.bind(lid, UiAction::SeekToSecs(ms as f64 / 1000.0));
            }
            scene.text(
                lrect,
                if line.text.trim().is_empty() { "\u{2022}  \u{2022}  \u{2022}" } else { &line.text },
                tokens.text_style(
                    if is_active { 15.0 } else { 13.5 },
                    if is_active { FontWeight::Bold } else { FontWeight::Medium },
                    color,
                ),
                TextAlign::Start,
                VerticalAlign::Center,
                2,
                true,
            );
        }
        draw_vertical_scrollbar(scene, body, scroll, &tokens);
    });
    hits.pop_clip();
}

fn draw_dock_queue(
    app: &mut MusicApp,
    body: Rect,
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
            body,
            s.queue_empty,
            tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            2,
            false,
        );
        return;
    }

    let hdr_h = 26.0;
    scene.text(
        Rect::new(body.x, body.y, body.width - 96.0, hdr_h),
        s.queue_heading_upper,
        tokens.text_style(11.0, FontWeight::Bold, tokens.outline),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    if app.audio.queue.len() > 1 {
        let clear_rect = Rect::new(body.right() - 96.0, body.y, 96.0, hdr_h);
        actions.bind(ids::QUEUE_CLEAR, UiAction::ClearQueue);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::QUEUE_CLEAR,
                rect: clear_rect,
                variant: ButtonVariant::Ghost,
                icon: None,
                icon_size: 0.0,
                label: Some(s.queue_clear_cta),
                badge_text: None,
                state: btn_state(app, ids::QUEUE_CLEAR, false, false),
                icon_color_override: None,
                collapsed: false,
            },
        );
    }

    let list_body = Rect::new(body.x, body.y + hdr_h + 6.0, body.width, (body.height - hdr_h - 6.0).max(24.0));
    let stride = 54.0;
    let total_h = app.audio.queue.len() as f32 * stride + 16.0;
    let scroll = scrolls.set_bounds(ids::DOCK_SCROLL, list_body.size(), Size::new(list_body.width, total_h));
    let visible = visible_item_range(scroll.y, list_body.height, stride, app.audio.queue.len());
    let cur_idx = app.audio.current_index;

    let rows: Vec<_> = visible
        .map(|idx| (idx, app.audio.queue[idx].clone()))
        .collect();

    hits.push_clip(list_body);
    scene.with_clip(list_body, Corners::ZERO, |scene| {
        for (idx, trk) in rows {
            let ry = list_body.y + idx as f32 * stride - scroll.y;
            let row_rect = Rect::new(list_body.x, ry, list_body.width - 6.0, 50.0);
            let wid = WidgetId::indexed("dock_q", idx);
            let is_cur = idx == cur_idx;
            let hovered = app.hovered == Some(wid);

            if is_cur {
                scene.rounded_rect(row_rect, tokens.shapes.corners_md(), Some(tokens.secondary_container.into()), None);
            } else if hovered {
                scene.rounded_rect(row_rect, tokens.shapes.corners_md(), Some(tokens.hover_overlay().into()), None);
            }
            hits.register(wid, row_rect, HitKind::Interactive, PointerCursor::Pointer);
            actions.bind(wid, UiAction::SelectQueueIndex(idx));

            let art = Rect::new(row_rect.x + 6.0, row_rect.y + 7.0, 36.0, 36.0);
            let img = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
            draw_artwork(scene, art, tokens.shapes.corners_sm(), img, f32::from(trk.hue), &tokens);

            let tx = art.right() + 10.0;
            let tw = (row_rect.right() - tx - 8.0).max(30.0);
            scene.text(
                Rect::new(tx, row_rect.y + 6.0, tw, 18.0),
                &trk.title,
                tokens.text_style(12.5, FontWeight::SemiBold, if is_cur { tokens.primary } else { tokens.on_surface }),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
            scene.text(
                Rect::new(tx, row_rect.y + 25.0, tw, 16.0),
                &trk.artist,
                tokens.text_style(11.0, FontWeight::Regular, tokens.on_surface_variant),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
        }
        draw_vertical_scrollbar(scene, list_body, scroll, &tokens);
    });
    hits.pop_clip();
}
