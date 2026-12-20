//! Primary live Desktop content views (`Home`, `Explore`, `Library`, `LikedSongs`, `Offline`,
//! `Podcasts`) delegating borderless cards & shelves to `editorial_cards.rs` and Hero / Explore
//! showcase widgets to `home_hero.rs` & `explore_stage.rs`.

use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, Column, Row, Space,
};
use iced::{Alignment, Element, Length};

use super::detail_table::{
    editorial_track_table, format_collection_stats, immersive_collection_header, HeaderIconAction,
};
use super::detail_views::{artist_detail_view, collection_detail_view, search_view};
pub(super) use super::editorial_cards::{
    artist_card, collection_card, render_shelf, render_shelf_opts, two_column_track_grid,
};
use super::explore_stage::{
    explore_editorial_banners, explore_featured_split, filter_home_mood_shelves,
};
use super::home_hero::{
    build_hero_slides, collect_rotation_tracks, editorial_track_row, hero_spotlight_card,
    home_greeting_headline, typographic_tabs,
};
use super::icons::{icon_rgb, Icon};
use super::widgets::{m3_filled_button_style, m3_text_button_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_SEMIBOLD};
use crate::state::library::CatalogShelfEntry;
use crate::state::navigation::{ExploreSection, HomeMood, LibraryFilterTab, ViewRoute};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

fn home_view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let active_mood = state.library.home_mood;

    let mood_items = HomeMood::ALL.map(|m| (m, m.label_for(tr)));

    let header = row![
        text(home_greeting_headline(state))
            .size(30)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        typographic_tabs(tokens, &mood_items, active_mood, Message::SelectHomeMood),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let mut col = Column::new().spacing(28).padding([12, 24]).push(header);

    if active_mood == HomeMood::ForYou {
        let rotation_pool = collect_rotation_tracks(state);
        let slides = build_hero_slides(state, &rotation_pool);

        if !slides.is_empty() || !rotation_pool.is_empty() {
            let hero_col: Element<'a, Message> = if !slides.is_empty() {
                container(hero_spotlight_card(state, &slides))
                    .width(Length::FillPortion(14))
                    .into()
            } else {
                Space::with_width(Length::FillPortion(14)).into()
            };

            let rotation_col: Element<'a, Message> = if !rotation_pool.is_empty() {
                let mut r_rows = Column::new().spacing(4);
                for (idx, trk) in rotation_pool.iter().take(4).enumerate() {
                    r_rows = r_rows.push(editorial_track_row(
                        state,
                        trk,
                        None,
                        48.0,
                        Message::PlayTrackList(rotation_pool.clone(), idx),
                    ));
                }
                let mut r_hdr = Row::new().align_y(Alignment::Center).push(
                    text(tr.home_on_rotation)
                        .size(20)
                        .font(GOOGLE_SANS_BOLD)
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                );
                r_hdr = r_hdr.push(horizontal_space());
                if rotation_pool.len() > 4 {
                    r_hdr = r_hdr.push(
                        button(text(tr.common_view_all).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                            .on_press(Message::PlayTrackList(rotation_pool.clone(), 0))
                            .padding([4, 10])
                            .style(move |_, status| m3_text_button_style(tokens, status)),
                    );
                }
                column![r_hdr, r_rows]
                    .spacing(10)
                    .width(Length::FillPortion(10))
                    .into()
            } else {
                Space::with_width(Length::FillPortion(10)).into()
            };

            col = col.push(
                row![hero_col, rotation_col]
                    .spacing(24)
                    .align_y(Alignment::Start),
            );
        }

        // Local on-device `TasteEngine` Smart Flow shelf ("Pour toi maintenant").
        if !state.library.for_you_now.is_empty() {
            let fy = state.library.for_you_now.clone();
            col = col.push(
                column![
                    row![
                        icon_rgb(Icon::SparkFlow, 17.0, tokens.primary),
                        text(tr.home_for_you_now)
                            .size(21)
                            .font(GOOGLE_SANS_BOLD)
                            .color(rgb_to_iced(tokens.on_surface, 1.0)),
                        horizontal_space(),
                        button(text(tr.play_all).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                            .on_press(Message::PlayTrackList(fy.clone(), 0))
                            .padding([4, 10])
                            .style(move |_, status| m3_text_button_style(tokens, status)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    two_column_track_grid(state, &fy, false),
                ]
                .spacing(12),
            );
        }

        if state.library.loading_home && state.library.home_shelves.is_empty() {
            col = col.push(
                text(tr.home_loading)
                    .size(14)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            );
        } else if state.library.home_shelves.is_empty() && state.library.for_you_now.is_empty() {
            col = col.push(
                text(tr.home_empty)
                    .size(14)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            );
        } else {
            let recent_idx = state.library.home_shelves.iter().position(|s| {
                s.entries
                    .iter()
                    .any(|e| !matches!(e, CatalogShelfEntry::Track(_)))
            });
            if let Some(r_idx) = recent_idx {
                col = col.push(render_shelf_opts(
                    state,
                    &state.library.home_shelves[r_idx],
                    Some(tr.home_recently_played),
                    false,
                ));
            }
            for (idx, shelf) in state.library.home_shelves.iter().enumerate() {
                if Some(idx) == recent_idx {
                    continue;
                }
                col = col.push(render_shelf(state, shelf));
            }
        }
    } else {
        let filtered = filter_home_mood_shelves(state, active_mood);
        if filtered.is_empty() {
            col = col.push(
                text(tr.home_empty)
                    .size(14)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            );
        } else {
            for shelf in &filtered {
                col = col.push(render_shelf(state, shelf));
            }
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
    let tr = state.tr();
    let active_sec = state.library.explore_section;

    let tab_items = ExploreSection::ALL.map(|s| (s, s.label_for(tr)));

    let header = row![
        text(tr.nav_explore)
            .size(30)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        typographic_tabs(tokens, &tab_items, active_sec, Message::SelectExploreSection),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let mut col = Column::new().spacing(26).padding([12, 24]).push(header);

    if active_sec == ExploreSection::Explore {
        col = col.push(explore_editorial_banners(state));
        if let Some(split) = explore_featured_split(state) {
            col = col.push(split);
        }
        if state.library.loading_explore && state.library.explore_shelves.is_empty() {
            col = col.push(
                text(tr.explore_loading)
                    .size(14)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            );
        } else {
            for shelf in &state.library.explore_shelves {
                col = col.push(render_shelf(state, shelf));
            }
        }
    } else {
        let shelves = match active_sec {
            ExploreSection::Explore => &state.library.explore_shelves,
            ExploreSection::NewReleases => &state.library.explore_new_shelves,
            ExploreSection::Charts => &state.library.explore_charts_shelves,
            ExploreSection::Podcasts => &state.library.podcasts_shelves,
        };
        let numbered = active_sec == ExploreSection::Charts;
        if state.library.loading_explore && shelves.is_empty() {
            col = col.push(
                text(tr.explore_loading)
                    .size(14)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            );
        } else {
            for shelf in shelves {
                col = col.push(render_shelf_opts(state, shelf, None, numbered));
            }
        }
    }
    col.into()
}

fn library_view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let tab_items = LibraryFilterTab::ALL.map(|t| (t, t.label_for(tr)));

    let content: Element<'a, Message> = match state.library_tab {
        LibraryFilterTab::Songs => editorial_track_table(state, &state.library.all_known_songs()),
        LibraryFilterTab::Downloaded => {
            editorial_track_table(state, &state.library.offline_tracks())
        }
        LibraryFilterTab::Artists => {
            let mut list = Row::new().spacing(18);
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
            let mut cards = Row::new().spacing(18);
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
            text(tr.nav_library)
                .size(30)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            horizontal_space(),
            button(
                row![
                    icon_rgb(Icon::Plus, 13.0, tokens.on_primary),
                    text(tr.lib_new_playlist).size(12.5).font(GOOGLE_SANS_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenCreatePlaylistModal)
            .padding([8, 18])
            .style(move |_, status| m3_filled_button_style(tokens, status)),
        ]
        .align_y(Alignment::Center),
        typographic_tabs(tokens, &tab_items, state.library_tab, Message::SelectLibraryTab),
        content,
    ]
    .spacing(20)
    .padding([12, 24])
    .into()
}

/// Dispatches the active `ViewRoute` inside a vertical scrollable stage.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let page: Element<'a, Message> = match state.nav.current() {
        ViewRoute::Home => home_view(state),
        ViewRoute::Explore => explore_view(state),
        ViewRoute::Library => library_view(state),
        ViewRoute::LikedSongs => {
            let liked = state.library.liked_tracks();
            let stats = format_collection_stats(
                &state.auth.full_name,
                &liked,
                tr.track_count_singular,
                tr.track_count_plural,
            );
            let mut circles = Vec::new();
            if liked.len() > 1 {
                let mut shuf = liked.clone();
                shuf.rotate_left(1);
                circles.push(HeaderIconAction {
                    icon: Icon::Shuffle,
                    active: false,
                    message: Message::PlayTrackList(shuf, 0),
                });
            }
            let header = immersive_collection_header(
                state,
                tr.overline_playlist,
                tr.nav_liked.to_owned(),
                stats,
                liked.first().and_then(|t| t.cover_url.as_deref()),
                CoverPaletteSamples::from_hue(28),
                (!liked.is_empty())
                    .then(|| (tr.hero_listen_cta, Message::PlayTrackList(liked.clone(), 0))),
                circles,
                Vec::new(),
            );
            column![
                header,
                container(editorial_track_table(state, &liked)).padding([4, 22]),
            ]
            .spacing(8)
            .into()
        }
        ViewRoute::Offline => {
            let dl = state.library.offline_tracks();
            let stats = format!("{} {}", dl.len(), tr.offline_tracks_suffix);
            let mut circles = Vec::new();
            if dl.len() > 1 {
                let mut shuf = dl.clone();
                shuf.rotate_left(1);
                circles.push(HeaderIconAction {
                    icon: Icon::Shuffle,
                    active: false,
                    message: Message::PlayTrackList(shuf, 0),
                });
            }
            let header = immersive_collection_header(
                state,
                tr.overline_offline_vault,
                tr.lib_tab_downloaded.to_owned(),
                stats,
                dl.first().and_then(|t| t.cover_url.as_deref()),
                CoverPaletteSamples::from_hue(152),
                (!dl.is_empty())
                    .then(|| (tr.hero_listen_cta, Message::PlayTrackList(dl.clone(), 0))),
                circles,
                Vec::new(),
            );
            column![
                header,
                container(editorial_track_table(state, &dl)).padding([4, 22]),
            ]
            .spacing(8)
            .into()
        }
        ViewRoute::Podcasts => {
            let mut col = Column::new().spacing(22).padding([12, 24]).push(
                text(tr.nav_podcasts)
                    .size(30)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
            );
            if state.library.loading_podcasts && state.library.podcasts_shelves.is_empty() {
                col = col.push(
                    text(tr.podcasts_loading)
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
