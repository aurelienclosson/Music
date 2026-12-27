//! Account & About panes for the Desktop Settings Modal (`src/ui/settings_panes.rs`).
//!
//! `about_pane` is the sole surface in the application displaying `"Seaow Music"` brand text,
//! paired with a plain-language update status and a single "Update and restart" action.

use iced::widget::{button, column, container, row, text, text_input, Column, Row};
use iced::{Alignment, Element, Length};
use engine::sync::SubscriptionPlan;

use super::icons::{icon_rgb, Icon};
use super::onboarding::connect_pairing_card;
use super::settings::section_heading;
use super::widgets::{
    m3_card_style, m3_filled_button_style, m3_filter_chip_style, m3_icon_button_style,
    m3_outlined_button_style, m3_switch_row, m3_text_button_style, m3_tonal_button_style,
    search_input_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD,
};
use crate::state::{AppState, Message, UpdateStatus};
use crate::theme::rgb_to_iced;

pub const ABOUT_BRAND_TITLE: &str = "Seaow Music";

pub(super) fn connections_pane<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let ob = &state.onboarding;
    let local_active = matches!(
        state.network.active_output(),
        engine::connect::ActiveOutputTarget::Local
    );

    let mut device_row = Row::new().spacing(8);
    let local_label = tr.conn_local.to_owned();
    let local_content: Element<'a, Message> = if local_active {
        row![
            icon_rgb(Icon::Check, 12.0, tokens.on_secondary_container),
            text(local_label).size(12).font(GOOGLE_SANS_BOLD),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into()
    } else {
        text(local_label).size(12).font(GOOGLE_SANS_MEDIUM).into()
    };
    device_row = device_row.push(
        button(local_content)
            .on_press(Message::SelectConnectOutput(None))
            .padding([6, 12])
            .style(move |_, status| m3_filter_chip_style(tokens, local_active, status)),
    );
    for peer in state.network.paired_peers() {
        let pid = peer.device_id.clone();
        let unlink_id = pid.clone();
        let active = matches!(
            state.network.active_output(),
            engine::connect::ActiveOutputTarget::Remote { device_id, .. } if device_id == &pid
        );
        let peer_content: Element<'a, Message> = if active {
            row![
                icon_rgb(Icon::Check, 12.0, tokens.on_secondary_container),
                text(peer.device_name.clone()).size(12).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(peer.device_name.clone())
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .into()
        };
        device_row = device_row.push(
            row![
                button(peer_content)
                    .on_press(Message::SelectConnectOutput(Some(pid)))
                    .padding([6, 12])
                    .style(move |_, status| m3_filter_chip_style(tokens, active, status)),
                button(icon_rgb(Icon::Close, 11.0, tokens.on_surface_variant))
                    .on_press(Message::ConnectUnlinkDevice(unlink_id))
                    .padding([6, 7])
                    .style(move |_, status| m3_icon_button_style(tokens, false, status)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        );
    }

    let plan_label = match state.auth.plan {
        SubscriptionPlan::Premium => tr.conn_plan_premium,
        SubscriptionPlan::Free => tr.conn_plan_free,
        SubscriptionPlan::Unknown => tr.conn_plan_verified,
    };

    let (account_name, account_plan) = if state.is_signed_in() {
        (state.auth.full_name.clone(), plan_label)
    } else {
        (tr.conn_signed_out.to_owned(), "")
    };

    let switch_btn: Element<'a, Message> = if ob.google_auth_in_progress {
        row![
            container(
                row![
                    icon_rgb(Icon::Refresh, 13.0, tokens.on_primary),
                    text(tr.onboarding_google_busy).size(11.5).font(GOOGLE_SANS_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(tokens.primary, 0.88))),
                text_color: Some(rgb_to_iced(tokens.on_primary, 1.0)),
                border: iced::Border {
                    radius: super::widgets::M3_SHAPE_FULL.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }),
            button(text(tr.common_cancel).size(11.5).font(GOOGLE_SANS_MEDIUM))
                .on_press(Message::CancelGoogleSignIn)
                .padding([7, 12])
                .style(move |_, status| m3_outlined_button_style(tokens, status)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        let label = if state.is_signed_in() {
            tr.account_switch
        } else {
            tr.onboarding_google_cta
        };
        let mut b = button(
            row![
                icon_rgb(Icon::User, 13.0, tokens.on_secondary_container),
                text(label).size(11.5).font(GOOGLE_SANS_SEMIBOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .style(move |_, status| m3_tonal_button_style(tokens, status));
        if !ob.auth_busy {
            b = b.on_press(Message::StartGoogleSignIn);
        }
        b.into()
    };

    let mut actions = row![switch_btn].spacing(8).align_y(Alignment::Center);
    if state.is_signed_in() {
        actions = actions.push(
            button(text(tr.conn_sign_out).size(11.5).font(GOOGLE_SANS_SEMIBOLD))
                .on_press(Message::SignOutAccount)
                .padding([7, 14])
                .style(move |_, status| m3_outlined_button_style(tokens, status)),
        );
    }

    let mut account_card_col = column![
        text(account_name)
            .size(14)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
    ]
    .spacing(8);
    if !account_plan.is_empty() {
        account_card_col = account_card_col.push(
            text(account_plan)
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    }
    account_card_col = account_card_col.push(actions);

    if let Some(err) = &ob.auth_error {
        account_card_col = account_card_col.push(
            text(err.clone())
                .size(11.5)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }

    let mut col = column![
        section_heading(state, tr.sec_connections, tr.conn_sub),
        container(account_card_col)
            .padding(16)
            .width(Length::Fill)
            .style(move |_| m3_card_style(tokens, false)),
    ]
    .spacing(12);

    col = col
        .push(
            text(tr.conn_active_output)
                .size(12.5)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        )
        .push(device_row.wrap())
        .push(
            container(connect_pairing_card(state))
                .padding(16)
                .width(Length::Fill)
                .style(move |_| m3_card_style(tokens, false)),
        )
        .push(m3_switch_row(
            tokens,
            tr.conn_discord,
            state.settings.discord_presence,
            Message::ToggleDiscordPresence,
        ));

    if state.lastfm_available() {
        col = col.push(lastfm_card(state));
    }

    if state.is_signed_in() {
        let mut reset_col = Column::new().spacing(4).push(
            button(
                text(tr.account_reset_reco)
                    .size(11.5)
                    .font(GOOGLE_SANS_MEDIUM)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            )
            .on_press(Message::ResetRecommendations)
            .padding([6, 10])
            .style(move |_, status| m3_text_button_style(tokens, status)),
        );
        if state.settings_ui.reco_reset_done {
            reset_col = reset_col.push(
                text(tr.account_reset_done)
                    .size(11.5)
                    .color(rgb_to_iced(tokens.success, 1.0)),
            );
        }
        col = col.push(reset_col);
    }

    col.into()
}

/// Last.fm card: plain sign-in form, or "Signed in as …" with a scrobbling switch.
fn lastfm_card<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let ui = &state.settings_ui;

    let content: Element<'a, Message> = match state.lastfm_connected_username() {
        Some(name) => column![
            m3_switch_row(
                tokens,
                tr.conn_lastfm,
                state.settings.lastfm_scrobbling,
                Message::ToggleLastFmScrobbling,
            ),
            row![
                text(format!("{} {name}", tr.lastfm_connected_as))
                    .size(12)
                    .font(GOOGLE_SANS_MEDIUM)
                    .width(Length::Fill)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                button(text(tr.lastfm_sign_out).size(11.5).font(GOOGLE_SANS_SEMIBOLD))
                    .on_press(Message::LastFmSignOut)
                    .padding([6, 12])
                    .style(move |_, status| m3_outlined_button_style(tokens, status)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10)
        .into(),
        None => {
            let ready = !ui.lastfm_busy
                && !ui.lastfm_username.trim().is_empty()
                && !ui.lastfm_password.is_empty();
            let label = if ui.lastfm_busy {
                tr.lastfm_signing_in
            } else {
                tr.lastfm_sign_in
            };
            let mut sign_in = button(text(label).size(12).font(GOOGLE_SANS_BOLD))
                .padding([8, 18])
                .style(move |_, status| m3_filled_button_style(tokens, status));
            if ready {
                sign_in = sign_in.on_press(Message::LastFmSignIn);
            }
            let mut col = column![
                text(tr.conn_lastfm)
                    .size(13)
                    .font(GOOGLE_SANS_SEMIBOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text_input(tr.lastfm_username, &ui.lastfm_username)
                    .on_input(Message::LastFmUsernameChanged)
                    .size(13)
                    .padding([8, 14])
                    .style(move |_, status| search_input_style(tokens, status)),
                text_input(tr.lastfm_password, &ui.lastfm_password)
                    .on_input(Message::LastFmPasswordChanged)
                    .on_submit(Message::LastFmSignIn)
                    .secure(true)
                    .size(13)
                    .padding([8, 14])
                    .style(move |_, status| search_input_style(tokens, status)),
                sign_in,
            ]
            .spacing(8);
            if ui.lastfm_error {
                col = col.push(
                    text(tr.lastfm_error)
                        .size(11.5)
                        .font(GOOGLE_SANS_MEDIUM)
                        .color(rgb_to_iced(tokens.error, 1.0)),
                );
            }
            col.into()
        }
    };

    container(content)
        .padding(16)
        .width(Length::Fill)
        .style(move |_| m3_card_style(tokens, false))
        .into()
}

pub(super) fn about_pane<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let staged = state.os_runtime.verified_shadow_binary.is_some();

    // (status line, show "Update and restart", show "Retry")
    let (status_text, can_install_restart, show_retry) = match &state.update_status {
        UpdateStatus::Idle => (String::new(), staged, false),
        UpdateStatus::Checking => (tr.about_update_checking.to_owned(), false, false),
        UpdateStatus::UpToDate { .. } => (format!("{}.", tr.about_up_to_date), false, false),
        UpdateStatus::Available {
            version,
            staged_ready,
            ..
        } => {
            if *staged_ready || staged {
                (
                    format!("{} \u{2022} {version}", tr.about_update_available),
                    true,
                    false,
                )
            } else {
                (
                    format!("{} \u{2022} {version}", tr.about_update_available),
                    false,
                    true,
                )
            }
        }
        UpdateStatus::OfflineVerified { .. } => {
            (format!("{}.", tr.about_update_error), staged, !staged)
        }
        UpdateStatus::Error(_) => (format!("{}.", tr.about_update_error), false, true),
    };

    let mut update_row = Row::new().spacing(10).align_y(Alignment::Center);
    if can_install_restart {
        update_row = update_row.push(
            button(
                row![
                    icon_rgb(Icon::Refresh, 13.5, tokens.on_primary),
                    text(tr.about_install_restart).size(12.5).font(GOOGLE_SANS_BOLD),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::InstallAndRestartUpdate)
            .padding([9, 18])
            .style(move |_, status| m3_filled_button_style(tokens, status)),
        );
    } else {
        let checking = matches!(state.update_status, UpdateStatus::Checking);
        let label = if show_retry {
            tr.about_retry
        } else {
            tr.about_check_updates
        };
        let mut b = button(text(label).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
            .padding([9, 18])
            .style(move |_, status| m3_tonal_button_style(tokens, status));
        if !checking {
            b = b.on_press(Message::CheckForUpdates);
        }
        update_row = update_row.push(b);
    }

    let selected_channel =
        crate::storage::ReleaseChannel::from_user_channel(&state.settings.update_channel);
    let (emblem_bg, emblem_center, emblem_outer) = match selected_channel {
        crate::storage::ReleaseChannel::Beta | crate::storage::ReleaseChannel::Ptb => (
            [0xF6, 0xEC, 0xE2],
            [0xB5, 0x5D, 0x2B],
            [0x2B, 0x21, 0x1C],
        ),
        crate::storage::ReleaseChannel::Nightly | crate::storage::ReleaseChannel::Canary => (
            [0x11, 0x16, 0x22],
            [0x8F, 0xB8, 0xFF],
            [0xE6, 0xEE, 0xFF],
        ),
        crate::storage::ReleaseChannel::Release => (
            [0x1E, 0x17, 0x14],
            [0xE3, 0x9B, 0x6D],
            [0xF5, 0xEA, 0xE0],
        ),
    };

    let channel_emblem = container(
        row![
            container(iced::widget::Space::new(2.5, 8.0)).style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(emblem_outer, 1.0))),
                border: iced::Border { radius: 2.0.into(), ..iced::Border::default() },
                ..container::Style::default()
            }),
            container(iced::widget::Space::new(2.5, 14.0)).style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(emblem_outer, 1.0))),
                border: iced::Border { radius: 2.0.into(), ..iced::Border::default() },
                ..container::Style::default()
            }),
            container(iced::widget::Space::new(2.8, 20.0)).style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(emblem_center, 1.0))),
                border: iced::Border { radius: 2.0.into(), ..iced::Border::default() },
                ..container::Style::default()
            }),
            container(iced::widget::Space::new(2.5, 14.0)).style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(emblem_outer, 1.0))),
                border: iced::Border { radius: 2.0.into(), ..iced::Border::default() },
                ..container::Style::default()
            }),
            container(iced::widget::Space::new(2.5, 8.0)).style(move |_| container::Style {
                background: Some(iced::Background::Color(rgb_to_iced(emblem_outer, 1.0))),
                border: iced::Border { radius: 2.0.into(), ..iced::Border::default() },
                ..container::Style::default()
            }),
        ]
        .spacing(2.5)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(38.0))
    .center_x(Length::Fixed(38.0))
    .center_y(Length::Fixed(38.0))
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(rgb_to_iced(emblem_bg, 1.0))),
        border: iced::Border {
            radius: 10.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    });

    let mut channel_row = Row::new().spacing(8).align_y(Alignment::Center);
    for (ch, label) in [
        (crate::storage::ReleaseChannel::Release, "Production"),
        (crate::storage::ReleaseChannel::Beta, "Beta"),
        (crate::storage::ReleaseChannel::Nightly, "Nightly"),
    ] {
        let active = selected_channel.canonical_slug() == ch.canonical_slug();
        let chip_label: Element<'a, Message> = if active {
            row![
                icon_rgb(Icon::Check, 12.0, tokens.on_secondary_container),
                text(label).size(12).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(label).size(12).font(GOOGLE_SANS_MEDIUM).into()
        };
        channel_row = channel_row.push(
            button(chip_label)
                .on_press(Message::SelectUpdateChannel(ch))
                .padding([6, 14])
                .style(move |_, status| m3_filter_chip_style(tokens, active, status)),
        );
    }

    let mut col = column![
        // Sole place in the application showing `"Seaow Music"` brand text.
        row![
            channel_emblem,
            column![
                text(ABOUT_BRAND_TITLE)
                    .size(22)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .size(13)
                    .font(GOOGLE_SANS_MEDIUM)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        column![
            text(tr.about_channel_label)
                .size(12)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            channel_row,
        ]
        .spacing(6),
    ]
    .spacing(12);
    if !status_text.is_empty() {
        col = col.push(
            text(status_text)
                .size(12.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        );
    }
    col.push(update_row)
        .push(
            text("\u{00a9} 2026 Seaow")
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 0.8)),
        )
        .into()
}
