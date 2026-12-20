//! Interactive contextual modal overlays (`src/ui/overlays.rs`):
//! - Track Overflow Menu: Play Next, Add to Queue, Add to Playlist, Go to Album/Artist,
//!   and Download Offline (`.seao` v2).
//! - Playlist Picker: live `playlists_for` membership toggles + inline Create & Add.
//! - Create / Rename / Delete Playlist modals wired to `SeaowRuntime`.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, text, text_input,
    Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::icons::{icon_rgb, Icon};
use super::widgets::{
    ghost_button_style, m3_dialog_style, m3_error_button_style, m3_filled_button_style,
    m3_icon_button_style, m3_segmented_group_style, m3_segmented_item_style, m3_text_button_style,
    search_input_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_REGULAR, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL,
    M3_SHAPE_MD, M3_SHAPE_SM, M3_SHAPE_XL,
};
use crate::state::library::OverlayModal;
use crate::state::navigation::ViewRoute;
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

/// Renders the active contextual modal overlay above the main Desktop workspace.
pub fn view<'a>(state: &'a AppState, modal: &'a OverlayModal) -> Element<'a, Message> {
    let tr = state.tr();
    let card: Element<'a, Message> = match modal {
        OverlayModal::TrackOverflow { track } => track_overflow_card(state, track),
        OverlayModal::PlaylistPicker {
            track,
            loading,
            choices,
            new_playlist_title,
            error,
        } => playlist_picker_card(
            state,
            track,
            *loading,
            choices,
            new_playlist_title,
            error.as_deref(),
        ),
        OverlayModal::CreatePlaylist {
            title,
            description,
            privacy,
            submitting,
            error,
        } => playlist_editor_card(
            state,
            tr.playlist_new_title,
            tr.playlist_create_cta,
            title,
            description,
            Some(privacy),
            *submitting,
            error.as_deref(),
        ),
        OverlayModal::RenamePlaylist {
            title,
            description,
            submitting,
            error,
            ..
        } => playlist_editor_card(
            state,
            tr.playlist_edit_title,
            tr.playlist_save_cta,
            title,
            description,
            None,
            *submitting,
            error.as_deref(),
        ),
        OverlayModal::ConfirmDeletePlaylist {
            title, submitting, ..
        } => delete_confirm_card(state, title, *submitting),
    };

    let guarded = mouse_area(card);

    mouse_area(
        container(guarded)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.06, 0.04, 0.03, 0.58))),
                border: Border {
                    radius: 0.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
    )
    .on_press(Message::CloseOverlay)
    .into()
}

fn menu_action_btn<'a>(
    state: &AppState,
    kind: Icon,
    label: String,
    msg: Message,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    button(
        row![
            container(icon_rgb(kind, 15.0, tokens.on_surface_variant))
                .width(Length::Fixed(22.0))
                .center_x(Length::Fixed(22.0)),
            text(label)
                .size(13)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(msg)
    .width(Length::Fill)
    .padding([9, 12])
    .style(move |_, status| ghost_button_style(tokens, false, M3_SHAPE_MD, status))
    .into()
}

fn track_overflow_card<'a>(
    state: &'a AppState,
    track: &'a crate::state::player::TrackItem,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let downloaded = state.library.is_downloaded(&track.id);
    let downloading = state.library.is_downloading(&track.id);

    let header = row![
        cover_art(
            state,
            track.cover_url.as_deref(),
            track.cover_samples(),
            44.0,
            44.0,
            M3_SHAPE_SM
        ),
        column![
            text(track.title.clone())
                .size(14)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(track.artist.clone())
                .size(12)
                .font(GOOGLE_SANS_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2),
        horizontal_space(),
        button(icon_rgb(Icon::Close, 14.0, tokens.on_surface_variant))
            .on_press(Message::CloseOverlay)
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut actions = Column::new().spacing(4);
    actions = actions.push(menu_action_btn(
        state,
        Icon::PlayNext,
        tr.menu_play_next.to_owned(),
        Message::PlayNextInQueue(track.id.clone()),
    ));
    actions = actions.push(menu_action_btn(
        state,
        Icon::Plus,
        tr.menu_add_queue.to_owned(),
        Message::AddTrackToQueue(track.id.clone()),
    ));
    actions = actions.push(menu_action_btn(
        state,
        Icon::PlaylistAdd,
        tr.menu_add_playlist.to_owned(),
        Message::TogglePlaylistSave(track.id.clone()),
    ));
    if !track.album_id.is_empty() {
        actions = actions.push(menu_action_btn(
            state,
            Icon::Album,
            tr.menu_go_album.to_owned(),
            Message::Navigate(ViewRoute::Collection(track.album_id.clone())),
        ));
    }
    if !track.artist_id.is_empty() {
        actions = actions.push(menu_action_btn(
            state,
            Icon::User,
            tr.menu_go_artist.to_owned(),
            Message::Navigate(ViewRoute::Artist(track.artist_id.clone())),
        ));
    }
    let dl_label = if downloading {
        tr.menu_downloading.to_owned()
    } else if downloaded {
        tr.menu_remove_offline.to_owned()
    } else {
        tr.menu_download_offline.to_owned()
    };
    actions = actions.push(menu_action_btn(
        state,
        if downloaded {
            Icon::Check
        } else {
            Icon::Download
        },
        dl_label,
        Message::ToggleOfflineDownload(track.id.clone()),
    ));

    container(column![header, Space::with_height(6), actions].spacing(6))
        .width(Length::Fixed(352.0))
        .padding(18)
        .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL))
        .into()
}

fn playlist_picker_card<'a>(
    state: &'a AppState,
    track: &'a crate::state::player::TrackItem,
    loading: bool,
    choices: &'a [seaowcore::catalog::model::PlaylistChoice],
    new_title: &'a str,
    error: Option<&'a str>,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let header = row![
        column![
            text(tr.menu_add_playlist)
                .size(16)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!("{} \u{2022} {}", track.title, track.artist))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2),
        horizontal_space(),
        button(icon_rgb(Icon::Close, 14.0, tokens.on_surface_variant))
            .on_press(Message::CloseOverlay)
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status)),
    ]
    .align_y(Alignment::Center);

    let list_body: Element<'a, Message> = if loading {
        text(tr.picker_loading)
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            .into()
    } else if choices.is_empty() {
        text(tr.picker_empty)
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            .into()
    } else {
        let mut col = Column::new().spacing(4);
        for choice in choices {
            let contains = choice.contains;
            let pid = choice.id.clone();
            let tid = track.id.clone();
            let title_ink = if contains {
                rgb_to_iced(tokens.on_secondary_container, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface, 1.0)
            };
            col = col.push(
                button(
                    row![
                        container(if contains {
                            icon_rgb(Icon::Check, 12.0, tokens.on_primary)
                        } else {
                            icon_rgb(Icon::Plus, 12.0, tokens.on_surface_variant)
                        })
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if contains {
                                rgb_to_iced(tokens.success, 1.0)
                            } else {
                                rgb_to_iced(tokens.surface_container_highest, 1.0)
                            })),
                            border: Border {
                                radius: M3_SHAPE_FULL.into(),
                                width: 0.0,
                                color: Color::TRANSPARENT,
                            },
                            ..container::Style::default()
                        }),
                        text(choice.title.clone())
                            .size(13)
                            .font(if contains { GOOGLE_SANS_SEMIBOLD } else { GOOGLE_SANS_MEDIUM })
                            .color(title_ink),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ToggleTrackInPlaylist {
                    playlist_id: pid,
                    track_id: tid,
                    currently_contains: contains,
                })
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_, status| ghost_button_style(tokens, contains, M3_SHAPE_MD, status)),
            );
        }
        scrollable(col).height(Length::Fixed(220.0)).into()
    };

    let new_input = text_input(tr.picker_new_placeholder, new_title)
        .on_input(Message::PlaylistPickerNewTitleChanged)
        .on_submit(Message::CreatePlaylistWithTrack(track.id.clone()))
        .size(12.5)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let create_btn = {
        let b = button(text(tr.picker_create_add).size(12).font(GOOGLE_SANS_BOLD))
            .padding([8, 14])
            .style(move |_, status| m3_filled_button_style(tokens, status));
        if new_title.trim().is_empty() {
            b
        } else {
            b.on_press(Message::CreatePlaylistWithTrack(track.id.clone()))
        }
    };

    let mut content = column![
        header,
        list_body,
        row![new_input, create_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    ]
    .spacing(12);

    if let Some(err) = error {
        content = content.push(
            text(err)
                .size(11.5)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }

    container(content)
        .width(Length::Fixed(404.0))
        .padding(20)
        .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL))
        .into()
}

#[allow(clippy::too_many_arguments)]
fn playlist_editor_card<'a>(
    state: &'a AppState,
    heading: &'static str,
    cta_label: &'static str,
    title: &'a str,
    description: &'a str,
    privacy: Option<&'a str>,
    submitting: bool,
    error: Option<&'a str>,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let header = row![
        text(heading)
            .size(16)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        button(icon_rgb(Icon::Close, 14.0, tokens.on_surface_variant))
            .on_press(Message::CloseOverlay)
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status)),
    ]
    .align_y(Alignment::Center);

    let title_input = text_input(tr.playlist_title_placeholder, title)
        .on_input(Message::PlaylistModalTitleChanged)
        .on_submit(Message::SubmitPlaylistModal)
        .size(13)
        .padding([8, 14])
        .style(move |_, status| search_input_style(tokens, status));

    let desc_input = text_input(tr.playlist_desc_placeholder, description)
        .on_input(Message::PlaylistModalDescriptionChanged)
        .size(12.5)
        .padding([8, 14])
        .style(move |_, status| search_input_style(tokens, status));

    let mut body = column![header, title_input, desc_input].spacing(10);

    if let Some(current_priv) = privacy {
        let mut priv_row = Row::new().spacing(4).align_y(Alignment::Center);
        for (value, label) in [
            ("PRIVATE", tr.privacy_private),
            ("UNLISTED", tr.privacy_unlisted),
            ("PUBLIC", tr.privacy_public),
        ] {
            let active = current_priv.eq_ignore_ascii_case(value);
            priv_row = priv_row.push(
                button(
                    container(
                        text(label)
                            .size(11.5)
                            .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_MEDIUM }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .on_press(Message::PlaylistModalPrivacyChanged(value.to_owned()))
                .width(Length::FillPortion(1))
                .padding([6, 10])
                .style(move |_, status| m3_segmented_item_style(tokens, active, status)),
            );
        }
        body = body.push(
            container(priv_row)
                .width(Length::Fill)
                .padding(3)
                .style(move |_| m3_segmented_group_style(tokens)),
        );
    }

    if let Some(err) = error {
        body = body.push(
            text(err)
                .size(11.5)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }

    let submit_btn = {
        let b = button(
            text(if submitting {
                tr.common_saving
            } else {
                cta_label
            })
            .size(12.5)
            .font(GOOGLE_SANS_BOLD),
        )
        .padding([9, 18])
        .style(move |_, status| m3_filled_button_style(tokens, status));
        if submitting || title.trim().is_empty() {
            b
        } else {
            b.on_press(Message::SubmitPlaylistModal)
        }
    };

    body = body.push(
        row![
            horizontal_space(),
            button(text(tr.common_cancel).size(12).font(GOOGLE_SANS_MEDIUM))
                .on_press(Message::CloseOverlay)
                .padding([9, 14])
                .style(move |_, status| m3_text_button_style(tokens, status)),
            submit_btn,
        ]
        .spacing(8),
    );

    container(body)
        .width(Length::Fixed(424.0))
        .padding(22)
        .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL))
        .into()
}

fn delete_confirm_card<'a>(
    state: &'a AppState,
    title: &'a str,
    submitting: bool,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let delete_btn = {
        let b = button(
            text(if submitting {
                tr.common_deleting
            } else {
                tr.delete_playlist_cta
            })
            .size(12.5)
            .font(GOOGLE_SANS_BOLD),
        )
        .padding([9, 18])
        .style(move |_, status| m3_error_button_style(tokens, status));
        if submitting {
            b
        } else {
            b.on_press(Message::ConfirmDeletePlaylist)
        }
    };

    container(
        column![
            text(tr.delete_playlist_title)
                .size(17)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!(
                "{} \"{title}\" {}",
                tr.delete_playlist_confirm_prefix, tr.delete_playlist_confirm_suffix
            ))
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            row![
                horizontal_space(),
                button(text(tr.common_cancel).size(12).font(GOOGLE_SANS_MEDIUM))
                    .on_press(Message::CloseOverlay)
                    .padding([9, 14])
                    .style(move |_, status| m3_text_button_style(tokens, status)),
                delete_btn,
            ]
            .spacing(8),
        ]
        .spacing(14),
    )
    .width(Length::Fixed(396.0))
    .padding(22)
    .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL))
    .into()
}
