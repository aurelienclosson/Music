//! Full-bleed Desktop Expanded Player (Sanctuary) matching Figma `Seaow Music · Desktop` &
//! `DesktopSanctuaryView`:
//! - Living cover-extracted animated immersion backdrop (4 soft hardware radial orbs + slow
//!   28 s Lissajous drift while playing, `0%` CPU paused, horizontal readability veil)
//! - Full-bleed edge-to-edge HD cover occupying the left 56% of the viewport with dual hardware
//!   2D alpha masks (vertical dissolve over lower controls + horizontal dissolve `0.42..0.96`
//!   seamlessly into the right stage — zero card frame or hard edges)
//! - Bottom-anchored left controls (bold title, clickable artist, Like, PlaylistAdd `+`, `···`,
//!   `PixelWave`, centered `56px` round primary Play FAB + active dots, inline Volume)
//! - Borderless centered auto-scrolling synchronized lyrics (`• • •`) or Queue pane
//! - Floating bottom-center 2-tab pill (`Paroles | File d'attente`, zero Focus/Sleep Timer).

use std::f32::consts::TAU;

use mizu::color::{Color, GradientStop, LinearGradient, RadialGradient};
use mizu::geometry::{Corners, Edges, Point, Rect};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, ImageFit, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::icons::{draw_icon, IconKind};
use mizu::widgets::scrubber::{draw_linear_slider, draw_pixel_wave_scrubber, PixelWaveProps};
use mizu::widgets::tabs::draw_segmented_tabs;
use mizu::widgets::InteractionState;

use crate::artwork_blur::CoverPalette;
use crate::covers::BUCKET_HERO;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{format_duration, PlayerTab, RepeatMode};
use crate::state::{ActiveDrag, MusicApp};
use crate::views::sanctuary_panels::{draw_sanctuary_lyrics, draw_sanctuary_queue};

fn btn_state(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

fn draw_orb(scene: &mut SceneBuilder, cx: f32, cy: f32, radius: f32, color: Color) {
    if radius <= 1.0 || color.a == 0 {
        return;
    }
    let rect = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
    let grad = RadialGradient::centered(vec![
        GradientStop::new(0.0, color),
        GradientStop::new(0.45, color.multiply_alpha(0.58)),
        GradientStop::new(0.78, color.multiply_alpha(0.16)),
        GradientStop::new(1.0, color.with_alpha(0.0)),
    ]);
    scene.rounded_rect(rect, Corners::FULL, Some(grad.into()), None);
}

/// Renders the living cover-extracted immersion backdrop (`_LivingImmersionPainter` 1:1 port).
fn draw_living_immersion_backdrop(
    scene: &mut SceneBuilder,
    viewport: Rect,
    palette: CoverPalette,
    surface: Color,
    is_dark: bool,
    phase: f32,
    aura_img: Option<mizu::scene::ImageId>,
) {
    let canvas_base = if is_dark {
        palette.dark_canvas
    } else {
        palette.light_canvas
    };
    scene.fill_rect(viewport, canvas_base);

    let angle = phase * TAU;
    let w = viewport.width;
    let h = viewport.height;
    let max_dim = w.max(h);

    // 1. Static soft atmospheric color field anchored to cover top zone.
    let effective_top = if is_dark && palette.is_light_top {
        palette.top_color.mix(canvas_base, 0.52)
    } else {
        palette.top_color
    };
    let top_alpha = if is_dark {
        if palette.is_light_top { 0.20 } else { 0.42 }
    } else {
        0.24
    };
    draw_orb(
        scene,
        viewport.x + w * 0.24,
        viewport.y + h * 0.18,
        max_dim * 0.85,
        effective_top.with_alpha(top_alpha),
    );

    // 2. Orb A — counter-flowing top-left vibrant aura (Lissajous harmonic 1:2).
    let orb_ax = viewport.x + w * (0.20 + 0.14 * angle.sin());
    let orb_ay = viewport.y + h * (0.26 + 0.10 * (angle * 2.0).cos());
    let orb_ar = max_dim * (0.82 + 0.09 * angle.sin());
    let orb_aa = if is_dark {
        if palette.is_light_top { 0.22 } else { 0.36 }
    } else {
        0.22
    };
    draw_orb(scene, orb_ax, orb_ay, orb_ar, palette.vibrant_color.with_alpha(orb_aa));

    // 3. Orb B — counter-flowing bottom-right deep secondary aura.
    let orb_bx = viewport.x + w * (0.80 - 0.15 * angle.cos());
    let orb_by = viewport.y + h * (0.76 - 0.12 * angle.sin());
    let orb_br = max_dim * (0.88 + 0.08 * (angle * 2.0).cos());
    let orb_ba = if is_dark {
        if palette.is_light_top { 0.22 } else { 0.34 }
    } else {
        0.22
    };
    draw_orb(scene, orb_bx, orb_by, orb_br, palette.bottom_color.with_alpha(orb_ba));

    // 4. Orb C — upper-right warm breathing luminous halo.
    let orb_cx = viewport.x + w * (0.72 + 0.10 * (angle * 2.0 + 1.1).sin());
    let orb_cy = viewport.y + h * (0.22 + 0.08 * (angle + 0.6).cos());
    let orb_cr = max_dim * (0.68 + 0.06 * angle.cos());
    let orb_ca = if is_dark {
        if palette.is_light_top { 0.14 } else { 0.24 }
    } else {
        0.15
    };
    draw_orb(
        scene,
        orb_cx,
        orb_cy,
        orb_cr,
        effective_top.mix(palette.vibrant_color, 0.5).with_alpha(orb_ca),
    );

    // Subtle organic texture wash from precomputed blurred cover aura.
    if let Some(aura_id) = aura_img {
        scene.image_with_opacity(viewport, Corners::ZERO, aura_id, ImageFit::Cover, 0.16);
    }

    // 5. Seamless horizontal desktop protective readability veil.
    scene.fill_rect(
        viewport,
        LinearGradient::horizontal(vec![
            GradientStop::new(0.0, canvas_base.with_alpha(if is_dark { 0.18 } else { 0.12 })),
            GradientStop::new(0.36, canvas_base.with_alpha(if is_dark { 0.52 } else { 0.54 })),
            GradientStop::new(0.74, surface.with_alpha(if is_dark { 0.78 } else { 0.82 })),
            GradientStop::new(1.0, surface.with_alpha(if is_dark { 0.88 } else { 0.90 })),
        ]),
    );
}

/// Renders the full-bleed edge-to-edge Sanctuary Expanded Player over `viewport`.
#[allow(clippy::too_many_arguments)]
pub fn draw_sanctuary(
    app: &mut MusicApp,
    viewport: Rect,
    maximized: bool,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let current = app.audio.current_track().cloned();
    let cover_url = current.as_ref().and_then(|t| t.cover_url.clone());
    let hue = current.as_ref().map_or(28, |t| t.hue);

    // Resolve cover, aura, and cover-extracted atmospheric palette.
    let hero_img = app.cover_for(images, cover_url.as_deref(), BUCKET_HERO);
    let aura_img = app.aura_for(images, cover_url.as_deref());
    let palette = app.sanctuary_palette(cover_url.as_deref(), hue);

    // 1. Living cover-extracted animated immersion backdrop.
    draw_living_immersion_backdrop(
        scene,
        viewport,
        palette,
        tokens.background,
        tokens.is_dark,
        app.immersion_phase,
        aura_img,
    );

    // 2. Full-bleed left 56% HD cover with dual hardware 2D alpha dissolve (vertical + horizontal).
    let stage_h = viewport.height.max(1.0);
    let left_stage_w = viewport.width * 0.56;
    let controls_top = (stage_h - 344.0).clamp(56.0, stage_h * 0.58);
    let dissolve_start = (controls_top - 124.0).clamp(0.0, stage_h * 0.44);
    let c_norm = (controls_top / stage_h).clamp(0.05, 0.90);
    let d_norm = (dissolve_start / stage_h).clamp(0.0, c_norm - 0.02);
    let mid_norm = (d_norm + (c_norm - d_norm) * 0.55).clamp(d_norm + 0.01, c_norm);
    let low_norm = (c_norm + 0.16).clamp(c_norm + 0.02, 0.96);

    let art_stage = Rect::new(viewport.x, viewport.y, left_stage_w, viewport.height);
    let vertical_mask = LinearGradient::vertical(vec![
        GradientStop::new(0.0, Color::rgba(0, 0, 0, 255)),
        GradientStop::new(d_norm, Color::rgba(0, 0, 0, 245)),
        GradientStop::new(mid_norm, Color::rgba(0, 0, 0, 189)),
        GradientStop::new(c_norm, Color::rgba(0, 0, 0, 107)),
        GradientStop::new(low_norm, Color::rgba(0, 0, 0, 31)),
        GradientStop::new(1.0, Color::rgba(0, 0, 0, 0)),
    ]);
    let horizontal_mask = LinearGradient::horizontal(vec![
        GradientStop::new(0.0, Color::rgba(0, 0, 0, 255)),
        GradientStop::new(0.42, Color::rgba(0, 0, 0, 255)),
        GradientStop::new(0.62, Color::rgba(0, 0, 0, 184)),
        GradientStop::new(0.78, Color::rgba(0, 0, 0, 92)),
        GradientStop::new(0.90, Color::rgba(0, 0, 0, 26)),
        GradientStop::new(0.96, Color::rgba(0, 0, 0, 0)),
        GradientStop::new(1.0, Color::rgba(0, 0, 0, 0)),
    ]);
    scene.with_alpha_mask(art_stage, vertical_mask, |scene| {
        scene.with_alpha_mask(art_stage, horizontal_mask, |scene| {
            if let Some(img_id) = hero_img {
                scene.image(art_stage, Corners::ZERO, img_id, ImageFit::Cover);
            } else {
                scene.fill_rect(
                    art_stage,
                    LinearGradient::diagonal(vec![
                        GradientStop::new(0.0, palette.vibrant_color),
                        GradientStop::new(1.0, palette.bottom_color),
                    ]),
                );
            }
        });
    });

    // 3. Top 96px subtle readability fade + Bottom protective scrim behind lower controls.
    let surface = tokens.background;
    scene.fill_rect(
        Rect::new(viewport.x, viewport.y, viewport.width, 96.0),
        LinearGradient::vertical(vec![
            GradientStop::new(0.0, surface.with_alpha(0.36)),
            GradientStop::new(0.55, surface.with_alpha(0.12)),
            GradientStop::new(1.0, surface.with_alpha(0.0)),
        ]),
    );

    let band_h = (stage_h - dissolve_start).clamp(0.0, stage_h);
    let c_local = if band_h > 0.0 {
        ((controls_top - dissolve_start) / band_h).clamp(0.10, 0.55)
    } else {
        0.25
    };
    let mid_local = c_local * 0.52;
    let after_local = (c_local + (1.0 - c_local) * 0.35).clamp(c_local + 0.05, 0.85);
    scene.fill_rect(
        Rect::new(viewport.x, viewport.bottom() - band_h, viewport.width, band_h),
        LinearGradient::vertical(vec![
            GradientStop::new(0.0, surface.with_alpha(0.0)),
            GradientStop::new(mid_local, surface.with_alpha(if tokens.is_dark { 0.28 } else { 0.30 })),
            GradientStop::new(c_local, surface.with_alpha(if tokens.is_dark { 0.66 } else { 0.68 })),
            GradientStop::new(after_local, surface.with_alpha(if tokens.is_dark { 0.84 } else { 0.85 })),
            GradientStop::new(0.88, surface.with_alpha(if tokens.is_dark { 0.93 } else { 0.94 })),
            GradientStop::new(1.0, surface.with_alpha(0.97)),
        ]),
    );

    // 4. Frameless 56px Sanctuary top bar (frosted collapse pill, drag region, Mini-Player, window controls).
    let topbar = Rect::new(viewport.x, viewport.y, viewport.width, 56.0);
    hits.register(ids::TOPBAR_DRAG, topbar, HitKind::WindowDrag, PointerCursor::Default);
    let cy = topbar.center().y;

    let close_rect = Rect::new(topbar.x + 18.0, cy - 18.0, 36.0, 36.0);
    let close_bg = if tokens.is_dark {
        Color::rgba(0x22, 0x1C, 0x19, 0xB4)
    } else {
        Color::rgba(0xFF, 0xF8, 0xF4, 0xDC)
    };
    scene.rounded_rect(close_rect, Corners::FULL, Some(close_bg.into()), None);
    actions.bind(ids::SANCTUARY_CLOSE, UiAction::CloseExpandedPlayer);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::SANCTUARY_CLOSE,
            close_rect,
            IconKind::Collapse,
            btn_state(app, ids::SANCTUARY_CLOSE, false, false),
        ),
    );

    let mut rx = topbar.right() - 12.0;
    let win_specs = [
        (ids::WIN_CLOSE, IconKind::Close, UiAction::WindowClose, true),
        (
            ids::WIN_MAX,
            if maximized { IconKind::Restore } else { IconKind::Maximize },
            UiAction::WindowToggleMaximize,
            false,
        ),
        (ids::WIN_MIN, IconKind::Minimize, UiAction::WindowMinimize, false),
    ];
    for (id, icon, act, is_close) in win_specs {
        let btn = Rect::new(rx - 34.0, cy - 16.0, 34.0, 32.0);
        actions.bind(id, act);
        let st = btn_state(app, id, false, false);
        if st.hovered {
            scene.rounded_rect(
                btn,
                Corners::all(8.0),
                Some(if is_close { tokens.error } else { tokens.hover_overlay() }.into()),
                None,
            );
        }
        hits.register(id, btn, HitKind::Interactive, PointerCursor::Pointer);
        draw_icon(
            scene,
            icon,
            btn.inset(Edges::all(8.5)),
            if is_close && st.hovered { tokens.on_error } else { tokens.on_surface_variant },
        );
        rx = btn.x - 4.0;
    }

    let mini_rect = Rect::new(rx - 40.0, cy - 17.0, 34.0, 34.0);
    actions.bind(ids::TOPBAR_MINI, UiAction::ToggleMiniPlayer);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_MINI,
            mini_rect,
            IconKind::MiniPlayer,
            btn_state(app, ids::TOPBAR_MINI, false, false),
        ),
    );

    // 5. Two-column Sanctuary stage (left 46%: bottom-anchored controls, right 54%: Lyrics / Queue).
    let left_col_w = viewport.width * 0.46;
    let narrow_left = left_col_w < 430.0;
    let pad_l = if narrow_left { 28.0 } else { 56.0 };
    let pad_r = if narrow_left { 24.0 } else { 44.0 };
    let left_x = viewport.x + pad_l;
    let left_w = (left_col_w - pad_l - pad_r).max(240.0);

    // Anchor left controls neatly at the bottom (`bottom_pad = 92px`), matching Flutter & Figma!
    let ctrl_bottom = viewport.bottom() - if narrow_left { 84.0 } else { 92.0 };
    let vol_h = 26.0;
    let vol_y = ctrl_bottom - vol_h;
    let trans_h = 56.0;
    let trans_y = vol_y - 20.0 - trans_h;
    let scrub_h = 44.0;
    let scrub_y = trans_y - 16.0 - scrub_h;
    let meta_h = 64.0;
    let meta_y = (scrub_y - 18.0 - meta_h).max(topbar.bottom() + 16.0);

    let has_track = current.is_some();
    if let Some(ref trk) = current {
        let more_rect = Rect::new(left_x + left_w - 34.0, meta_y + 6.0, 34.0, 34.0);
        actions.bind(
            ids::PLAYER_MORE,
            UiAction::OpenTrackMenu {
                track: trk.clone(),
                anchor: Point::new(more_rect.x, more_rect.bottom() + 4.0),
            },
        );
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::icon_circle(
                ids::PLAYER_MORE,
                more_rect,
                IconKind::MoreVert,
                btn_state(app, ids::PLAYER_MORE, false, false),
            ),
        );

        let add_pl_rect = Rect::new(more_rect.x - 38.0, meta_y + 6.0, 34.0, 34.0);
        actions.bind(ids::SANCTUARY_ADD_PLAYLIST, UiAction::OpenPlaylistPicker(trk.clone()));
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::icon_circle(
                ids::SANCTUARY_ADD_PLAYLIST,
                add_pl_rect,
                IconKind::PlaylistAdd,
                btn_state(app, ids::SANCTUARY_ADD_PLAYLIST, false, false),
            ),
        );

        let like_rect = Rect::new(add_pl_rect.x - 38.0, meta_y + 6.0, 34.0, 34.0);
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
                icon_size: 19.0,
                label: None,
                badge_text: None,
                state: btn_state(app, ids::PLAYER_LIKE, false, false),
                icon_color_override: Some(if liked { tokens.primary } else { tokens.on_surface_variant }),
                collapsed: false,
            },
        );

        let tw = (like_rect.x - left_x - 10.0).max(80.0);
        scene.text(
            Rect::new(left_x, meta_y, tw, 36.0),
            &trk.title,
            tokens.text_style(24.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            2,
            true,
        );

        let mut ax = left_x;
        let mut aw = tw;
        if app.offline_ids.contains(&trk.id) {
            let dl_dot = Rect::new(ax, meta_y + 42.0, 14.0, 14.0);
            scene.rounded_rect(dl_dot, Corners::FULL, Some(tokens.success.into()), None);
            draw_icon(
                scene,
                IconKind::Check,
                Rect::new(dl_dot.x + 2.5, dl_dot.y + 2.5, 9.0, 9.0),
                tokens.on_primary,
            );
            ax += 20.0;
            aw = (aw - 20.0).max(40.0);
        }
        let artist_rect = Rect::new(ax, meta_y + 38.0, aw, 22.0);
        if !trk.artist.trim().is_empty() {
            let hit_w = ((trk.artist.chars().count() as f32 * 8.4) + 6.0).clamp(28.0, aw);
            hits.register(
                ids::SANCTUARY_ARTIST_LINK,
                Rect::new(artist_rect.x, artist_rect.y, hit_w, artist_rect.height),
                HitKind::Interactive,
                PointerCursor::Pointer,
            );
            actions.bind(
                ids::SANCTUARY_ARTIST_LINK,
                UiAction::OpenArtist {
                    id: trk.artist_id.clone(),
                    name: trk.artist.clone(),
                },
            );
        }
        scene.text(
            artist_rect,
            &trk.artist,
            tokens.text_style(
                15.0,
                FontWeight::Medium,
                if app.hovered == Some(ids::SANCTUARY_ARTIST_LINK) {
                    tokens.primary
                } else {
                    tokens.on_surface_variant
                },
            ),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
    }

    // PixelWave scrubber + timestamps.
    let wave_rect = Rect::new(left_x, scrub_y, left_w, 26.0);
    draw_pixel_wave_scrubber(
        scene,
        hits,
        &tokens,
        PixelWaveProps {
            id: ids::SANCTUARY_SCRUBBER,
            rect: wave_rect,
            progress: app.audio.progress_ratio(),
            playing: app.audio.playing,
            phase: app.audio.wave_phase,
            hovered: app.hovered == Some(ids::SANCTUARY_SCRUBBER),
            dragging: app.active_drag == Some(ActiveDrag::Scrubber),
        },
    );
    let ts_style = tokens.text_style(11.5, FontWeight::Medium, tokens.on_surface_variant);
    scene.text(
        Rect::new(left_x, wave_rect.bottom() + 2.0, 64.0, 16.0),
        format_duration(app.audio.position_secs.round().max(0.0) as u32),
        ts_style.clone(),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(left_x + left_w - 64.0, wave_rect.bottom() + 2.0, 64.0, 16.0),
        format_duration(app.audio.duration_secs.round().max(0.0) as u32),
        ts_style,
        TextAlign::End,
        VerticalAlign::Center,
        1,
        false,
    );

    // Centered transport with 56px round primary FAB + active dots under Shuffle / Repeat.
    let tcx = left_x + left_w * 0.5;
    let play_rect = Rect::new(tcx - 28.0, trans_y, 56.0, 56.0);
    let prev_rect = Rect::new(play_rect.x - 58.0, trans_y + 8.0, 40.0, 40.0);
    let shuf_rect = Rect::new(prev_rect.x - 54.0, trans_y + 8.0, 40.0, 40.0);
    let next_rect = Rect::new(play_rect.right() + 18.0, trans_y + 8.0, 40.0, 40.0);
    let rep_rect = Rect::new(next_rect.right() + 14.0, trans_y + 8.0, 40.0, 40.0);

    actions.bind(ids::PLAYER_SHUFFLE, UiAction::ToggleShuffle);
    actions.bind(ids::PLAYER_PREV, UiAction::PrevTrack);
    actions.bind(ids::PLAYER_PLAY_PAUSE, UiAction::TogglePlayPause);
    actions.bind(ids::PLAYER_NEXT, UiAction::NextTrack);
    actions.bind(ids::PLAYER_REPEAT, UiAction::CycleRepeat);

    draw_button(scene, hits, &tokens, ButtonProps::icon_circle(ids::PLAYER_SHUFFLE, shuf_rect, IconKind::Shuffle, btn_state(app, ids::PLAYER_SHUFFLE, app.audio.shuffle, !has_track)));
    if app.audio.shuffle {
        scene.rounded_rect(Rect::new(shuf_rect.center().x - 2.0, shuf_rect.bottom() - 3.0, 4.0, 4.0), Corners::FULL, Some(tokens.primary.into()), None);
    }
    draw_button(scene, hits, &tokens, ButtonProps::icon_circle(ids::PLAYER_PREV, prev_rect, IconKind::SkipPrev, btn_state(app, ids::PLAYER_PREV, false, !has_track)));
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::PLAYER_PLAY_PAUSE,
            rect: play_rect,
            variant: ButtonVariant::PlayFab,
            icon: Some(if app.audio.playing { IconKind::Pause } else { IconKind::Play }),
            icon_size: 21.0,
            label: None,
            badge_text: None,
            state: btn_state(app, ids::PLAYER_PLAY_PAUSE, app.audio.playing, !has_track),
            icon_color_override: None,
            collapsed: false,
        },
    );
    draw_button(scene, hits, &tokens, ButtonProps::icon_circle(ids::PLAYER_NEXT, next_rect, IconKind::SkipNext, btn_state(app, ids::PLAYER_NEXT, false, !has_track)));
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_REPEAT,
            rep_rect,
            if app.audio.repeat == RepeatMode::One { IconKind::RepeatOne } else { IconKind::Repeat },
            btn_state(app, ids::PLAYER_REPEAT, app.audio.repeat != RepeatMode::Off, !has_track),
        ),
    );
    if app.audio.repeat != RepeatMode::Off {
        scene.rounded_rect(Rect::new(rep_rect.center().x - 2.0, rep_rect.bottom() - 3.0, 4.0, 4.0), Corners::FULL, Some(tokens.primary.into()), None);
    }

    // Inline Volume slider below transport.
    let mute_rect = Rect::new(left_x, vol_y - 2.0, 30.0, 30.0);
    actions.bind(ids::PLAYER_MUTE, UiAction::ToggleMute);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::PLAYER_MUTE,
            mute_rect,
            if app.audio.effective_volume() == 0 { IconKind::VolumeMuted } else { IconKind::VolumeHigh },
            btn_state(app, ids::PLAYER_MUTE, app.audio.muted, false),
        ),
    );
    let vol_rect = Rect::new(mute_rect.right() + 10.0, vol_y + 3.0, (left_w - 42.0).max(80.0), 20.0);
    draw_linear_slider(
        scene,
        hits,
        &tokens,
        ids::SANCTUARY_VOLUME,
        vol_rect,
        f32::from(app.audio.effective_volume()) / 100.0,
        app.hovered == Some(ids::SANCTUARY_VOLUME),
        app.active_drag == Some(ActiveDrag::Volume),
    );

    // 6. Right stage (`54%` width): borderless centered Lyrics or Queue pane.
    let right_inset = if viewport.width < 960.0 { 24.0 } else { 56.0 };
    let right_x = viewport.x + left_col_w + 16.0;
    let right_w = (viewport.right() - right_x - right_inset).max(240.0);
    let panel_rect = Rect::new(
        right_x,
        topbar.bottom() + 12.0,
        right_w,
        (viewport.bottom() - topbar.bottom() - 106.0).max(120.0),
    );
    hits.register(ids::SANCTUARY_SCROLL, panel_rect, HitKind::ScrollVertical, PointerCursor::Default);

    match app.right_dock_tab {
        PlayerTab::Lyrics => draw_sanctuary_lyrics(app, panel_rect, scene, hits, scrolls, actions),
        PlayerTab::Queue => draw_sanctuary_queue(app, panel_rect, scene, hits, scrolls, images, actions),
    }

    // 7. Floating bottom-center 2-tab pill (`Paroles | File d'attente`, zero Focus/Sleep Timer!).
    let tab_w = 280.0f32.min(viewport.width - 48.0);
    let tab_rect = Rect::new(
        viewport.x + (viewport.width - tab_w) * 0.5,
        viewport.bottom() - 64.0,
        tab_w,
        40.0,
    );
    let active_tab = usize::from(app.right_dock_tab == PlayerTab::Queue);
    let hov_tab = if app.hovered == Some(WidgetId::indexed(ids::SANCTUARY_TAB_PREFIX, 0)) {
        Some(0)
    } else if app.hovered == Some(WidgetId::indexed(ids::SANCTUARY_TAB_PREFIX, 1)) {
        Some(1)
    } else {
        None
    };
    actions.bind(WidgetId::indexed(ids::SANCTUARY_TAB_PREFIX, 0), UiAction::SelectDockTab(PlayerTab::Lyrics));
    actions.bind(WidgetId::indexed(ids::SANCTUARY_TAB_PREFIX, 1), UiAction::SelectDockTab(PlayerTab::Queue));
    scene.rounded_rect(
        tab_rect.inset(Edges::all(-1.0)),
        Corners::FULL,
        Some(tokens.surface_container_high.with_alpha(if tokens.is_dark { 0.90 } else { 0.94 }).into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );
    draw_segmented_tabs(
        scene,
        hits,
        &tokens,
        tab_rect,
        ids::SANCTUARY_TAB_PREFIX,
        &[s.tab_lyrics, s.tab_queue],
        active_tab,
        hov_tab,
    );
}
