//! Playlist / Album / Artist / Liked Songs / Downloads detail views.

use mizu::geometry::{Corners, Point, Rect};
use mizu::layout::{HitTester, ScrollRegistry};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::IconKind;
use mizu::widgets::list::{draw_track_row, visible_item_range, TrackRowProps};
use mizu::widgets::InteractionState;

use crate::covers::{BUCKET_CARD, BUCKET_THUMB};
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{format_collection_stats, format_duration, Route, Track};
use crate::state::MusicApp;
use crate::views::banner::draw_immersive_banner;
use crate::views::shelves::{draw_media_shelf, draw_two_col_tracks};

/// Optional metadata enabling Download & icon-only Edit header actions on a collection view.
pub struct CollectionHeaderActions<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub cover_url: Option<&'a str>,
    pub hue: u16,
    pub editable: bool,
}

/// Draws the full-bleed Playlist / Album / Liked / Downloads view with immersive header banner
/// and virtualized `# / TITRE / ALBUM / DURÉE` editorial track table with `···` menus.
#[allow(clippy::too_many_arguments)]
pub fn draw_collection_view(
    app: &mut MusicApp,
    viewport: Rect,
    scroll_y: f32,
    overline: &str,
    title: &str,
    author: &str,
    cover_url: Option<&str>,
    fallback_hue: u16,
    tracks: &[Track],
    continuation: Option<(&str, &str)>,
    header_actions: Option<CollectionHeaderActions<'_>>,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let pad_x = 28.0;
    let banner_h = (viewport.width * 0.28).clamp(352.0, 432.0);
    let y0 = viewport.y - scroll_y;
    let banner_rect = Rect::new(viewport.x, y0, viewport.width, banner_h);

    // 1. iOS 26.4-style aspect-adapted HD-upscaled immersive banner.
    draw_immersive_banner(app, banner_rect, scroll_y, cover_url, fallback_hue, false, scene, images);

    let art_size = 176.0;
    let art_rect = Rect::new(viewport.x + pad_x, y0 + banner_h - art_size - 28.0, art_size, art_size);
    let card_img = app.cover_for(images, cover_url, BUCKET_CARD);
    draw_artwork(scene, art_rect, tokens.shapes.corners_lg(), card_img, f32::from(fallback_hue), &tokens);

    let info_x = art_rect.right() + 26.0;
    let info_w = (viewport.right() - info_x - pad_x).max(160.0);
    scene.text(
        Rect::new(info_x, art_rect.y + 6.0, info_w, 18.0),
        overline,
        tokens.text_style(11.0, FontWeight::Bold, tokens.primary),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(info_x, art_rect.y + 28.0, info_w, 48.0),
        title,
        tokens.text_style(34.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    let stats = format_collection_stats(author, tracks, s.track_singular, s.track_plural);
    if !stats.is_empty() {
        scene.text(
            Rect::new(info_x, art_rect.y + 82.0, info_w, 22.0),
            stats,
            tokens.text_style(13.5, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
    }

    let cta_y = art_rect.bottom() - 42.0;
    let has_tracks = !tracks.is_empty();
    let play_rect = Rect::new(info_x, cta_y, 126.0, 42.0);
    if has_tracks {
        actions.bind(
            ids::COLLECTION_PLAY,
            UiAction::PlayTrackList { tracks: tracks.to_vec(), index: 0, shuffle: false },
        );
        actions.bind(
            ids::COLLECTION_SHUFFLE,
            UiAction::PlayTrackList { tracks: tracks.to_vec(), index: 0, shuffle: true },
        );
    }
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::COLLECTION_PLAY,
            play_rect,
            Some(IconKind::Play),
            s.listen_cta,
            InteractionState {
                hovered: app.hovered == Some(ids::COLLECTION_PLAY),
                disabled: !has_tracks,
                ..InteractionState::default()
            },
        ),
    );
    let mut cx = play_rect.right() + 10.0;
    let shuf_rect = Rect::new(cx, cta_y, 42.0, 42.0);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::COLLECTION_SHUFFLE,
            rect: shuf_rect,
            variant: ButtonVariant::Tonal,
            icon: Some(IconKind::Shuffle),
            icon_size: 16.0,
            label: None,
            badge_text: None,
            state: InteractionState {
                hovered: app.hovered == Some(ids::COLLECTION_SHUFFLE),
                disabled: !has_tracks,
                ..InteractionState::default()
            },
            icon_color_override: None,
            collapsed: false,
        },
    );
    cx = shuf_rect.right() + 10.0;

    if let Some(meta) = header_actions {
        if has_tracks {
            let dl_rect = Rect::new(cx, cta_y, 42.0, 42.0);
            actions.bind(
                ids::COLLECTION_DOWNLOAD,
                UiAction::DownloadCollection {
                    id: meta.id.to_owned(),
                    kind: meta.kind.to_owned(),
                },
            );
            draw_button(
                scene,
                hits,
                &tokens,
                ButtonProps {
                    id: ids::COLLECTION_DOWNLOAD,
                    rect: dl_rect,
                    variant: ButtonVariant::Tonal,
                    icon: Some(IconKind::Download),
                    icon_size: 16.0,
                    label: None,
                    badge_text: None,
                    state: InteractionState {
                        hovered: app.hovered == Some(ids::COLLECTION_DOWNLOAD),
                        ..InteractionState::default()
                    },
                    icon_color_override: None,
                    collapsed: false,
                },
            );
            cx = dl_rect.right() + 10.0;
        }
        if meta.editable {
            let edit_rect = Rect::new(cx, cta_y, 42.0, 42.0);
            actions.bind(
                ids::COLLECTION_EDIT,
                UiAction::OpenEditPlaylist {
                    id: meta.id.to_owned(),
                    title: meta.title.to_owned(),
                    description: meta.description.to_owned(),
                    cover_url: meta.cover_url.map(str::to_owned),
                    hue: meta.hue,
                },
            );
            draw_button(
                scene,
                hits,
                &tokens,
                ButtonProps {
                    id: ids::COLLECTION_EDIT,
                    rect: edit_rect,
                    variant: ButtonVariant::Tonal,
                    icon: Some(IconKind::Edit),
                    icon_size: 16.0,
                    label: None,
                    badge_text: None,
                    state: InteractionState {
                        hovered: app.hovered == Some(ids::COLLECTION_EDIT),
                        ..InteractionState::default()
                    },
                    icon_color_override: None,
                    collapsed: false,
                },
            );
        }
    }

    // 2. Editorial Track Table header (`#  TITRE  ALBUM  DURÉE`).
    let mut y = y0 + banner_h + 12.0;
    let table_x = viewport.x + pad_x;
    let table_w = (viewport.width - pad_x * 2.0).max(300.0);

    if tracks.is_empty() {
        let msg = if app.loading_collection { s.loading } else { s.playlist_empty };
        scene.text(
            Rect::new(table_x, y + 8.0, table_w, 24.0),
            msg,
            tokens.text_style(14.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        return banner_h + 72.0;
    }

    let hdr_style = tokens.text_style(11.0, FontWeight::SemiBold, tokens.outline);
    scene.text(Rect::new(table_x + 10.0, y, 26.0, 20.0), "#", hdr_style.clone(), TextAlign::Center, VerticalAlign::Center, 1, false);
    scene.text(Rect::new(table_x + 94.0, y, 160.0, 20.0), s.col_title, hdr_style.clone(), TextAlign::Start, VerticalAlign::Center, 1, false);
    if table_w > 560.0 {
        let album_w = ((table_w - 200.0) * 0.34).clamp(110.0, 240.0);
        scene.text(
            Rect::new(table_x + table_w - 134.0 - album_w, y, album_w, 20.0),
            s.col_album,
            hdr_style.clone(),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
    }
    scene.text(
        Rect::new(table_x + table_w - 94.0, y, 56.0, 20.0),
        s.col_duration,
        hdr_style,
        TextAlign::End,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 28.0;
    scene.fill_rect(Rect::new(table_x, y, table_w, 1.0), tokens.sidebar_border);
    y += 8.0;

    let stride = 56.0;
    let rel_scroll = (viewport.y - y).max(0.0);
    let visible = visible_item_range(rel_scroll, viewport.height, stride, tracks.len());
    let current_id = app.audio.current_track().map(|t| t.id.clone());
    let is_playing = app.audio.playing;
    let phase = app.audio.wave_phase;

    for idx in visible {
        let trk = &tracks[idx];
        let row_y = y + idx as f32 * stride;
        let row_id = ids::track_row_id("col", idx);
        let like_id = ids::track_like_id("col", idx);
        let more_id = ids::track_more_id("col", idx);
        let artist_link_id = ids::track_artist_id("col", idx);
        let album_link_id = ids::track_album_id("col", idx);
        let row_rect = Rect::new(table_x, row_y, table_w, 54.0);
        let img_id = app.cover_for(images, trk.cover_url.as_deref(), BUCKET_THUMB);
        let dur_lbl = (trk.duration_secs > 0).then(|| format_duration(trk.duration_secs));
        let alb = (!trk.album.trim().is_empty()).then_some(trk.album.as_str());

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
        if let Some(ref alb_id) = trk.album_id {
            actions.bind(
                album_link_id,
                UiAction::Navigate(Route::Collection {
                    id: alb_id.clone(),
                    kind: "album".to_owned(),
                }),
            );
        }

        let is_cur = current_id.as_deref() == Some(trk.id.as_str());
        app.record_stage_playing_bars(viewport, row_rect, true, is_cur, is_playing);
        draw_track_row(
            scene,
            hits,
            &tokens,
            TrackRowProps {
                row_id,
                like_id,
                more_id: Some(more_id),
                artist_link_id: (!trk.artist.trim().is_empty()).then_some(artist_link_id),
                album_link_id: trk.album_id.as_ref().map(|_| album_link_id),
                rect: row_rect,
                cover_size: 40.0,
                rank: Some(idx + 1),
                title: &trk.title,
                artist: &trk.artist,
                album: alb,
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
                album_hovered: app.hovered == Some(album_link_id),
            },
        );
    }

    let mut total_y = (y - y0) + tracks.len() as f32 * stride + 18.0;
    if continuation.is_some() || app.loading_collection {
        scene.text(
            Rect::new(table_x, y0 + total_y, 220.0, 26.0),
            s.loading,
            tokens.text_style(12.5, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        total_y += 38.0;
    }

    total_y + 18.0
}

/// Draws the dedicated Artist page (`hero banner + Subscribe + Top Songs + Albums/Singles shelves`).
#[allow(clippy::too_many_arguments)]
pub fn draw_artist_view(
    app: &mut MusicApp,
    artist_id: &str,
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
    let y0 = viewport.y - scroll_y;
    let Some(artist) = app.active_artist.clone().filter(|a| a.id == artist_id) else {
        scene.text(
            Rect::new(viewport.x + pad_x, y0 + 24.0, viewport.width - pad_x * 2.0, 26.0),
            s.loading,
            tokens.text_style(15.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        return 120.0;
    };

    let has_desc = !artist.description.trim().is_empty();
    let has_sub = !artist.subtitle.trim().is_empty();
    let banner_h = (viewport.width * 0.29).clamp(if has_desc { 376.0 } else { 352.0 }, 448.0);
    let banner_rect = Rect::new(viewport.x, y0, viewport.width, banner_h);
    draw_immersive_banner(app, banner_rect, scroll_y, artist.cover_url.as_deref(), artist.hue, true, scene, images);

    let av_size = 168.0;
    let av_rect = Rect::new(viewport.x + pad_x, y0 + banner_h - av_size - 28.0, av_size, av_size);
    let av_img = app.cover_for(images, artist.cover_url.as_deref(), BUCKET_CARD);
    draw_artwork(scene, av_rect, Corners::all(av_size * 0.5), av_img, f32::from(artist.hue), &tokens);

    let info_x = av_rect.right() + 24.0;
    let info_w = (viewport.right() - info_x - pad_x).max(180.0);
    let text_top = if has_desc { av_rect.y - 14.0 } else { av_rect.y + 4.0 };
    scene.text(
        Rect::new(info_x, text_top, info_w, 18.0),
        s.overline_artist,
        tokens.text_style(11.0, FontWeight::Bold, tokens.primary),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(info_x, text_top + 20.0, info_w, 44.0),
        &artist.name,
        tokens.text_style(34.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    let mut meta_y = text_top + 66.0;
    if has_sub {
        scene.text(
            Rect::new(info_x, meta_y, info_w, 20.0),
            &artist.subtitle,
            tokens.text_style(13.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        meta_y += 22.0;
    }
    if has_desc {
        let desc_w = info_w.min(620.0);
        let desc_h = (av_rect.bottom() - 48.0 - meta_y).clamp(24.0, 56.0);
        let desc_lines = if desc_h >= 40.0 { 2 } else { 1 };
        scene.text(
            Rect::new(info_x, meta_y + 2.0, desc_w, desc_h),
            artist.description.trim(),
            tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant.with_alpha(0.92)),
            TextAlign::Start,
            VerticalAlign::Top,
            desc_lines,
            true,
        );
    }

    let cta_y = av_rect.bottom() - 40.0;
    let play_rect = Rect::new(info_x, cta_y, 124.0, 40.0);
    if !artist.top_tracks.is_empty() {
        actions.bind(
            ids::COLLECTION_PLAY,
            UiAction::PlayTrackList {
                tracks: artist.top_tracks.clone(),
                index: 0,
                shuffle: false,
            },
        );
    }
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::COLLECTION_PLAY,
            play_rect,
            Some(IconKind::Play),
            s.listen_cta,
            InteractionState {
                hovered: app.hovered == Some(ids::COLLECTION_PLAY),
                disabled: artist.top_tracks.is_empty(),
                ..InteractionState::default()
            },
        ),
    );
    let sub_rect = Rect::new(play_rect.right() + 10.0, cta_y, 128.0, 40.0);
    actions.bind(
        ids::ARTIST_SUBSCRIBE,
        UiAction::ToggleSubscribeArtist {
            id: artist.id.clone(),
            subscribe: !artist.subscribed,
        },
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::ARTIST_SUBSCRIBE,
            rect: sub_rect,
            variant: ButtonVariant::Tonal,
            icon: None,
            icon_size: 0.0,
            label: Some(if artist.subscribed {
                s.artist_subscribed
            } else {
                s.artist_subscribe
            }),
            badge_text: None,
            state: InteractionState {
                hovered: app.hovered == Some(ids::ARTIST_SUBSCRIBE),
                active: artist.subscribed,
                ..InteractionState::default()
            },
            icon_color_override: None,
            collapsed: false,
        },
    );

    let mut y = y0 + banner_h + 18.0;
    let content_x = viewport.x + pad_x;
    let content_w = (viewport.width - pad_x * 2.0).max(320.0);

    if !artist.top_tracks.is_empty() {
        scene.text(
            Rect::new(content_x, y, content_w, 28.0),
            s.artist_top_songs,
            tokens.text_style(21.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        y += 38.0;
        let h = draw_two_col_tracks(
            app,
            "art_top",
            &artist.top_tracks,
            content_x,
            y,
            content_w,
            viewport,
            scene,
            hits,
            images,
            actions,
        );
        y += h + 26.0;
    }

    for (idx, shelf) in artist.shelves.iter().enumerate() {
        let h = draw_media_shelf(
            app,
            400 + idx,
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

    if has_desc && artist.description.trim().chars().count() > 110 {
        let bio_w = content_w.min(760.0);
        let bio_h = 148.0;
        let card = Rect::new(content_x, y, bio_w, bio_h);
        scene.rounded_rect(
            card,
            tokens.shapes.corners_lg(),
            Some(tokens.surface_container_low.with_alpha(0.65).into()),
            Some(BorderStroke::new(tokens.outline_variant.with_alpha(0.45), 1.0)),
        );
        scene.text(
            Rect::new(card.x + 20.0, card.y + 14.0, bio_w - 40.0, 24.0),
            s.artist_about,
            tokens.text_style(16.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        scene.text(
            Rect::new(card.x + 20.0, card.y + 44.0, bio_w - 40.0, bio_h - 58.0),
            artist.description.trim(),
            tokens.text_style(13.5, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Top,
            5,
            true,
        );
        y += bio_h + 24.0;
    }

    (y - y0) + 28.0
}
