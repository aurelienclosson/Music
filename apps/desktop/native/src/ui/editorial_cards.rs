//! Borderless 22h `DesktopEditorialCard` (`168x168` `M3_SHAPE_LG = 16px` square cover + round
//! `M3_SHAPE_FULL` Play FAB + top-left offline check badge — ZERO boxed card wrappers, ZERO
//! `"Ouvrir"` buttons), circular Artist cards, and 5-column shelf / 2-column track grid builders.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, stack, text, Column,
    Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};

use super::artwork::cover_art;
use super::home_hero::editorial_track_row;
use super::icons::{icon_rgb, playing_bars_icon, Icon};
use super::widgets::{
    m3_icon_button_style, m3_play_fab_style, m3_text_button_style, GOOGLE_SANS_BOLD,
    GOOGLE_SANS_MEDIUM, GOOGLE_SANS_REGULAR, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_LG,
    M3_SHAPE_MD, M3_SHAPE_SM,
};
use crate::state::library::{ArtistProfile, CatalogShelf, CatalogShelfEntry, CollectionCard};
use crate::state::navigation::ViewRoute;
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Uniform full-width Desktop track row (used in Search results).
pub fn track_row<'a>(
    state: &'a AppState,
    index_label: Option<String>,
    track: &TrackItem,
    from_search: bool,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let pad_y = state.density.track_row_padding_y();
    let is_current = state
        .player
        .current_track()
        .is_some_and(|cur| cur.id == track.id);
    let liked = state.library.is_liked(&track.id);
    let in_playlist = state.library.is_in_playlist(&track.id);
    let downloaded = state.library.is_downloaded(&track.id);

    let play_msg = if from_search {
        Message::PlayTrackFromSearch(track.id.clone())
    } else {
        Message::PlayTrackById(track.id.clone())
    };
    let artist_id = track.artist_id.clone();

    let primary_ink = if is_current {
        tokens.on_secondary_container
    } else {
        tokens.on_surface
    };
    let muted_ink = if is_current {
        tokens.on_secondary_container
    } else {
        tokens.on_surface_variant
    };
    let muted_alpha = if is_current { 0.86 } else { 1.0 };

    let lead: Element<'a, Message> = if let Some(lbl) = index_label {
        container(
            text(lbl)
                .size(12)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(muted_ink, 1.0)),
        )
        .width(Length::Fixed(28.0))
        .into()
    } else {
        cover_art(
            state,
            track.cover_url.as_deref(),
            track.cover_samples(),
            40.0,
            40.0,
            M3_SHAPE_SM,
        )
    };

    let subline = if track.album.is_empty() {
        track.artist.clone()
    } else {
        format!("{} \u{2022} {}", track.artist, track.album)
    };

    let title_line: Element<'a, Message> = if is_current {
        row![
            playing_bars_icon(state.player.wave_phase, state.player.playing, 14.0, tokens.primary),
            text(track.title.clone())
                .size(13.5)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(primary_ink, 1.0)),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    } else {
        text(track.title.clone())
            .size(13.5)
            .font(GOOGLE_SANS_SEMIBOLD)
            .color(rgb_to_iced(primary_ink, 1.0))
            .into()
    };

    let play_btn = button(
        row![
            lead,
            column![
                title_line,
                text(subline)
                    .size(12)
                    .font(GOOGLE_SANS_REGULAR)
                    .color(rgb_to_iced(muted_ink, muted_alpha)),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(play_msg)
    .width(Length::FillPortion(6))
    .padding([2, 6])
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    });

    let artist_btn: Element<'a, Message> = if !artist_id.is_empty() {
        button(
            text(track.artist.clone())
                .size(12)
                .font(GOOGLE_SANS_MEDIUM),
        )
        .on_press(Message::Navigate(ViewRoute::Artist(artist_id)))
        .padding([4, 8])
        .style(move |_, status| button::Style {
            background: None,
            text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                rgb_to_iced(primary_ink, 1.0)
            } else {
                rgb_to_iced(muted_ink, muted_alpha)
            },
            ..button::Style::default()
        })
        .into()
    } else {
        Space::with_width(0).into()
    };

    let offline_badge: Element<'a, Message> = if downloaded {
        container(icon_rgb(Icon::Check, 10.5, tokens.on_primary))
            .width(Length::Fixed(17.0))
            .height(Length::Fixed(17.0))
            .center_x(Length::Fixed(17.0))
            .center_y(Length::Fixed(17.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.success, 1.0))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            })
            .into()
    } else {
        Space::with_width(17.0).into()
    };

    let like_btn = button(icon_rgb(
        if liked {
            Icon::HeartFilled
        } else {
            Icon::HeartOutline
        },
        14.5,
        if liked { tokens.primary } else { muted_ink },
    ))
    .on_press(Message::ToggleLike(track.id.clone()))
    .padding([5, 7])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let playlist_btn = button(icon_rgb(
        if in_playlist {
            Icon::PlaylistDone
        } else {
            Icon::PlaylistAdd
        },
        14.5,
        if in_playlist {
            tokens.primary
        } else {
            muted_ink
        },
    ))
    .on_press(Message::TogglePlaylistSave(track.id.clone()))
    .padding([5, 7])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let more_btn = button(icon_rgb(Icon::MoreVert, 14.5, muted_ink))
        .on_press(Message::OpenTrackOverflow(track.id.clone()))
        .padding([5, 7])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let duration_txt = text(format_duration(track.duration_secs))
        .size(12)
        .font(GOOGLE_SANS_MEDIUM)
        .color(rgb_to_iced(muted_ink, 0.90));

    let row_key = format!("srch:{}", track.id);
    let is_hovered = state.hovered_row.as_deref() == Some(row_key.as_str());
    let row_bg = if is_current {
        Some(Background::Color(rgb_to_iced(
            tokens.secondary_container,
            if tokens.is_dark() { 0.85 } else { 0.92 },
        )))
    } else if is_hovered {
        Some(Background::Color(rgb_to_iced(
            tokens.on_surface,
            if tokens.is_dark() { 0.06 } else { 0.05 },
        )))
    } else {
        None
    };

    mouse_area(
        container(
            row![
                play_btn,
                artist_btn,
                horizontal_space(),
                offline_badge,
                like_btn,
                playlist_btn,
                more_btn,
                container(duration_txt)
                    .width(Length::Fixed(46.0))
                    .align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([pad_y, 12])
        .style(move |_| container::Style {
            background: row_bg,
            border: Border {
                radius: M3_SHAPE_MD.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..container::Style::default()
        }),
    )
    .on_enter(Message::RowEnter(row_key.clone()))
    .on_exit(Message::RowExit(row_key))
    .into()
}

/// Borderless 22h `DesktopEditorialCard` (`168x168` `M3_SHAPE_LG = 16px` sharp cover, top-left
/// `26x26` frosted offline check badge, bottom-right `38x38` ROUND `M3_SHAPE_FULL` Play FAB, and
/// clean title + subtitle directly on the canvas — ZERO card box wrapper, ZERO `"Ouvrir"` button).
pub(super) fn collection_card<'a>(
    state: &'a AppState,
    card: &CollectionCard,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let nav_id = card.id.clone();
    let nav_title_id = card.id.clone();
    let play_id = card.id.clone();

    let is_downloaded = state
        .library
        .offline_collections
        .iter()
        .any(|c| c.id == card.id)
        || (!card.tracks.is_empty()
            && card
                .tracks
                .iter()
                .all(|t| state.library.is_downloaded(&t.id)));

    let cover_open_btn = button(cover_art(
        state,
        card.cover_url.as_deref(),
        card.cover_samples(),
        168.0,
        168.0,
        M3_SHAPE_LG,
    ))
    .on_press(Message::Navigate(ViewRoute::Collection(nav_id)))
    .padding(0)
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    });

    let play_fab = button(
        container(icon_rgb(Icon::Play, 14.0, tokens.on_primary))
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(38.0))
            .center_x(Length::Fixed(38.0))
            .center_y(Length::Fixed(38.0)),
    )
    .on_press(Message::PlayCollectionById(play_id))
    .padding(0)
    .style(move |_, status| m3_play_fab_style(tokens, false, false, status));

    let fab_overlay: Element<'a, Message> = column![
        Space::with_height(Length::Fill),
        row![horizontal_space(), play_fab],
    ]
    .padding(10)
    .width(Length::Fixed(168.0))
    .height(Length::Fixed(168.0))
    .into();

    let mut cover_layers: Vec<Element<'a, Message>> = vec![cover_open_btn.into()];

    if is_downloaded {
        let dl_badge = container(icon_rgb(Icon::Check, 13.0, tokens.on_primary))
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .center_x(Length::Fixed(26.0))
            .center_y(Length::Fixed(26.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.success, 0.94))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 1.0,
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.28),
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 6.0,
                },
                ..container::Style::default()
            });
        cover_layers.push(
            column![
                row![dl_badge, horizontal_space()],
                Space::with_height(Length::Fill),
            ]
            .padding(9)
            .width(Length::Fixed(168.0))
            .height(Length::Fixed(168.0))
            .into(),
        );
    }
    let card_key = card.id.clone();
    if state.hovered_card.as_deref() == Some(card_key.as_str()) {
        cover_layers.push(fab_overlay);
    }

    let cover_stage = mouse_area(
        container(
            stack(cover_layers)
                .width(Length::Fixed(168.0))
                .height(Length::Fixed(168.0)),
        )
        .width(Length::Fixed(168.0))
        .height(Length::Fixed(168.0)),
    )
    .on_enter(Message::CardEnter(card_key.clone()))
    .on_exit(Message::CardExit(card_key));

    let sub = if !card.subtitle.trim().is_empty() {
        card.subtitle.clone()
    } else {
        card.author.clone()
    };

    let title_btn = button(
        column![
            text(card.title.clone())
                .size(14)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(sub)
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2)
        .width(Length::Fixed(168.0)),
    )
    .on_press(Message::Navigate(ViewRoute::Collection(nav_title_id)))
    .padding([4, 0])
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    });

    column![cover_stage, title_btn]
        .spacing(4)
        .width(Length::Fixed(168.0))
        .into()
}

/// Borderless circular (`M3_SHAPE_FULL`) artist editorial card (`168x168` round cover + centered name).
pub(super) fn artist_card<'a>(state: &'a AppState, art: &ArtistProfile) -> Element<'a, Message> {
    let tokens = state.tokens();
    let id = art.id.clone();
    button(
        column![
            cover_art(
                state,
                art.cover_url.as_deref(),
                CoverPaletteSamples::from_hue(art.hue),
                168.0,
                168.0,
                M3_SHAPE_FULL,
            ),
            Space::with_height(4.0),
            text(art.name.clone())
                .size(14)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(art.subscribers_label.clone())
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2)
        .align_x(Alignment::Center)
        .width(Length::Fixed(168.0)),
    )
    .on_press(Message::Navigate(ViewRoute::Artist(id)))
    .padding(0)
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    })
    .into()
}

pub(super) fn two_column_track_grid<'a>(
    state: &'a AppState,
    tracks: &[TrackItem],
    numbered: bool,
) -> Element<'a, Message> {
    let capped: Vec<TrackItem> = tracks.iter().take(8).cloned().collect();
    let mid = capped.len().div_ceil(2);
    let mut left = Column::new().spacing(4).width(Length::FillPortion(1));
    let mut right = Column::new().spacing(4).width(Length::FillPortion(1));

    for (idx, trk) in capped.iter().enumerate() {
        let row_el = editorial_track_row(
            state,
            trk,
            numbered.then_some(idx + 1),
            if numbered { 44.0 } else { 48.0 },
            Message::PlayTrackList(tracks.to_vec(), idx),
        );
        if idx < mid {
            left = left.push(row_el);
        } else {
            right = right.push(row_el);
        }
    }

    if capped.len() <= 1 {
        left.into()
    } else {
        row![left, right].spacing(22).into()
    }
}

/// Renders a borderless 22h 5-column square cover shelf or 2-column editorial track grid.
pub(super) fn render_shelf<'a>(state: &'a AppState, shelf: &CatalogShelf) -> Element<'a, Message> {
    render_shelf_opts(state, shelf, None, false)
}

pub(super) fn render_shelf_opts<'a>(
    state: &'a AppState,
    shelf: &CatalogShelf,
    override_title: Option<&'static str>,
    numbered_tracks: bool,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let all_tracks = !shelf.entries.is_empty()
        && shelf
            .entries
            .iter()
            .all(|e| matches!(e, CatalogShelfEntry::Track(_)));

    let heading_text = override_title
        .map(str::to_owned)
        .unwrap_or_else(|| shelf.title.clone());

    let mut section = Column::new().spacing(14);
    if !heading_text.trim().is_empty() {
        let mut header_row = Row::new().spacing(6).align_y(Alignment::Center);
        header_row = header_row.push(
            text(heading_text)
                .size(21)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        );
        if override_title.is_some() || shelf.entries.len() > 5 {
            header_row = header_row.push(icon_rgb(
                Icon::ChevronRight,
                16.0,
                tokens.on_surface_variant,
            ));
        }
        header_row = header_row.push(horizontal_space());
        if all_tracks {
            let track_vec: Vec<TrackItem> = shelf
                .entries
                .iter()
                .filter_map(|e| match e {
                    CatalogShelfEntry::Track(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            if !track_vec.is_empty() {
                header_row = header_row.push(
                    button(text(tr.play_all).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                        .on_press(Message::PlayTrackList(track_vec, 0))
                        .padding([4, 10])
                        .style(move |_, status| m3_text_button_style(tokens, status)),
                );
            }
        }
        section = section.push(header_row);
    }

    if all_tracks {
        let track_vec: Vec<TrackItem> = shelf
            .entries
            .iter()
            .filter_map(|e| match e {
                CatalogShelfEntry::Track(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        section = section.push(two_column_track_grid(state, &track_vec, numbered_tracks));
    } else {
        let mut rail = Row::new().spacing(18);
        for entry in shelf.entries.iter().take(10) {
            match entry {
                CatalogShelfEntry::Collection(c) => rail = rail.push(collection_card(state, c)),
                CatalogShelfEntry::Artist(a) => rail = rail.push(artist_card(state, a)),
                CatalogShelfEntry::Track(t) => {
                    let play_id = t.id.clone();
                    let card = button(
                        column![
                            cover_art(
                                state,
                                t.cover_url.as_deref(),
                                t.cover_samples(),
                                168.0,
                                168.0,
                                M3_SHAPE_LG,
                            ),
                            Space::with_height(4.0),
                            text(t.title.clone())
                                .size(14)
                                .font(GOOGLE_SANS_BOLD)
                                .color(rgb_to_iced(tokens.on_surface, 1.0)),
                            text(t.artist.clone())
                                .size(12)
                                .font(GOOGLE_SANS_MEDIUM)
                                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                        ]
                        .spacing(2)
                        .width(Length::Fixed(168.0)),
                    )
                    .on_press(Message::PlayTrackById(play_id))
                    .padding(0)
                    .style(|_, _| button::Style {
                        background: None,
                        ..button::Style::default()
                    });
                    rail = rail.push(card);
                }
            }
        }
        section = section.push(
            scrollable(rail).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new()
                    .width(0)
                    .scroller_width(0)
                    .margin(0),
            )),
        );
    }
    section.into()
}
