//! Immersive 22h Desktop Home Hero, typographic tabs, greeting, and editorial track rows
//! (`src/ui/home_hero.rs` — `DesktopHomeView.svelte`, `Hero.svelte`, `DesktopMoodTabs.svelte` 1:1).

use std::collections::HashSet;

use iced::mouse;
use iced::widget::canvas::{gradient::Linear, Canvas, Frame, Geometry, Program};
use iced::widget::{button, column, container, mouse_area, row, stack, text, Row, Space};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Shadow, Size, Theme,
    Vector,
};
use seaowcore::catalog::model::Kind;

use super::artwork::{cover_art, full_bleed_sharp_cover};
use super::icons::{icon, icon_rgb, playing_bars_icon, Icon};
use super::rounded::corner_mask;
use super::widgets::{
    m3_filled_button_style, m3_icon_button_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM,
    M3_SHAPE_FULL, M3_SHAPE_MD, M3_SHAPE_XL,
};
use crate::catalog::current_local_hour;
use crate::state::library::{CatalogShelfEntry, CollectionCard};
use crate::state::navigation::ViewRoute;
use crate::state::player::TrackItem;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples, DesignTokens};

/// Multi-stop dark bottom & left cinematic GPU gradient vignette (`rgba(16, 13, 11, 0.08 -> 0.88)`).
#[derive(Debug, Clone, Copy)]
pub struct CinematicVignetteCanvas {
    pub strong_left: bool,
}

impl Program<Message> for CinematicVignetteCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(8.0);
        let h = bounds.height.max(8.0);
        let dark_rgb = [16_u8, 13, 11];

        let vertical = Linear::new(Point::ORIGIN, Point::new(0.0, h))
            .add_stop(0.00, rgb_to_iced(dark_rgb, 0.10))
            .add_stop(0.35, rgb_to_iced(dark_rgb, 0.08))
            .add_stop(0.55, rgb_to_iced(dark_rgb, 0.28))
            .add_stop(0.75, rgb_to_iced(dark_rgb, 0.62))
            .add_stop(1.00, rgb_to_iced(dark_rgb, 0.88));
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), vertical);

        if self.strong_left {
            let span_w = w * 0.68;
            let horizontal = Linear::new(Point::ORIGIN, Point::new(span_w, 0.0))
                .add_stop(0.00, rgb_to_iced(dark_rgb, 0.34))
                .add_stop(0.45, rgb_to_iced(dark_rgb, 0.18))
                .add_stop(1.00, rgb_to_iced(dark_rgb, 0.00));
            frame.fill_rectangle(Point::ORIGIN, Size::new(span_w, h), horizontal);
        }

        vec![frame.into_geometry()]
    }
}

/// Extracts the user's display first name from `AuthSnapshot::full_name`.
pub fn extract_first_name(full_name: &str) -> Option<String> {
    let trimmed = full_name.trim().trim_start_matches('@').trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.split_whitespace().next()?.trim_matches(',');
    (!first.is_empty()).then(|| first.to_owned())
}

/// Time-of-day editorial greeting (`"Bonsoir, Aurélien"` / `"Bonjour, Aurélien"`).
pub fn home_greeting_headline(state: &AppState) -> String {
    let tr = state.tr();
    let hour = current_local_hour();
    let greeting = if !(5..18).contains(&hour) {
        tr.greeting_evening
    } else if hour < 12 {
        tr.greeting_morning
    } else {
        tr.greeting_afternoon
    };
    match extract_first_name(&state.auth.full_name) {
        Some(first) => format!("{greeting}, {first}"),
        None => greeting.to_owned(),
    }
}

/// Pure typographic tab bar with centered `5x5` `tokens.primary` active dot (`DesktopMoodTabs` 1:1).
pub fn typographic_tabs<'a, T: Copy + PartialEq>(
    tokens: &'static DesignTokens,
    items: &[(T, &'static str)],
    active: T,
    on_select: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let mut tabs = Row::new().spacing(22).align_y(Alignment::Center);
    for &(id, label) in items {
        let selected = id == active;
        let indicator: Element<'a, Message> = if selected {
            container(Space::with_width(5.0))
                .width(Length::Fixed(5.0))
                .height(Length::Fixed(5.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(rgb_to_iced(tokens.primary, 1.0))),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..container::Style::default()
                })
                .into()
        } else {
            Space::with_height(5.0).into()
        };

        let label_color = if selected {
            rgb_to_iced(tokens.on_surface, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };

        let tab_btn = button(
            column![
                text(label)
                    .size(14)
                    .font(if selected { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_MEDIUM })
                    .color(label_color),
                indicator,
            ]
            .spacing(5)
            .align_x(Alignment::Center),
        )
        .on_press(on_select(id))
        .padding([4, 2])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: None,
                text_color: if selected || hovered {
                    rgb_to_iced(tokens.on_surface, 1.0)
                } else {
                    rgb_to_iced(tokens.on_surface_variant, 1.0)
                },
                border: Border::default(),
                ..button::Style::default()
            }
        });
        tabs = tabs.push(tab_btn);
    }
    tabs.into()
}

/// Spotlight slide data for the Desktop Home `Hero` card (`0..4` slides).
#[derive(Debug, Clone)]
pub struct HeroSlide {
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
    pub samples: CoverPaletteSamples,
    pub collection_id: Option<String>,
    pub track_id: Option<String>,
}

/// Builds up to 4 photographic Hero spotlight slides from featured playlists/albums on Home.
pub fn build_hero_slides(state: &AppState, rotation_pool: &[TrackItem]) -> Vec<HeroSlide> {
    let mut seen = HashSet::new();
    let mut with_art = Vec::new();
    let mut without_art = Vec::new();

    let push_col = |c: &CollectionCard,
                    seen: &mut HashSet<String>,
                    with_art: &mut Vec<HeroSlide>,
                    without_art: &mut Vec<HeroSlide>| {
        if c.id.is_empty() || !seen.insert(c.id.clone()) {
            return;
        }
        let subtitle = if !c.subtitle.trim().is_empty() {
            c.subtitle.clone()
        } else {
            c.author.clone()
        };
        let slide = HeroSlide {
            title: c.title.clone(),
            subtitle,
            cover_url: c.cover_url.clone(),
            samples: c.cover_samples(),
            collection_id: Some(c.id.clone()),
            track_id: None,
        };
        if slide.cover_url.is_some() {
            with_art.push(slide);
        } else {
            without_art.push(slide);
        }
    };

    for shelf in &state.library.home_shelves {
        for entry in &shelf.entries {
            if let CatalogShelfEntry::Collection(c) = entry {
                if matches!(c.kind, Kind::Playlist | Kind::Album) {
                    push_col(c, &mut seen, &mut with_art, &mut without_art);
                }
            }
        }
    }
    for c in state.library.playlists.iter().chain(state.library.albums.iter()) {
        push_col(c, &mut seen, &mut with_art, &mut without_art);
    }

    let mut chosen = if !with_art.is_empty() {
        with_art
    } else {
        without_art
    };
    chosen.truncate(4);

    if chosen.is_empty() {
        if let Some(first) = rotation_pool.first() {
            chosen.push(HeroSlide {
                title: first.title.clone(),
                subtitle: first.artist.clone(),
                cover_url: first.cover_url.clone(),
                samples: first.cover_samples(),
                collection_id: None,
                track_id: Some(first.id.clone()),
            });
        }
    }
    chosen
}

/// Collects deduplicated quick-pick tracks for the 4-row `"En rotation"` showcase on Home.
pub fn collect_rotation_tracks(state: &AppState) -> Vec<TrackItem> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |t: &TrackItem| {
        if !t.id.is_empty() && seen.insert(t.id.clone()) {
            out.push(t.clone());
        }
    };
    for shelf in &state.library.home_shelves {
        for entry in &shelf.entries {
            if let CatalogShelfEntry::Track(t) = entry {
                push(t);
            }
        }
    }
    for t in &state.library.for_you_now {
        push(t);
    }
    for t in &state.library.liked_tracks {
        push(t);
    }
    out
}

/// Full-bleed photographic `Hero` Spotlight Card (`height: 304px`, `M3_SHAPE_XL = 28.0`, `Hero.svelte` 1:1).
pub fn hero_spotlight_card<'a>(
    state: &'a AppState,
    slides: &[HeroSlide],
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let slide_count = slides.len();
    let active_idx = state.library.hero_slide.min(slide_count.saturating_sub(1));
    let slide = &slides[active_idx];

    let hour = current_local_hour();
    let kicker = if !(5..18).contains(&hour) {
        tr.hero_kicker_tonight
    } else {
        tr.hero_kicker_now
    };

    let play_msg = if let Some(ref cid) = slide.collection_id {
        Message::PlayCollectionById(cid.clone())
    } else if let Some(ref tid) = slide.track_id {
        Message::PlayTrackById(tid.clone())
    } else {
        Message::NoopResult
    };

    let listen_btn = button(
        container(
            row![
                icon_rgb(Icon::Play, 14.0, tokens.on_primary),
                text(tr.hero_listen_cta).size(14).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(42.0))
        .center_y(Length::Fixed(42.0)),
    )
    .on_press(play_msg)
    .padding([0, 22])
    .style(move |_, status| m3_filled_button_style(tokens, status));

    let mut cta_row = row![listen_btn].spacing(10).align_y(Alignment::Center);

    if let Some(ref cid) = slide.collection_id {
        let shuf_id = cid.clone();
        let shuffle_btn = button(
            container(icon(Icon::Shuffle, 15.5, Color::WHITE))
                .width(Length::Fixed(42.0))
                .height(Length::Fixed(42.0))
                .center_x(Length::Fixed(42.0))
                .center_y(Length::Fixed(42.0)),
        )
        .on_press(Message::PlayCollectionShuffled(shuf_id))
        .padding(0)
        .style(|_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    1.0,
                    1.0,
                    1.0,
                    if hovered { 0.26 } else { 0.16 },
                ))),
                text_color: Color::WHITE,
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 1.0,
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.24),
                },
                ..button::Style::default()
            }
        });
        cta_row = cta_row.push(shuffle_btn);
    }

    let title_el: Element<'a, Message> = if let Some(ref cid) = slide.collection_id {
        let nav_id = cid.clone();
        button(
            text(slide.title.clone())
                .size(31)
                .font(GOOGLE_SANS_BOLD)
                .color(Color::WHITE),
        )
        .on_press(Message::Navigate(ViewRoute::Collection(nav_id)))
        .padding(0)
        .style(|_, _| button::Style {
            background: None,
            text_color: Color::WHITE,
            ..button::Style::default()
        })
        .into()
    } else {
        text(slide.title.clone())
            .size(31)
            .font(GOOGLE_SANS_BOLD)
            .color(Color::WHITE)
            .into()
    };

    let mut left_info = column![
        text(kicker)
            .size(11)
            .font(GOOGLE_SANS_BOLD)
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.82)),
        title_el,
    ]
    .spacing(4)
    .width(Length::Fill);

    if !slide.subtitle.trim().is_empty() {
        left_info = left_info.push(
            text(slide.subtitle.clone())
                .size(13.5)
                .font(GOOGLE_SANS_MEDIUM)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.85)),
        );
    }
    left_info = left_info.push(Space::with_height(10.0)).push(cta_row);

    let dots_el: Element<'a, Message> = if slide_count > 1 {
        let mut dots = Row::new().spacing(6).align_y(Alignment::Center);
        for idx in 0..slide_count {
            let current = idx == active_idx;
            let w = if current { 20.0 } else { 5.0 };
            let dot_pill = container(Space::with_width(w))
                .width(Length::Fixed(w))
                .height(Length::Fixed(5.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        1.0,
                        1.0,
                        1.0,
                        if current { 1.0 } else { 0.42 },
                    ))),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..container::Style::default()
                });
            dots = dots.push(
                button(container(dot_pill).padding([6, 2]))
                    .on_press(Message::SelectHeroSlide(idx))
                    .padding(0)
                    .style(|_, _| button::Style {
                        background: None,
                        ..button::Style::default()
                    }),
            );
        }
        dots.into()
    } else {
        Space::with_width(0.0).into()
    };

    let overlay = column![
        Space::with_height(Length::Fill),
        row![left_info, dots_el]
            .spacing(16)
            .align_y(Alignment::End)
            .width(Length::Fill),
    ]
    .padding([24, 28])
    .width(Length::Fill)
    .height(Length::Fill);

    let cover_layer = full_bleed_sharp_cover(state, slide.cover_url.as_deref(), slide.samples);
    let vignette_layer: Element<'a, Message> =
        Canvas::new(CinematicVignetteCanvas { strong_left: true })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();

    container(
        stack![
            cover_layer,
            vignette_layer,
            corner_mask(M3_SHAPE_XL, rgb_to_iced(tokens.background, 1.0)),
            overlay
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(304.0))
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x10, 0x0D, 0x0B))),
        border: Border {
            radius: M3_SHAPE_XL.into(),
            width: 1.0,
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.42 } else { 0.14 }),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    })
    .into()
}

/// Borderless 22h editorial track row (`48x48` or `44x44` cover, `M3_SHAPE_MD = 12px` radius,
/// optional `1..5` chart rank, inline offline check badge, and `[Heart] [Playlist] [More]` actions).
pub fn editorial_track_row<'a>(
    state: &'a AppState,
    track: &TrackItem,
    rank: Option<usize>,
    cover_size: f32,
    play_msg: Message,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let is_current = state
        .player
        .current_track()
        .is_some_and(|cur| cur.id == track.id);
    let liked = state.library.is_liked(&track.id);
    let in_playlist = state.library.is_in_playlist(&track.id);
    let downloaded = state.library.is_downloaded(&track.id);

    let title_ink = if is_current {
        tokens.on_secondary_container
    } else {
        tokens.on_surface
    };
    let sub_ink = if is_current {
        tokens.on_secondary_container
    } else {
        tokens.on_surface_variant
    };

    let rank_el: Element<'a, Message> = if let Some(r) = rank {
        container(if is_current {
            playing_bars_icon(
                state.player.wave_phase,
                state.player.playing,
                14.0,
                tokens.primary,
            )
        } else {
            text(format!("{r}"))
                .size(13.5)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
                .into()
        })
        .width(Length::Fixed(22.0))
        .center_x(Length::Fixed(22.0))
        .into()
    } else {
        Space::with_width(0.0).into()
    };

    let artist_row = if downloaded {
        let dot = container(icon_rgb(Icon::Check, 10.0, tokens.on_primary))
            .width(Length::Fixed(15.0))
            .height(Length::Fixed(15.0))
            .center_x(Length::Fixed(15.0))
            .center_y(Length::Fixed(15.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.success, 1.0))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            });
        row![
            dot,
            text(track.artist.clone())
                .size(12.5)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(sub_ink, if is_current { 0.88 } else { 1.0 })),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
    } else {
        row![text(track.artist.clone())
            .size(12.5)
            .font(GOOGLE_SANS_MEDIUM)
            .color(rgb_to_iced(sub_ink, if is_current { 0.88 } else { 1.0 }))]
    };

    let main_btn = button(
        row![
            rank_el,
            cover_art(
                state,
                track.cover_url.as_deref(),
                track.cover_samples(),
                cover_size,
                cover_size,
                M3_SHAPE_MD,
            ),
            column![
                if is_current && rank.is_none() {
                    Element::from(
                        row![
                            playing_bars_icon(
                                state.player.wave_phase,
                                state.player.playing,
                                13.5,
                                tokens.primary,
                            ),
                            text(track.title.clone())
                                .size(14)
                                .font(GOOGLE_SANS_BOLD)
                                .color(rgb_to_iced(title_ink, 1.0)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                } else {
                    text(track.title.clone())
                        .size(14)
                        .font(GOOGLE_SANS_BOLD)
                        .color(rgb_to_iced(title_ink, 1.0))
                        .into()
                },
                artist_row,
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(play_msg)
    .width(Length::Fill)
    .padding([4, 6])
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    });

    let like_btn = button(icon_rgb(
        if liked {
            Icon::HeartFilled
        } else {
            Icon::HeartOutline
        },
        15.0,
        if liked { tokens.primary } else { sub_ink },
    ))
    .on_press(Message::ToggleLike(track.id.clone()))
    .padding([5, 6])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let pl_btn = button(icon_rgb(
        if in_playlist {
            Icon::PlaylistDone
        } else {
            Icon::PlaylistAdd
        },
        15.0,
        if in_playlist {
            tokens.primary
        } else {
            sub_ink
        },
    ))
    .on_press(Message::TogglePlaylistSave(track.id.clone()))
    .padding([5, 6])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let more_btn = button(icon_rgb(Icon::MoreVert, 15.0, sub_ink))
        .on_press(Message::OpenTrackOverflow(track.id.clone()))
        .padding([5, 6])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let row_key = format!("ed:{}:{}", rank.unwrap_or(0), track.id);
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
            row![main_btn, like_btn, pl_btn, more_btn]
                .spacing(3)
                .align_y(Alignment::Center),
        )
        .padding([4, 8])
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
