//! Explore (3 tabs), Library (5 tabs + New Playlist), Live Search, and Signed-Out onboarding views.

use engine::catalog::model::Kind;
use mizu::geometry::{Point, Rect};
use mizu::layout::{HitTester, ScrollRegistry, TextMeasurer, WidgetId};
use mizu::scene::{FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps};
use mizu::widgets::card::{draw_media_card, MediaCardProps};
use mizu::widgets::icons::{draw_waveform_emblem, IconKind};
use mizu::widgets::tabs::draw_typographic_tabs;
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_CARD;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{ExploreTab, LibraryTab, Route, ShelfItem, UiShelf};
use crate::state::MusicApp;
use crate::views::shelves::{draw_media_shelf, draw_two_col_tracks};

/// Draws the Explore view with 3 typographic sub-tabs (`À la une · Nouveautés · Classements`).
#[allow(clippy::too_many_arguments)]
pub fn draw_explore_view(
    app: &mut MusicApp,
    viewport: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let pad_x = 28.0;
    let x = viewport.x + pad_x;
    let w = (viewport.width - pad_x * 2.0).max(320.0);
    let mut y = viewport.y + 18.0 - scroll_y;
    let start_y = y;

    scene.text(
        Rect::new(x, y, w, 38.0),
        s.nav_explore,
        tokens.text_style(28.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    y += 46.0;

    let labels = [s.explore_tab_featured, s.explore_tab_new, s.explore_tab_charts];
    let hov = ExploreTab::ALL
        .iter()
        .position(|t| app.hovered == Some(WidgetId::indexed(ids::EXPLORE_TAB_PREFIX, t.index())));
    for t in ExploreTab::ALL {
        actions.bind(
            WidgetId::indexed(ids::EXPLORE_TAB_PREFIX, t.index()),
            UiAction::SelectExploreTab(t),
        );
    }
    draw_typographic_tabs(
        scene,
        hits,
        measurer,
        &tokens,
        Point::new(x, y),
        ids::EXPLORE_TAB_PREFIX,
        &labels,
        app.explore_tab.index(),
        hov,
    );
    y += 42.0;

    let shelves: Vec<UiShelf> = app.active_explore_shelves().to_vec();
    if shelves.is_empty() {
        scene.text(
            Rect::new(x, y + 8.0, w, 24.0),
            s.loading,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        return (y - start_y) + 80.0;
    }

    for (idx, shelf) in shelves.iter().enumerate() {
        let h = draw_media_shelf(
            app,
            100 + idx,
            &shelf.title,
            &shelf.items,
            x,
            y,
            w,
            viewport,
            scene,
            hits,
            scrolls,
            images,
            actions,
        );
        if h > 0.0 {
            y += h + 28.0;
        }
    }
    (y - start_y) + 24.0
}

/// Draws the Library view (`Playlists · Albums · Titres · Artistes · Téléchargés` + New Playlist).
#[allow(clippy::too_many_arguments)]
pub fn draw_library_view(
    app: &mut MusicApp,
    viewport: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let pad_x = 28.0;
    let x = viewport.x + pad_x;
    let w = (viewport.width - pad_x * 2.0).max(320.0);
    let mut y = viewport.y + 18.0 - scroll_y;
    let start_y = y;

    scene.text(
        Rect::new(x, y, w - 180.0, 38.0),
        s.nav_library,
        tokens.text_style(28.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    let new_btn = Rect::new(x + w - 168.0, y + 2.0, 168.0, 36.0);
    actions.bind(ids::LIB_NEW_PLAYLIST, UiAction::OpenCreatePlaylist);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::LIB_NEW_PLAYLIST,
            new_btn,
            Some(IconKind::Plus),
            s.lib_new_playlist,
            InteractionState {
                hovered: app.hovered == Some(ids::LIB_NEW_PLAYLIST),
                ..InteractionState::default()
            },
        ),
    );
    y += 48.0;

    let labels = [
        s.lib_tab_playlists,
        s.lib_tab_albums,
        s.lib_tab_songs,
        s.lib_tab_artists,
        s.lib_tab_downloaded,
    ];
    let hov = LibraryTab::ALL
        .iter()
        .position(|t| app.hovered == Some(WidgetId::indexed(ids::LIB_TAB_PREFIX, t.index())));
    for t in LibraryTab::ALL {
        actions.bind(
            WidgetId::indexed(ids::LIB_TAB_PREFIX, t.index()),
            UiAction::SelectLibraryTab(t),
        );
    }
    draw_typographic_tabs(
        scene,
        hits,
        measurer,
        &tokens,
        Point::new(x, y),
        ids::LIB_TAB_PREFIX,
        &labels,
        app.library_tab.index(),
        hov,
    );
    y += 44.0;

    match app.library_tab {
        LibraryTab::Songs => {
            let tracks = app.liked_tracks.clone();
            let h = draw_two_col_tracks(app, "lib_s", &tracks, x, y, w, viewport, scene, hits, images, actions);
            return (y - start_y) + h + 28.0;
        }
        LibraryTab::Downloaded => {
            let tracks = app.offline_tracks.clone();
            let h = draw_two_col_tracks(app, "lib_d", &tracks, x, y, w, viewport, scene, hits, images, actions);
            return (y - start_y) + h + 28.0;
        }
        _ => {}
    }

    let filtered: Vec<_> = app
        .playlists
        .iter()
        .filter(|c| match app.library_tab {
            LibraryTab::Albums => c.kind == Kind::Album,
            LibraryTab::Artists => c.kind == Kind::Artist,
            _ => c.kind != Kind::Album && c.kind != Kind::Artist,
        })
        .cloned()
        .collect();

    let card_w = 172.0;
    let card_h = 222.0;
    let gap = 18.0;
    let cols = (((w + gap) / (card_w + gap)).floor() as usize).max(1);

    for (idx, pl) in filtered.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cx = x + col as f32 * (card_w + gap);
        let cy = y + row as f32 * (card_h + 18.0);
        if cy + card_h < viewport.y - 120.0 || cy > viewport.bottom() + 120.0 {
            continue;
        }
        let cid = ids::shelf_card(200, idx);
        let pid = ids::shelf_card_play(200, idx);
        let img = app.cover_for(images, pl.cover_url.as_deref(), BUCKET_CARD);
        let sub = if !pl.subtitle.is_empty() {
            pl.subtitle.as_str()
        } else {
            pl.author.as_str()
        };
        if pl.kind == Kind::Artist {
            actions.bind(cid, UiAction::Navigate(Route::Artist { id: pl.id.clone() }));
        } else {
            actions.bind(
                cid,
                UiAction::Navigate(Route::Collection {
                    id: pl.id.clone(),
                    kind: pl.kind_slug().to_owned(),
                }),
            );
            actions.bind(
                pid,
                UiAction::PlayCollection {
                    id: pl.id.clone(),
                    kind: pl.kind_slug().to_owned(),
                    shuffle: true,
                },
            );
        }
        draw_media_card(
            scene,
            hits,
            &tokens,
            MediaCardProps {
                card_id: cid,
                play_id: pid,
                rect: Rect::new(cx, cy, card_w, card_h),
                title: &pl.title,
                subtitle: sub,
                image_id: img,
                fallback_hue: f32::from(pl.hue),
                circular: pl.kind == Kind::Artist,
                offline: false,
                hovered: app.hovered == Some(cid),
                play_hovered: app.hovered == Some(pid),
            },
        );
    }

    let rows = filtered.len().div_ceil(cols).max(1);
    (y - start_y) + rows as f32 * (card_h + 18.0) + 24.0
}

/// Draws live Search results (tracks + albums/playlists/artists).
#[allow(clippy::too_many_arguments)]
pub fn draw_search_view(
    app: &mut MusicApp,
    query: &str,
    viewport: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let pad_x = 28.0;
    let x = viewport.x + pad_x;
    let w = (viewport.width - pad_x * 2.0).max(320.0);
    let mut y = viewport.y + 18.0 - scroll_y;
    let start_y = y;

    scene.text(
        Rect::new(x, y, w, 36.0),
        format!("{} \u{00ab} {query} \u{00bb}", s.search_results_for),
        tokens.text_style(24.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    y += 48.0;

    if app.loading_search && app.search_tracks.is_empty() && app.search_others.is_empty() {
        scene.text(
            Rect::new(x, y, w, 24.0),
            s.loading,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        return (y - start_y) + 80.0;
    }

    let tracks = app.search_tracks.clone();
    if !tracks.is_empty() {
        let h = draw_two_col_tracks(app, "srch", &tracks, x, y, w, viewport, scene, hits, images, actions);
        y += h + 26.0;
    }

    let others: Vec<ShelfItem> = app.search_others.clone();
    if !others.is_empty() {
        let h = draw_media_shelf(
            app,
            300,
            s.search_collections,
            &others,
            x,
            y,
            w,
            viewport,
            scene,
            hits,
            scrolls,
            images,
            actions,
        );
        y += h + 24.0;
    }

    if tracks.is_empty() && others.is_empty() {
        scene.text(
            Rect::new(x, y, w, 24.0),
            s.search_empty,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        y += 40.0;
    }
    (y - start_y) + 24.0
}

/// Draws the clean Signed-Out onboarding screen (emblem-only, zero brand text in chrome).
pub fn draw_signed_out_view(
    app: &MusicApp,
    viewport: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let cx = viewport.center().x;
    let cy = viewport.center().y - 30.0;

    draw_waveform_emblem(scene, Rect::new(cx - 28.0, cy - 84.0, 56.0, 56.0), &tokens);
    scene.text(
        Rect::new(cx - 240.0, cy - 12.0, 480.0, 34.0),
        s.sign_in_title,
        tokens.text_style(24.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Center,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(cx - 260.0, cy + 26.0, 520.0, 24.0),
        s.sign_in_subtitle,
        tokens.text_style(14.0, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Center,
        VerticalAlign::Center,
        2,
        true,
    );
    let btn_rect = Rect::new(cx - 128.0, cy + 72.0, 256.0, 44.0);
    actions.bind(ids::SIGN_IN_BTN, UiAction::StartGoogleSignIn);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::SIGN_IN_BTN,
            btn_rect,
            None,
            if app.sign_in_busy { s.sign_in_busy } else { s.sign_in_cta },
            InteractionState {
                hovered: app.hovered == Some(ids::SIGN_IN_BTN),
                disabled: app.sign_in_busy,
                ..InteractionState::default()
            },
        ),
    );
}
