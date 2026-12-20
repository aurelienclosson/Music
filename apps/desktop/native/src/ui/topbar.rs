//! Frameless Desktop TopBar with Back/Forward navigation, responsive `Search… (Ctrl K)` pill,
//! Listen Together E2E popover trigger, Settings button, real verified Account avatar/initials &
//! plan badge, and custom vector window controls (zero hardcoded initials, zero app brand text).

use iced::widget::{
    button, column, container, image as iced_image, mouse_area, row, text, text_input, Space,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use seaowcore::sync::SubscriptionPlan;

use super::icons::{icon_rgb, Icon};
use super::widgets::{
    m3_dialog_style, m3_filled_button_style, m3_icon_button_style, m3_tonal_button_style,
    search_input_style, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_SM,
    M3_SHAPE_XL,
};
use crate::state::navigation::SettingsSection;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, Rgb};

/// Returns the deterministic widget ID used to focus the Search pill on `Ctrl+K`.
pub fn search_input_id() -> text_input::Id {
    text_input::Id::new("desktop_topbar_search_input")
}

/// Renders custom frameless vector window controls (Minimize, Maximize/Restore, Close).
pub fn frameless_window_controls<'a>(
    ink_rgb: Rgb,
    muted_rgb: Rgb,
    danger_rgb: Rgb,
    maximized: bool,
) -> Element<'a, Message> {
    let win_btn = |kind: Icon, msg: Message, is_close: bool| {
        let icon_color = if is_close { ink_rgb } else { muted_rgb };
        button(
            container(icon_rgb(kind, 12.5, icon_color))
                .center_x(Length::Fixed(34.0))
                .center_y(Length::Fixed(28.0)),
        )
        .on_press(msg)
        .padding(0)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if hovered && is_close {
                Some(Background::Color(rgb_to_iced(danger_rgb, 0.24)))
            } else if hovered {
                Some(Background::Color(rgb_to_iced(ink_rgb, 0.10)))
            } else {
                None
            };
            button::Style {
                background: bg,
                text_color: rgb_to_iced(ink_rgb, 1.0),
                border: Border {
                    radius: M3_SHAPE_SM.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..button::Style::default()
            }
        })
    };

    let max_icon = if maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    row![
        win_btn(Icon::Minimize, Message::WindowMinimize, false),
        win_btn(max_icon, Message::WindowToggleMaximize, false),
        win_btn(Icon::Close, Message::WindowClose, true),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

fn compact_account_name(full_name: &str) -> String {
    let trimmed = full_name.trim();
    if trimmed.chars().count() <= 14 {
        return trimmed.to_owned();
    }
    let first = trimmed.split_whitespace().next().unwrap_or(trimmed);
    if first.chars().count() <= 14 {
        first.to_owned()
    } else {
        let mut s: String = first.chars().take(13).collect();
        s.push('\u{2026}');
        s
    }
}

/// Renders the 52px frameless Material 3 TopBar with responsive Espresso search pill.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let back_color = if state.nav.can_go_back() {
        tokens.on_surface
    } else {
        tokens.outline
    };
    let back_btn = {
        let b = button(icon_rgb(Icon::ChevronLeft, 15.0, back_color))
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status));
        if state.nav.can_go_back() {
            b.on_press(Message::NavigateBack)
        } else {
            b
        }
    };

    let fwd_color = if state.nav.can_go_forward() {
        tokens.on_surface
    } else {
        tokens.outline
    };
    let fwd_btn = {
        let b = button(icon_rgb(Icon::ChevronRight, 15.0, fwd_color))
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status));
        if state.nav.can_go_forward() {
            b.on_press(Message::NavigateForward)
        } else {
            b
        }
    };

    let search_field = text_input(tr.search_placeholder, &state.search_query)
        .id(search_input_id())
        .on_input(Message::SearchInputChanged)
        .on_submit(Message::SubmitSearch)
        .size(12.5)
        .font(INTER_MEDIUM)
        .padding([8, 14])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let mut search_row = row![
        icon_rgb(Icon::Search, 14.5, tokens.on_surface_variant),
        search_field,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if !state.search_query.is_empty() {
        search_row = search_row.push(
            button(icon_rgb(Icon::Close, 12.0, tokens.on_surface_variant))
                .on_press(Message::ClearSearch)
                .padding([6, 7])
                .style(move |_, status| m3_icon_button_style(tokens, false, status)),
        );
    }

    let search_cluster = container(search_row)
        .width(Length::FillPortion(6))
        .max_width(340.0);

    let drag_spacer_left = container(
        mouse_area(Space::with_width(Length::Fill).height(Length::Fixed(52.0)))
            .on_press(Message::WindowDragStart),
    )
    .width(Length::FillPortion(1));

    let drag_spacer_right = container(
        mouse_area(Space::with_width(Length::Fill).height(Length::Fixed(52.0)))
            .on_press(Message::WindowDragStart),
    )
    .width(Length::FillPortion(1));

    let lt_active =
        state.listen_together.popover_open || state.listen_together.room_code.is_some();
    let lt_icon_color = if lt_active {
        tokens.on_secondary_container
    } else {
        tokens.on_surface_variant
    };
    let listen_together_btn = button(
        row![
            icon_rgb(Icon::ListenTogether, 14.0, lt_icon_color),
            text(tr.listen_together)
                .size(12)
                .font(if lt_active { INTER_SEMIBOLD } else { INTER_MEDIUM }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleListenTogetherPopover)
    .padding([6, 12])
    .style(move |_, status| m3_icon_button_style(tokens, lt_active, status));

    let mini_active = state.os_runtime.window_modes.mode.is_mini();
    let mini_player_btn = button(icon_rgb(
        Icon::MiniPlayer,
        15.0,
        if mini_active {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::ToggleMiniPlayer)
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, mini_active, status));

    let settings_open = state.settings_modal.is_some();
    let settings_btn = button(icon_rgb(
        Icon::Settings,
        15.5,
        if settings_open {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::OpenSettings(SettingsSection::Appearance))
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, settings_open, status));

    // Real verified Google Account avatar (or real full_name initials; never hardcoded initials).
    let avatar_visual: Element<'a, Message> = if let Some(loaded) = state
        .auth
        .avatar_url
        .as_deref()
        .and_then(|u| state.artwork.get(u))
    {
        container(
            iced_image::Image::new(loaded.sharp.clone())
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .content_fit(ContentFit::Cover),
        )
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .clip(true)
        .style(|_| container::Style {
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..container::Style::default()
        })
        .into()
    } else {
        let inner: Element<'a, Message> = if !state.account_initials.is_empty() {
            text(state.account_initials.clone())
                .size(11.5)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_primary, 1.0))
                .into()
        } else {
            icon_rgb(Icon::User, 14.0, tokens.on_primary)
        };
        container(inner)
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .center_x(Length::Fixed(28.0))
            .center_y(Length::Fixed(28.0))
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
    };

    let plan_tag = match state.auth.plan {
        SubscriptionPlan::Premium => Some(tr.plan_premium),
        SubscriptionPlan::Free => Some(tr.plan_free),
        SubscriptionPlan::Unknown => None,
    };

    let mut account_row = row![avatar_visual].spacing(6).align_y(Alignment::Center);
    if !state.auth.full_name.trim().is_empty() {
        account_row = account_row.push(
            text(compact_account_name(&state.auth.full_name))
                .size(12)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 0.94)),
        );
    }
    if let Some(badge) = plan_tag {
        let is_premium = state.auth.plan == SubscriptionPlan::Premium;
        account_row = account_row.push(
            container(
                text(badge)
                    .size(10)
                    .font(INTER_SEMIBOLD)
                    .color(rgb_to_iced(
                        if is_premium {
                            tokens.on_tertiary_container
                        } else {
                            tokens.on_surface_variant
                        },
                        1.0,
                    )),
            )
            .padding([2, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(
                    if is_premium {
                        tokens.tertiary_container
                    } else {
                        tokens.surface_container_highest
                    },
                    1.0,
                ))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
        );
    }

    let account_btn = button(account_row)
        .on_press(Message::OpenSettings(SettingsSection::Connections))
        .padding([3, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let win_controls = frameless_window_controls(
        tokens.on_surface,
        tokens.on_surface_variant,
        tokens.error,
        state.window_maximized,
    );

    container(
        row![
            row![back_btn, fwd_btn].spacing(2).align_y(Alignment::Center),
            drag_spacer_left,
            search_cluster,
            drag_spacer_right,
            row![
                listen_together_btn,
                mini_player_btn,
                settings_btn,
                account_btn,
                win_controls,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .padding([0, 12])
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(52.0))
    .center_y(Length::Fixed(52.0))
    .into()
}

/// Renders the Listen Together E2E (`AES-256-GCM`) Material 3 popover card anchored below TopBar.
pub fn listen_together_popover<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let body: Element<'a, Message> = if let Some(code) = &state.listen_together.room_code {
        let seq = state
            .network
            .active_together_room()
            .map(|r| r.session.outgoing_seq())
            .unwrap_or(1);
        let relay_status = if state.listen_together.ws_connected {
            tr.lt_relay_connected
        } else {
            tr.lt_relay_connecting
        };
        column![
            text(tr.lt_active_room)
                .size(13.5)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!(
                "{}: {code} \u{2022} {} {}",
                tr.lt_code_prefix, state.listen_together.peers_connected, tr.lt_listeners_suffix
            ))
            .size(12)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            text(format!(
                "{relay_status} \u{2022} AES-256-GCM \u{2022} seq #{seq}"
            ))
            .size(11)
            .color(rgb_to_iced(tokens.success, 1.0)),
            button(text(tr.lt_leave).size(12).font(INTER_SEMIBOLD))
                .on_press(Message::LeaveListenTogetherRoom)
                .padding([8, 16])
                .style(move |_, status| m3_tonal_button_style(tokens, status)),
        ]
        .spacing(8)
        .into()
    } else {
        let join_input = text_input(tr.lt_join_placeholder, &state.listen_together.join_code_input)
            .on_input(Message::JoinListenTogetherInputChanged)
            .on_submit(Message::JoinListenTogetherRoom)
            .size(12)
            .font(INTER_MEDIUM)
            .padding([8, 12])
            .width(Length::Fill)
            .style(move |_, status| search_input_style(tokens, status));

        let join_btn = button(text(tr.lt_join_btn).size(12).font(INTER_SEMIBOLD))
            .on_press(Message::JoinListenTogetherRoom)
            .padding([8, 14])
            .style(move |_, status| m3_tonal_button_style(tokens, status));

        column![
            text(tr.listen_together)
                .size(14.5)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(tr.lt_desc)
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            button(text(tr.lt_start_session).size(12).font(INTER_SEMIBOLD))
                .on_press(Message::StartListenTogetherRoom)
                .padding([9, 16])
                .style(move |_, status| m3_filled_button_style(tokens, status)),
            row![join_input, join_btn]
                .spacing(6)
                .align_y(Alignment::Center),
        ]
        .spacing(10)
        .into()
    };

    container(body)
        .width(Length::Fixed(312.0))
        .padding(18)
        .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL))
        .into()
}
