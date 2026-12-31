//! Create / Edit Playlist modal (with live cover picker & reset + Delete action) and Delete
//! Playlist confirmation modal.

use mizu::color::Color;
use mizu::geometry::{Corners, Rect};
use mizu::layout::{HitKind, HitTester, PointerCursor, TextMeasurer, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::card::draw_artwork;
use mizu::widgets::icons::{draw_icon, IconKind};
use mizu::widgets::text_input::draw_text_input;
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_CARD;
use crate::ids::{self, ActionMap, UiAction};
use crate::state::MusicApp;
use crate::state_anim::ModalCoverEdit;

pub(super) struct EditPlaylistView<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub cover_url: Option<&'a str>,
    pub hue: u16,
}

fn st(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_playlist_form(
    app: &mut MusicApp,
    viewport: Rect,
    edit: Option<EditPlaylistView<'_>>,
    busy: bool,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let editing = edit.is_some();

    scene.fill_rect(viewport, Color::rgba(0, 0, 0, 155));
    hits.register(ids::OVERLAY_BACKDROP, viewport, HitKind::Interactive, PointerCursor::Default);
    actions.bind(ids::OVERLAY_BACKDROP, UiAction::CloseOverlay);

    let modal_w = if editing { 476.0 } else { 440.0 };
    let modal_h = if editing { 370.0 } else { 318.0 };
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

    let px = modal.x + 22.0;
    let pw = modal.width - 44.0;
    let mut y = modal.y + 20.0;

    scene.text(
        Rect::new(px, y, pw, 26.0),
        if editing { s.playlist_edit_title } else { s.playlist_new_title },
        tokens.text_style(18.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    y += 40.0;

    // Cover artwork preview + native file picker / reset controls when editing a playlist.
    if let Some(ref info) = edit {
        let cov_rect = Rect::new(px, y, 88.0, 88.0);
        let preview_img = match &app.modal_cover_edit {
            ModalCoverEdit::Replace { preview_id, .. } => Some(*preview_id),
            ModalCoverEdit::Remove => None,
            ModalCoverEdit::Unchanged => app.cover_for(images, info.cover_url, BUCKET_CARD),
        };
        draw_artwork(
            scene,
            cov_rect,
            tokens.shapes.corners_lg(),
            preview_img,
            f32::from(info.hue),
            &tokens,
        );
        if app.hovered == Some(ids::MODAL_COVER_PICK) {
            scene.rounded_rect(
                cov_rect,
                tokens.shapes.corners_lg(),
                Some(Color::rgba(0, 0, 0, 128).into()),
                Some(BorderStroke::new(tokens.primary, 1.5)),
            );
            draw_icon(
                scene,
                IconKind::Camera,
                Rect::new(cov_rect.center().x - 12.0, cov_rect.center().y - 12.0, 24.0, 24.0),
                Color::WHITE,
            );
        }
        hits.register(ids::MODAL_COVER_PICK, cov_rect, HitKind::Interactive, PointerCursor::Pointer);
        actions.bind(ids::MODAL_COVER_PICK, UiAction::PickPlaylistCover);

        let bx = cov_rect.right() + 16.0;
        let bw = (px + pw - bx).max(160.0);
        let pick_btn = Rect::new(bx, y + 6.0, bw.min(200.0), 34.0);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::MODAL_COVER_PICK,
                rect: pick_btn,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::Camera),
                icon_size: 14.0,
                label: Some(s.playlist_change_cover),
                badge_text: None,
                state: st(app, ids::MODAL_COVER_PICK, false, busy),
                icon_color_override: None,
                collapsed: false,
            },
        );
        let has_cover = !matches!(app.modal_cover_edit, ModalCoverEdit::Remove)
            && (info.cover_url.is_some()
                || matches!(app.modal_cover_edit, ModalCoverEdit::Replace { .. }));
        let reset_btn = Rect::new(bx, y + 48.0, bw.min(132.0), 32.0);
        actions.bind(ids::MODAL_COVER_RESET, UiAction::ResetPlaylistCover);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::MODAL_COVER_RESET,
                rect: reset_btn,
                variant: ButtonVariant::Ghost,
                icon: None,
                icon_size: 0.0,
                label: Some(s.playlist_reset_cover),
                badge_text: None,
                state: st(app, ids::MODAL_COVER_RESET, false, busy || !has_cover),
                icon_color_override: None,
                collapsed: false,
            },
        );
        y += 104.0;
    }

    actions.bind(ids::MODAL_TITLE_INPUT, UiAction::FocusTextInput(ids::MODAL_TITLE_INPUT));
    draw_text_input(
        scene,
        hits,
        measurer,
        &tokens,
        ids::MODAL_TITLE_INPUT,
        WidgetId(0),
        Rect::new(px, y, pw, 38.0),
        s.playlist_title_placeholder,
        &app.modal_title_input,
        app.hovered == Some(ids::MODAL_TITLE_INPUT),
        false,
    );
    y += 50.0;

    actions.bind(ids::MODAL_DESC_INPUT, UiAction::FocusTextInput(ids::MODAL_DESC_INPUT));
    draw_text_input(
        scene,
        hits,
        measurer,
        &tokens,
        ids::MODAL_DESC_INPUT,
        WidgetId(0),
        Rect::new(px, y, pw, 38.0),
        s.playlist_desc_placeholder,
        &app.modal_desc_input,
        app.hovered == Some(ids::MODAL_DESC_INPUT),
        false,
    );
    y += 52.0;

    if !editing {
        let privs = [
            (ids::MODAL_PRIVACY_PRIVATE, s.privacy_private, "PRIVATE"),
            (ids::MODAL_PRIVACY_UNLISTED, s.privacy_unlisted, "UNLISTED"),
            (ids::MODAL_PRIVACY_PUBLIC, s.privacy_public, "PUBLIC"),
        ];
        let bw = (pw - 16.0) / 3.0;
        for (i, (id, lbl, val)) in privs.iter().enumerate() {
            let active = app.modal_privacy == *val;
            actions.bind(*id, UiAction::SetPlaylistPrivacy(val));
            draw_button(
                scene,
                hits,
                &tokens,
                ButtonProps {
                    id: *id,
                    rect: Rect::new(px + i as f32 * (bw + 8.0), y, bw, 34.0),
                    variant: if active { ButtonVariant::Filled } else { ButtonVariant::Tonal },
                    icon: None,
                    icon_size: 0.0,
                    label: Some(lbl),
                    badge_text: None,
                    state: st(app, *id, active, false),
                    icon_color_override: None,
                    collapsed: false,
                },
            );
        }
    }

    let btn_y = modal.bottom() - 54.0;
    if let Some(info) = edit {
        let del_rect = Rect::new(px, btn_y, 126.0, 36.0);
        actions.bind(
            ids::MODAL_DELETE_PLAYLIST,
            UiAction::OpenDeletePlaylist {
                id: info.id.to_owned(),
                title: info.title.to_owned(),
            },
        );
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::MODAL_DELETE_PLAYLIST,
                rect: del_rect,
                variant: ButtonVariant::Ghost,
                icon: Some(IconKind::Trash),
                icon_size: 14.0,
                label: Some(s.playlist_delete_short),
                badge_text: None,
                state: st(app, ids::MODAL_DELETE_PLAYLIST, false, busy),
                icon_color_override: Some(tokens.error),
                collapsed: false,
            },
        );
    }

    let submit = Rect::new(modal.right() - 148.0, btn_y, 126.0, 36.0);
    let cancel = Rect::new(submit.x - 104.0, btn_y, 96.0, 36.0);
    actions.bind(ids::MODAL_SUBMIT, UiAction::SubmitPlaylistModal);
    actions.bind(ids::MODAL_CANCEL, UiAction::CloseOverlay);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::MODAL_CANCEL,
            rect: cancel,
            variant: ButtonVariant::Tonal,
            icon: None,
            icon_size: 0.0,
            label: Some(s.common_cancel),
            badge_text: None,
            state: st(app, ids::MODAL_CANCEL, false, busy),
            icon_color_override: None,
            collapsed: false,
        },
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::MODAL_SUBMIT,
            submit,
            None,
            if busy {
                s.common_saving
            } else if editing {
                s.playlist_save_cta
            } else {
                s.playlist_create_cta
            },
            st(app, ids::MODAL_SUBMIT, false, busy || app.modal_title_input.value.trim().is_empty()),
        ),
    );
}

pub(super) fn draw_delete_confirm(
    app: &MusicApp,
    viewport: Rect,
    title: &str,
    busy: bool,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    scene.fill_rect(viewport, Color::rgba(0, 0, 0, 155));
    hits.register(ids::OVERLAY_BACKDROP, viewport, HitKind::Interactive, PointerCursor::Default);
    actions.bind(ids::OVERLAY_BACKDROP, UiAction::CloseOverlay);

    let modal_w = 420.0;
    let modal_h = 196.0;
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

    let px = modal.x + 22.0;
    let pw = modal.width - 44.0;
    scene.text(
        Rect::new(px, modal.y + 20.0, pw, 26.0),
        s.delete_playlist_title,
        tokens.text_style(17.5, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(px, modal.y + 56.0, pw, 48.0),
        format!(
            "{} \u{00ab} {title} \u{00bb} {}",
            s.delete_playlist_confirm_prefix, s.delete_playlist_confirm_suffix
        ),
        tokens.text_style(13.0, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Top,
        3,
        true,
    );

    let btn_y = modal.bottom() - 54.0;
    let confirm = Rect::new(modal.right() - 186.0, btn_y, 164.0, 36.0);
    let cancel = Rect::new(confirm.x - 110.0, btn_y, 100.0, 36.0);
    actions.bind(ids::MODAL_SUBMIT, UiAction::ConfirmDeletePlaylist);
    actions.bind(ids::MODAL_CANCEL, UiAction::CloseOverlay);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::MODAL_CANCEL,
            rect: cancel,
            variant: ButtonVariant::Tonal,
            icon: None,
            icon_size: 0.0,
            label: Some(s.common_cancel),
            badge_text: None,
            state: st(app, ids::MODAL_CANCEL, false, busy),
            icon_color_override: None,
            collapsed: false,
        },
    );
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::filled_cta(
            ids::MODAL_SUBMIT,
            confirm,
            None,
            s.delete_playlist_cta,
            st(app, ids::MODAL_SUBMIT, false, busy),
        ),
    );
}
