//! Full-bleed `288px` Immersive Cover Wallpaper Header and borderless `# / TITRE / ALBUM / DURÉE`
//! editorial track table (`src/ui/detail_table.rs` — `CollectionHeader.svelte` parity).

use iced::mouse;
use iced::widget::canvas::{gradient::Linear, Canvas, Frame, Geometry, Program};
use iced::widget::{
    button, column, container, mouse_area, row, stack, text, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Size, Theme};

use super::artwork::{blurred_aura_backdrop, cover_art, full_bleed_sharp_cover};
use super::icons::{icon_rgb, playing_bars_icon, Icon};
use super::rounded::corner_mask;
use super::widgets::{
    m3_filled_button_style, m3_icon_button_style, m3_tonal_button_style, GOOGLE_SANS_BOLD,
    GOOGLE_SANS_MEDIUM, GOOGLE_SANS_REGULAR, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_MD,
    M3_SHAPE_SM, M3_SHAPE_XL,
};
use crate::state::navigation::ViewRoute;
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{mix_rgb, rgb_to_iced, CoverPaletteSamples, Rgb};

/// Directional GPU gradient veil melting the bottom of the `288px` full-bleed HD cover wallpaper
/// seamlessly (`alpha -> 1.0`) into `tokens.background` with zero seam and WCAG AA contrast.
#[derive(Debug, Clone, Copy)]
struct HeaderDissolveVeilCanvas {
    background: Rgb,
    vibrant: Rgb,
    is_dark: bool,
}

impl Program<Message> for HeaderDissolveVeilCanvas {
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

        let tint = mix_rgb(self.background, self.vibrant, if self.is_dark { 0.18 } else { 0.12 });
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            rgb_to_iced(tint, if self.is_dark { 0.24 } else { 0.28 }),
        );

        let (top_a, mid_a) = if self.is_dark { (0.38, 0.18) } else { (0.44, 0.22) };
        let vertical = Linear::new(Point::ORIGIN, Point::new(0.0, h))
            .add_stop(0.00, rgb_to_iced(self.background, top_a))
            .add_stop(0.22, rgb_to_iced(self.background, mid_a))
            .add_stop(0.55, rgb_to_iced(self.background, mid_a + (1.0 - mid_a) * 0.40))
            .add_stop(0.82, rgb_to_iced(self.background, mid_a + (1.0 - mid_a) * 0.84))
            .add_stop(1.00, rgb_to_iced(self.background, 1.0));
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), vertical);

        let span_w = w * 0.72;
        let left_peak = if self.is_dark { 0.46 } else { 0.54 };
        let horizontal = Linear::new(Point::ORIGIN, Point::new(span_w, 0.0))
            .add_stop(0.00, rgb_to_iced(self.background, left_peak))
            .add_stop(0.45, rgb_to_iced(self.background, left_peak * 0.52))
            .add_stop(1.00, rgb_to_iced(self.background, 0.0));
        frame.fill_rectangle(Point::ORIGIN, Size::new(span_w, h), horizontal);

        vec![frame.into_geometry()]
    }
}

/// Action circle (`40x40` `M3_SHAPE_FULL` frosted/tonal icon button) for the Collection Header triptych.
pub struct HeaderIconAction {
    pub icon: Icon,
    pub active: bool,
    pub message: Message,
}

/// Formats total collection duration (`"48 min"` or `"1 h 24 min"`).
pub fn format_collection_stats(
    author: &str,
    tracks: &[TrackItem],
    count_singular: &str,
    count_plural: &str,
) -> String {
    let n = tracks.len();
    let count_word = if n == 1 { count_singular } else { count_plural };
    let total_secs: u64 = tracks.iter().map(|t| u64::from(t.duration_secs)).sum();
    let mins = (total_secs / 60).max(if n > 0 { 1 } else { 0 });
    let dur_part = if mins >= 60 {
        let h = mins / 60;
        let m = mins % 60;
        if m > 0 {
            format!("{h} h {m} min")
        } else {
            format!("{h} h")
        }
    } else if mins > 0 {
        format!("{mins} min")
    } else {
        String::new()
    };

    let mut parts = Vec::new();
    if !author.trim().is_empty() {
        parts.push(author.trim().to_owned());
    }
    parts.push(format!("{n} {count_word}"));
    if !dur_part.is_empty() {
        parts.push(dur_part);
    }
    parts.join(" \u{2022} ")
}

/// Full-bleed edge-to-edge `288px` Immersive Cover Wallpaper Header (`CollectionHeader.svelte` 1:1).
#[allow(clippy::too_many_arguments)]
pub fn immersive_collection_header<'a>(
    state: &'a AppState,
    overline: &'static str,
    title: String,
    subtitle: String,
    cover_url: Option<&str>,
    fallback_samples: CoverPaletteSamples,
    primary_play: Option<(&'static str, Message)>,
    circle_actions: Vec<HeaderIconAction>,
    pill_actions: Vec<(&'static str, Message)>,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let samples = state.artwork.palette_for(cover_url, fallback_samples);

    let mut actions = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some((lbl, msg)) = primary_play {
        actions = actions.push(
            button(
                container(
                    row![
                        icon_rgb(Icon::Play, 14.0, tokens.on_primary),
                        text(lbl).size(14).font(GOOGLE_SANS_BOLD),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .height(Length::Fixed(42.0))
                .center_y(Length::Fixed(42.0)),
            )
            .on_press(msg)
            .padding([0, 24])
            .style(move |_, status| m3_filled_button_style(tokens, status)),
        );
    }

    for act in circle_actions {
        let is_active = act.active;
        let ic_color = if is_active {
            tokens.on_secondary_container
        } else {
            tokens.on_surface
        };
        let circle_btn = button(
            container(icon_rgb(act.icon, 16.0, ic_color))
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0))
                .center_x(Length::Fixed(40.0))
                .center_y(Length::Fixed(40.0)),
        )
        .on_press(act.message)
        .padding(0)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if is_active {
                rgb_to_iced(tokens.secondary_container, 0.96)
            } else {
                rgb_to_iced(
                    tokens.surface_container_high,
                    if hovered { 0.96 } else { 0.84 },
                )
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: rgb_to_iced(ic_color, 1.0),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 1.0,
                    color: rgb_to_iced(tokens.outline_variant, 0.72),
                },
                ..button::Style::default()
            }
        });
        actions = actions.push(circle_btn);
    }

    for (lbl, msg) in pill_actions {
        actions = actions.push(
            button(
                container(text(lbl).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                    .height(Length::Fixed(38.0))
                    .center_y(Length::Fixed(38.0)),
            )
            .on_press(msg)
            .padding([0, 16])
            .style(move |_, status| m3_tonal_button_style(tokens, status)),
        );
    }

    let fg = column![
        Space::with_height(Length::Fill),
        text(overline)
            .size(11)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.primary, 1.0)),
        text(title)
            .size(36)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(subtitle)
            .size(13.5)
            .font(GOOGLE_SANS_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        Space::with_height(8.0),
        actions,
    ]
    .spacing(4)
    .padding([20, 26])
    .width(Length::Fill)
    .height(Length::Fill);

    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(4);
    if let Some(aura) = blurred_aura_backdrop(state, cover_url) {
        layers.push(aura);
    }
    layers.push(full_bleed_sharp_cover(state, cover_url, samples));
    layers.push(
        Canvas::new(HeaderDissolveVeilCanvas {
            background: tokens.background,
            vibrant: samples.vibrant,
            is_dark: tokens.is_dark(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    );
    layers.push(corner_mask(M3_SHAPE_XL, rgb_to_iced(tokens.background, 1.0)));
    layers.push(fg.into());

    container(
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(288.0))
    .clip(true)
    .into()
}

/// Borderless `# / TITRE / ALBUM / DURÉE` editorial track table shared by Collection, Artist, Liked, and Offline views.
pub fn editorial_track_table<'a>(
    state: &'a AppState,
    tracks: &[TrackItem],
) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    if tracks.is_empty() {
        return Space::with_height(0.0).into();
    }

    let header_ink = rgb_to_iced(tokens.on_surface_variant, 0.78);
    let table_header = column![
        container(
            row![
                container(text("#").size(11).font(GOOGLE_SANS_BOLD).color(header_ink))
                    .width(Length::Fixed(30.0)),
                container(
                    text(tr.table_col_title)
                        .size(11)
                        .font(GOOGLE_SANS_BOLD)
                        .color(header_ink)
                )
                .width(Length::FillPortion(6)),
                container(
                    text(tr.table_col_album)
                        .size(11)
                        .font(GOOGLE_SANS_BOLD)
                        .color(header_ink)
                )
                .width(Length::FillPortion(4)),
                Space::with_width(Length::Fixed(108.0)),
                container(
                    text(tr.table_col_duration)
                        .size(11)
                        .font(GOOGLE_SANS_BOLD)
                        .color(header_ink)
                )
                .width(Length::Fixed(52.0))
                .align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([6, 14]),
        container(Space::with_height(1.0))
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.outline_variant, 0.36))),
                ..container::Style::default()
            }),
    ]
    .spacing(4);

    let pad_y = state.density.track_row_padding_y();
    let mut rows = Column::new().spacing(2).push(table_header);

    for (idx, track) in tracks.iter().enumerate() {
        let is_current = state
            .player
            .current_track()
            .is_some_and(|cur| cur.id == track.id);
        let liked = state.library.is_liked(&track.id);
        let in_playlist = state.library.is_in_playlist(&track.id);
        let downloaded = state.library.is_downloaded(&track.id);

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

        let num_col = container(if is_current {
            playing_bars_icon(
                state.player.wave_phase,
                state.player.playing,
                15.0,
                tokens.primary,
            )
        } else {
            text(format!("{}", idx + 1))
                .size(12.5)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(muted_ink, 1.0))
                .into()
        })
        .width(Length::Fixed(30.0));

        let artist_line = if downloaded {
            let dl_badge = container(icon_rgb(Icon::Check, 10.0, tokens.on_primary))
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
                dl_badge,
                text(track.artist.clone())
                    .size(12)
                    .font(GOOGLE_SANS_REGULAR)
                    .color(rgb_to_iced(muted_ink, 0.92)),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
        } else {
            row![text(track.artist.clone())
                .size(12)
                .font(GOOGLE_SANS_REGULAR)
                .color(rgb_to_iced(muted_ink, 0.92))]
        };

        let play_list = tracks.to_vec();
        let title_btn = button(
            row![
                num_col,
                cover_art(
                    state,
                    track.cover_url.as_deref(),
                    track.cover_samples(),
                    40.0,
                    40.0,
                    M3_SHAPE_SM,
                ),
                column![
                    text(track.title.clone())
                        .size(13.5)
                        .font(if is_current { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_SEMIBOLD })
                        .color(rgb_to_iced(primary_ink, 1.0)),
                    artist_line,
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayTrackList(play_list, idx))
        .width(Length::FillPortion(6))
        .padding([2, 4])
        .style(|_, _| button::Style {
            background: None,
            ..button::Style::default()
        });

        let album_label = if !track.album.trim().is_empty() {
            track.album.clone()
        } else {
            track.artist.clone()
        };
        let album_col: Element<'a, Message> = if !track.album_id.is_empty() {
            let aid = track.album_id.clone();
            button(
                text(album_label)
                    .size(12.5)
                    .font(GOOGLE_SANS_REGULAR),
            )
            .on_press(Message::Navigate(ViewRoute::Collection(aid)))
            .width(Length::FillPortion(4))
            .padding([4, 6])
            .style(move |_, status| button::Style {
                background: None,
                text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    rgb_to_iced(primary_ink, 1.0)
                } else {
                    rgb_to_iced(muted_ink, 0.90)
                },
                ..button::Style::default()
            })
            .into()
        } else {
            container(
                text(album_label)
                    .size(12.5)
                    .font(GOOGLE_SANS_REGULAR)
                    .color(rgb_to_iced(muted_ink, 0.90)),
            )
            .width(Length::FillPortion(4))
            .padding([4, 6])
            .into()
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

        let pl_btn = button(icon_rgb(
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

        let dur_col = container(
            text(format_duration(track.duration_secs))
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(muted_ink, 0.90)),
        )
        .width(Length::Fixed(52.0))
        .align_x(iced::alignment::Horizontal::Right);

        let row_key = format!("tbl:{idx}:{}", track.id);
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

        rows = rows.push(
            mouse_area(
                container(
                    row![
                        title_btn,
                        album_col,
                        row![like_btn, pl_btn, more_btn]
                            .spacing(2)
                            .width(Length::Fixed(108.0))
                            .align_y(Alignment::Center),
                        dur_col,
                    ]
                    .spacing(10)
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
            .on_exit(Message::RowExit(row_key)),
        );
    }

    rows.into()
}
