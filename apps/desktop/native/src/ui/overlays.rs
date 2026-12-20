//! Interactive contextual modal overlays (`src/ui/overlays.rs`):
//! - Track Overflow Menu (`⋮`): Play Next, Add to Queue, Add to Playlist, Go to Album/Artist,
//!   and Download Offline (`.seao` v2).
//! - Playlist Picker (`≣+`): live `playlists_for` membership toggles + inline Create & Add.
//! - Create / Rename / Delete Playlist modals wired to `SeaowRuntime`.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, text, text_input,
    Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::widgets::{
    floating_dock_style, ghost_button_style, primary_cta_button_style, search_input_style,
    INTER_BOLD, INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::state::library::OverlayModal;
use crate::state::navigation::ViewRoute;
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

/// Renders the active contextual modal overlay above the main Desktop workspace.
pub fn view<'a>(state: &'a AppState, modal: &'a OverlayModal) -> Element<'a, Message> {
    let card: Element<'a, Message> = match modal {
        OverlayModal::TrackOverflow { track } => track_overflow_card(state, track),
        OverlayModal::PlaylistPicker {
            track,
            loading,
            choices,
            new_playlist_title,
            error,
        } => playlist_picker_card(state, track, *loading, choices, new_playlist_title, error.as_deref()),
        OverlayModal::CreatePlaylist {
            title,
            description,
            privacy,
            submitting,
            error,
        } => playlist_editor_card(
            state,
            "New Playlist",
            "Create",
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
            "Edit Playlist",
            "Save Changes",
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
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.54))),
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
    glyph: &'static str,
    label: String,
    msg: Message,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    button(
        row![
            container(
                text(glyph)
                    .size(14)
                    .font(INTER_SEMIBOLD)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            )
            .width(Length::Fixed(22.0))
            .center_x(Length::Fixed(22.0)),
            text(label)
                .size(13)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(msg)
    .width(Length::Fill)
    .padding([9, 12])
    .style(move |_, status| ghost_button_style(tokens, false, 10.0, status))
    .into()
}

fn track_overflow_card<'a>(
    state: &'a AppState,
    track: &'a crate::state::player::TrackItem,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let downloaded = state.library.is_downloaded(&track.id);
    let downloading = state.library.is_downloading(&track.id);

    let header = row![
        cover_art(
            state,
            track.cover_url.as_deref(),
            track.cover_samples(),
            44.0,
            44.0,
            8.0
        ),
        column![
            text(track.title.clone())
                .size(14)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(track.artist.clone())
                .size(12)
                .font(INTER_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2),
        horizontal_space(),
        button(text("\u{00d7}").size(16))
            .on_press(Message::CloseOverlay)
            .padding([4, 9])
            .style(move |_, status| ghost_button_style(tokens, false, 8.0, status)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut actions = Column::new().spacing(4);
    actions = actions.push(menu_action_btn(
        state,
        "\u{21b3}",
        "Play Next".into(),
        Message::PlayNextInQueue(track.id.clone()),
    ));
    actions = actions.push(menu_action_btn(
        state,
        "+",
        "Add to Queue".into(),
        Message::AddTrackToQueue(track.id.clone()),
    ));
    actions = actions.push(menu_action_btn(
        state,
        "\u{2263}+",
        "Add to Playlist".into(),
        Message::TogglePlaylistSave(track.id.clone()),
    ));
    if !track.album_id.is_empty() {
        actions = actions.push(menu_action_btn(
            state,
            "\u{25ce}",
            "Go to Album".into(),
            Message::Navigate(ViewRoute::Collection(track.album_id.clone())),
        ));
    }
    if !track.artist_id.is_empty() {
        actions = actions.push(menu_action_btn(
            state,
            "\u{25c9}",
            "Go to Artist".into(),
            Message::Navigate(ViewRoute::Artist(track.artist_id.clone())),
        ));
    }
    let dl_label = if downloading {
        "Downloading (.seao v2)\u{2026}".to_owned()
    } else if downloaded {
        "Remove Offline Download".to_owned()
    } else {
        "Download Offline".to_owned()
    };
    actions = actions.push(menu_action_btn(
        state,
        if downloaded { "\u{2713}" } else { "\u{2193}" },
        dl_label,
        Message::ToggleOfflineDownload(track.id.clone()),
    ));

    container(column![header, Space::with_height(6), actions].spacing(6))
        .width(Length::Fixed(348.0))
        .padding(16)
        .style(move |_| floating_dock_style(tokens, 18.0))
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
    let header = row![
        column![
            text("Add to Playlist")
                .size(16)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!("{} \u{2022} {}", track.title, track.artist))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2),
        horizontal_space(),
        button(text("\u{00d7}").size(16))
            .on_press(Message::CloseOverlay)
            .padding([4, 9])
            .style(move |_, status| ghost_button_style(tokens, false, 8.0, status)),
    ]
    .align_y(Alignment::Center);

    let list_body: Element<'a, Message> = if loading {
        text("Loading playlists\u{2026}")
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            .into()
    } else if choices.is_empty() {
        text("No playlists found yet. Create one below.")
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            .into()
    } else {
        let mut col = Column::new().spacing(4);
        for choice in choices {
            let contains = choice.contains;
            let pid = choice.id.clone();
            let tid = track.id.clone();
            col = col.push(
                button(
                    row![
                        container(
                            text(if contains { "\u{2713}" } else { "+" })
                                .size(11.5)
                                .font(INTER_BOLD)
                                .color(if contains {
                                    Color::WHITE
                                } else {
                                    rgb_to_iced(tokens.on_surface_variant, 1.0)
                                }),
                        )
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
                                radius: 11.0.into(),
                                width: 0.0,
                                color: Color::TRANSPARENT,
                            },
                            ..container::Style::default()
                        }),
                        text(choice.title.clone())
                            .size(13)
                            .font(if contains { INTER_SEMIBOLD } else { INTER_MEDIUM })
                            .color(rgb_to_iced(tokens.on_surface, 1.0)),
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
                .style(move |_, status| ghost_button_style(tokens, contains, 10.0, status)),
            );
        }
        scrollable(col).height(Length::Fixed(220.0)).into()
    };

    let new_input = text_input("New playlist title\u{2026}", new_title)
        .on_input(Message::PlaylistPickerNewTitleChanged)
        .on_submit(Message::CreatePlaylistWithTrack(track.id.clone()))
        .size(12.5)
        .padding([7, 11])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let create_btn = {
        let b = button(text("Create & Add").size(12).font(INTER_BOLD))
            .padding([7, 12])
            .style(move |_, status| primary_cta_button_style(tokens, 10.0, status));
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
        .width(Length::Fixed(400.0))
        .padding(18)
        .style(move |_| floating_dock_style(tokens, 18.0))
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
    let header = row![
        text(heading)
            .size(16)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        button(text("\u{00d7}").size(16))
            .on_press(Message::CloseOverlay)
            .padding([4, 9])
            .style(move |_, status| ghost_button_style(tokens, false, 8.0, status)),
    ]
    .align_y(Alignment::Center);

    let title_input = text_input("Playlist title", title)
        .on_input(Message::PlaylistModalTitleChanged)
        .on_submit(Message::SubmitPlaylistModal)
        .size(13)
        .padding([8, 12])
        .style(move |_, status| search_input_style(tokens, status));

    let desc_input = text_input("Description (optional)", description)
        .on_input(Message::PlaylistModalDescriptionChanged)
        .size(12.5)
        .padding([8, 12])
        .style(move |_, status| search_input_style(tokens, status));

    let mut body = column![header, title_input, desc_input].spacing(10);

    if let Some(current_priv) = privacy {
        let mut priv_row = Row::new().spacing(8);
        for opt in ["PRIVATE", "UNLISTED", "PUBLIC"] {
            let active = current_priv.eq_ignore_ascii_case(opt);
            priv_row = priv_row.push(
                button(
                    text(opt)
                        .size(11.5)
                        .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
                )
                .on_press(Message::PlaylistModalPrivacyChanged(opt.to_owned()))
                .padding([6, 12])
                .style(move |_, status| {
                    if active {
                        primary_cta_button_style(tokens, 12.0, status)
                    } else {
                        ghost_button_style(tokens, false, 12.0, status)
                    }
                }),
            );
        }
        body = body.push(priv_row);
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
            text(if submitting { "Saving\u{2026}" } else { cta_label })
                .size(12.5)
                .font(INTER_BOLD),
        )
        .padding([8, 16])
        .style(move |_, status| primary_cta_button_style(tokens, 12.0, status));
        if submitting || title.trim().is_empty() {
            b
        } else {
            b.on_press(Message::SubmitPlaylistModal)
        }
    };

    body = body.push(
        row![
            horizontal_space(),
            button(text("Cancel").size(12).font(INTER_MEDIUM))
                .on_press(Message::CloseOverlay)
                .padding([8, 14])
                .style(move |_, status| ghost_button_style(tokens, false, 12.0, status)),
            submit_btn,
        ]
        .spacing(8),
    );

    container(body)
        .width(Length::Fixed(420.0))
        .padding(20)
        .style(move |_| floating_dock_style(tokens, 18.0))
        .into()
}

fn delete_confirm_card<'a>(
    state: &'a AppState,
    title: &'a str,
    submitting: bool,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let delete_btn = {
        let b = button(
            text(if submitting {
                "Deleting\u{2026}"
            } else {
                "Delete Playlist"
            })
            .size(12.5)
            .font(INTER_BOLD),
        )
        .padding([8, 16])
        .style(move |_, _| button::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.error, 1.0))),
            text_color: Color::WHITE,
            border: Border {
                radius: 12.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        });
        if submitting {
            b
        } else {
            b.on_press(Message::ConfirmDeletePlaylist)
        }
    };

    container(
        column![
            text("Delete Playlist?")
                .size(17)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!(
                "Permanently delete \"{title}\" from your YouTube Music library?"
            ))
            .size(12.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            row![
                horizontal_space(),
                button(text("Cancel").size(12).font(INTER_MEDIUM))
                    .on_press(Message::CloseOverlay)
                    .padding([8, 14])
                    .style(move |_, status| ghost_button_style(tokens, false, 12.0, status)),
                delete_btn,
            ]
            .spacing(8),
        ]
        .spacing(14),
    )
    .width(Length::Fixed(390.0))
    .padding(20)
    .style(move |_| floating_dock_style(tokens, 18.0))
    .into()
}
