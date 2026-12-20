//! Frameless Desktop TopBar with Back/Forward navigation, `Search… (Ctrl K)` pill, Listen Together
//! E2E popover trigger, Settings button, real verified Account avatar/initials & plan badge, and
//! custom window controls (zero hardcoded initials, zero app brand text).

use iced::widget::{
    button, column, container, horizontal_space, image as iced_image, mouse_area, row, text,
    text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use seaowcore::sync::SubscriptionPlan;

use super::widgets::{
    floating_dock_style, ghost_button_style, primary_cta_button_style, search_input_style,
    INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD,
};
use crate::state::navigation::SettingsSection;
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

pub const SEARCH_PLACEHOLDER: &str = "Search\u{2026} (Ctrl K)";
pub const TOPBAR_LISTEN_TOGETHER_LABEL: &str = "Listen Together";

/// Returns the deterministic widget ID used to focus the Search pill on `Ctrl+K`.
pub fn search_input_id() -> text_input::Id {
    text_input::Id::new("desktop_topbar_search_input")
}

/// Renders custom frameless window controls (`—`, `□`, `×`) shared by TopBar and Sanctuary header.
pub fn frameless_window_controls<'a>(
    ink_rgb: [u8; 3],
    muted_rgb: [u8; 3],
    danger_rgb: [u8; 3],
    maximized: bool,
) -> Element<'a, Message> {
    let win_btn = |glyph: &'static str, msg: Message, is_close: bool| {
        button(
            container(text(glyph).size(13).font(INTER_MEDIUM))
                .center_x(Length::Fixed(34.0))
                .center_y(Length::Fixed(28.0)),
        )
        .on_press(msg)
        .padding(0)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if hovered && is_close {
                Some(Background::Color(rgb_to_iced(danger_rgb, 0.92)))
            } else if hovered {
                Some(Background::Color(rgb_to_iced(ink_rgb, 0.09)))
            } else {
                None
            };
            let fg = if hovered && is_close {
                Color::WHITE
            } else if hovered {
                rgb_to_iced(ink_rgb, 1.0)
            } else {
                rgb_to_iced(muted_rgb, 1.0)
            };
            button::Style {
                background: bg,
                text_color: fg,
                border: Border {
                    radius: 7.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..button::Style::default()
            }
        })
    };

    let max_glyph = if maximized { "\u{2750}" } else { "\u{25a1}" };
    row![
        win_btn("\u{2014}", Message::WindowMinimize, false),
        win_btn(max_glyph, Message::WindowToggleMaximize, false),
        win_btn("\u{00d7}", Message::WindowClose, true),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

/// Renders the 52px frameless TopBar (zero app name text).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let back_btn = {
        let b = button(text("\u{2039}").size(18).font(INTER_SEMIBOLD))
            .padding([4, 10])
            .style(move |_, status| ghost_button_style(tokens, false, 9.0, status));
        if state.nav.can_go_back() {
            b.on_press(Message::NavigateBack)
        } else {
            b
        }
    };

    let fwd_btn = {
        let b = button(text("\u{203a}").size(18).font(INTER_SEMIBOLD))
            .padding([4, 10])
            .style(move |_, status| ghost_button_style(tokens, false, 9.0, status));
        if state.nav.can_go_forward() {
            b.on_press(Message::NavigateForward)
        } else {
            b
        }
    };

    let search_field = text_input(SEARCH_PLACEHOLDER, &state.search_query)
        .id(search_input_id())
        .on_input(Message::SearchInputChanged)
        .on_submit(Message::SubmitSearch)
        .size(13)
        .font(INTER_MEDIUM)
        .padding([8, 14])
        .width(Length::Fixed(320.0))
        .style(move |_, status| search_input_style(tokens, status));

    let mut search_cluster = row![search_field].spacing(6).align_y(Alignment::Center);
    if !state.search_query.is_empty() {
        search_cluster = search_cluster.push(
            button(text("\u{00d7}").size(14))
                .on_press(Message::ClearSearch)
                .padding([5, 9])
                .style(move |_, status| ghost_button_style(tokens, false, 12.0, status)),
        );
    }

    let drag_spacer_left = mouse_area(
        container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fixed(52.0)),
    )
    .on_press(Message::WindowDragStart);

    let drag_spacer_right = mouse_area(
        container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fixed(52.0)),
    )
    .on_press(Message::WindowDragStart);

    let lt_active =
        state.listen_together.popover_open || state.listen_together.room_code.is_some();
    let listen_together_btn = button(
        row![
            text("\u{25ce}").size(13),
            text(TOPBAR_LISTEN_TOGETHER_LABEL)
                .size(12)
                .font(INTER_MEDIUM),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleListenTogetherPopover)
    .padding([6, 11])
    .style(move |_, status| ghost_button_style(tokens, lt_active, 16.0, status));

    let mini_player_btn = button(text("\u{29c9}").size(14).font(INTER_SEMIBOLD))
        .on_press(Message::ToggleMiniPlayer)
        .padding([6, 9])
        .style(move |_, status| {
            ghost_button_style(
                tokens,
                state.os_runtime.window_modes.mode.is_mini(),
                10.0,
                status,
            )
        });

    let settings_btn = button(text("\u{2699}").size(16))
        .on_press(Message::OpenSettings(SettingsSection::Appearance))
        .padding([6, 10])
        .style(move |_, status| {
            ghost_button_style(tokens, state.settings_modal.is_some(), 10.0, status)
        });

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
                radius: 14.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..container::Style::default()
        })
        .into()
    } else {
        let glyph = if !state.account_initials.is_empty() {
            state.account_initials.clone()
        } else {
            "\u{25cb}".to_owned()
        };
        container(
            text(glyph)
                .size(11.5)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_primary, 1.0)),
        )
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .center_x(Length::Fixed(28.0))
        .center_y(Length::Fixed(28.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.primary, 0.90))),
            border: Border {
                radius: 14.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..container::Style::default()
        })
        .into()
    };

    let plan_tag = match state.auth.plan {
        SubscriptionPlan::Premium => Some("Premium"),
        SubscriptionPlan::Free => Some("Free"),
        SubscriptionPlan::Unknown => None,
    };

    let mut account_row = row![avatar_visual].spacing(7).align_y(Alignment::Center);
    if !state.auth.full_name.trim().is_empty() {
        account_row = account_row.push(
            text(state.auth.full_name.clone())
                .size(12)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 0.92)),
        );
    }
    if let Some(badge) = plan_tag {
        account_row = account_row.push(
            container(
                text(badge)
                    .size(10)
                    .font(INTER_SEMIBOLD)
                    .color(rgb_to_iced(
                        if state.auth.plan == SubscriptionPlan::Premium {
                            tokens.success
                        } else {
                            tokens.on_surface_variant
                        },
                        1.0,
                    )),
            )
            .padding([2, 6])
            .style(move |_| container::Style {
                background: Some(Background::Color(if state.auth.plan == SubscriptionPlan::Premium {
                    tokens.success_soft.to_iced()
                } else {
                    tokens.v3_pill_bg.to_iced()
                })),
                border: Border {
                    radius: 8.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
        );
    }

    let account_btn = button(account_row)
        .on_press(Message::OpenSettings(SettingsSection::Connections))
        .padding([3, 7])
        .style(move |_, status| ghost_button_style(tokens, false, 16.0, status));

    let win_controls = frameless_window_controls(
        tokens.on_surface,
        tokens.on_surface_variant,
        tokens.error,
        state.window_maximized,
    );

    container(
        row![
            row![back_btn, fwd_btn].spacing(4).align_y(Alignment::Center),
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
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .padding([0, 14])
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(52.0))
    .center_y(Length::Fixed(52.0))
    .into()
}

/// Renders the Listen Together E2E (`AES-256-GCM`) popover card anchored below TopBar.
pub fn listen_together_popover<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let body: Element<'a, Message> = if let Some(code) = &state.listen_together.room_code {
        let seq = state
            .network
            .active_together_room()
            .map(|r| r.session.outgoing_seq())
            .unwrap_or(1);
        let relay_status = if state.listen_together.ws_connected {
            "Live E2E Relay Connected"
        } else {
            "Connecting E2E Relay\u{2026}"
        };
        column![
            text("Active E2E Room")
                .size(13)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(format!(
                "Code: {code} \u{2022} {} listener(s)",
                state.listen_together.peers_connected
            ))
            .size(12)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            text(format!(
                "{relay_status} \u{2022} AES-256-GCM \u{2022} seq #{seq}"
            ))
            .size(11)
            .color(rgb_to_iced(tokens.success, 1.0)),
            button(text("Leave Session").size(12).font(INTER_SEMIBOLD))
                .on_press(Message::LeaveListenTogetherRoom)
                .padding([7, 14])
                .style(move |_, status| ghost_button_style(tokens, true, 10.0, status)),
        ]
        .spacing(8)
        .into()
    } else {
        let join_input = text_input(
            "Room code (XXXX-XXXXX)",
            &state.listen_together.join_code_input,
        )
        .on_input(Message::JoinListenTogetherInputChanged)
        .on_submit(Message::JoinListenTogetherRoom)
        .size(12)
        .font(INTER_MEDIUM)
        .padding([7, 11])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

        let join_btn = button(text("Join").size(12).font(INTER_SEMIBOLD))
            .on_press(Message::JoinListenTogetherRoom)
            .padding([7, 12])
            .style(move |_, status| ghost_button_style(tokens, true, 10.0, status));

        column![
            text(TOPBAR_LISTEN_TOGETHER_LABEL)
                .size(14)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text("Synchronize playback in real time inside an E2E AES-256-GCM encrypted room.")
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            button(text("Start Private Session").size(12).font(INTER_SEMIBOLD))
                .on_press(Message::StartListenTogetherRoom)
                .padding([8, 14])
                .style(move |_, status| primary_cta_button_style(tokens, 10.0, status)),
            row![join_input, join_btn]
                .spacing(6)
                .align_y(Alignment::Center),
        ]
        .spacing(10)
        .into()
    };

    container(body)
        .width(Length::Fixed(308.0))
        .padding(16)
        .style(move |_| floating_dock_style(tokens, 16.0))
        .into()
}
