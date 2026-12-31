//! Figma-aligned Desktop Sidebar (emblem-only brand, strictly 5 nav items, `+` New Playlist,
//! real playlist covers) and frameless TopBar (clean Search pill without magnifying glass or
//! `(Ctrl K)`, icon-only Listen Together + interactive session popover, Mini-Player trigger,
//! Settings trigger, update pill, real Google avatar, and vector window controls).

use mizu::geometry::{Corners, Edges, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, TextMeasurer, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, ImageFit, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::{draw_waveform_emblem, IconKind};
use mizu::widgets::list::{draw_vertical_scrollbar, visible_item_range};
use mizu::widgets::text_input::draw_text_input;
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_THUMB;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{extract_first_name, initials_from_name, Route, SettingsSection};
use crate::state::{ActiveDrag, MusicApp};

struct NavEntrySpec<'a> {
    id: WidgetId,
    icon: IconKind,
    label: &'a str,
    route: Route,
    badge: Option<&'a str>,
    gap_after: f32,
}

struct VisiblePlaylistRow {
    idx: usize,
    id: String,
    kind: String,
    title: String,
    subtitle: String,
    cover_url: Option<String>,
    hue: u16,
}

fn state_for(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

/// Renders the collapsible Desktop left Sidebar strictly matching Figma `Seaow Music · Desktop`.
pub fn draw_sidebar(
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
    let collapsed = app.sidebar_collapsed;

    scene.fill_rect(rect, tokens.sidebar_bg);
    scene.fill_rect(
        Rect::new(rect.right() - 1.0, rect.y, 1.0, rect.height),
        tokens.sidebar_border,
    );

    // Header (56px): pictogram-only circular waveform emblem + collapse toggle (zero app name text).
    let header_y = rect.y + 12.0;
    if collapsed {
        let emb_rect = Rect::new(rect.x + (rect.width - 34.0) * 0.5, header_y, 34.0, 34.0);
        hits.register(ids::SIDEBAR_EMBLEM, emb_rect, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(ids::SIDEBAR_EMBLEM, UiAction::ToggleSidebar);
        draw_waveform_emblem(scene, emb_rect, &tokens);
    } else {
        let emb_rect = Rect::new(rect.x + 16.0, header_y, 32.0, 32.0);
        hits.register(ids::SIDEBAR_EMBLEM, emb_rect, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(ids::SIDEBAR_EMBLEM, UiAction::Navigate(Route::Home));
        draw_waveform_emblem(scene, emb_rect, &tokens);

        let col_rect = Rect::new(rect.right() - 44.0, header_y, 32.0, 32.0);
        actions.bind(ids::SIDEBAR_COLLAPSE, UiAction::ToggleSidebar);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::icon_circle(
                ids::SIDEBAR_COLLAPSE,
                col_rect,
                IconKind::SidebarToggle,
                state_for(app, ids::SIDEBAR_COLLAPSE, false, false),
            ),
        );
    }

    // Navigation pills: strictly 5 items (Accueil, Explorer, Bibliothèque | Titres aimés, Téléchargements).
    let pad_x = 12.0;
    let pill_w = (rect.width - pad_x * 2.0).max(32.0);
    let mut y = rect.y + 62.0;

    let liked_badge = (!app.liked_tracks.is_empty()).then(|| app.liked_tracks.len().to_string());
    let dl_badge = (!app.offline_tracks.is_empty()).then(|| app.offline_tracks.len().to_string());

    let nav_items = [
        NavEntrySpec {
            id: ids::NAV_HOME,
            icon: IconKind::Home,
            label: s.nav_home,
            route: Route::Home,
            badge: None,
            gap_after: 2.0,
        },
        NavEntrySpec {
            id: ids::NAV_EXPLORE,
            icon: IconKind::Explore,
            label: s.nav_explore,
            route: Route::Explore,
            badge: None,
            gap_after: 2.0,
        },
        NavEntrySpec {
            id: ids::NAV_LIBRARY,
            icon: IconKind::Library,
            label: s.nav_library,
            route: Route::Library,
            badge: None,
            gap_after: 2.0,
        },
        NavEntrySpec {
            id: ids::NAV_LIKED,
            icon: IconKind::HeartOutline,
            label: s.nav_liked,
            route: Route::LikedSongs,
            badge: liked_badge.as_deref(),
            gap_after: 2.0,
        },
        NavEntrySpec {
            id: ids::NAV_DOWNLOADS,
            icon: IconKind::Download,
            label: s.nav_downloads,
            route: Route::Downloads,
            badge: dl_badge.as_deref(),
            gap_after: 0.0,
        },
    ];

    for item in nav_items {
        let active = app.route == item.route
            || (matches!(item.route, Route::Explore) && matches!(app.route, Route::Search(_)));
        let btn_rect = Rect::new(rect.x + pad_x, y, pill_w, 40.0);
        actions.bind(item.id, UiAction::Navigate(item.route));
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: item.id,
                rect: btn_rect,
                variant: ButtonVariant::NavPill,
                icon: Some(item.icon),
                icon_size: 18.0,
                label: Some(item.label),
                badge_text: item.badge,
                state: state_for(app, item.id, active, false),
                icon_color_override: None,
                collapsed,
            },
        );
        y += 40.0 + item.gap_after;
    }

    y += 16.0;
    if !collapsed {
        scene.text(
            Rect::new(rect.x + 20.0, y + 2.0, rect.width - 68.0, 22.0),
            s.sidebar_playlists,
            tokens.text_style(12.0, FontWeight::SemiBold, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let add_rect = Rect::new(rect.right() - 40.0, y, 26.0, 26.0);
        actions.bind(ids::SIDEBAR_NEW_PLAYLIST, UiAction::OpenCreatePlaylist);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::icon_circle(
                ids::SIDEBAR_NEW_PLAYLIST,
                add_rect,
                IconKind::Plus,
                state_for(app, ids::SIDEBAR_NEW_PLAYLIST, false, false),
            ),
        );
        y += 30.0;
    }

    // Scrollable user playlists list with real 34x34 covers + drag-and-drop reordering.
    let list_rect = Rect::new(
        rect.x,
        y,
        rect.width - 1.0,
        (rect.bottom() - y - 10.0).max(0.0),
    );
    app.last_sidebar_list_rect = Some(list_rect);
    let stride = 48.0;
    let total_h = app.playlists.len() as f32 * stride + 8.0;
    let scroll = scrolls.set_bounds(
        ids::SIDEBAR_PLAYLIST_SCROLL,
        list_rect.size(),
        Size::new(list_rect.width, total_h),
    );
    hits.register(
        ids::SIDEBAR_PLAYLIST_SCROLL,
        list_rect,
        HitKind::ScrollVertical,
        PointerCursor::Default,
    );

    let visible = visible_item_range(scroll.y, list_rect.height, stride, app.playlists.len());
    let active_col_id = match &app.route {
        Route::Collection { id, .. } => Some(id.clone()),
        _ => None,
    };

    let visible_items: Vec<VisiblePlaylistRow> = visible
        .map(|idx| {
            let pl = &app.playlists[idx];
            VisiblePlaylistRow {
                idx,
                id: pl.id.clone(),
                kind: pl.kind_slug().to_owned(),
                title: pl.title.clone(),
                subtitle: if pl.subtitle.trim().is_empty() {
                    s.sidebar_playlist_fallback.to_owned()
                } else {
                    pl.subtitle.clone()
                },
                cover_url: pl.cover_url.clone(),
                hue: pl.hue,
            }
        })
        .collect();

    let active_drag = app
        .playlist_drag
        .as_ref()
        .filter(|d| d.active)
        .map(|d| (d.from_index, d.current_y, d.grab_offset_y, d.lift.value(), d.dest_smooth.value()));

    let mut lifted_card: Option<crate::views::sidebar_drag::LiftedPlaylistCard> = None;
    if let Some((from_idx, _, _, _, _)) = active_drag {
        if let Some(pl) = app.playlists.get(from_idx) {
            lifted_card = Some(crate::views::sidebar_drag::LiftedPlaylistCard {
                title: pl.title.clone(),
                subtitle: if pl.subtitle.is_empty() {
                    s.sidebar_playlist_fallback.to_owned()
                } else {
                    pl.subtitle.clone()
                },
                cover_url: pl.cover_url.clone(),
                hue: pl.hue,
            });
        }
    }

    hits.push_clip(list_rect);
    scene.with_clip(list_rect, Corners::ZERO, |scene| {
        if let Some((_, _, _, lift, dest_smooth)) = active_drag {
            crate::views::sidebar_drag::draw_recessed_drop_pocket(
                scene,
                rect,
                list_rect,
                dest_smooth,
                stride,
                scroll.y,
                lift,
                &tokens,
            );
        }
        for item in visible_items {
            if active_drag.is_some_and(|(from, _, _, _, _)| from == item.idx) {
                continue;
            }
            let visual_slot = match active_drag {
                Some((from, _, _, _, dest_smooth)) => {
                    crate::views::sidebar_drag::displaced_row_slot(item.idx, from, dest_smooth)
                }
                None => item.idx as f32,
            };
            let item_y = list_rect.y + visual_slot * stride - scroll.y;
            let row_rect = Rect::new(rect.x + 10.0, item_y, rect.width - 20.0, 44.0);
            let wid = ids::sidebar_playlist(item.idx);
            let is_active = active_col_id.as_deref() == Some(item.id.as_str());
            let is_hovered = active_drag.is_none() && app.hovered == Some(wid);

            if is_active {
                scene.rounded_rect(
                    row_rect,
                    tokens.shapes.corners_md(),
                    Some(tokens.secondary_container.into()),
                    None,
                );
            } else if is_hovered {
                scene.rounded_rect(
                    row_rect,
                    tokens.shapes.corners_md(),
                    Some(tokens.hover_overlay().into()),
                    None,
                );
            }

            hits.register(
                wid,
                row_rect,
                HitKind::Interactive,
                if active_drag.is_some() {
                    PointerCursor::Grabbing
                } else {
                    PointerCursor::Pointer
                },
            );
            actions.bind(
                wid,
                UiAction::SelectSidebarPlaylist {
                    index: item.idx,
                    id: item.id,
                    kind: item.kind,
                },
            );

            let img_id = app.cover_for(images, item.cover_url.as_deref(), BUCKET_THUMB);
            if collapsed {
                let art = Rect::new(
                    row_rect.x + (row_rect.width - 34.0) * 0.5,
                    row_rect.y + 5.0,
                    34.0,
                    34.0,
                );
                draw_artwork(scene, art, tokens.shapes.corners_sm(), img_id, f32::from(item.hue), &tokens);
            } else {
                let art = Rect::new(row_rect.x + 6.0, row_rect.y + 5.0, 34.0, 34.0);
                draw_artwork(scene, art, tokens.shapes.corners_sm(), img_id, f32::from(item.hue), &tokens);
                let tx = art.right() + 10.0;
                let tw = (row_rect.right() - tx - 8.0).max(20.0);
                let fg = if is_active {
                    tokens.on_secondary_container
                } else {
                    tokens.on_surface
                };
                let sub_fg = if is_active {
                    tokens.on_secondary_container.with_alpha(0.80)
                } else {
                    tokens.on_surface_variant
                };
                scene.text(
                    Rect::new(tx, row_rect.y + 4.0, tw, 18.0),
                    item.title,
                    tokens.text_style(12.5, FontWeight::SemiBold, fg),
                    TextAlign::Start,
                    VerticalAlign::Center,
                    1,
                    true,
                );
                scene.text(
                    Rect::new(tx, row_rect.y + 22.0, tw, 16.0),
                    item.subtitle,
                    tokens.text_style(11.0, FontWeight::Regular, sub_fg),
                    TextAlign::Start,
                    VerticalAlign::Center,
                    1,
                    true,
                );
            }
        }
        draw_vertical_scrollbar(scene, list_rect, scroll, &tokens);
    });
    hits.pop_clip();

    // Render the lifted iPhone-style floating playlist card ABOVE the list clip so its 4-layer
    // drop shadow and scaled surface float unmistakably off the sidebar.
    if let (Some((_, cur_y, grab_off, lift, _)), Some(card)) = (active_drag, lifted_card) {
        crate::views::sidebar_drag::draw_lifted_playlist_card(
            app,
            rect,
            list_rect,
            &card,
            cur_y,
            grab_off,
            lift,
            collapsed,
            scene,
            images,
        );
    }

    // Full-height draggable sidebar resize border (`188..360px`, snaps to `72px` collapsed `< 112px`).
    let resize_handle = Rect::new(rect.right() - 4.0, rect.y, 8.0, rect.height);
    hits.register(
        ids::SIDEBAR_RESIZE,
        resize_handle,
        HitKind::Interactive,
        PointerCursor::ResizeEW,
    );
    let resize_hot = app.hovered == Some(ids::SIDEBAR_RESIZE)
        || app.active_drag == Some(ActiveDrag::SidebarResize);
    if resize_hot {
        scene.fill_rect(
            Rect::new(rect.right() - 2.0, rect.y, 2.0, rect.height),
            tokens.primary.with_alpha(0.65),
        );
    }
}

/// Renders the frameless `56px` TopBar matching Figma `Seaow Music · Desktop`.
#[allow(clippy::too_many_arguments)]
pub fn draw_topbar(
    app: &mut MusicApp,
    rect: Rect,
    window_width: f32,
    maximized: bool,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    hits.register(ids::TOPBAR_DRAG, rect, HitKind::WindowDrag, PointerCursor::Default);

    let cy = rect.center().y;
    let pad_x = 18.0;

    // 1. Back / Forward circular navigation buttons.
    let back_rect = Rect::new(rect.x + pad_x, cy - 16.0, 32.0, 32.0);
    let fwd_rect = Rect::new(back_rect.right() + 6.0, cy - 16.0, 32.0, 32.0);
    actions.bind(ids::TOPBAR_BACK, UiAction::GoBack);
    actions.bind(ids::TOPBAR_FWD, UiAction::GoForward);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_BACK,
            back_rect,
            IconKind::ChevronLeft,
            state_for(app, ids::TOPBAR_BACK, false, app.history_back.is_empty()),
        ),
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_FWD,
            fwd_rect,
            IconKind::ChevronRight,
            state_for(app, ids::TOPBAR_FWD, false, app.history_forward.is_empty()),
        ),
    );

    // 2. Right cluster first so the centered Search pill knows its exact collision-free bounds.
    let mut rx = rect.right() - 10.0;
    let win_specs = [
        (ids::WIN_CLOSE, IconKind::Close, UiAction::WindowClose, true),
        (
            ids::WIN_MAX,
            if maximized {
                IconKind::Restore
            } else {
                IconKind::Maximize
            },
            UiAction::WindowToggleMaximize,
            false,
        ),
        (ids::WIN_MIN, IconKind::Minimize, UiAction::WindowMinimize, false),
    ];
    for (id, icon, act, is_close) in win_specs {
        let btn = Rect::new(rx - 34.0, cy - 16.0, 34.0, 32.0);
        actions.bind(id, act);
        let st = state_for(app, id, false, false);
        let bg = if is_close && st.hovered {
            Some(tokens.error.into())
        } else if st.hovered {
            Some(tokens.hover_overlay().into())
        } else {
            None
        };
        if let Some(fill) = bg {
            scene.rounded_rect(btn, Corners::all(8.0), Some(fill), None);
        }
        hits.register(id, btn, HitKind::Interactive, PointerCursor::Pointer);
        let fg = if is_close && st.hovered {
            tokens.on_error
        } else {
            tokens.on_surface_variant
        };
        mizu::widgets::icons::draw_icon(scene, icon, btn.inset(Edges::all(8.5)), fg);
        rx = btn.x - 4.0;
    }

    rx -= 8.0;
    scene.fill_rect(Rect::new(rx, cy - 10.0, 1.0, 20.0), tokens.sidebar_border);
    rx -= 10.0;

    // Google Account chip (clicks open Settings -> Account).
    let avatar_url = app.auth.avatar_url.clone();
    let full_name = app.auth.full_name.clone();
    if app.auth.signed_in {
        let first = extract_first_name(&full_name);
        let chip_w = if let Some(ref f) = first {
            (46.0 + f.chars().count().min(14) as f32 * 7.2).clamp(72.0, 140.0)
        } else {
            34.0
        };
        let chip_rect = Rect::new(rx - chip_w, cy - 17.0, chip_w, 34.0);
        let hovered = app.hovered == Some(ids::TOPBAR_ACCOUNT);
        scene.rounded_rect(
            chip_rect,
            Corners::all(17.0),
            Some(
                if hovered {
                    tokens.surface_container_highest
                } else {
                    tokens.surface_container_high
                }
                .into(),
            ),
            Some(BorderStroke::new(tokens.outline_variant, 1.0)),
        );
        hits.register(ids::TOPBAR_ACCOUNT, chip_rect, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(ids::TOPBAR_ACCOUNT, UiAction::OpenSettings(SettingsSection::Account));

        let av_rect = Rect::new(chip_rect.x + 4.0, chip_rect.y + 4.0, 26.0, 26.0);
        let av_img = app.cover_for(images, avatar_url.as_deref(), BUCKET_THUMB);
        if let Some(img_id) = av_img {
            scene.image(av_rect, Corners::all(13.0), img_id, ImageFit::Cover);
        } else {
            scene.rounded_rect(av_rect, Corners::all(13.0), Some(tokens.primary_container.into()), None);
            let init = initials_from_name(&full_name);
            scene.text(
                av_rect,
                if init.is_empty() { "S".to_owned() } else { init },
                tokens.text_style(11.0, FontWeight::Bold, tokens.on_primary_container),
                TextAlign::Center,
                VerticalAlign::Center,
                1,
                false,
            );
        }
        if let Some(name) = first {
            scene.text(
                Rect::new(av_rect.right() + 7.0, chip_rect.y, chip_w - 40.0, chip_rect.height),
                name,
                tokens.text_style(12.0, FontWeight::Medium, tokens.on_surface),
                TextAlign::Start,
                VerticalAlign::Center,
                1,
                true,
            );
        }
        rx = chip_rect.x - 6.0;
    }

    // Settings gear button.
    let set_rect = Rect::new(rx - 34.0, cy - 17.0, 34.0, 34.0);
    actions.bind(ids::TOPBAR_SETTINGS, UiAction::OpenSettings(SettingsSection::Appearance));
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_SETTINGS,
            set_rect,
            IconKind::Settings,
            state_for(
                app,
                ids::TOPBAR_SETTINGS,
                matches!(app.overlay, crate::model::OverlayState::Settings),
                false,
            ),
        ),
    );
    rx = set_rect.x - 4.0;

    // Mini-Player button.
    let mini_rect = Rect::new(rx - 34.0, cy - 17.0, 34.0, 34.0);
    actions.bind(ids::TOPBAR_MINI, UiAction::ToggleMiniPlayer);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_MINI,
            mini_rect,
            IconKind::MiniPlayer,
            state_for(app, ids::TOPBAR_MINI, false, false),
        ),
    );
    rx = mini_rect.x - 4.0;

    // Icon-only Listen Together button (`Users` icon, zero text label per Figma spec).
    let lt_rect = Rect::new(rx - 34.0, cy - 17.0, 34.0, 34.0);
    actions.bind(ids::TOPBAR_TOGETHER, UiAction::ToggleTogether);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::TOPBAR_TOGETHER,
            lt_rect,
            IconKind::ListenTogether,
            state_for(
                app,
                ids::TOPBAR_TOGETHER,
                app.together_popover_open || app.together_code.is_some(),
                false,
            ),
        ),
    );
    rx = lt_rect.x - 6.0;

    // Update Ready pill (strictly when a verified signed update is staged on disk).
    if app.updater.stage == "ready" && rx - (fwd_rect.right() + 220.0) > 120.0 {
        let up_rect = Rect::new(rx - 106.0, cy - 15.0, 106.0, 30.0);
        actions.bind(ids::TOPBAR_UPDATE_PILL, UiAction::OpenSettings(SettingsSection::About));
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::TOPBAR_UPDATE_PILL,
                up_rect,
                None,
                s.update_pill,
                state_for(app, ids::TOPBAR_UPDATE_PILL, false, false),
            ),
        );
        rx = up_rect.x - 8.0;
    }

    // 3. Search pill centered on the full window horizontal axis (NO magnifying glass or `(Ctrl K)`).
    let min_x = fwd_rect.right() + 16.0;
    let max_right = (rx - 16.0).max(min_x + 140.0);
    let avail_w = (max_right - min_x).max(140.0);
    let center_x = window_width * 0.5;
    let sym_w = ((max_right - center_x).min(center_x - min_x) * 2.0).max(0.0);
    let search_w = if sym_w >= 260.0 {
        sym_w.min(420.0)
    } else {
        avail_w.min(360.0)
    };
    let ideal_x = center_x - search_w * 0.5;
    let search_x = ideal_x.clamp(min_x, (max_right - search_w).max(min_x));
    let search_rect = Rect::new(search_x, cy - 19.0, search_w, 38.0);
    actions.bind(ids::TOPBAR_SEARCH, UiAction::FocusSearch);
    actions.bind(ids::TOPBAR_SEARCH_CLEAR, UiAction::ClearSearch);
    draw_text_input(
        scene,
        hits,
        measurer,
        &tokens,
        ids::TOPBAR_SEARCH,
        ids::TOPBAR_SEARCH_CLEAR,
        search_rect,
        s.search_placeholder,
        &app.search_input,
        app.hovered == Some(ids::TOPBAR_SEARCH),
        app.hovered == Some(ids::TOPBAR_SEARCH_CLEAR),
    );

    // Listen Together interactive popover anchored cleanly beneath its icon with smooth reveal.
    if app.together_popover_open {
        let lt_t = app.transitions.together.value();
        if lt_t < 0.995 {
            scene.with_opacity(lt_t.clamp(0.0, 1.0), |scene| {
                scene.with_transform(0.0, (1.0 - lt_t) * -8.0, |scene| {
                    crate::views::together::draw_together_popover(
                        app, lt_rect, scene, hits, measurer, actions,
                    );
                });
            });
        } else {
            crate::views::together::draw_together_popover(app, lt_rect, scene, hits, measurer, actions);
        }
    }
}
