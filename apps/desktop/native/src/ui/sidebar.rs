//! Resizable Desktop left Sidebar with Canvas-drawn waveform emblem badge (zero app name text),
//! unified 6-item navigation list, live GPU-artwork playlist list + New Playlist button, and
//! interactive vertical resize rail.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, text, Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::widgets::{ghost_button_style, waveform_emblem, INTER_MEDIUM, INTER_SEMIBOLD};
use crate::state::navigation::ViewRoute;
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

/// Canonical 6-item Desktop Sidebar navigation labels (zero brand text).
pub const SIDEBAR_NAV_LABELS: [&str; 6] = [
    "Home",
    "Explore",
    "Library",
    "Liked Songs",
    "Offline",
    "Podcasts",
];

#[derive(Clone, Copy)]
enum IconTone {
    Neutral,
    Accent,
    Success,
}

struct NavItemSpec {
    glyph: &'static str,
    label: &'static str,
    route: ViewRoute,
    active: bool,
    badge_count: Option<usize>,
    tone: IconTone,
}

fn nav_entry<'a>(state: &AppState, spec: NavItemSpec) -> Element<'a, Message> {
    let tokens = state.tokens();
    let compact = state.sidebar_compact;
    let active = spec.active;

    let icon_color = match spec.tone {
        IconTone::Success => rgb_to_iced(tokens.success, 1.0),
        IconTone::Accent => rgb_to_iced(tokens.primary, 1.0),
        IconTone::Neutral => {
            if active {
                rgb_to_iced(tokens.primary, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 1.0)
            }
        }
    };

    let content: Element<'a, Message> = if compact {
        container(text(spec.glyph).size(16).color(icon_color))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    } else {
        let label_font = if active { INTER_SEMIBOLD } else { INTER_MEDIUM };
        let label_color = if active {
            rgb_to_iced(tokens.on_surface, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };
        let mut r = row![
            container(text(spec.glyph).size(15).color(icon_color))
                .width(Length::Fixed(20.0))
                .center_x(Length::Fixed(20.0)),
            text(spec.label).size(13).font(label_font).color(label_color),
            horizontal_space(),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if let Some(count) = spec.badge_count.filter(|c| *c > 0) {
            r = r.push(
                text(format!("{count}"))
                    .size(11.5)
                    .font(INTER_MEDIUM)
                    .color(rgb_to_iced(tokens.on_surface_variant, 0.82)),
            );
        }
        r.into()
    };

    let btn_height = if compact { 40.0 } else { 36.0 };
    button(content)
        .on_press(Message::Navigate(spec.route))
        .width(Length::Fill)
        .height(Length::Fixed(btn_height))
        .padding(if compact { [6, 6] } else { [7, 12] })
        .style(move |_, status| ghost_button_style(tokens, active, 10.0, status))
        .into()
}

/// Renders the left Sidebar and its interactive right-edge resize handle.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let compact = state.sidebar_compact;
    let width = f32::from(state.effective_sidebar_width());
    let cur_route = state.nav.current();

    // Header (52px): pictogram waveform emblem ONLY (zero "Seaow" or "Seaow Music" text).
    let emblem_btn = button(waveform_emblem(tokens, 26.0))
        .on_press(if compact {
            Message::ToggleSidebarCollapse
        } else {
            Message::Navigate(ViewRoute::Home)
        })
        .padding(4)
        .style(move |_, status| ghost_button_style(tokens, false, 10.0, status));

    let header: Element<'a, Message> = if compact {
        container(emblem_btn)
            .width(Length::Fill)
            .height(Length::Fixed(52.0))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(52.0))
            .into()
    } else {
        let collapse_btn = button(
            text("\u{25e7}")
                .size(15)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .on_press(Message::ToggleSidebarCollapse)
        .padding([5, 8])
        .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

        container(
            row![emblem_btn, horizontal_space(), collapse_btn]
                .align_y(Alignment::Center)
                .padding([0, 12]),
        )
        .width(Length::Fill)
        .height(Length::Fixed(52.0))
        .center_y(Length::Fixed(52.0))
        .into()
    };

    // Unified 6-item navigation list (zero horizontal divider lines).
    let nav_col = column![
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{2302}",
                label: SIDEBAR_NAV_LABELS[0],
                route: ViewRoute::Home,
                active: matches!(cur_route, ViewRoute::Home),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{25ce}",
                label: SIDEBAR_NAV_LABELS[1],
                route: ViewRoute::Explore,
                active: matches!(cur_route, ViewRoute::Explore | ViewRoute::Search(_)),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{25a6}",
                label: SIDEBAR_NAV_LABELS[2],
                route: ViewRoute::Library,
                active: matches!(cur_route, ViewRoute::Library),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{2665}",
                label: SIDEBAR_NAV_LABELS[3],
                route: ViewRoute::LikedSongs,
                active: matches!(cur_route, ViewRoute::LikedSongs),
                badge_count: Some(state.library.liked_ids.len()),
                tone: IconTone::Accent,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{2713}",
                label: SIDEBAR_NAV_LABELS[4],
                route: ViewRoute::Offline,
                active: matches!(cur_route, ViewRoute::Offline),
                badge_count: Some(state.library.downloaded_ids.len()),
                tone: IconTone::Success,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                glyph: "\u{25c9}",
                label: SIDEBAR_NAV_LABELS[5],
                route: ViewRoute::Podcasts,
                active: matches!(cur_route, ViewRoute::Podcasts),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
    ]
    .spacing(if compact { 6 } else { 2 })
    .padding([4, 8]);

    let mut body = Column::new().push(header).push(nav_col);

    // Scrollable user playlists list when sidebar is expanded.
    if !compact {
        let mut playlist_col = Column::new().spacing(3).padding([8, 8]);
        playlist_col = playlist_col.push(
            row![
                text("Playlists")
                    .size(11)
                    .font(INTER_SEMIBOLD)
                    .color(rgb_to_iced(tokens.outline, 1.0)),
                horizontal_space(),
                button(text("+").size(13).font(INTER_SEMIBOLD))
                    .on_press(Message::OpenCreatePlaylistModal)
                    .padding([2, 7])
                    .style(move |_, status| ghost_button_style(tokens, false, 7.0, status)),
            ]
            .padding([4, 10])
            .align_y(Alignment::Center),
        );

        for pl in &state.library.playlists {
            let is_active =
                matches!(cur_route, ViewRoute::Collection(active_id) if active_id == &pl.id);
            let pl_id = pl.id.clone();
            let sub_text = if !pl.subtitle.is_empty() {
                pl.subtitle.clone()
            } else if !pl.tracks.is_empty() {
                format!("{} tracks", pl.tracks.len())
            } else {
                "Playlist".to_owned()
            };
            let row_item = row![
                cover_art(
                    state,
                    pl.cover_url.as_deref(),
                    pl.cover_samples(),
                    32.0,
                    32.0,
                    6.0,
                ),
                column![
                    text(pl.title.clone())
                        .size(12.5)
                        .font(if is_active {
                            INTER_SEMIBOLD
                        } else {
                            INTER_MEDIUM
                        })
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                    text(sub_text)
                        .size(11)
                        .color(rgb_to_iced(tokens.on_surface_variant, 0.85)),
                ]
                .spacing(1),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            playlist_col = playlist_col.push(
                button(row_item)
                    .on_press(Message::Navigate(ViewRoute::Collection(pl_id)))
                    .width(Length::Fill)
                    .padding([5, 8])
                    .style(move |_, status| ghost_button_style(tokens, is_active, 9.0, status)),
            );
        }

        body = body.push(Space::with_height(4)).push(
            scrollable(playlist_col)
                .width(Length::Fill)
                .height(Length::Fill),
        );
    } else {
        body = body.push(Space::with_height(Length::Fill));
    }

    let sidebar_box = container(body)
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.v3_sidebar_bg, 1.0))),
            ..container::Style::default()
        });

    let resize_rail = mouse_area(
        container(Space::with_width(4.0))
            .width(Length::Fixed(4.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(if state.sidebar_resizing {
                    rgb_to_iced(tokens.primary, 0.55)
                } else {
                    tokens.v3_sidebar_border.to_iced()
                })),
                border: Border {
                    width: 0.0,
                    radius: 0.0.into(),
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
    )
    .on_press(Message::SidebarResizeStart)
    .interaction(iced::mouse::Interaction::ResizingHorizontally);

    row![sidebar_box, resize_rail].height(Length::Fill).into()
}
