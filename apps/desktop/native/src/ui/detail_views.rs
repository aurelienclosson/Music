//! Collection (Playlist / Album / Podcast), Artist, and Search detail views (`src/ui/detail_views.rs`),
//! composed over the `288px` full-bleed Immersive Cover Wallpaper Header and editorial track table.

use iced::widget::{button, column, container, scrollable, text, Column, Row};
use iced::Element;

use super::detail_table::{
    editorial_track_table, format_collection_stats, immersive_collection_header, HeaderIconAction,
};
use super::editorial_cards::{artist_card, collection_card, render_shelf, track_row};
use super::icons::Icon;
use super::widgets::{
    m3_filter_chip_style, m3_tonal_button_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD,
};
use crate::state::library::CatalogShelfEntry;
use crate::state::navigation::ViewRoute;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

pub(super) fn collection_detail_view<'a>(state: &'a AppState, id: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let Some(col) = state.library.find_collection(id) else {
        let msg = if state.library.loading_collection {
            tr.collection_loading
        } else {
            tr.collection_not_loaded
        };
        return container(
            text(msg)
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .padding([16, 22])
        .into();
    };

    let overline = match col.kind {
        seaowcore::catalog::model::Kind::Album => tr.overline_album,
        seaowcore::catalog::model::Kind::Podcast => tr.overline_podcast,
        _ => tr.overline_playlist,
    };

    let all_downloaded = !col.tracks.is_empty()
        && col
            .tracks
            .iter()
            .all(|t| state.library.is_downloaded(&t.id));

    let mut circles = vec![
        HeaderIconAction {
            icon: Icon::Shuffle,
            active: false,
            message: Message::PlayCollectionShuffled(col.id.clone()),
        },
        HeaderIconAction {
            icon: if all_downloaded {
                Icon::Check
            } else {
                Icon::Download
            },
            active: all_downloaded,
            message: Message::DownloadCollection(col.page_kind_str().to_owned(), col.id.clone()),
        },
    ];
    if let Some(saved) = col.in_library {
        circles.push(HeaderIconAction {
            icon: if saved { Icon::Check } else { Icon::Plus },
            active: saved,
            message: Message::ToggleSaveCollectionToLibrary(col.id.clone()),
        });
    }
    if let Some(artist_id) = col.artist_id.clone().filter(|s| !s.is_empty()) {
        circles.push(HeaderIconAction {
            icon: Icon::User,
            active: false,
            message: Message::Navigate(ViewRoute::Artist(artist_id)),
        });
    }

    let mut pills = Vec::new();
    if col.is_editable_user_playlist() {
        pills.push((tr.action_edit, Message::OpenRenamePlaylistModal(col.id.clone())));
        pills.push((tr.action_delete, Message::OpenDeletePlaylistModal(col.id.clone())));
    }

    let subtitle = if !col.tracks.is_empty() {
        format_collection_stats(
            if !col.author.is_empty() {
                &col.author
            } else {
                &col.subtitle
            },
            &col.tracks,
            tr.track_count_singular,
            tr.track_count_plural,
        )
    } else if !col.author.is_empty() && !col.subtitle.is_empty() {
        format!("{} \u{2022} {}", col.author, col.subtitle)
    } else if !col.author.is_empty() {
        col.author.clone()
    } else {
        col.subtitle.clone()
    };

    let header = immersive_collection_header(
        state,
        overline,
        col.title.clone(),
        subtitle,
        col.cover_url.as_deref(),
        col.cover_samples(),
        (!col.tracks.is_empty())
            .then(|| (tr.hero_listen_cta, Message::PlayCollectionById(col.id.clone()))),
        circles,
        pills,
    );

    let mut body = Column::new()
        .spacing(16)
        .padding([4, 22])
        .push(editorial_track_table(state, &col.tracks));

    if col.continuation.is_some() {
        body = body.push(
            button(
                text(if state.library.loading_collection {
                    tr.action_loading_more
                } else {
                    tr.action_load_more
                })
                .size(12.5)
                .font(GOOGLE_SANS_SEMIBOLD),
            )
            .on_press(Message::LoadCollectionContinuation(col.id))
            .padding([9, 18])
            .style(move |_, status| m3_tonal_button_style(tokens, status)),
        );
    }

    column![header, body].spacing(8).into()
}

pub(super) fn artist_detail_view<'a>(state: &'a AppState, id: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let Some(art) = state.library.find_artist(id) else {
        let msg = if state.library.loading_artist {
            tr.artist_loading
        } else {
            tr.artist_not_loaded
        };
        return container(
            text(msg)
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .padding([16, 22])
        .into();
    };

    let sub_on = art.subscribed.unwrap_or(false);
    let mut circles = Vec::new();
    if !art.top_tracks.is_empty() {
        let mut shuf = art.top_tracks.clone();
        let len = shuf.len();
        shuf.rotate_left(1 % len);
        circles.push(HeaderIconAction {
            icon: Icon::Shuffle,
            active: false,
            message: Message::PlayTrackList(shuf, 0),
        });
    }
    circles.push(HeaderIconAction {
        icon: if sub_on { Icon::Check } else { Icon::Plus },
        active: sub_on,
        message: Message::ToggleArtistSubscribe(art.id.clone()),
    });

    let mut pills = vec![(
        if sub_on {
            tr.artist_subscribed
        } else {
            tr.artist_subscribe
        },
        Message::ToggleArtistSubscribe(art.id.clone()),
    )];
    if let Some(songs_pl) = art.songs_playlist_id.clone().filter(|s| !s.is_empty()) {
        pills.push((tr.artist_all_songs, Message::Navigate(ViewRoute::Collection(songs_pl))));
    }

    let subtitle = if art.bio.trim().is_empty() {
        art.subscribers_label.clone()
    } else if art.subscribers_label.trim().is_empty() {
        art.bio.clone()
    } else {
        format!("{} \u{2022} {}", art.subscribers_label, art.bio)
    };

    let header = immersive_collection_header(
        state,
        tr.overline_artist,
        art.name.clone(),
        subtitle,
        art.cover_url.as_deref(),
        CoverPaletteSamples::from_hue(art.hue),
        (!art.top_tracks.is_empty()).then(|| {
            (
                tr.hero_listen_cta,
                Message::PlayTrackList(art.top_tracks.clone(), 0),
            )
        }),
        circles,
        pills,
    );

    let mut body = Column::new().spacing(20).padding([4, 22]);
    if !art.top_tracks.is_empty() {
        body = body.push(
            text(tr.artist_top_songs)
                .size(20)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        );
        body = body.push(editorial_track_table(state, &art.top_tracks));
    }
    for shelf in &art.shelves {
        body = body.push(render_shelf(state, shelf));
    }
    column![header, body].spacing(8).into()
}

pub(super) fn search_view<'a>(state: &'a AppState, query: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let mut page = Column::new().spacing(16).padding([12, 22]);
    page = page.push(
        text(format!("{} \"{query}\"", tr.search_results_for))
            .size(24)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
    );

    if !state.library.search_suggestions.is_empty() {
        let mut chips = Row::new().spacing(8);
        for suggestion in state.library.search_suggestions.iter().take(6) {
            let s = suggestion.clone();
            chips = chips.push(
                button(text(suggestion.clone()).size(12).font(GOOGLE_SANS_MEDIUM))
                    .on_press(Message::ApplySearchSuggestion(s))
                    .padding([6, 12])
                    .style(move |_, status| m3_filter_chip_style(tokens, false, status)),
            );
        }
        page = page.push(chips);
    }

    if state.library.loading_search && state.library.search_entries.is_empty() {
        page = page.push(
            text(tr.search_loading)
                .size(13.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    } else {
        let mut track_list = Column::new().spacing(3);
        let mut card_rail = Row::new().spacing(18);
        let mut has_cards = false;

        for entry in state
            .library
            .search_top
            .iter()
            .chain(state.library.search_entries.iter())
        {
            match entry {
                CatalogShelfEntry::Track(t) => {
                    track_list = track_list.push(track_row(state, None, t, true));
                }
                CatalogShelfEntry::Collection(c) => {
                    has_cards = true;
                    card_rail = card_rail.push(collection_card(state, c));
                }
                CatalogShelfEntry::Artist(a) => {
                    has_cards = true;
                    card_rail = card_rail.push(artist_card(state, a));
                }
            }
        }
        page = page.push(track_list);
        if has_cards {
            page = page.push(
                text(tr.search_collections_heading)
                    .size(18)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
            );
            page = page.push(
                scrollable(card_rail).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new()
                        .width(0)
                        .scroller_width(0)
                        .margin(0),
                )),
            );
        }
    }
    page.into()
}
