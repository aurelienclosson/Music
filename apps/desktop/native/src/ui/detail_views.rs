//! Collection (Album / Playlist / Podcast), Artist, Search detail views, and adaptive WCAG AA
//! hero banner (`src/ui/detail_views.rs`).

use iced::widget::{button, column, container, row, scrollable, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::views::{artist_card, collection_card, render_shelf, track_row};
use super::widgets::{
    ghost_button_style, surface_card_style, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD,
};
use crate::state::library::CatalogShelfEntry;
use crate::state::navigation::ViewRoute;
use crate::state::{AppState, Message};
use crate::theme::{adaptive_stage_palette, rgb_to_iced, CoverPaletteSamples};

/// WCAG AA contrast-adapted editorial banner shared across Collection, Artist, Liked Songs, and Offline.
#[allow(clippy::too_many_arguments)]
pub(super) fn adaptive_banner<'a>(
    state: &'a AppState,
    overline: &'static str,
    title: String,
    subtitle: String,
    cover_url: Option<&str>,
    fallback_samples: CoverPaletteSamples,
    primary_action: Option<(&'static str, Message)>,
    extra_actions: Vec<(String, Message)>,
) -> Element<'a, Message> {
    let samples = state.artwork.palette_for(cover_url, fallback_samples);
    let stage = adaptive_stage_palette(samples, state.resolved_theme());
    let bg_rgb = stage.effective_right;
    let body_ink = rgb_to_iced(stage.body_ink, 1.0);
    let muted_ink = rgb_to_iced(stage.muted_ink, 1.0);
    let accent_ink = rgb_to_iced(stage.accent_ink, 1.0);

    let mut actions = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some((lbl, msg)) = primary_action {
        let thumb_bg = stage.pill_thumb.to_iced();
        let thumb_fg = rgb_to_iced(stage.pill_active_ink, 1.0);
        actions = actions.push(
            button(text(lbl).size(13).font(INTER_BOLD))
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
    for (lbl, msg) in extra_actions {
        let pill_bg = stage.pill_bg.to_iced();
        let pill_border = stage.pill_border.to_iced();
        let pill_fg = rgb_to_iced(stage.pill_active_ink, 1.0);
        actions = actions.push(
            button(text(lbl).size(12).font(INTER_SEMIBOLD))
                .on_press(msg)
                .padding([8, 14])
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
            cover_art(state, cover_url, samples, 132.0, 132.0, 14.0),
            column![
                text(overline).size(11).font(INTER_BOLD).color(accent_ink),
                text(title).size(25).font(INTER_BOLD).color(body_ink),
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

pub(super) fn collection_detail_view<'a>(state: &'a AppState, id: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let Some(col) = state.library.find_collection(id) else {
        let msg = if state.library.loading_collection {
            "Loading collection\u{2026}"
        } else {
            "Collection not loaded yet."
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
        seaowcore::catalog::model::Kind::Album => "ALBUM",
        seaowcore::catalog::model::Kind::Podcast => "PODCAST",
        _ => "PLAYLIST",
    };
    let mut extras = vec![
        (
            "Smart Shuffle".to_owned(),
            Message::PlayCollectionShuffled(col.id.clone()),
        ),
        (
            "\u{2193} Download Offline".to_owned(),
            Message::DownloadCollection(col.page_kind_str().to_owned(), col.id.clone()),
        ),
    ];
    if let Some(artist_id) = col.artist_id.clone().filter(|s| !s.is_empty()) {
        extras.push((
            "Go to Artist".to_owned(),
            Message::Navigate(ViewRoute::Artist(artist_id)),
        ));
    }
    if let Some(saved) = col.in_library {
        extras.push((
            if saved {
                "In Library \u{2713}"
            } else {
                "+ Save to Library"
            }
            .to_owned(),
            Message::ToggleSaveCollectionToLibrary(col.id.clone()),
        ));
    }
    if col.is_editable_user_playlist() {
        extras.push((
            "Edit".to_owned(),
            Message::OpenRenamePlaylistModal(col.id.clone()),
        ));
        extras.push((
            "Delete".to_owned(),
            Message::OpenDeletePlaylistModal(col.id.clone()),
        ));
    }
    let subtitle = if col.author.is_empty() {
        col.subtitle.clone()
    } else if col.subtitle.is_empty() {
        col.author.clone()
    } else {
        format!("{} \u{2022} {}", col.author, col.subtitle)
    };
    let banner = adaptive_banner(
        state,
        overline,
        col.title.clone(),
        subtitle,
        col.cover_url.as_deref(),
        col.cover_samples(),
        (!col.tracks.is_empty())
            .then(|| ("\u{25b6} Play All", Message::PlayCollectionById(col.id.clone()))),
        extras,
    );

    let mut rows = Column::new().spacing(3);
    for (idx, trk) in col.tracks.iter().enumerate() {
        rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), trk, false));
    }
    let mut page = column![banner, rows].spacing(18).padding([8, 22]);
    if col.continuation.is_some() {
        page = page.push(
            button(
                text(if state.library.loading_collection {
                    "Loading more tracks\u{2026}"
                } else {
                    "Load More"
                })
                .size(12.5)
                .font(INTER_SEMIBOLD),
            )
            .on_press(Message::LoadCollectionContinuation(col.id))
            .padding([8, 16])
            .style(move |_, status| ghost_button_style(tokens, true, 12.0, status)),
        );
    }
    page.into()
}

pub(super) fn artist_detail_view<'a>(state: &'a AppState, id: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let Some(art) = state.library.find_artist(id) else {
        let msg = if state.library.loading_artist {
            "Loading artist\u{2026}"
        } else {
            "Artist not loaded yet."
        };
        return container(
            text(msg)
                .size(14)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .padding([16, 22])
        .into();
    };
    let sub_lbl = if art.subscribed.unwrap_or(false) {
        "Subscribed \u{2713}"
    } else {
        "Subscribe"
    };
    let mut extras = vec![(sub_lbl.to_owned(), Message::ToggleArtistSubscribe(art.id.clone()))];
    if let Some(songs_pl) = art.songs_playlist_id.clone().filter(|s| !s.is_empty()) {
        extras.push((
            "All Songs".to_owned(),
            Message::Navigate(ViewRoute::Collection(songs_pl)),
        ));
    }
    let banner = adaptive_banner(
        state,
        "ARTIST",
        art.name.clone(),
        if art.bio.is_empty() {
            art.subscribers_label.clone()
        } else {
            format!("{} \u{2022} {}", art.subscribers_label, art.bio)
        },
        art.cover_url.as_deref(),
        CoverPaletteSamples::from_hue(art.hue),
        art.top_tracks
            .first()
            .map(|t| ("\u{25b6} Play Top", Message::PlayTrackById(t.id.clone()))),
        extras,
    );

    let mut page = Column::new().spacing(18).padding([8, 22]).push(banner);
    if !art.top_tracks.is_empty() {
        let mut rows = Column::new().spacing(3);
        for (idx, t) in art.top_tracks.iter().enumerate() {
            rows = rows.push(track_row(state, Some(format!("{}", idx + 1)), t, false));
        }
        page = page.push(
            text("Top Songs")
                .size(18)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        );
        page = page.push(rows);
    }
    for shelf in &art.shelves {
        page = page.push(render_shelf(state, shelf));
    }
    page.into()
}

pub(super) fn search_view<'a>(state: &'a AppState, query: &str) -> Element<'a, Message> {
    let tokens = state.tokens();
    let mut page = Column::new().spacing(14).padding([8, 22]);
    page = page.push(
        text(format!("Results for \"{query}\""))
            .size(20)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
    );

    if !state.library.search_suggestions.is_empty() {
        let mut chips = Row::new().spacing(8);
        for suggestion in state.library.search_suggestions.iter().take(6) {
            let s = suggestion.clone();
            chips = chips.push(
                button(text(suggestion.clone()).size(12).font(INTER_MEDIUM))
                    .on_press(Message::ApplySearchSuggestion(s))
                    .padding([5, 11])
                    .style(move |_, status| ghost_button_style(tokens, false, 14.0, status)),
            );
        }
        page = page.push(chips);
    }

    if state.library.loading_search && state.library.search_entries.is_empty() {
        page = page.push(
            text("Searching YouTube Music\u{2026}")
                .size(13.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    } else {
        let mut track_list = Column::new().spacing(3);
        let mut card_rail = Row::new().spacing(14);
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
                text("Albums, Playlists & Artists")
                    .size(16)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
            );
            page = page.push(
                scrollable(card_rail).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                )),
            );
        }
    }
    page.into()
}
