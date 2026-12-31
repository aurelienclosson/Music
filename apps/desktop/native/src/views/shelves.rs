//! Reusable 2-column track grid (with `···` overflow menu) and horizontal scrollable media
//! card carousels shared by Home, Explore, Artist, and Search views.

use mizu::geometry::{Corners, Point, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry};
use mizu::scene::{FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::{draw_media_card, MediaCardProps};
use mizu::widgets::list::{draw_track_row, TrackRowProps};
use mizu::widgets::InteractionState;

use crate::covers::{BUCKET_CARD, BUCKET_THUMB};
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{format_duration, Route, ShelfItem, Track};
use crate::state::MusicApp;

/// Renders up to 8 tracks in a responsive 2-column editorial grid.
#[allow(clippy::too_many_arguments)]
pub fn draw_two_col_tracks(
    app: &mut MusicApp,
    scope: &str,
    tracks: &[Track],
    x: f32,
    y: f32,
    width: f32,
    viewport: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let capped: Vec<Track> = tracks.iter().take(8).cloned().collect();
    let two_cols = width >= 740.0 && capped.len() > 1;
    let mid = if two_cols { capped.len().div_ceil(2) } else { capped.len() };
    let gap = 22.0;
    let col_w = if two_cols { (width - gap) * 0.5 } else { width };
    let current_id = app.audio.current_track().map(|t| t.id.clone());
    let is_playing = app.audio.playing;
    let phase = app.audio.wave_phase;

    for (idx, trk) in capped.iter().enumerate() {
        let (col_idx, row_idx) = if two_cols && idx >= mid {
            (1usize, idx - mid)
        } else {
            (0usize, idx)
        };
        let rx = x + col_idx as f32 * (col_w + gap);
        let ry = y + row_idx as f32 * 64.0;
        let row_id = ids::track_row_id(scope, idx);
        let like_id = ids::track_like_id(scope, idx);
        let more_id = ids::track_more_id(scope, idx);
        let artist_link_id = ids::track_artist_id(scope, idx);
        let row_rect = Rect::new(rx, ry, col_w, 60.0);
        let img_id = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
        let dur_lbl = (trk.duration_secs > 0).then(|| format_duration(trk.duration_secs));

        actions.bind(
            row_id,
            UiAction::PlayTrackList {
                tracks: tracks.to_vec(),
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
                duration_label: dur_lbl.as_deref(),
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
    }

    mid as f32 * 64.0
}

/// Renders one horizontal scrollable shelf of `168x168` borderless editorial cards.
#[allow(clippy::too_many_arguments)]
pub fn draw_media_shelf(
    app: &mut MusicApp,
    shelf_idx: usize,
    heading: &str,
    items: &[ShelfItem],
    x: f32,
    y: f32,
    width: f32,
    viewport: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    if items.is_empty() {
        return 0.0;
    }
    let tokens = app.tokens();
    let s = app.strings();
    let all_tracks = items.iter().all(|it| matches!(it, ShelfItem::Track(_)));
    let shown_len = items.len().min(16);
    let sc_id = ids::shelf_scroll(shelf_idx);
    let mut dy = 0.0;
    if !heading.trim().is_empty() {
        scene.text(
            Rect::new(x, y, width - 96.0, 28.0),
            heading,
            tokens.text_style(21.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        if !all_tracks && shown_len > 5 {
            let va_id = ids::shelf_view_all(shelf_idx);
            actions.bind(va_id, UiAction::ScrollShelfPage(sc_id));
            draw_button(
                scene,
                hits,
                &tokens,
                ButtonProps {
                    id: va_id,
                    rect: Rect::new(x + width - 86.0, y, 86.0, 28.0),
                    variant: ButtonVariant::Ghost,
                    icon: None,
                    icon_size: 0.0,
                    label: Some(s.view_all),
                    badge_text: None,
                    state: InteractionState {
                        hovered: app.hovered == Some(va_id),
                        ..InteractionState::default()
                    },
                    icon_color_override: None,
                    collapsed: false,
                },
            );
        }
        dy += 38.0;
    }

    if all_tracks {
        let tracks: Vec<Track> = items
            .iter()
            .filter_map(|it| match it {
                ShelfItem::Track(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        let scope = format!("sh_t_{shelf_idx}");
        return dy + draw_two_col_tracks(app, &scope, &tracks, x, y + dy, width, viewport, scene, hits, images, actions);
    }

    let card_w = 168.0;
    let card_h = 218.0;
    let gap = 18.0;
    let strip_rect = Rect::new(x, y + dy, width, card_h);
    let total_w = (shown_len as f32 * (card_w + gap) - gap).max(0.0);
    let scroll = scrolls.set_bounds(sc_id, strip_rect.size(), Size::new(total_w.max(width), card_h));

    if strip_rect.bottom() < viewport.y - 260.0 || strip_rect.y > viewport.bottom() + 260.0 {
        return dy + card_h;
    }

    hits.register(sc_id, strip_rect, HitKind::ScrollHorizontal, PointerCursor::Default);
    hits.push_clip(strip_rect);
    scene.with_clip(strip_rect, Corners::ZERO, |scene| {
        for (item_idx, item) in items.iter().take(16).enumerate() {
            let cx = strip_rect.x + item_idx as f32 * (card_w + gap) - scroll.x;
            let card_rect = Rect::new(cx, strip_rect.y, card_w, card_h);
            if card_rect.right() < strip_rect.x - card_w || card_rect.x > strip_rect.right() + card_w {
                continue;
            }
            let cid = ids::shelf_card(shelf_idx, item_idx);
            let pid = ids::shelf_card_play(shelf_idx, item_idx);

            match item {
                ShelfItem::Collection(col) => {
                    let img_id = app.cover_for(images, col.cover_url.as_deref(), BUCKET_CARD);
                    let sub = if !col.subtitle.is_empty() {
                        col.subtitle.as_str()
                    } else {
                        col.author.as_str()
                    };
                    actions.bind(
                        cid,
                        UiAction::Navigate(Route::Collection {
                            id: col.id.clone(),
                            kind: col.kind_slug().to_owned(),
                        }),
                    );
                    actions.bind(
                        pid,
                        UiAction::PlayCollection {
                            id: col.id.clone(),
                            kind: col.kind_slug().to_owned(),
                            shuffle: true,
                        },
                    );
                    draw_media_card(
                        scene,
                        hits,
                        &tokens,
                        MediaCardProps {
                            card_id: cid,
                            play_id: pid,
                            rect: card_rect,
                            title: &col.title,
                            subtitle: sub,
                            image_id: img_id,
                            fallback_hue: f32::from(col.hue),
                            circular: false,
                            offline: false,
                            hovered: app.hovered == Some(cid),
                            play_hovered: app.hovered == Some(pid),
                        },
                    );
                }
                ShelfItem::Artist(art) => {
                    let img_id = app.cover_for(images, art.cover_url.as_deref(), BUCKET_CARD);
                    actions.bind(cid, UiAction::Navigate(Route::Artist { id: art.id.clone() }));
                    draw_media_card(
                        scene,
                        hits,
                        &tokens,
                        MediaCardProps {
                            card_id: cid,
                            play_id: pid,
                            rect: card_rect,
                            title: &art.name,
                            subtitle: &art.subtitle,
                            image_id: img_id,
                            fallback_hue: f32::from(art.hue),
                            circular: true,
                            offline: false,
                            hovered: app.hovered == Some(cid),
                            play_hovered: false,
                        },
                    );
                }
                ShelfItem::Track(trk) => {
                    let img_id = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_CARD);
                    let act = UiAction::PlayTrackList {
                        tracks: vec![trk.clone()],
                        index: 0,
                        shuffle: false,
                    };
                    actions.bind(cid, act.clone());
                    actions.bind(pid, act);
                    draw_media_card(
                        scene,
                        hits,
                        &tokens,
                        MediaCardProps {
                            card_id: cid,
                            play_id: pid,
                            rect: card_rect,
                            title: &trk.title,
                            subtitle: &trk.artist,
                            image_id: img_id,
                            fallback_hue: f32::from(trk.hue),
                            circular: false,
                            offline: app.offline_ids.contains(&trk.id),
                            hovered: app.hovered == Some(cid),
                            play_hovered: app.hovered == Some(pid),
                        },
                    );
                }
            }
        }
    });
    hits.pop_clip();

    dy + card_h
}
