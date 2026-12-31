//! Contextual Track `···` menu and Add to Playlist Picker (with inline Create & Add); playlist
//! CRUD modals live in [`super::overlays_modals`].

use engine::catalog::model::PlaylistChoice;
use mizu::color::Color;
use mizu::geometry::{Corners, Edges, Point, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, TextMeasurer, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps};
use mizu::widgets::icons::{draw_icon, IconKind};
use mizu::widgets::list::draw_vertical_scrollbar;
use mizu::widgets::text_input::draw_text_input;
use mizu::widgets::InteractionState;

use crate::ids::{self, ActionMap, UiAction};
use crate::model::{OverlayState, Route, Track};
use crate::state::MusicApp;
use crate::views::overlays_modals::{draw_delete_confirm, draw_playlist_form, EditPlaylistView};

fn st(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

/// Dispatches rendering of any non-Settings overlay (Track Menu, Playlist Picker, Playlist CRUD).
#[allow(clippy::too_many_arguments)]
pub fn draw_overlay(
    app: &mut MusicApp,
    viewport: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let overlay = app.overlay.clone();
    match &overlay {
        OverlayState::TrackMenu { track, anchor } => {
            draw_track_menu(app, viewport, track, *anchor, scene, hits, actions);
        }
        OverlayState::PlaylistPicker {
            track,
            choices,
            loading,
            busy,
        } => {
            draw_playlist_picker(
                app, viewport, track, choices, *loading, *busy, scene, hits, scrolls, measurer,
                actions,
            );
        }
        OverlayState::CreatePlaylist { busy } => {
            draw_playlist_form(app, viewport, None, *busy, scene, hits, measurer, images, actions);
        }
        OverlayState::EditPlaylist {
            id,
            title,
            cover_url,
            hue,
            busy,
        } => {
            draw_playlist_form(
                app,
                viewport,
                Some(EditPlaylistView {
                    id,
                    title,
                    cover_url: cover_url.as_deref(),
                    hue: *hue,
                }),
                *busy,
                scene,
                hits,
                measurer,
                images,
                actions,
            );
        }
        OverlayState::DeletePlaylist { title, busy, .. } => {
            draw_delete_confirm(app, viewport, title, *busy, scene, hits, actions);
        }
        OverlayState::None | OverlayState::Settings => {}
    }
}

fn draw_track_menu(
    app: &MusicApp,
    viewport: Rect,
    track: &Track,
    anchor: Point,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    hits.register(ids::OVERLAY_BACKDROP, viewport, HitKind::Interactive, PointerCursor::Default);
    actions.bind(ids::OVERLAY_BACKDROP, UiAction::CloseOverlay);

    let is_dl = app.offline_ids.contains(&track.id);
    let is_downloading = app.downloading_ids.contains(&track.id);
    let dl_lbl = if is_downloading {
        s.menu_downloading
    } else if is_dl {
        s.menu_remove_offline
    } else {
        s.menu_download_offline
    };

    let mut items: Vec<(WidgetId, IconKind, &str, UiAction)> = vec![
        (ids::MENU_PLAY_NEXT, IconKind::PlayNext, s.menu_play_next, UiAction::PlayNext(track.clone())),
        (ids::MENU_ADD_QUEUE, IconKind::Queue, s.menu_add_queue, UiAction::AddToQueue(track.clone())),
        (ids::MENU_ADD_PLAYLIST, IconKind::Plus, s.menu_add_playlist, UiAction::OpenPlaylistPicker(track.clone())),
    ];
    if let Some(ref aid) = track.album_id {
        items.push((
            ids::MENU_GO_ALBUM,
            IconKind::Album,
            s.menu_go_album,
            UiAction::Navigate(Route::Collection {
                id: aid.clone(),
                kind: "album".to_owned(),
            }),
        ));
    }
    if !track.artist.trim().is_empty() {
        items.push((
            ids::MENU_GO_ARTIST,
            IconKind::User,
            s.menu_go_artist,
            UiAction::OpenArtist {
                id: track.artist_id.clone(),
                name: track.artist.clone(),
            },
        ));
    }
    items.push((
        ids::MENU_OFFLINE,
        if is_dl { IconKind::Trash } else { IconKind::Download },
        dl_lbl,
        UiAction::ToggleOfflineTrack(track.clone()),
    ));

    let row_h = 36.0;
    let menu_w = 236.0;
    let menu_h = items.len() as f32 * row_h + 12.0;
    let mx = anchor.x.min(viewport.right() - menu_w - 14.0).max(viewport.x + 14.0);
    let my = if anchor.y + menu_h > viewport.bottom() - 14.0 {
        (anchor.y - menu_h).max(viewport.y + 14.0)
    } else {
        anchor.y.max(viewport.y + 14.0)
    };
    let menu = Rect::new(mx, my, menu_w, menu_h);

    hits.register(ids::OVERLAY_CARD, menu, HitKind::Interactive, PointerCursor::Default);
    scene.rounded_rect(
        menu,
        tokens.shapes.corners_lg(),
        Some(tokens.surface_container_high.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );

    let mut y = menu.y + 6.0;
    for (id, icon, label, act) in items {
        let r = Rect::new(menu.x + 6.0, y, menu_w - 12.0, row_h);
        if app.hovered == Some(id) {
            scene.rounded_rect(r, tokens.shapes.corners_md(), Some(tokens.hover_overlay().into()), None);
        }
        hits.register(id, r, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(id, act);
        draw_icon(scene, icon, Rect::new(r.x + 10.0, r.center().y - 8.0, 16.0, 16.0), tokens.on_surface_variant);
        scene.text(
            Rect::new(r.x + 34.0, r.y, r.width - 42.0, r.height),
            label,
            tokens.text_style(13.0, FontWeight::Medium, tokens.on_surface),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        y += row_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_playlist_picker(
    app: &MusicApp,
    viewport: Rect,
    track: &Track,
    choices: &[PlaylistChoice],
    loading: bool,
    busy: bool,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    measurer: &dyn TextMeasurer,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    scene.fill_rect(viewport, Color::rgba(0, 0, 0, 155));
    hits.register(ids::OVERLAY_BACKDROP, viewport, HitKind::Interactive, PointerCursor::Default);
    actions.bind(ids::OVERLAY_BACKDROP, UiAction::CloseOverlay);

    let modal_w = 440.0;
    let modal_h = 460.0;
    let rise = (1.0 - app.transitions.overlay.value()) * 16.0;
    let modal = Rect::new(
        viewport.x + (viewport.width - modal_w) * 0.5,
        viewport.y + (viewport.height - modal_h) * 0.5 + rise,
        modal_w,
        modal_h,
    );
    hits.register(ids::OVERLAY_CARD, modal, HitKind::Interactive, PointerCursor::Default);
    scene.rounded_rect(
        modal,
        Corners::all(18.0),
        Some(tokens.surface_container.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );

    let px = modal.x + 20.0;
    let pw = modal.width - 40.0;
    scene.text(
        Rect::new(px, modal.y + 18.0, pw - 34.0, 26.0),
        s.picker_title,
        tokens.text_style(17.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(px, modal.y + 44.0, pw - 34.0, 18.0),
        format!("{} \u{2022} {}", track.title, track.artist),
        tokens.text_style(12.0, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    let close_rect = Rect::new(modal.right() - 44.0, modal.y + 16.0, 28.0, 28.0);
    actions.bind(ids::OVERLAY_CLOSE, UiAction::CloseOverlay);
    draw_button(scene, hits, &tokens, ButtonProps::icon_circle(ids::OVERLAY_CLOSE, close_rect, IconKind::Close, st(app, ids::OVERLAY_CLOSE, false, false)));

    let list_rect = Rect::new(px, modal.y + 74.0, pw, modal_h - 146.0);
    hits.register(ids::PICKER_SCROLL, list_rect, HitKind::ScrollVertical, PointerCursor::Default);

    if loading {
        scene.text(
            list_rect,
            s.picker_loading,
            tokens.text_style(13.0, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            1,
            false,
        );
    } else if choices.is_empty() {
        scene.text(
            list_rect,
            s.picker_empty,
            tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Center,
            VerticalAlign::Center,
            2,
            false,
        );
    } else {
        let stride = 44.0;
        let scroll = scrolls.set_bounds(
            ids::PICKER_SCROLL,
            list_rect.size(),
            Size::new(list_rect.width, choices.len() as f32 * stride + 8.0),
        );
        hits.push_clip(list_rect);
        scene.with_clip(list_rect, Corners::ZERO, |scene| {
            for (idx, ch) in choices.iter().enumerate() {
                let ry = list_rect.y + idx as f32 * stride - scroll.y;
                if ry + stride < list_rect.y || ry > list_rect.bottom() {
                    continue;
                }
                let row = Rect::new(list_rect.x, ry, list_rect.width - 8.0, 40.0);
                let id = ids::picker_row_id(idx);
                if app.hovered == Some(id) {
                    scene.rounded_rect(row, tokens.shapes.corners_md(), Some(tokens.hover_overlay().into()), None);
                }
                hits.register(id, row, HitKind::Interactive, PointerCursor::Pointer);
                actions.bind(
                    id,
                    UiAction::ToggleTrackInPlaylist {
                        playlist_id: ch.id.clone(),
                        add: !ch.contains,
                    },
                );
                let box_r = Rect::new(row.x + 8.0, row.center().y - 9.0, 18.0, 18.0);
                scene.rounded_rect(
                    box_r,
                    Corners::all(4.0),
                    Some(if ch.contains { tokens.primary } else { tokens.surface_container_high }.into()),
                    Some(BorderStroke::new(if ch.contains { tokens.primary } else { tokens.outline }, 1.0)),
                );
                if ch.contains {
                    draw_icon(scene, IconKind::Check, box_r.inset(Edges::all(3.0)), tokens.on_primary);
                }
                scene.text(
                    Rect::new(box_r.right() + 12.0, row.y, row.width - 42.0, row.height),
                    &ch.title,
                    tokens.text_style(13.5, FontWeight::Medium, tokens.on_surface),
                    TextAlign::Start,
                    VerticalAlign::Center,
                    1,
                    true,
                );
            }
            draw_vertical_scrollbar(scene, list_rect, scroll, &tokens);
        });
        hits.pop_clip();
    }

    let foot_y = modal.bottom() - 56.0;
    let in_rect = Rect::new(px, foot_y, pw - 134.0, 36.0);
    let add_rect = Rect::new(in_rect.right() + 8.0, foot_y, 126.0, 36.0);
    actions.bind(ids::PICKER_NEW_INPUT, UiAction::FocusTextInput(ids::PICKER_NEW_INPUT));
    actions.bind(ids::PICKER_CREATE_BTN, UiAction::CreatePlaylistAndAdd);
    draw_text_input(
        scene,
        hits,
        measurer,
        &tokens,
        ids::PICKER_NEW_INPUT,
        WidgetId(0),
        in_rect,
        s.picker_new_placeholder,
        &app.picker_new_input,
        app.hovered == Some(ids::PICKER_NEW_INPUT),
        false,
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::PICKER_CREATE_BTN,
            add_rect,
            None,
            if busy { s.common_saving } else { s.picker_create_add },
            st(app, ids::PICKER_CREATE_BTN, false, busy || app.picker_new_input.value.trim().is_empty()),
        ),
    );
}
