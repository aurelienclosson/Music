//! Resizable Desktop left Sidebar with Canvas-drawn waveform emblem badge (zero app name text),
//! unified navigation list, live GPU-artwork playlist list + New Playlist button, Devices shortcut,
//! and interactive vertical resize rail (`src/ui/sidebar.rs`).

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, text, Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
#[cfg(test)]
use super::i18n::UiStrings;
use super::icons::{icon, Icon};
use super::widgets::{
    m3_icon_button_style, m3_nav_item_style, waveform_emblem, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD,
    M3_SHAPE_SM,
};
use crate::state::navigation::{SettingsSection, ViewRoute};
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

/// Returns all visible sidebar navigation labels for automated brand/invariant verification.
#[cfg(test)]
pub fn sidebar_visible_labels(tr: &UiStrings) -> Vec<&'static str> {
    vec![
        tr.nav_home,
        tr.nav_explore,
        tr.nav_library,
        tr.nav_liked,
        tr.nav_offline,
        tr.nav_podcasts,
        tr.sidebar_playlists,
        tr.nav_devices,
    ]
}

#[derive(Clone, Copy)]
enum IconTone {
    Neutral,
    Accent,
    Success,
}

struct NavItemSpec {
    icon_kind: Icon,
    label: &'static str,
    msg: Message,
    active: bool,
    badge_count: Option<usize>,
    tone: IconTone,
}

fn nav_entry<'a>(state: &AppState, spec: NavItemSpec) -> Element<'a, Message> {
    let tokens = state.tokens();
    let compact = state.sidebar_compact;
    let active = spec.active;

    let icon_color = if active {
        rgb_to_iced(tokens.on_secondary_container, 1.0)
    } else {
        match spec.tone {
            IconTone::Success => rgb_to_iced(tokens.success, 1.0),
            IconTone::Accent => rgb_to_iced(tokens.primary, 1.0),
            IconTone::Neutral => rgb_to_iced(tokens.on_surface_variant, 1.0),
        }
    };

    let content: Element<'a, Message> = if compact {
        container(icon(spec.icon_kind, 17.5, icon_color))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    } else {
        let label_font = if active { GOOGLE_SANS_SEMIBOLD } else { GOOGLE_SANS_MEDIUM };
        let label_color = if active {
            rgb_to_iced(tokens.on_secondary_container, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };
        let mut r = row![
            container(icon(spec.icon_kind, 16.0, icon_color))
                .width(Length::Fixed(20.0))
                .center_x(Length::Fixed(20.0)),
            text(spec.label).size(13).font(label_font).color(label_color),
            horizontal_space(),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if let Some(count) = spec.badge_count.filter(|c| *c > 0) {
            let badge_color = if active {
                rgb_to_iced(tokens.on_secondary_container, 0.90)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 0.85)
            };
            r = r.push(text(format!("{count}")).size(11.5).font(GOOGLE_SANS_MEDIUM).color(badge_color));
        }
        r.into()
    };

    let btn_height = if compact { 40.0 } else { 38.0 };
    button(content)
        .on_press(spec.msg)
        .width(Length::Fill)
        .height(Length::Fixed(btn_height))
        .padding(if compact { [6, 6] } else { [7, 14] })
        .style(move |_, status| m3_nav_item_style(tokens, active, status))
        .into()
}

/// Renders the Material 3 Espresso Navigation Rail / Drawer and interactive resize rail.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let compact = state.sidebar_compact;
    let width = f32::from(state.effective_sidebar_width());
    let cur_route = state.nav.current();

    // Header (52px): pictogram waveform emblem ONLY (zero "Seaow" or "Seaow Music" text).
    let emblem_btn = button(waveform_emblem(tokens, 28.0))
        .on_press(if compact {
            Message::ToggleSidebarCollapse
        } else {
            Message::Navigate(ViewRoute::Home)
        })
        .padding(3)
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let header: Element<'a, Message> = if compact {
        container(emblem_btn)
            .width(Length::Fill)
            .height(Length::Fixed(52.0))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(52.0))
            .into()
    } else {
        let collapse_btn = button(icon(
            Icon::SidebarToggle,
            16.0,
            rgb_to_iced(tokens.on_surface_variant, 1.0),
        ))
        .on_press(Message::ToggleSidebarCollapse)
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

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

    // Unified navigation list (zero horizontal divider lines).
    let nav_col = column![
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::Home,
                label: tr.nav_home,
                msg: Message::Navigate(ViewRoute::Home),
                active: matches!(cur_route, ViewRoute::Home),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::Explore,
                label: tr.nav_explore,
                msg: Message::Navigate(ViewRoute::Explore),
                active: matches!(cur_route, ViewRoute::Explore | ViewRoute::Search(_)),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::Library,
                label: tr.nav_library,
                msg: Message::Navigate(ViewRoute::Library),
                active: matches!(cur_route, ViewRoute::Library),
                badge_count: None,
                tone: IconTone::Neutral,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::HeartFilled,
                label: tr.nav_liked,
                msg: Message::Navigate(ViewRoute::LikedSongs),
                active: matches!(cur_route, ViewRoute::LikedSongs),
                badge_count: Some(state.library.liked_ids.len()),
                tone: IconTone::Accent,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::Download,
                label: tr.nav_offline,
                msg: Message::Navigate(ViewRoute::Offline),
                active: matches!(cur_route, ViewRoute::Offline),
                badge_count: Some(state.library.downloaded_ids.len()),
                tone: IconTone::Success,
            },
        ),
        nav_entry(
            state,
            NavItemSpec {
                icon_kind: Icon::Podcasts,
                label: tr.nav_podcasts,
                msg: Message::Navigate(ViewRoute::Podcasts),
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
                text(tr.sidebar_playlists)
                    .size(11)
                    .font(GOOGLE_SANS_SEMIBOLD)
                    .color(rgb_to_iced(tokens.outline, 1.0)),
                horizontal_space(),
                button(icon(
                    Icon::Plus,
                    13.0,
                    rgb_to_iced(tokens.on_surface_variant, 1.0),
                ))
                .on_press(Message::OpenCreatePlaylistModal)
                .padding([5, 6])
                .style(move |_, status| m3_icon_button_style(tokens, false, status)),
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
                let unit = if pl.tracks.len() == 1 {
                    tr.track_count_singular
                } else {
                    tr.track_count_plural
                };
                format!("{} {unit}", pl.tracks.len())
            } else {
                tr.sidebar_playlist_fallback.to_owned()
            };
            let title_color = if is_active {
                rgb_to_iced(tokens.on_secondary_container, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface, 1.0)
            };
            let sub_color = if is_active {
                rgb_to_iced(tokens.on_secondary_container, 0.85)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 0.85)
            };
            let row_item = row![
                cover_art(
                    state,
                    pl.cover_url.as_deref(),
                    pl.cover_samples(),
                    32.0,
                    32.0,
                    M3_SHAPE_SM,
                ),
                column![
                    text(pl.title.clone())
                        .size(12.5)
                        .font(if is_active {
                            GOOGLE_SANS_SEMIBOLD
                        } else {
                            GOOGLE_SANS_MEDIUM
                        })
                        .color(title_color),
                    text(sub_text).size(11).color(sub_color),
                ]
                .spacing(1),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            playlist_col = playlist_col.push(
                button(row_item)
                    .on_press(Message::Navigate(ViewRoute::Collection(pl_id)))
                    .width(Length::Fill)
                    .padding([5, 10])
                    .style(move |_, status| m3_nav_item_style(tokens, is_active, status)),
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

    // Compact footer shortcut to multi-device Connect panel.
    let devices_footer = container(nav_entry(
        state,
        NavItemSpec {
            icon_kind: Icon::Devices,
            label: tr.nav_devices,
            msg: Message::OpenSettings(SettingsSection::Connections),
            active: state.settings_modal == Some(SettingsSection::Connections),
            badge_count: (!state.network.paired_peers().is_empty())
                .then_some(state.network.paired_peers().len()),
            tone: IconTone::Neutral,
        },
    ))
    .padding([6, 8]);
    body = body.push(devices_footer);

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
