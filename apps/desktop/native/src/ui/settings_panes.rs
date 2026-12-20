//! Connections & About panes for the Desktop Settings Modal (`src/ui/settings_panes.rs`).
//!
//! `about_pane` is the sole surface in the application displaying `"Seaow Music"` brand text,
//! paired with update checking and Minisign-verified `"Install & Restart"`.

use iced::widget::{button, column, container, horizontal_space, row, text, text_input, Row};
use iced::{Alignment, Element, Length};
use seaowcore::sync::SubscriptionPlan;

use super::icons::{icon_rgb, Icon};
use super::onboarding::{browser_cookie_form, connect_pairing_card};
use super::settings::section_heading;
use super::widgets::{
    m3_card_style, m3_filled_button_style, m3_filter_chip_style, m3_icon_button_style,
    m3_outlined_button_style, m3_switch_row, m3_tonal_button_style, search_input_style, GOOGLE_SANS_BOLD,
    GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD,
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
        seaowcore::connect::ActiveOutputTarget::Local
    );

    let mut device_row = Row::new().spacing(8);
    let local_label = format!("{} ({})", tr.conn_local, state.network.local_device_name());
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
            seaowcore::connect::ActiveOutputTarget::Remote { device_id, .. } if device_id == &pid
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

    let account_summary = if state.is_signed_in() {
        let handle = state
            .auth
            .handle
            .as_deref()
            .map(|h| format!(" ({h})"))
            .unwrap_or_default();
        format!(
            "{}{handle} \u{2022} {plan_label} \u{2022} #{}",
            state.auth.full_name, state.auth.session_epoch
        )
    } else {
        format!("{} (#{})", tr.conn_signed_out, state.auth.session_epoch)
    };

    let room_summary = match state.network.active_together_room() {
        Some(room) => format!(
            "{} {} ({})",
            tr.conn_lt_active, room.canonical_code, room.relay_server
        ),
        None => tr.conn_lt_idle.to_owned(),
    };

    let google_btn: Element<'a, Message> = if ob.google_auth_in_progress {
        row![
            button(
                row![
                    icon_rgb(Icon::Refresh, 13.0, tokens.on_primary),
                    text(tr.onboarding_google_busy).size(11.5).font(GOOGLE_SANS_BOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(move |_, status| m3_filled_button_style(tokens, status)),
            button(text(tr.common_cancel).size(11.5).font(GOOGLE_SANS_MEDIUM))
                .on_press(Message::CancelGoogleSignIn)
                .padding([7, 12])
                .style(move |_, status| m3_outlined_button_style(tokens, status)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        let mut b = button(
            row![
                icon_rgb(Icon::User, 13.0, tokens.on_primary),
                text(tr.onboarding_google_cta).size(11.5).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .style(move |_, status| m3_filled_button_style(tokens, status));
        if !ob.auth_busy {
            b = b.on_press(Message::StartGoogleSignIn);
        }
        b.into()
    };

    let mut account_card_col = column![
        row![
            text(account_summary)
                .size(12.5)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            horizontal_space(),
        ],
        row![
            google_btn,
            button(
                text(if ob.show_switch_account_form {
                    tr.conn_manual_hide
                } else {
                    tr.conn_manual_show
                })
                .size(11.5)
                .font(GOOGLE_SANS_SEMIBOLD)
            )
            .on_press(Message::ToggleSwitchAccountForm)
            .padding([7, 14])
            .style(move |_, status| m3_tonal_button_style(tokens, status)),
            button(text(tr.conn_sign_out).size(11.5).font(GOOGLE_SANS_SEMIBOLD))
                .on_press(Message::SignOutAccount)
                .padding([7, 14])
                .style(move |_, status| m3_outlined_button_style(tokens, status)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);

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
            .padding(14)
            .width(Length::Fill)
            .style(move |_| m3_card_style(tokens, false)),
    ]
    .spacing(12);

    if ob.show_switch_account_form {
        col = col.push(
            container(browser_cookie_form(state))
                .padding(14)
                .width(Length::Fill)
                .style(move |_| m3_card_style(tokens, true)),
        );
    }

    col = col
        .push(
            text(room_summary)
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .push(
            text(tr.conn_active_output)
                .size(12.5)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        )
        .push(device_row)
        .push(
            container(connect_pairing_card(state))
                .padding(14)
                .width(Length::Fill)
                .style(move |_| m3_card_style(tokens, false)),
        )
        .push(m3_switch_row(
            tokens,
            tr.conn_discord,
            state.settings.discord_presence,
            Message::ToggleDiscordPresence,
        ))
        .push(m3_switch_row(
            tokens,
            tr.conn_lastfm,
            state.settings.lastfm_scrobbling,
            Message::ToggleLastFmScrobbling,
        ))
        .push(
            text(tr.conn_lastfm_handle)
                .size(12)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .push(
            text_input(tr.conn_username_placeholder, &state.settings.lastfm_username)
                .on_input(Message::LastFmUsernameChanged)
                .size(13)
                .padding([8, 14])
                .style(move |_, status| search_input_style(tokens, status)),
        );

    col.into()
}

pub(super) fn about_pane<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let (status_text, can_install_restart) = match &state.update_status {
        UpdateStatus::Idle => (
            tr.about_update_ready.to_owned(),
            state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::Checking => (tr.about_update_checking.to_owned(), false),
        UpdateStatus::UpToDate { version } => (
            format!(
                "{} (v{version} \u{2022} {}).",
                tr.about_up_to_date,
                state.banner.channel.label()
            ),
            false,
        ),
        UpdateStatus::Available {
            version,
            staged_ready,
            ..
        } => (
            format!(
                "{}: v{version} ({}).",
                tr.about_update_available,
                state.banner.channel.label()
            ),
            *staged_ready || state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::OfflineVerified { version } => (
            format!(
                "{} v{version} ({}).",
                tr.about_offline_verified,
                state.banner.channel.label()
            ),
            state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::Error(err) => (format!("{}: {err}", tr.about_update_error), false),
    };

    let shadow_note = match &state.os_runtime.verified_shadow_binary {
        Some(path) => format!("{}: {}", tr.about_staged_bin, path.display()),
        None => format!(
            "{}: {}",
            tr.about_staging_root,
            state.banner.bin_dir().display()
        ),
    };

    let mut update_row = row![
        button(
            row![
                icon_rgb(Icon::Refresh, 13.5, tokens.on_primary),
                text(tr.about_check_updates).size(12.5).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::CheckForUpdates)
        .padding([9, 18])
        .style(move |_, status| m3_filled_button_style(tokens, status)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if can_install_restart {
        update_row = update_row.push(
            button(text(tr.about_install_restart).size(12.5).font(GOOGLE_SANS_BOLD))
                .on_press(Message::InstallAndRestartUpdate)
                .padding([9, 18])
                .style(move |_, status| m3_tonal_button_style(tokens, status)),
        );
    }

    column![
        // Sole place in the application showing `"Seaow Music"` brand text.
        text(ABOUT_BRAND_TITLE)
            .size(24)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(format!(
            "Version {} ({}) \u{2022} {}",
            env!("CARGO_PKG_VERSION"),
            state.banner.channel.label(),
            tr.about_runtime_tagline
        ))
        .size(13)
        .font(GOOGLE_SANS_MEDIUM)
        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        update_row,
        text(status_text)
            .size(12)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        container(
            column![
                text(format!(
                    "{}: {}",
                    tr.about_config_banner,
                    state.banner.config_dir.display()
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "{}: {}",
                    tr.about_data_banner,
                    state.banner.local_dir.display()
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(shadow_note)
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(tr.about_trust_anchor)
                    .size(11.5)
                    .color(rgb_to_iced(tokens.success, 0.95)),
                text("Copyright \u{00a9} 2026 Seaow \u{2022} PolyForm Noncommercial License 1.0.0")
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 0.88)),
            ]
            .spacing(4),
        )
        .padding(14)
        .width(Length::Fill)
        .style(move |_| m3_card_style(tokens, false)),
    ]
    .spacing(12)
    .into()
}
