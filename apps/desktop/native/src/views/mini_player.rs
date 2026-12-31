//! Always-on-top frameless `372x128` Mini-Player with ZERO brand text (`"Seaow"` never appears).

use mizu::color::Color;
use mizu::geometry::{Corners, Edges, Point, Rect};
use mizu::layout::{HitKind, PointerCursor, WidgetId};
use mizu::platform::AppContext;
use mizu::scene::{BorderStroke, FontWeight, ImageFit, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::{draw_waveform_emblem, IconKind};
use mizu::widgets::scrubber::{draw_pixel_wave_scrubber, PixelWaveProps};
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_CARD;
use crate::ids::{self, ActionMap, UiAction};
use crate::state::{ActiveDrag, MusicApp};

fn btn_state(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

/// Renders the compact always-on-top `372x128` Mini-Player window.
pub fn render_mini_player(
    app: &mut MusicApp,
    ctx: &mut AppContext<'_>,
    scene: &mut SceneBuilder,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let vp = Rect::from_origin_size(Point::ZERO, ctx.viewport);
    scene.clear_color(tokens.dock_bg);
    actions.clear();

    let current = app.audio.current_track().cloned();
    let has_track = current.is_some();
    let cover_url = current.as_ref().and_then(|t| t.cover_url.clone());
    let hue = current.as_ref().map_or(28, |t| t.hue);

    // Subtle precomputed blurred cover aura behind the entire 372x128 surface.
    if let Some(aura_id) = app.aura_for(ctx.images, cover_url.as_deref()) {
        scene.with_opacity(0.42, |scene| {
            scene.image(vp, Corners::ZERO, aura_id, ImageFit::Cover);
        });
    }
    let scrim = if tokens.is_dark {
        Color::from_hex(0x161210).with_alpha(0.76)
    } else {
        tokens.dock_bg.with_alpha(0.84)
    };
    scene.rounded_rect(
        vp,
        Corners::ZERO,
        Some(scrim.into()),
        Some(BorderStroke::new(tokens.dock_border, 1.0)),
    );

    // Entire background is draggable (`WindowDrag`) except interactive controls.
    ctx.hits
        .register(ids::MINI_DRAG, vp, HitKind::WindowDrag, PointerCursor::Default);

    // 76x76 rounded artwork on the left.
    let art_rect = Rect::new(14.0, 14.0, 76.0, 76.0);
    if let Some(ref trk) = current {
        let img = app.cover_for(ctx.images, trk.cover_url.as_deref(), BUCKET_CARD);
        draw_artwork(scene, art_rect, Corners::all(12.0), img, f32::from(hue), &tokens);
    } else {
        scene.rounded_rect(
            art_rect,
            Corners::all(12.0),
            Some(tokens.surface_container_high.into()),
            None,
        );
        draw_waveform_emblem(scene, art_rect.inset(Edges::all(20.0)), &tokens);
    }

    // Top-right expand-back & close buttons (no brand text anywhere!).
    let close_rect = Rect::new(vp.right() - 32.0, 8.0, 24.0, 24.0);
    let expand_rect = Rect::new(close_rect.x - 28.0, 8.0, 24.0, 24.0);
    actions.bind(ids::WIN_CLOSE, UiAction::WindowClose);
    actions.bind(ids::MINI_EXPAND, UiAction::ToggleMiniPlayer);
    draw_button(
        scene,
        ctx.hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::MINI_EXPAND,
            expand_rect,
            IconKind::Expand,
            btn_state(app, ids::MINI_EXPAND, false, false),
        ),
    );
    draw_button(
        scene,
        ctx.hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::WIN_CLOSE,
            close_rect,
            IconKind::Close,
            btn_state(app, ids::WIN_CLOSE, false, false),
        ),
    );

    // Title & Artist beside cover.
    let tx = art_rect.right() + 12.0;
    let tw = (expand_rect.x - tx - 6.0).max(80.0);
    let title = current
        .as_ref()
        .map_or(s.player_no_track, |t| t.title.as_str());
    let artist = current.as_ref().map_or("", |t| t.artist.as_str());
    scene.text(
        Rect::new(tx, 14.0, tw, 20.0),
        title,
        tokens.text_style(13.5, FontWeight::SemiBold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    if !artist.is_empty() {
        scene.text(
            Rect::new(tx, 34.0, tw, 18.0),
            artist,
            tokens.text_style(11.5, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
    }

    // Compact transport row: Like + Prev + Play/Pause FAB + Next.
    let ctrl_y = 56.0;
    let prev_rect = Rect::new(tx, ctrl_y + 3.0, 30.0, 30.0);
    let play_rect = Rect::new(prev_rect.right() + 6.0, ctrl_y, 36.0, 36.0);
    let next_rect = Rect::new(play_rect.right() + 6.0, ctrl_y + 3.0, 30.0, 30.0);
    let like_rect = Rect::new(vp.right() - 42.0, ctrl_y + 3.0, 30.0, 30.0);

    actions.bind(ids::PLAYER_PREV, UiAction::PrevTrack);
    actions.bind(ids::PLAYER_PLAY_PAUSE, UiAction::TogglePlayPause);
    actions.bind(ids::PLAYER_NEXT, UiAction::NextTrack);
    if let Some(ref trk) = current {
        let liked = app.liked_ids.contains(&trk.id);
        actions.bind(ids::PLAYER_LIKE, UiAction::ToggleLike(trk.clone()));
        draw_button(
            scene,
            ctx.hits,
            &tokens,
            ButtonProps {
                id: ids::PLAYER_LIKE,
                rect: like_rect,
                variant: ButtonVariant::IconCircle,
                icon: Some(if liked { IconKind::HeartFilled } else { IconKind::HeartOutline }),
                icon_size: 15.0,
                label: None,
                badge_text: None,
                state: btn_state(app, ids::PLAYER_LIKE, false, false),
                icon_color_override: Some(if liked { tokens.primary } else { tokens.on_surface_variant }),
                collapsed: false,
            },
        );
    }
    draw_button(
        scene,
        ctx.hits,
        &tokens,
        ButtonProps::icon_circle(ids::PLAYER_PREV, prev_rect, IconKind::SkipPrev, btn_state(app, ids::PLAYER_PREV, false, !has_track)),
    );
    draw_button(
        scene,
        ctx.hits,
        &tokens,
        ButtonProps {
            id: ids::PLAYER_PLAY_PAUSE,
            rect: play_rect,
            variant: ButtonVariant::PlayFab,
            icon: Some(if app.audio.playing { IconKind::Pause } else { IconKind::Play }),
            icon_size: 15.0,
            label: None,
            badge_text: None,
            state: btn_state(app, ids::PLAYER_PLAY_PAUSE, app.audio.playing, !has_track),
            icon_color_override: None,
            collapsed: false,
        },
    );
    draw_button(
        scene,
        ctx.hits,
        &tokens,
        ButtonProps::icon_circle(ids::PLAYER_NEXT, next_rect, IconKind::SkipNext, btn_state(app, ids::PLAYER_NEXT, false, !has_track)),
    );

    // Bottom full-width PixelWave scrubber strip.
    let wave_rect = Rect::new(14.0, vp.bottom() - 24.0, (vp.width - 28.0).max(80.0), 18.0);
    draw_pixel_wave_scrubber(
        scene,
        ctx.hits,
        &tokens,
        PixelWaveProps {
            id: ids::MINI_SCRUBBER,
            rect: wave_rect,
            progress: app.audio.progress_ratio(),
            playing: app.audio.playing,
            phase: app.audio.wave_phase,
            hovered: app.hovered == Some(ids::MINI_SCRUBBER),
            dragging: app.active_drag == Some(ActiveDrag::Scrubber),
        },
    );
}
