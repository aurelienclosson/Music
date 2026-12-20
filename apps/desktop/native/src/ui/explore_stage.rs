//! 22h Desktop Home mood filtering and Explore photographic editorial banners + `58% / 42%` split
//! (`src/ui/explore_stage.rs` — `DesktopHomeView.svelte` & `DesktopExploreView.svelte` parity).

use std::collections::HashSet;

use iced::widget::canvas::Canvas;
use iced::widget::{button, column, container, horizontal_space, row, stack, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};
use seaowcore::catalog::model::Kind;

use super::artwork::full_bleed_sharp_cover;
use super::editorial_cards::collection_card;
use super::home_hero::{editorial_track_row, CinematicVignetteCanvas};
use super::icons::{icon, icon_rgb, Icon};
use super::rounded::corner_mask;
use super::widgets::{m3_text_button_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL};
use crate::state::library::{CatalogShelf, CatalogShelfEntry};
use crate::state::navigation::{ExploreSection, HomeMood};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

fn matches_any_keyword(haystack: &str, needles: &[&str]) -> bool {
    let lower = haystack.to_lowercase();
    needles.iter().any(|kw| lower.contains(kw))
}

/// Filters Home shelves by `HomeMood` (`DesktopHomeView.svelte` lines 324-359).
pub fn filter_home_mood_shelves(state: &AppState, mood: HomeMood) -> Vec<CatalogShelf> {
    let tr = state.tr();
    match mood {
        HomeMood::ForYou => state.library.home_shelves.clone(),
        HomeMood::Podcasts => {
            if !state.library.podcasts_shelves.is_empty() {
                return state.library.podcasts_shelves.clone();
            }
            let pod_kw = ["podcast", "émission", "emission", "épisode", "episode"];
            state
                .library
                .home_shelves
                .iter()
                .filter_map(|s| {
                    let entries: Vec<_> = s
                        .entries
                        .iter()
                        .filter(|e| match e {
                            CatalogShelfEntry::Collection(c) => {
                                c.kind == Kind::Podcast
                                    || c.id.starts_with("MPSP")
                                    || c.id.starts_with("VLMPSP")
                                    || matches_any_keyword(
                                        &format!("{} {} {}", s.title, c.title, c.subtitle),
                                        &pod_kw,
                                    )
                            }
                            _ => false,
                        })
                        .cloned()
                        .collect();
                    (!entries.is_empty()).then(|| CatalogShelf {
                        title: s.title.clone(),
                        entries,
                    })
                })
                .collect()
        }
        HomeMood::Chill | HomeMood::Focus | HomeMood::Night => {
            let kw: &[&str] = match mood {
                HomeMood::Chill => &[
                    "détente", "detente", "chill", "relax", "calme", "calm", "doux", "soft",
                    "acoustic", "acoustique", "ambient", "ambiant", "lofi", "lo-fi", "peace",
                ],
                HomeMood::Focus => &[
                    "focus", "concentr", "study", "étude", "etude", "work", "travail", "piano",
                    "instrument", "deep", "flow", "zen",
                ],
                _ => &[
                    "nuit", "night", "soir", "evening", "midnight", "minuit", "sleep", "sommeil",
                    "nocturn", "lune", "moon", "dream", "rêve",
                ],
            };
            let mut matched_shelves = Vec::new();
            let mut matched_entries = Vec::new();
            let mut seen_ids = HashSet::new();

            for s in &state.library.home_shelves {
                if matches_any_keyword(&s.title, kw) {
                    matched_shelves.push(s.clone());
                } else {
                    for e in &s.entries {
                        if let CatalogShelfEntry::Collection(c) = e {
                            if matches_any_keyword(&format!("{} {}", c.title, c.subtitle), kw)
                                && seen_ids.insert(c.id.clone())
                            {
                                matched_entries.push(e.clone());
                            }
                        }
                    }
                }
            }
            if !matched_entries.is_empty() {
                matched_shelves.insert(
                    0,
                    CatalogShelf {
                        title: mood.label_for(tr).to_owned(),
                        entries: matched_entries,
                    },
                );
            }
            if !matched_shelves.is_empty() {
                matched_shelves
            } else {
                state
                    .library
                    .home_shelves
                    .iter()
                    .filter(|s| {
                        s.entries
                            .iter()
                            .any(|e| matches!(e, CatalogShelfEntry::Collection(_)))
                    })
                    .cloned()
                    .collect()
            }
        }
    }
}

fn pick_distinct_banner_art(
    shelves_groups: &[&[CatalogShelf]],
    used_urls: &mut HashSet<String>,
    fallback_hue: u16,
) -> (Option<String>, CoverPaletteSamples) {
    for group in shelves_groups {
        for shelf in *group {
            for entry in &shelf.entries {
                match entry {
                    CatalogShelfEntry::Collection(c) => {
                        if let Some(ref u) = c.cover_url {
                            if used_urls.insert(u.clone()) {
                                return (Some(u.clone()), c.cover_samples());
                            }
                        }
                    }
                    CatalogShelfEntry::Track(t) => {
                        if let Some(ref u) = t.cover_url {
                            if used_urls.insert(u.clone()) {
                                return (Some(u.clone()), t.cover_samples());
                            }
                        }
                    }
                    CatalogShelfEntry::Artist(_) => {}
                }
            }
        }
    }
    (None, CoverPaletteSamples::from_hue(fallback_hue))
}

/// 3 wide full-bleed photographic editorial banners (`height: 156px`, `DesktopExploreView.svelte` 1:1).
pub fn explore_editorial_banners<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let mut used = HashSet::new();

    let lib = &state.library;
    let new_art = pick_distinct_banner_art(
        &[&lib.explore_new_shelves, &lib.explore_shelves, &lib.home_shelves],
        &mut used,
        28,
    );
    let charts_art = pick_distinct_banner_art(
        &[&lib.explore_charts_shelves, &lib.explore_shelves, &lib.home_shelves],
        &mut used,
        18,
    );
    let pod_art = pick_distinct_banner_art(
        &[&lib.podcasts_shelves, &lib.explore_shelves, &lib.home_shelves],
        &mut used,
        38,
    );

    let specs = [
        (
            tr.explore_banner_new_kicker,
            tr.explore_tab_new,
            ExploreSection::NewReleases,
            new_art,
        ),
        (
            tr.explore_banner_charts_kicker,
            tr.explore_tab_charts,
            ExploreSection::Charts,
            charts_art,
        ),
        (
            tr.explore_banner_podcasts_kicker,
            tr.nav_podcasts,
            ExploreSection::Podcasts,
            pod_art,
        ),
    ];

    let mut banners_row = Row::new().spacing(16).width(Length::Fill);
    for (kicker, title, target_sec, (cover_url, samples)) in specs {
        let cover_el = full_bleed_sharp_cover(state, cover_url.as_deref(), samples);
        let vignette_el: Element<'a, Message> =
            Canvas::new(CinematicVignetteCanvas { strong_left: false })
                .width(Length::Fill)
                .height(Length::Fill)
                .into();

        let chevron_circle = container(icon(Icon::ChevronRight, 14.0, Color::WHITE))
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .center_x(Length::Fixed(32.0))
            .center_y(Length::Fixed(32.0))
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.06, 0.05, 0.04, 0.46))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 1.0,
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.20),
                },
                ..container::Style::default()
            });

        let fg_btn = button(
            column![
                Space::with_height(Length::Fill),
                row![
                    column![
                        text(kicker)
                            .size(10.5)
                            .font(GOOGLE_SANS_BOLD)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.80)),
                        text(title).size(20).font(GOOGLE_SANS_BOLD).color(Color::WHITE),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    chevron_circle,
                ]
                .spacing(10)
                .align_y(Alignment::End),
            ]
            .padding([18, 20])
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .on_press(Message::SelectExploreSection(target_sec))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0)
        .style(|_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered
                    .then(|| Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.05))),
                border: Border {
                    radius: 24.0.into(),
                    ..Border::default()
                },
                text_color: Color::WHITE,
                ..button::Style::default()
            }
        });

        let card = container(
            stack![
                cover_el,
                vignette_el,
                corner_mask(24.0, rgb_to_iced(tokens.background, 1.0)),
                fg_btn
            ]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::FillPortion(1))
        .height(Length::Fixed(156.0))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x10, 0x0D, 0x0B))),
            border: Border {
                radius: 24.0.into(),
                width: 1.0,
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.36 } else { 0.12 }),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        });
        banners_row = banners_row.push(card);
    }

    banners_row.into()
}

/// Explore `58% / 42%` (`FillPortion(14)` / `FillPortion(10)`) editorial split:
/// borderless `"Sorties remarquées"` square cover grid on the left + `1..5` numbered `"Tendances"` rows on the right.
pub fn explore_featured_split<'a>(state: &'a AppState) -> Option<Element<'a, Message>> {
    let tokens = state.tokens();
    let tr = state.tr();
    let lib = &state.library;

    let mut notable = Vec::new();
    let mut seen_cols = HashSet::new();
    for shelf in lib.explore_new_shelves.iter().chain(lib.explore_shelves.iter()) {
        for entry in &shelf.entries {
            if let CatalogShelfEntry::Collection(c) = entry {
                if c.kind != Kind::Podcast && seen_cols.insert(c.id.clone()) {
                    notable.push(c.clone());
                    if notable.len() >= 3 {
                        break;
                    }
                }
            }
        }
        if notable.len() >= 3 {
            break;
        }
    }

    let mut trending = Vec::new();
    let mut seen_trks = HashSet::new();
    for shelf in lib.explore_charts_shelves.iter().chain(lib.explore_shelves.iter()) {
        for entry in &shelf.entries {
            if let CatalogShelfEntry::Track(t) = entry {
                if seen_trks.insert(t.id.clone()) {
                    trending.push(t.clone());
                    if trending.len() >= 5 {
                        break;
                    }
                }
            }
        }
        if trending.len() >= 5 {
            break;
        }
    }

    let mut podcasts = Vec::new();
    let mut seen_pods = HashSet::new();
    for shelf in lib.podcasts_shelves.iter().chain(lib.explore_shelves.iter()) {
        for entry in &shelf.entries {
            if let CatalogShelfEntry::Collection(c) = entry {
                if (c.kind == Kind::Podcast || c.id.starts_with("MPSP"))
                    && seen_pods.insert(c.id.clone())
                {
                    podcasts.push(c.clone());
                    if podcasts.len() >= 2 {
                        break;
                    }
                }
            }
        }
        if podcasts.len() >= 2 {
            break;
        }
    }

    if notable.is_empty() && trending.is_empty() && podcasts.is_empty() {
        return None;
    }

    let left_col: Element<'a, Message> = if !notable.is_empty() || !podcasts.is_empty() {
        let mut left_stack = Column::new().spacing(20).width(Length::FillPortion(14));
        if !notable.is_empty() {
            let mut cards = Row::new().spacing(18);
            for c in &notable {
                cards = cards.push(collection_card(state, c));
            }
            left_stack = left_stack.push(
                column![
                    button(
                        row![
                            text(tr.explore_notable_releases)
                                .size(20)
                                .font(GOOGLE_SANS_BOLD)
                                .color(rgb_to_iced(tokens.on_surface, 1.0)),
                            icon_rgb(Icon::ChevronRight, 16.0, tokens.on_surface_variant),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SelectExploreSection(ExploreSection::NewReleases))
                    .padding(0)
                    .style(|_, _| button::Style {
                        background: None,
                        ..button::Style::default()
                    }),
                    cards,
                ]
                .spacing(14),
            );
        }
        if !podcasts.is_empty() {
            let mut pod_cards = Row::new().spacing(18);
            for p in &podcasts {
                pod_cards = pod_cards.push(collection_card(state, p));
            }
            left_stack = left_stack.push(
                column![
                    text(tr.explore_trending_podcasts)
                        .size(18.5)
                        .font(GOOGLE_SANS_BOLD)
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                    pod_cards,
                ]
                .spacing(12),
            );
        }
        left_stack.into()
    } else {
        Space::with_width(Length::FillPortion(14)).into()
    };

    let right_col: Element<'a, Message> = if !trending.is_empty() {
        let mut rows = Column::new().spacing(4);
        for (idx, trk) in trending.iter().enumerate() {
            rows = rows.push(editorial_track_row(
                state,
                trk,
                Some(idx + 1),
                44.0,
                Message::PlayTrackList(trending.clone(), idx),
            ));
        }
        column![
            row![
                text(tr.explore_trending_charts)
                    .size(20)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                horizontal_space(),
                button(text(tr.common_view_all).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                    .on_press(Message::SelectExploreSection(ExploreSection::Charts))
                    .padding([4, 10])
                    .style(move |_, status| m3_text_button_style(tokens, status)),
            ]
            .align_y(Alignment::Center),
            rows,
        ]
        .spacing(10)
        .width(Length::FillPortion(10))
        .into()
    } else {
        Space::with_width(Length::FillPortion(10)).into()
    };

    Some(
        row![left_col, right_col]
            .spacing(26)
            .align_y(Alignment::Start)
            .into(),
    )
}
