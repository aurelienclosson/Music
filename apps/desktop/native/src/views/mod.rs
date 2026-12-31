//! Top-level Desktop shell composition computed with `mizu::layout::LayoutTree` (`taffy 0.17`),
//! supporting:
//! - Frameless `372x128` Mini-Player mode
//! - Zero-relayout DXGI `Present1` dirty-rect fast path when only the `PlayerBar` `PixelWave` ticks
//! - Fullscreen Sanctuary Expanded Player overlay
//! - Settings, Track `···` Context Menu, Add to Playlist Picker, Playlist CRUD modals, and Toast.

pub mod banner;
pub mod browse;
pub mod chrome;
pub mod home;
pub mod mini_player;
pub mod overlays;
mod overlays_modals;
pub mod player;
pub mod playlist;
pub mod sanctuary;
mod sanctuary_panels;
pub mod settings;
pub mod settings_panes;
pub mod settings_system;
pub mod shelves;
pub mod sidebar_drag;
pub mod together;

use engine::catalog::model::Kind;
use mizu::color::{Color, GradientStop, LinearGradient, RadialGradient};
use mizu::geometry::{Corners, Edges, Point, Rect, Size};
use mizu::layout::{HitKind, LayoutStyle, LayoutTree, PointerCursor};
use mizu::platform::AppContext;
use mizu::scene::{BorderStroke, FontWeight, ImageFit, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::icons::draw_playing_bars;
use mizu::widgets::list::draw_vertical_scrollbar;

use crate::ids::{self, ActionMap};
use crate::model::{OverlayState, Route, WindowMode};
use crate::state::MusicApp;

/// Renders the active frame (Mini-Player, partial dirty-rect PlayerBar, or full Desktop shell).
pub fn render_root(
    app: &mut MusicApp,
    ctx: &mut AppContext<'_>,
    scene: &mut SceneBuilder,
    actions: &mut ActionMap,
) {
    if app.window_mode == WindowMode::MiniPlayer {
        app.last_full_layout_valid = false;
        scene.clear_dirty_rect();
        mini_player::render_mini_player(app, ctx, scene, actions);
        return;
    }

    // True zero-relayout, zero-main-redraw fast path when DXGI/Cairo authorized a bounded
    // dirty-rect frame strictly for the animating `PlayerBar` (`PixelWave` scrubber) + optional
    // single visible 3-bar playing spectrum on stage (2-rect DXGI `Present1` at native 120 Hz!).
    if let Some(dirty) = scene.dirty_rect() {
        if app.can_partial_render_player_bar(dirty) {
            if let Some(player_rect) = app.last_player_rect {
                let tokens = app.tokens();
                if let Some((cov, hue)) = app.active_immersion_source() {
                    let pal = app.sanctuary_palette(cov.as_deref(), hue);
                    scene.clear_color(if tokens.is_dark { pal.dark_canvas } else { pal.light_canvas });
                } else {
                    scene.clear_color(tokens.background);
                }
                player::render_player_bar_partial(app, player_rect, scene, ctx.images);
                if !app.stage_playing_bars.is_empty() {
                    let tokens = app.tokens();
                    let row_bg = tokens
                        .secondary_container
                        .with_alpha(if tokens.is_dark { 0.85 } else { 0.92 });
                    for &bars_rect in &app.stage_playing_bars {
                        let bars_dirty = Rect::new(
                            bars_rect.x - 2.0,
                            bars_rect.y - 2.0,
                            bars_rect.width + 4.0,
                            bars_rect.height + 4.0,
                        );
                        scene.add_extra_dirty_rect(bars_dirty);
                        scene.fill_rect(bars_dirty, row_bg);
                        draw_playing_bars(
                            scene,
                            bars_rect,
                            app.audio.wave_phase,
                            app.audio.playing,
                            tokens.primary,
                        );
                    }
                }
                return;
            }
        }
    }

    scene.clear_dirty_rect();
    render_shell(app, ctx, scene, actions);
}

fn render_shell(
    app: &mut MusicApp,
    ctx: &mut AppContext<'_>,
    scene: &mut SceneBuilder,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    scene.clear_color(tokens.background);
    actions.clear();
    app.stage_playing_bars.clear();

    let vp = ctx.viewport;
    if vp.width < 100.0 || vp.height < 100.0 {
        return;
    }

    // If fullscreen Sanctuary is fully open (or directly snapped open), render it exclusively.
    let sanc_t = if app.expanded_player
        && !app.transitions.sanctuary.is_moving()
        && app.transitions.sanctuary.target() < 0.5
    {
        1.0
    } else {
        app.transitions.sanctuary.value()
    };
    let sanc_visible = app.transitions.sanctuary_visible() || app.expanded_player;
    if sanc_visible && sanc_t >= 0.995 {
        app.last_full_layout_valid = false;
        sanctuary::draw_sanctuary(
            app,
            Rect::from_origin_size(Point::ZERO, vp),
            ctx.maximized,
            scene,
            ctx.hits,
            ctx.scrolls,
            ctx.images,
            actions,
        );
        draw_overlays_and_toast(app, vp, ctx, scene, actions);
        return;
    }

    // Compute primary shell geometry via Taffy 0.17 Flexbox.
    let sidebar_w = if app.sidebar_collapsed {
        72.0
    } else {
        app.sidebar_width.clamp(188.0, 360.0)
    };
    let show_dock = app.right_dock_open && vp.width >= 960.0;

    let mut tree = LayoutTree::new();
    let sidebar_node = tree.new_leaf(LayoutStyle::column().width(sidebar_w).fill_height());
    let topbar_node = tree.new_leaf(LayoutStyle::row().fill_width().height(56.0));
    let stage_node = tree.new_leaf(LayoutStyle::column().flex_grow(1.0).fill_height());
    let dock_node = show_dock.then(|| tree.new_leaf(LayoutStyle::column().width(320.0).fill_height()));

    let mid_children: Vec<_> = match dock_node {
        Some(dn) => vec![stage_node, dn],
        None => vec![stage_node],
    };
    let mid_row = tree.new_with_children(
        LayoutStyle::row().fill_width().flex_grow(1.0),
        &mid_children,
    );
    let player_node = tree.new_leaf(LayoutStyle::row().fill_width().height(98.0));
    let right_col = tree.new_with_children(
        LayoutStyle::column().flex_grow(1.0).fill_height(),
        &[topbar_node, mid_row, player_node],
    );
    let root = tree.new_with_children(
        LayoutStyle::row().size(vp.width, vp.height),
        &[sidebar_node, right_col],
    );

    tree.compute(root, vp, ctx.text_measurer);
    let rects = tree.resolve_absolute_rects(root, Point::ZERO);

    let sidebar_rect = rects[&sidebar_node];
    let topbar_rect = rects[&topbar_node];
    let stage_rect = rects[&stage_node];
    let player_rect = rects[&player_node];
    app.last_player_rect = Some(player_rect);
    app.last_full_layout_valid = true;

    // 0. Apple Music iOS 26.4-style full-page cover-colored atmospheric canvas across the entire
    // right pane (behind TopBar + full scrollable tracklist + PlayerBar surround, zero hard cut).
    if let Some((cov, hue)) = app.active_immersion_source() {
        let pal = app.sanctuary_palette(cov.as_deref(), hue);
        let canvas_base = if tokens.is_dark { pal.dark_canvas } else { pal.light_canvas };
        let aura_img = app.aura_for(ctx.images, cov.as_deref());
        scene.clear_color(canvas_base);
        let right_pane = Rect::new(
            topbar_rect.x,
            0.0,
            (vp.width - topbar_rect.x).max(0.0),
            vp.height,
        );
        scene.with_clip(right_pane, Corners::ZERO, |scene| {
            scene.fill_rect(right_pane, canvas_base);
            let rw = right_pane.width;
            let rh = right_pane.height;
            let max_d = rw.max(rh);
            let draw_bg_orb = |scene: &mut SceneBuilder, cx: f32, cy: f32, rad: f32, col: Color| {
                let r = Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0);
                scene.rounded_rect(
                    r,
                    Corners::FULL,
                    Some(
                        RadialGradient::centered(vec![
                            GradientStop::new(0.0, col),
                            GradientStop::new(0.48, col.multiply_alpha(0.48)),
                            GradientStop::new(1.0, col.with_alpha(0.0)),
                        ])
                        .into(),
                    ),
                    None,
                );
            };
            let a_hi = if tokens.is_dark { 0.34 } else { 0.22 };
            let a_lo = if tokens.is_dark { 0.24 } else { 0.16 };
            draw_bg_orb(scene, right_pane.x + rw * 0.28, rh * 0.14, max_d * 0.68, pal.top_color.with_alpha(a_hi));
            draw_bg_orb(scene, right_pane.x + rw * 0.78, rh * 0.22, max_d * 0.62, pal.vibrant_color.with_alpha(a_hi));
            draw_bg_orb(scene, right_pane.x + rw * 0.44, rh * 0.86, max_d * 0.65, pal.bottom_color.with_alpha(a_lo));
            if let Some(aura_id) = aura_img {
                scene.image_with_opacity(
                    right_pane,
                    Corners::ZERO,
                    aura_id,
                    ImageFit::Cover,
                    if tokens.is_dark { 0.18 } else { 0.11 },
                );
            }
            scene.fill_rect(
                right_pane,
                LinearGradient::vertical(vec![
                    GradientStop::new(0.00, canvas_base.with_alpha(0.24)),
                    GradientStop::new(0.42, canvas_base.with_alpha(0.44)),
                    GradientStop::new(0.75, canvas_base.with_alpha(0.78)),
                    GradientStop::new(1.00, canvas_base.with_alpha(0.92)),
                ]),
            );
        });
    }

    // 1. Main scrollable content stage.
    ctx.hits
        .register(ids::MAIN_SCROLL, stage_rect, HitKind::ScrollVertical, PointerCursor::Default);
    let cur_scroll = ctx.scrolls.get(ids::MAIN_SCROLL);

    ctx.hits.push_clip(stage_rect);
    let mut content_h = stage_rect.height;
    let route_t = app.transitions.route.value();
    scene.with_clip(stage_rect, Corners::ZERO, |scene| {
        let mut draw_stage_inner = |scene: &mut SceneBuilder| {
            if !app.auth.signed_in && app.home_shelves.is_empty() && app.playlists.is_empty() {
                browse::draw_signed_out_view(app, stage_rect, scene, ctx.hits, actions);
            } else {
                let route = app.route.clone();
                content_h = match route {
                    Route::Home => home::draw_home_view(
                        app,
                        stage_rect,
                        cur_scroll.y,
                        scene,
                        ctx.hits,
                        ctx.scrolls,
                        ctx.text_measurer,
                        ctx.images,
                        actions,
                    ),
                    Route::Explore => browse::draw_explore_view(
                        app,
                        stage_rect,
                        cur_scroll.y,
                        scene,
                        ctx.hits,
                        ctx.scrolls,
                        ctx.text_measurer,
                        ctx.images,
                        actions,
                    ),
                    Route::Library => browse::draw_library_view(
                        app,
                        stage_rect,
                        cur_scroll.y,
                        scene,
                        ctx.hits,
                        ctx.text_measurer,
                        ctx.images,
                        actions,
                    ),
                    Route::LikedSongs => {
                        let tracks = app.liked_tracks.clone();
                        let cover = tracks.first().and_then(|t| t.cover_url.clone());
                        let author = app.auth.full_name.clone();
                        playlist::draw_collection_view(
                            app,
                            stage_rect,
                            cur_scroll.y,
                            s.overline_playlist,
                            s.nav_liked,
                            &author,
                            cover.as_deref(),
                            28,
                            &tracks,
                            None,
                            None,
                            scene,
                            ctx.hits,
                            ctx.images,
                            actions,
                        )
                    }
                    Route::Downloads => {
                        let tracks = app.offline_tracks.clone();
                        let cover = tracks.first().and_then(|t| t.cover_url.clone());
                        playlist::draw_collection_view(
                            app,
                            stage_rect,
                            cur_scroll.y,
                            s.overline_downloads,
                            s.nav_downloads,
                            "",
                            cover.as_deref(),
                            152,
                            &tracks,
                            None,
                            None,
                            scene,
                            ctx.hits,
                            ctx.images,
                            actions,
                        )
                    }
                    Route::Collection { ref id, .. } => {
                        if let Some(col) = app.active_collection.clone().filter(|c| c.id == *id) {
                            let overline = match col.kind {
                                Kind::Album => s.overline_album,
                                Kind::Artist => s.overline_artist,
                                Kind::Podcast => s.overline_podcast,
                                _ => s.overline_playlist,
                            };
                            let author = if !col.author.is_empty() {
                                col.author.as_str()
                            } else {
                                col.subtitle.as_str()
                            };
                            let cont = col.continuation.as_deref().map(|tok| (col.id.as_str(), tok));
                            let meta = playlist::CollectionHeaderActions {
                                id: col.id.as_str(),
                                kind: col.kind_slug(),
                                title: col.title.as_str(),
                                description: col.description.as_str(),
                                cover_url: col.cover_url.as_deref(),
                                hue: col.hue,
                                editable: col.editable,
                            };
                            playlist::draw_collection_view(
                                app,
                                stage_rect,
                                cur_scroll.y,
                                overline,
                                &col.title,
                                author,
                                col.cover_url.as_deref(),
                                col.hue,
                                &col.tracks,
                                cont,
                                Some(meta),
                                scene,
                                ctx.hits,
                                ctx.images,
                                actions,
                            )
                        } else {
                            let known = app.playlists.iter().find(|p| p.id == *id).cloned();
                            let title = known
                                .as_ref()
                                .map_or(s.loading, |p| p.title.as_str())
                                .to_owned();
                            let author = known
                                .as_ref()
                                .map(|p| p.subtitle.clone())
                                .unwrap_or_default();
                            let cover = known.as_ref().and_then(|p| p.cover_url.clone());
                            let hue = known.as_ref().map_or(28, |p| p.hue);
                            playlist::draw_collection_view(
                                app,
                                stage_rect,
                                cur_scroll.y,
                                s.overline_playlist,
                                &title,
                                &author,
                                cover.as_deref(),
                                hue,
                                &[],
                                None,
                                None,
                                scene,
                                ctx.hits,
                                ctx.images,
                                actions,
                            )
                        }
                    }
                    Route::Artist { ref id } => playlist::draw_artist_view(
                        app,
                        id,
                        stage_rect,
                        cur_scroll.y,
                        scene,
                        ctx.hits,
                        ctx.scrolls,
                        ctx.images,
                        actions,
                    ),
                    Route::Search(ref q) => browse::draw_search_view(
                        app,
                        q,
                        stage_rect,
                        cur_scroll.y,
                        scene,
                        ctx.hits,
                        ctx.scrolls,
                        ctx.images,
                        actions,
                    ),
                };
            }
        };
        if route_t < 0.995 {
            let alpha = 0.25 + 0.75 * route_t;
            let dy = (1.0 - route_t) * 14.0;
            scene.with_opacity(alpha, |scene| {
                scene.with_transform(0.0, dy, draw_stage_inner);
            });
        } else {
            draw_stage_inner(scene);
        }
        let updated = ctx
            .scrolls
            .set_bounds(ids::MAIN_SCROLL, stage_rect.size(), Size::new(stage_rect.width, content_h));
        draw_vertical_scrollbar(scene, stage_rect, updated, &tokens);
    });
    ctx.hits.pop_clip();

    // 2. Optional 320px right dock (`Paroles | File d'attente`).
    if let Some(dn) = dock_node {
        player::draw_right_dock(
            app,
            rects[&dn],
            scene,
            ctx.hits,
            ctx.scrolls,
            ctx.images,
            actions,
        );
    }

    // 3. Left Sidebar + floating Player Bar + frameless TopBar.
    chrome::draw_sidebar(app, sidebar_rect, scene, ctx.hits, ctx.scrolls, ctx.images, actions);
    player::draw_player_bar(app, player_rect, scene, ctx.hits, ctx.images, actions);
    chrome::draw_topbar(
        app,
        topbar_rect,
        vp.width,
        ctx.maximized,
        scene,
        ctx.hits,
        ctx.text_measurer,
        ctx.images,
        actions,
    );

    // 4. Smoothly animating Sanctuary slide+fade overlay while opening or closing (`0 < sanc_t < 1`).
    if sanc_visible {
        app.last_full_layout_valid = false;
        let dy = (1.0 - sanc_t) * 38.0;
        scene.with_opacity(sanc_t.clamp(0.0, 1.0), |scene| {
            scene.with_transform(0.0, dy, |scene| {
                sanctuary::draw_sanctuary(
                    app,
                    Rect::from_origin_size(Point::ZERO, vp),
                    ctx.maximized,
                    scene,
                    ctx.hits,
                    ctx.scrolls,
                    ctx.images,
                    actions,
                );
            });
        });
    }

    // 5. Overlays (Settings, Track menu, Playlist Picker, Playlist CRUD modals) & Toast.
    draw_overlays_and_toast(app, vp, ctx, scene, actions);
}

fn draw_overlays_and_toast(
    app: &mut MusicApp,
    vp: Size,
    ctx: &mut AppContext<'_>,
    scene: &mut SceneBuilder,
    actions: &mut ActionMap,
) {
    let vp_rect = Rect::from_origin_size(Point::ZERO, vp);
    let has_overlay = !matches!(app.overlay, OverlayState::None);
    let ov_t = app.transitions.overlay.value();
    if has_overlay {
        let mut draw_ov = |scene: &mut SceneBuilder| match app.overlay {
            OverlayState::None => {}
            OverlayState::Settings => {
                settings::draw_settings_modal(
                    app,
                    vp_rect,
                    scene,
                    ctx.hits,
                    ctx.scrolls,
                    ctx.text_measurer,
                    ctx.images,
                    actions,
                );
            }
            _ => {
                overlays::draw_overlay(
                    app,
                    vp_rect,
                    scene,
                    ctx.hits,
                    ctx.scrolls,
                    ctx.text_measurer,
                    ctx.images,
                    actions,
                );
            }
        };
        if ov_t < 0.995 {
            scene.with_opacity(ov_t.clamp(0.0, 1.0), draw_ov);
        } else {
            draw_ov(scene);
        }
    }

    if let Some((ref msg, _)) = app.last_toast {
        let tokens = app.tokens();
        let style = tokens.text_style(12.5, FontWeight::Medium, tokens.on_surface);
        let max_pill_w = (vp.width - 48.0).max(220.0);
        let measured = ctx
            .text_measurer
            .measure(msg, &style, Some((max_pill_w - 44.0).max(160.0)), 2);
        let tw = (measured.width + 48.0).clamp(200.0, max_pill_w);
        let th = (measured.height + 18.0).max(38.0);
        let toast_rect = Rect::new((vp.width - tw) * 0.5, vp.height - 114.0 - th, tw, th);
        scene.rounded_rect(
            toast_rect,
            Corners::all(th * 0.5),
            Some(tokens.surface_container_highest.into()),
            Some(BorderStroke::new(tokens.outline_variant, 1.0)),
        );
        scene.text(
            toast_rect.inset(Edges::symmetric(4.0, 18.0)),
            msg,
            style,
            TextAlign::Center,
            VerticalAlign::Center,
            2,
            false,
        );
    }
}
