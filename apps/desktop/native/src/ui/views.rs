//! Primary live Desktop content views (`Home`, `Explore`, `Library`, `LikedSongs`, `Offline`,
//! `Podcasts`) and reusable GPU artwork row/card/shelf/banner primitives (`src/ui/views.rs`).
//!
//! Detail views (`Collection`, `Artist`, `Search`) live in `src/ui/detail_views.rs`.

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::detail_views::{adaptive_banner, artist_detail_view, collection_detail_view, search_view};
use super::widgets::{
    ghost_button_style, primary_cta_button_style, surface_card_style, INTER_BOLD, INTER_MEDIUM,
    INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::state::library::{ArtistProfile, CatalogShelf, CatalogShelfEntry, CollectionCard};
use crate::state::navigation::{ExploreSection, LibraryFilterTab, ViewRoute};
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Renders a uniform Desktop track row with `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]` actions and offline badge.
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
    let like_id = track.id.clone();
    let pl_id = track.id.clone();
    let more_id = track.id.clone();

    let lead: Element<'a, Message> = if let Some(lbl) = index_label {
        container(
            text(lbl)
                .size(12)
                .font(INTER_SEMIBOLD)
                .color(if is_current {
                    rgb_to_iced(tokens.primary, 1.0)
                } else {
                    rgb_to_iced(tokens.on_surface_variant, 1.0)
                }),
        )
        .width(Length::Fixed(28.0))
        .into()
    } else {
        cover_art(
            state,
            track.cover_url.as_deref(),
            track.cover_samples(),
            36.0,
            36.0,
            7.0,
        )
    };

    let subline = if track.album.is_empty() {
        track.artist.clone()
    } else {
        format!("{} \u{2022} {}", track.artist, track.album)
    };

    let play_btn = button(
        row![
            lead,
            column![
                text(track.title.clone())
                    .size(13.5)
                    .font(if is_current { INTER_BOLD } else { INTER_SEMIBOLD })
                    .color(if is_current {
                        rgb_to_iced(tokens.primary, 1.0)
                    } else {
                        rgb_to_iced(tokens.on_surface, 1.0)
                    }),
                text(subline)
                    .size(12)
                    .font(INTER_REGULAR)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(play_msg)
    .width(Length::FillPortion(6))
    .padding([2, 6])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let artist_btn: Element<'a, Message> = if !artist_id.is_empty() {
        button(
            text(track.artist.clone())
                .size(12)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .on_press(Message::Navigate(ViewRoute::Artist(artist_id)))
        .padding([4, 8])
        .style(move |_, status| ghost_button_style(tokens, false, 7.0, status))
        .into()
    } else {
        Space::with_width(0).into()
    };

    let offline_badge: Element<'a, Message> = if downloaded {
        container(
            text("\u{2713}")
                .size(10.5)
                .font(INTER_BOLD)
                .color(Color::WHITE),
        )
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .center_x(Length::Fixed(18.0))
        .center_y(Length::Fixed(18.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.success, 1.0))),
            border: Border {
                radius: 9.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..container::Style::default()
        })
        .into()
    } else {
        Space::with_width(18.0).into()
    };

    let like_btn = button(
        text(if liked { "\u{2665}" } else { "\u{2661}" })
            .size(14)
            .color(if liked {
                rgb_to_iced(tokens.primary, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 1.0)
            }),
    )
    .on_press(Message::ToggleLike(like_id))
    .padding([4, 8])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let playlist_btn = button(
        text(if in_playlist {
            "\u{2263}\u{2713}"
        } else {
            "\u{2263}+"
        })
        .size(12)
        .font(INTER_SEMIBOLD)
        .color(if in_playlist {
            Color::WHITE
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        }),
    )
    .on_press(Message::TogglePlaylistSave(pl_id))
    .padding([4, 8])
    .style(move |_, status| {
        if in_playlist {
            button::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.success, 0.92))),
                text_color: Color::WHITE,
                border: Border {
                    radius: 8.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..button::Style::default()
            }
        } else {
            ghost_button_style(tokens, false, 8.0, status)
        }
    });

    let more_btn = button(
        text("\u{22ee}")
            .size(14)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    )
    .on_press(Message::OpenTrackOverflow(more_id))
    .padding([4, 8])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let duration_txt = text(format_duration(track.duration_secs))
        .size(12)
        .font(INTER_MEDIUM)
        .color(rgb_to_iced(tokens.on_surface_variant, 0.88));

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
        background: if is_current {
            Some(Background::Color(tokens.primary_container.to_iced()))
        } else {
            None
        },
        border: Border {
            radius: 10.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..container::Style::default()
    })
    .into()
}

pub(super) fn collection_card<'a>(state: &'a AppState, card: &CollectionCard) -> Element<'a, Message> {
    let tokens = state.tokens();
    let nav_id = card.id.clone();
    let play_id = card.id.clone();

    let inner = column![
        cover_art(
            state,
            card.cover_url.as_deref(),
            card.cover_samples(),
            156.0,
            156.0,
            12.0,
        ),
        Space::with_height(6),
        text(card.title.clone())
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(if !card.subtitle.is_empty() {
            card.subtitle.clone()
        } else {
            card.author.clone()
        })
        .size(11.5)
        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        row![
            button(text("Open").size(11.5).font(INTER_SEMIBOLD))
                .on_press(Message::Navigate(ViewRoute::Collection(nav_id)))
                .padding([4, 10])
                .style(move |_, status| primary_cta_button_style(tokens, 14.0, status)),
            button(text("\u{25b6}").size(11.5).font(INTER_MEDIUM))
                .on_press(Message::PlayCollectionById(play_id))
                .padding([4, 10])
                .style(move |_, status| ghost_button_style(tokens, false, 14.0, status)),
        ]
        .spacing(6),
    ]
    .spacing(4)
    .width(Length::Fixed(176.0));

    container(inner)
        .padding(10)
        .style(move |_| {
            surface_card_style(
                rgb_to_iced(tokens.surface_container, 1.0),
                rgb_to_iced(tokens.outline_variant, 0.7),
                14.0,
            )
        })
        .into()
}

pub(super) fn artist_card<'a>(state: &'a AppState, art: &ArtistProfile) -> Element<'a, Message> {
    let tokens = state.tokens();
    let id = art.id.clone();
    button(
        column![
            cover_art(
                state,
                art.cover_url.as_deref(),
                CoverPaletteSamples::from_hue(art.hue),
                116.0,
                116.0,
                58.0,
            ),
            text(art.name.clone())
                .size(13)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(art.subscribers_label.clone())
                .size(11)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(6)
        .align_x(Alignment::Center)
        .width(Length::Fixed(140.0)),
    )
    .on_press(Message::Navigate(ViewRoute::Artist(id)))
    .padding(10)
    .style(move |_, status| ghost_button_style(tokens, false, 14.0, status))
    .into()
}

pub(super) fn render_shelf<'a>(state: &'a AppState, shelf: &CatalogShelf) -> Element<'a, Message> {
    let tokens = state.tokens();
    let all_tracks = shelf
        .entries
        .iter()
        .all(|e| matches!(e, CatalogShelfEntry::Track(_)));

    let mut section = Column::new().spacing(10);
    if !shelf.title.trim().is_empty() {
        section = section.push(
            text(shelf.title.clone())
                .size(18)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        );
    }

    if all_tracks {
        let mut rows = Column::new().spacing(3);
        for (idx, entry) in shelf.entries.iter().enumerate() {
            if let CatalogShelfEntry::Track(t) = entry {
                rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), t, false));
            }
        }
        section = section.push(rows);
    } else {
        let mut rail = Row::new().spacing(14);
        for entry in &shelf.entries {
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
                                144.0,
                                144.0,
                                12.0,
                            ),
                            text(t.title.clone())
                                .size(13)
                                .font(INTER_SEMIBOLD)
                                .color(rgb_to_iced(tokens.on_surface, 1.0)),
                            text(t.artist.clone())
                                .size(11.5)
                                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                        ]
                        .spacing(5)
                        .width(Length::Fixed(156.0)),
                    )
                    .on_press(Message::PlayTrackById(play_id))
                    .padding(8)
                    .style(move |_, status| ghost_button_style(tokens, false, 14.0, status));
                    rail = rail.push(card);
                }
            }
        }
        section = section.push(
            scrollable(rail).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
        );
    }
    section.into()
}

fn home_view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let mut col = Column::new().spacing(20).padding([8, 22]);

    // Local on-device `TasteEngine` shelf ("Pour toi maintenant") prepended whenever non-empty!
    if !state.library.for_you_now.is_empty() {
        let mut rows = Column::new().spacing(3);
        for (idx, trk) in state.library.for_you_now.iter().enumerate() {
            rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), trk, false));
        }
        col = col.push(
            column![
                text("Pour toi maintenant")
                    .size(20)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                rows,
            ]
            .spacing(10),
        );
    }

    if state.library.loading_home && state.library.home_shelves.is_empty() {
        col = col.push(
            text("Loading your YouTube Music feed\u{2026}")
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    } else if state.library.home_shelves.is_empty() && state.library.for_you_now.is_empty() {
        col = col.push(
            text("Your home shelves will appear here once synced with YouTube Music.")
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    } else {
        for shelf in &state.library.home_shelves {
            col = col.push(render_shelf(state, shelf));
        }
    }

    if let Some(err) = &state.library.last_error {
        col = col.push(
            text(err.clone())
                .size(12)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }
    col.into()
}

fn explore_view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let mut section_tabs = Row::new().spacing(8);
    for sec in ExploreSection::ALL {
        let active = state.library.explore_section == sec;
        section_tabs = section_tabs.push(
            button(
                text(sec.label())
                    .size(12.5)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SelectExploreSection(sec))
            .padding([6, 14])
            .style(move |_, status| {
                if active {
                    primary_cta_button_style(tokens, 16.0, status)
                } else {
                    ghost_button_style(tokens, false, 16.0, status)
                }
            }),
        );
    }

    let mut col = Column::new()
        .spacing(18)
        .padding([8, 22])
        .push(section_tabs);
    if state.library.loading_explore && state.library.explore_shelves.is_empty() {
        col = col.push(
            text("Loading Explore\u{2026}")
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    } else {
        for shelf in &state.library.explore_shelves {
            col = col.push(render_shelf(state, shelf));
        }
    }
    col.into()
}

fn library_view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let mut tabs_row = Row::new().spacing(8);
    for tab in LibraryFilterTab::ALL {
        let active = state.library_tab == tab;
        tabs_row = tabs_row.push(
            button(
                text(tab.label())
                    .size(12.5)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SelectLibraryTab(tab))
            .padding([6, 14])
            .style(move |_, status| {
                if active {
                    primary_cta_button_style(tokens, 16.0, status)
                } else {
                    ghost_button_style(tokens, false, 16.0, status)
                }
            }),
        );
    }

    let content: Element<'a, Message> = match state.library_tab {
        LibraryFilterTab::Songs => {
            let mut list = Column::new().spacing(3);
            for t in state.library.all_known_songs() {
                list = list.push(track_row(state, None, &t, false));
            }
            list.into()
        }
        LibraryFilterTab::Downloaded => {
            let mut list = Column::new().spacing(3);
            for t in state.library.offline_tracks() {
                list = list.push(track_row(state, None, &t, false));
            }
            list.into()
        }
        LibraryFilterTab::Artists => {
            let mut list = Row::new().spacing(14);
            for art in &state.library.artists {
                list = list.push(artist_card(state, art));
            }
            scrollable(list)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .into()
        }
        tab => {
            let mut cards = Row::new().spacing(14);
            if matches!(tab, LibraryFilterTab::All | LibraryFilterTab::Playlists) {
                for c in &state.library.playlists {
                    cards = cards.push(collection_card(state, c));
                }
            }
            if matches!(tab, LibraryFilterTab::All | LibraryFilterTab::Albums) {
                for c in &state.library.albums {
                    cards = cards.push(collection_card(state, c));
                }
            }
            if matches!(tab, LibraryFilterTab::Podcasts) {
                for c in &state.library.podcasts {
                    cards = cards.push(collection_card(state, c));
                }
            }
            scrollable(cards)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
                .into()
        }
    };

    column![
        row![
            text("Library")
                .size(22)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            horizontal_space(),
            button(text("+ New Playlist").size(12).font(INTER_SEMIBOLD))
                .on_press(Message::OpenCreatePlaylistModal)
                .padding([6, 14])
                .style(move |_, status| primary_cta_button_style(tokens, 14.0, status)),
        ]
        .align_y(Alignment::Center),
        tabs_row,
        content,
    ]
    .spacing(16)
    .padding([8, 22])
    .into()
}

/// Dispatches the active `ViewRoute` inside a vertical scrollable stage.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let page: Element<'a, Message> = match state.nav.current() {
        ViewRoute::Home => home_view(state),
        ViewRoute::Explore => explore_view(state),
        ViewRoute::Library => library_view(state),
        ViewRoute::LikedSongs => {
            let liked = state.library.liked_tracks();
            let first = liked
                .first()
                .map(|t| ("\u{25b6} Play All", Message::PlayTrackById(t.id.clone())));
            let banner = adaptive_banner(
                state,
                "COLLECTION",
                "Liked Songs".into(),
                format!("{} saved tracks", liked.len()),
                liked.first().and_then(|t| t.cover_url.as_deref()),
                CoverPaletteSamples::from_hue(348),
                first,
                Vec::new(),
            );
            let mut rows = Column::new().spacing(3);
            for (idx, trk) in liked.iter().enumerate() {
                rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), trk, false));
            }
            column![banner, rows].spacing(18).padding([8, 22]).into()
        }
        ViewRoute::Offline => {
            let dl = state.library.offline_tracks();
            let first = dl
                .first()
                .map(|t| ("\u{25b6} Play Offline", Message::PlayTrackById(t.id.clone())));
            let banner = adaptive_banner(
                state,
                "ENCRYPTED OFFLINE VAULT (.SEAO V2)",
                "Downloaded".into(),
                format!("{} tracks available offline (ChaCha20-Poly1305)", dl.len()),
                dl.first().and_then(|t| t.cover_url.as_deref()),
                CoverPaletteSamples::from_hue(152),
                first,
                Vec::new(),
            );
            let mut rows = Column::new().spacing(3);
            for (idx, trk) in dl.iter().enumerate() {
                rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), trk, false));
            }
            column![banner, rows].spacing(18).padding([8, 22]).into()
        }
        ViewRoute::Podcasts => {
            let mut col = Column::new().spacing(18).padding([8, 22]).push(
                text("Podcasts")
                    .size(22)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
            );
            if state.library.loading_podcasts && state.library.podcasts_shelves.is_empty() {
                col = col.push(
                    text("Loading Podcasts\u{2026}")
                        .size(14)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                );
            } else {
                for shelf in &state.library.podcasts_shelves {
                    col = col.push(render_shelf(state, shelf));
                }
            }
            col.into()
        }
        ViewRoute::Collection(id) => collection_detail_view(state, id),
        ViewRoute::Artist(id) => artist_detail_view(state, id),
        ViewRoute::Search(query) => search_view(state, query),
    };

    scrollable(column![page, Space::with_height(24.0)])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
