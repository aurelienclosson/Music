//! Primary Desktop content views (`Home`, `Explore`, `Library`, `LikedSongs`, `Offline`,
//! `Podcasts`, `Collection`, `Artist`, and `Search`).
//!
//! Enforces adaptive WCAG AA contrast (`adaptive_stage_palette`) on editorial hero & collection
//! banners, uniform track row actions (`[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`), all 7 Library filter tabs,
//! and zero application brand text in main chrome.

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::widgets::{
    artwork_swatch, ghost_button_style, primary_cta_button_style, surface_card_style, INTER_BOLD,
    INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::state::library::CollectionCard;
use crate::state::navigation::{LibraryFilterTab, ViewRoute};
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{adaptive_stage_palette, rgb_to_iced, CoverPaletteSamples};

/// Renders a uniform Desktop track row with `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]` actions and offline badge.
pub fn track_row<'a>(
    state: &AppState,
    index_label: Option<String>,
    track: &TrackItem,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let pad_y = state.density.track_row_padding_y();
    let is_current = state
        .player
        .current_track()
        .map(|cur| cur.id == track.id)
        .unwrap_or(false);
    let liked = state.library.is_liked(&track.id);
    let in_playlist = state.library.is_in_playlist(&track.id);
    let downloaded = state.library.is_downloaded(&track.id);

    let play_id = track.id.clone();
    let artist_id = track.artist_id.clone();
    let like_id = track.id.clone();
    let pl_id = track.id.clone();
    let dl_id = track.id.clone();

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
        artwork_swatch(track.cover_samples(), 36.0, 36.0, 7.0)
    };

    let play_btn = button(
        row![
            lead,
            column![
                text(track.title.clone())
                    .size(13.5)
                    .font(if is_current {
                        INTER_BOLD
                    } else {
                        INTER_SEMIBOLD
                    })
                    .color(if is_current {
                        rgb_to_iced(tokens.primary, 1.0)
                    } else {
                        rgb_to_iced(tokens.on_surface, 1.0)
                    }),
                text(format!("{} \u{2022} {}", track.artist, track.album))
                    .size(12)
                    .font(INTER_REGULAR)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayTrackById(play_id))
    .width(Length::FillPortion(6))
    .padding([2, 6])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let artist_btn = button(
        text(track.artist.clone())
            .size(12)
            .font(INTER_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    )
    .on_press(Message::Navigate(ViewRoute::Artist(artist_id)))
    .padding([4, 8])
    .style(move |_, status| ghost_button_style(tokens, false, 7.0, status));

    // Offline `download-done` solid green badge + white check when downloaded.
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

    // Uniform track row actions: `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`.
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
    .on_press(Message::ToggleOfflineDownload(dl_id))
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

fn collection_card<'a>(state: &AppState, card: &CollectionCard) -> Element<'a, Message> {
    let tokens = state.tokens();
    let nav_id = card.id.clone();
    let play_id = card.id.clone();

    let inner = column![
        artwork_swatch(card.cover_samples(), 156.0, 156.0, 12.0),
        Space::with_height(6),
        text(card.title.clone())
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(card.subtitle.clone())
            .size(11.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        row![
            button(text("\u{25b6} Play").size(11.5).font(INTER_SEMIBOLD))
                .on_press(Message::PlayCollectionById(play_id))
                .padding([4, 10])
                .style(move |_, status| primary_cta_button_style(tokens, 14.0, status)),
            button(text("Open").size(11.5).font(INTER_MEDIUM))
                .on_press(Message::Navigate(ViewRoute::Collection(nav_id)))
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

fn adaptive_banner<'a>(
    state: &AppState,
    overline: &'static str,
    title: String,
    subtitle: String,
    samples: CoverPaletteSamples,
    play_msg: Option<Message>,
    secondary_btn: Option<(&'static str, Message)>,
) -> Element<'a, Message> {
    let stage = adaptive_stage_palette(samples, state.resolved_theme());
    let bg_rgb = stage.effective_right;
    let body_ink = rgb_to_iced(stage.body_ink, 1.0);
    let muted_ink = rgb_to_iced(stage.muted_ink, 1.0);
    let accent_ink = rgb_to_iced(stage.accent_ink, 1.0);

    let mut actions = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(msg) = play_msg {
        let thumb_bg = stage.pill_thumb.to_iced();
        let thumb_fg = rgb_to_iced(stage.pill_active_ink, 1.0);
        actions = actions.push(
            button(text("\u{25b6} Listen Now").size(13).font(INTER_BOLD))
                .on_press(msg)
                .padding([9, 18])
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(thumb_bg)),
                    text_color: thumb_fg,
                    border: Border {
                        radius: 18.0.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }),
        );
    }
    if let Some((lbl, msg)) = secondary_btn {
        let pill_bg = stage.pill_bg.to_iced();
        let pill_border = stage.pill_border.to_iced();
        let pill_fg = rgb_to_iced(stage.pill_active_ink, 1.0);
        actions = actions.push(
            button(text(lbl).size(12.5).font(INTER_SEMIBOLD))
                .on_press(msg)
                .padding([8, 16])
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(pill_bg)),
                    text_color: pill_fg,
                    border: Border {
                        radius: 18.0.into(),
                        width: 1.0,
                        color: pill_border,
                    },
                    ..button::Style::default()
                }),
        );
    }

    container(
        row![
            artwork_swatch(samples, 132.0, 132.0, 14.0),
            column![
                text(overline).size(11).font(INTER_BOLD).color(accent_ink),
                text(title).size(26).font(INTER_BOLD).color(body_ink),
                text(subtitle).size(13).font(INTER_MEDIUM).color(muted_ink),
                Space::with_height(6),
                actions,
            ]
            .spacing(4),
        ]
        .spacing(22)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(22)
    .style(move |_| {
        surface_card_style(rgb_to_iced(bg_rgb, 1.0), stage.pill_border.to_iced(), 18.0)
    })
    .into()
}

fn home_view<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let hero = &state.library.hero_spotlight;

    let hero_banner = adaptive_banner(
        state,
        "EDITORIAL SPOTLIGHT",
        hero.title.clone(),
        format!("{} \u{2022} {}", hero.author, hero.subtitle),
        hero.cover_samples(),
        Some(Message::PlayCollectionById(hero.id.clone())),
        Some((
            "Open Release",
            Message::Navigate(ViewRoute::Collection(hero.id.clone())),
        )),
    );

    let mut rotation_table = Column::new().spacing(3);
    for (idx, trk) in state.library.on_rotation.iter().enumerate() {
        rotation_table = rotation_table.push(track_row(state, Some(format!("{}", idx + 1)), trk));
    }

    let mut recent_grid = Row::new().spacing(14);
    for card in &state.library.recently_played {
        recent_grid = recent_grid.push(collection_card(state, card));
    }

    column![
        hero_banner,
        text("On Rotation")
            .size(18)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        rotation_table,
        text("Recently Played")
            .size(18)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        scrollable(recent_grid).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        )),
    ]
    .spacing(18)
    .padding([8, 22])
    .into()
}

fn explore_view<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let mut spotlights = Row::new().spacing(14);
    for card in &state.library.explore_spotlights {
        spotlights = spotlights.push(collection_card(state, card));
    }

    let mut charts_col = Column::new().spacing(4);
    for item in &state.library.explore_charts {
        let trend = if item.delta > 0 {
            format!("#{} \u{25b2}", item.rank)
        } else if item.delta < 0 {
            format!("#{} \u{25bc}", item.rank)
        } else {
            format!("#{}", item.rank)
        };
        charts_col = charts_col.push(track_row(state, Some(trend), &item.track));
    }

    column![
        text("Curated Spotlights")
            .size(20)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        spotlights,
        text("Top Charts")
            .size(20)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        charts_col,
    ]
    .spacing(18)
    .padding([8, 22])
    .into()
}

fn library_view<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    // All 7 canonical Library tabs.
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
            for t in &state.library.on_rotation {
                list = list.push(track_row(state, None, t));
            }
            list.into()
        }
        LibraryFilterTab::Downloaded => {
            let mut list = Column::new().spacing(3);
            for t in state.library.offline_tracks() {
                list = list.push(track_row(state, None, &t));
            }
            list.into()
        }
        LibraryFilterTab::Artists => {
            let mut list = Column::new().spacing(10);
            for art in &state.library.artists {
                let id = art.id.clone();
                list = list.push(
                    button(
                        row![
                            artwork_swatch(CoverPaletteSamples::from_hue(art.hue), 48.0, 48.0, 24.0),
                            column![
                                text(art.name.clone())
                                    .size(14.5)
                                    .font(INTER_BOLD)
                                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                                text(art.subscribers_label.clone())
                                    .size(12)
                                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                            ]
                            .spacing(2),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::Navigate(ViewRoute::Artist(id)))
                    .width(Length::Fill)
                    .padding(10)
                    .style(move |_, status| ghost_button_style(tokens, false, 12.0, status)),
                );
            }
            list.into()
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
        text("Library")
            .size(22)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        tabs_row,
        content,
    ]
    .spacing(16)
    .padding([8, 22])
    .into()
}

fn collection_or_tracks_view<'a>(
    state: &AppState,
    overline: &'static str,
    title: String,
    subtitle: String,
    samples: CoverPaletteSamples,
    tracks: Vec<TrackItem>,
    play_all: Option<Message>,
) -> Element<'a, Message> {
    let banner = adaptive_banner(state, overline, title, subtitle, samples, play_all, None);
    let mut rows = Column::new().spacing(3);
    for (idx, trk) in tracks.iter().enumerate() {
        rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), trk));
    }
    column![banner, rows].spacing(18).padding([8, 22]).into()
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
            let first_id = liked.first().map(|t| Message::PlayTrackById(t.id.clone()));
            collection_or_tracks_view(
                state,
                "COLLECTION",
                "Liked Songs".into(),
                format!("{} saved tracks", liked.len()),
                CoverPaletteSamples::from_hue(348),
                liked,
                first_id,
            )
        }
        ViewRoute::Offline => {
            let dl = state.library.offline_tracks();
            let first_id = dl.first().map(|t| Message::PlayTrackById(t.id.clone()));
            collection_or_tracks_view(
                state,
                "ENCRYPTED OFFLINE VAULT (.SEAO V2)",
                "Downloaded".into(),
                format!("{} tracks available offline (ChaCha20-Poly1305)", dl.len()),
                CoverPaletteSamples::from_hue(152),
                dl,
                first_id,
            )
        }
        ViewRoute::Podcasts => {
            let mut cards = Row::new().spacing(14);
            for pod in &state.library.podcasts {
                cards = cards.push(collection_card(state, pod));
            }
            column![
                text("Podcasts")
                    .size(22)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                cards,
            ]
            .spacing(16)
            .padding([8, 22])
            .into()
        }
        ViewRoute::Collection(id) => {
            if let Some(col) = state.library.find_collection(id) {
                let overline = match col.kind {
                    seaowcore::catalog::model::Kind::Album => "ALBUM",
                    seaowcore::catalog::model::Kind::Podcast => "PODCAST",
                    _ => "PLAYLIST",
                };
                collection_or_tracks_view(
                    state,
                    overline,
                    col.title.clone(),
                    format!("{} \u{2022} {}", col.author, col.subtitle),
                    col.cover_samples(),
                    col.tracks,
                    Some(Message::PlayCollectionById(col.id)),
                )
            } else {
                home_view(state)
            }
        }
        ViewRoute::Artist(id) => {
            if let Some(art) = state.library.find_artist(id) {
                let first = art
                    .top_tracks
                    .first()
                    .map(|t| Message::PlayTrackById(t.id.clone()));
                collection_or_tracks_view(
                    state,
                    "ARTIST",
                    art.name,
                    format!("{} \u{2022} {}", art.subscribers_label, art.bio),
                    CoverPaletteSamples::from_hue(art.hue),
                    art.top_tracks,
                    first,
                )
            } else {
                home_view(state)
            }
        }
        ViewRoute::Search(query) => {
            let matches = state.library.search_tracks(query);
            let mut list = Column::new().spacing(3);
            for t in &matches {
                list = list.push(track_row(state, None, t));
            }
            column![
                text(format!("Results for \"{query}\" ({})", matches.len()))
                    .size(20)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                list,
            ]
            .spacing(14)
            .padding([8, 22])
            .into()
        }
    };

    scrollable(column![page, Space::with_height(24.0)])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
