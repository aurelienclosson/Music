//! Desktop Home view aligned with Figma `Seaow Music · Desktop`:
//! - Greeting + 5 typographic mood tabs (`Pour vous · Détente · Focus · Nuit · Podcasts`)
//! - Taffy CSS Grid 58%/42% split: full-bleed Hero spotlight card + 4-row `"En rotation"` list
//! - `"Pour vous"` 2-column track grid (with `···` contextual track menus)
//! - Horizontal shelves with all covers loaded on demand.

use mizu::geometry::{Point, Rect, Size};
use mizu::layout::{HitTester, LayoutStyle, LayoutTree, ScrollRegistry, TextMeasurer, WidgetId};
use mizu::scene::{FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::{draw_hero_card, HeroCardProps};
use mizu::widgets::icons::{draw_icon, IconKind};
use mizu::widgets::list::{draw_track_row, TrackRowProps};
use mizu::widgets::tabs::{draw_typographic_tabs, measure_typographic_tabs};
use mizu::widgets::InteractionState;

use crate::covers::{BUCKET_HERO, BUCKET_THUMB};
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{
    current_local_hour, extract_first_name, HomeMood, Route, ShelfItem, UiShelf,
};
use crate::state::MusicApp;
use crate::views::shelves::{draw_media_shelf, draw_two_col_tracks};

/// Renders the scrollable Home view inside `viewport` (shifted vertically by `scroll_y`) and
/// returns the total content height in logical DIPs.
#[allow(clippy::too_many_arguments)]
pub fn draw_home_view(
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
    let content_x = viewport.x + pad_x;
    let content_w = (viewport.width - pad_x * 2.0).max(320.0);
    let mut y = viewport.y + 14.0 - scroll_y;
    let start_y = y;

    // 1. Greeting + 5 typographic mood tabs.
    let hour = current_local_hour();
    let greet_prefix = if !(5..18).contains(&hour) {
        s.greeting_evening
    } else {
        s.greeting_morning
    };
    let greeting = match extract_first_name(&app.auth.full_name) {
        Some(first) => format!("{greet_prefix}, {first}"),
        None => greet_prefix.to_owned(),
    };
    let mood_labels = [
        s.mood_for_you,
        s.mood_chill,
        s.mood_focus,
        s.mood_night,
        s.mood_podcasts,
    ];
    let hovered_mood = HomeMood::ALL
        .iter()
        .position(|m| app.hovered == Some(WidgetId::indexed(ids::HOME_MOOD_PREFIX, m.index())));
    for m in HomeMood::ALL {
        actions.bind(
            WidgetId::indexed(ids::HOME_MOOD_PREFIX, m.index()),
            UiAction::SelectMood(m),
        );
    }

    let tabs_w = measure_typographic_tabs(measurer, &tokens, &mood_labels, app.home_mood.index());
    if content_w >= tabs_w + 260.0 {
        scene.text(
            Rect::new(content_x, y, (content_w - tabs_w - 16.0).max(160.0), 40.0),
            greeting,
            tokens.text_style(28.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        draw_typographic_tabs(
            scene,
            hits,
            measurer,
            &tokens,
            Point::new(content_x + content_w - tabs_w, y + 6.0),
            ids::HOME_MOOD_PREFIX,
            &mood_labels,
            app.home_mood.index(),
            hovered_mood,
        );
        y += 56.0;
    } else {
        scene.text(
            Rect::new(content_x, y, content_w, 40.0),
            greeting,
            tokens.text_style(26.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        y += 44.0;
        draw_typographic_tabs(
            scene,
            hits,
            measurer,
            &tokens,
            Point::new(content_x, y),
            ids::HOME_MOOD_PREFIX,
            &mood_labels,
            app.home_mood.index(),
            hovered_mood,
        );
        y += 38.0;
    }

    let rotation = app.rotation_tracks();
    let slides = app.hero_slides(&rotation);
    let for_you = app.for_you_section_tracks(&rotation);
    let shelves: Vec<UiShelf> = app.active_home_shelves().to_vec();

    if app.loading_home && slides.is_empty() && rotation.is_empty() && shelves.is_empty() {
        scene.text(
            Rect::new(content_x, y + 8.0, content_w, 24.0),
            s.loading,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        return (y - start_y) + 80.0;
    }

    // 2. Taffy 58%/42% Grid Split: Hero Spotlight Card + "En rotation" (4 tracks).
    if !slides.is_empty() || !rotation.is_empty() {
        let (hero_rect, rot_rect, split_h) = compute_hero_split(content_x, y, content_w, measurer);

        if !slides.is_empty() {
            let active_idx = app.hero_slide.min(slides.len() - 1);
            let slide = &slides[active_idx];
            let hero_img = app.cover_for(images, slide.cover_url.as_deref(), BUCKET_HERO);
            let kicker = if !(5..18).contains(&hour) {
                s.hero_kicker_tonight
            } else {
                s.hero_kicker_now
            };

            if let Some(ref cid) = slide.collection_id {
                actions.bind(
                    ids::HERO_OPEN,
                    UiAction::Navigate(Route::Collection {
                        id: cid.clone(),
                        kind: slide.collection_kind.clone(),
                    }),
                );
                actions.bind(
                    ids::HERO_PLAY,
                    UiAction::PlayCollection {
                        id: cid.clone(),
                        kind: slide.collection_kind.clone(),
                        shuffle: false,
                    },
                );
                actions.bind(
                    ids::HERO_SHUFFLE,
                    UiAction::PlayCollection {
                        id: cid.clone(),
                        kind: slide.collection_kind.clone(),
                        shuffle: true,
                    },
                );
            } else if !rotation.is_empty() {
                actions.bind(
                    ids::HERO_PLAY,
                    UiAction::PlayTrackList { tracks: rotation.clone(), index: 0, shuffle: false },
                );
                actions.bind(
                    ids::HERO_SHUFFLE,
                    UiAction::PlayTrackList { tracks: rotation.clone(), index: 0, shuffle: true },
                );
            }
            for i in 0..slides.len() {
                actions.bind(
                    WidgetId::indexed(ids::HERO_DOT_PREFIX, i),
                    UiAction::SelectHeroSlide(i),
                );
            }

            draw_hero_card(
                scene,
                hits,
                &tokens,
                HeroCardProps {
                    open_id: ids::HERO_OPEN,
                    play_id: ids::HERO_PLAY,
                    shuffle_id: ids::HERO_SHUFFLE,
                    dot_id_prefix: ids::HERO_DOT_PREFIX,
                    rect: hero_rect,
                    kicker,
                    title: &slide.title,
                    subtitle: &slide.subtitle,
                    listen_cta: s.listen_cta,
                    image_id: hero_img,
                    fallback_hue: f32::from(slide.hue),
                    slide_count: slides.len(),
                    active_slide: active_idx,
                    play_hovered: app.hovered == Some(ids::HERO_PLAY),
                    shuffle_hovered: app.hovered == Some(ids::HERO_SHUFFLE),
                },
            );
        }

        // Right column: "En rotation" (4 borderless track rows with 48px covers + `···`).
        scene.text(
            Rect::new(rot_rect.x + 8.0, rot_rect.y, rot_rect.width - 16.0, 28.0),
            s.on_rotation,
            tokens.text_style(20.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let mut ry = rot_rect.y + 38.0;
        let current_id = app.audio.current_track().map(|t| t.id.clone());
        let is_playing = app.audio.playing;
        let phase = app.audio.wave_phase;

        for (idx, trk) in rotation.iter().take(4).enumerate() {
            let row_id = ids::track_row_id("rot", idx);
            let like_id = ids::track_like_id("rot", idx);
            let more_id = ids::track_more_id("rot", idx);
            let artist_link_id = ids::track_artist_id("rot", idx);
            let img_id = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
            let row_rect = Rect::new(rot_rect.x, ry, rot_rect.width, 60.0);
            actions.bind(
                row_id,
                UiAction::PlayTrackList {
                    tracks: rotation.clone(),
                    index: idx,
                    shuffle: false,
                },
            );
            actions.bind(like_id, UiAction::ToggleLike(trk.clone()));
            actions.bind(
                more_id,
                UiAction::OpenTrackMenu {
                    track: trk.clone(),
                    anchor: Point::new(row_rect.right() - 28.0, row_rect.bottom()),
                },
            );
            if !trk.artist.trim().is_empty() {
                actions.bind(
                    artist_link_id,
                    UiAction::OpenArtist {
                        id: trk.artist_id.clone(),
                        name: trk.artist.clone(),
                    },
                );
            }

            let is_cur = current_id.as_deref() == Some(trk.id.as_str());
            app.record_stage_playing_bars(viewport, row_rect, false, is_cur, is_playing);
            draw_track_row(
                scene,
                hits,
                &tokens,
                TrackRowProps {
                    row_id,
                    like_id,
                    more_id: Some(more_id),
                    artist_link_id: (!trk.artist.trim().is_empty()).then_some(artist_link_id),
                    album_link_id: None,
                    rect: row_rect,
                    cover_size: 48.0,
                    rank: None,
                    title: &trk.title,
                    artist: &trk.artist,
                    album: None,
                    duration_label: None,
                    image_id: img_id,
                    fallback_hue: f32::from(trk.hue),
                    is_current: is_cur,
                    is_playing,
                    wave_phase: phase,
                    liked: app.liked_ids.contains(&trk.id),
                    downloaded: app.offline_ids.contains(&trk.id),
                    hovered: app.hovered == Some(row_id),
                    like_hovered: app.hovered == Some(like_id),
                    more_hovered: app.hovered == Some(more_id),
                    artist_hovered: app.hovered == Some(artist_link_id),
                    album_hovered: false,
                },
            );
            ry += 62.0;
        }
        y += split_h + 30.0;
    }

    // 3. "Pour vous" 2-column editorial track grid.
    if !for_you.is_empty() {
        let icon_rect = Rect::new(content_x, y + 6.0, 18.0, 18.0);
        draw_icon(scene, IconKind::SparkFlow, icon_rect, tokens.primary);
        scene.text(
            Rect::new(content_x + 26.0, y, content_w - 150.0, 30.0),
            s.for_you,
            tokens.text_style(21.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let play_all = Rect::new(content_x + content_w - 104.0, y, 104.0, 32.0);
        actions.bind(
            ids::FOR_YOU_PLAY_ALL,
            UiAction::PlayTrackList {
                tracks: for_you.clone(),
                index: 0,
                shuffle: false,
            },
        );
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::FOR_YOU_PLAY_ALL,
                rect: play_all,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::Play),
                icon_size: 13.0,
                label: Some(s.listen_cta),
                badge_text: None,
                state: InteractionState {
                    hovered: app.hovered == Some(ids::FOR_YOU_PLAY_ALL),
                    ..InteractionState::default()
                },
                icon_color_override: None,
                collapsed: false,
            },
        );
        y += 42.0;
        let grid_h = draw_two_col_tracks(
            app,
            "fy",
            &for_you,
            content_x,
            y,
            content_w,
            viewport,
            scene,
            hits,
            images,
            actions,
        );
        y += grid_h + 26.0;
    }

    // 4. Horizontal shelves ("Écoutés récemment", "Recommandés", etc.).
    let mut skipped_first_tracks_shelf = !rotation.is_empty();
    for (shelf_idx, shelf) in shelves.iter().enumerate() {
        let all_tracks = shelf.items.iter().all(|it| matches!(it, ShelfItem::Track(_)));
        if all_tracks && skipped_first_tracks_shelf {
            skipped_first_tracks_shelf = false;
            continue;
        }
        let h = draw_media_shelf(
            app,
            shelf_idx,
            &shelf.title,
            &shelf.items,
            content_x,
            y,
            content_w,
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

    if slides.is_empty() && rotation.is_empty() && shelves.is_empty() {
        scene.text(
            Rect::new(content_x, y + 8.0, content_w, 24.0),
            s.home_empty,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        y += 48.0;
    }

    (y - start_y) + 24.0
}

fn compute_hero_split(
    x: f32,
    y: f32,
    width: f32,
    measurer: &dyn TextMeasurer,
) -> (Rect, Rect, f32) {
    let mut tree = LayoutTree::new();
    if width >= 780.0 {
        let hero_h = 288.0;
        let left = tree.new_leaf(LayoutStyle::column().height(hero_h));
        let right = tree.new_leaf(LayoutStyle::column().height(hero_h));
        let grid = tree.new_with_children(
            LayoutStyle::grid_weighted_columns(&[0.58, 0.42])
                .size(width, hero_h)
                .gap(24.0),
            &[left, right],
        );
        tree.compute(grid, Size::new(width, hero_h), measurer);
        let rects = tree.resolve_absolute_rects(grid, Point::new(x, y));
        (rects[&left], rects[&right], hero_h)
    } else {
        let hero_h = 256.0;
        let rot_h = 290.0;
        let hero = Rect::new(x, y, width, hero_h);
        let rot = Rect::new(x, y + hero_h + 20.0, width, rot_h);
        (hero, rot, hero_h + rot_h + 20.0)
    }
}
