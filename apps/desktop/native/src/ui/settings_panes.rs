//! Connections & About panes for the Desktop Settings Modal (`src/ui/settings_panes.rs`).
//!
//! `about_pane` is the sole surface in the application displaying `"Seaow Music"` brand text,
//! paired with `"Check for updates"` and Minisign-verified `"Install & Restart"`.

use iced::widget::{
    button, column, container, horizontal_space, row, text, text_input, toggler, Row,
};
use iced::{Alignment, Element, Length};
use seaowcore::sync::SubscriptionPlan;

use super::onboarding::{browser_cookie_form, connect_pairing_card};
use super::settings::section_heading;
use super::widgets::{
    ghost_button_style, primary_cta_button_style, search_input_style, surface_card_style,
    INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD,
};
use crate::state::{AppState, Message, UpdateStatus};
use crate::theme::rgb_to_iced;

pub const ABOUT_BRAND_TITLE: &str = "Seaow Music";
pub const CHECK_FOR_UPDATES_LABEL: &str = "Check for updates";

pub(super) fn connections_pane<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let local_active = matches!(
        state.network.active_output(),
        seaowcore::connect::ActiveOutputTarget::Local
    );

    let mut device_row = Row::new().spacing(8);
    device_row = device_row.push(
        button(
            text(format!("Local ({})", state.network.local_device_name()))
                .size(12)
                .font(if local_active { INTER_BOLD } else { INTER_MEDIUM }),
        )
        .on_press(Message::SelectConnectOutput(None))
        .padding([6, 12])
        .style(move |_, status| ghost_button_style(tokens, local_active, 12.0, status)),
    );
    for peer in state.network.paired_peers() {
        let pid = peer.device_id.clone();
        let unlink_id = pid.clone();
        let active = matches!(
            state.network.active_output(),
            seaowcore::connect::ActiveOutputTarget::Remote { device_id, .. } if device_id == &pid
        );
        device_row = device_row.push(
            row![
                button(
                    text(peer.device_name.clone())
                        .size(12)
                        .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
                )
                .on_press(Message::SelectConnectOutput(Some(pid)))
                .padding([6, 12])
                .style(move |_, status| ghost_button_style(tokens, active, 12.0, status)),
                button(text("\u{00d7}").size(11))
                    .on_press(Message::ConnectUnlinkDevice(unlink_id))
                    .padding([5, 7])
                    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status)),
            ]
            .spacing(2),
        );
    }

    let plan_label = match state.auth.plan {
        SubscriptionPlan::Premium => "YouTube Music Premium",
        SubscriptionPlan::Free => "Free Tier (Premium required for playback)",
        SubscriptionPlan::Unknown => "Verified Session",
    };

    let account_summary = if state.is_signed_in() {
        let handle = state
            .auth
            .handle
            .as_deref()
            .map(|h| format!(" ({h})"))
            .unwrap_or_default();
        format!(
            "{}{handle} \u{2022} {plan_label} \u{2022} epoch #{}",
            state.auth.full_name, state.auth.session_epoch
        )
    } else {
        format!("Signed out (epoch #{})", state.auth.session_epoch)
    };

    let room_summary = match state.network.active_together_room() {
        Some(room) => format!(
            "E2E Room {} active ({})",
            room.canonical_code, room.relay_server
        ),
        None => "Listen Together E2E: Idle".to_owned(),
    };

    let mut col = column![
        section_heading(
            state,
            "Connections",
            "Verified Google account, multi-device handoff, Discord presence, and Last.fm scrobbling."
        ),
        container(
            column![
                row![
                    text(account_summary)
                        .size(12.5)
                        .font(INTER_SEMIBOLD)
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                    horizontal_space(),
                ],
                row![
                    button(
                        text(if state.onboarding.show_switch_account_form {
                            "Hide Switch Account"
                        } else {
                            "Switch Account"
                        })
                        .size(11.5)
                        .font(INTER_SEMIBOLD)
                    )
                    .on_press(Message::ToggleSwitchAccountForm)
                    .padding([6, 12])
                    .style(move |_, status| ghost_button_style(tokens, true, 10.0, status)),
                    button(text("Sign Out").size(11.5).font(INTER_SEMIBOLD))
                        .on_press(Message::SignOutAccount)
                        .padding([6, 12])
                        .style(move |_, status| ghost_button_style(tokens, false, 10.0, status)),
                ]
                .spacing(8),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| {
            surface_card_style(
                rgb_to_iced(tokens.surface_container_high, 1.0),
                rgb_to_iced(tokens.outline_variant, 1.0),
                12.0,
            )
        }),
    ]
    .spacing(12);

    if state.onboarding.show_switch_account_form {
        col = col.push(
            container(browser_cookie_form(state))
                .padding(12)
                .width(Length::Fill)
                .style(move |_| {
                    surface_card_style(
                        rgb_to_iced(tokens.surface_container, 1.0),
                        rgb_to_iced(tokens.outline_variant, 0.8),
                        12.0,
                    )
                }),
        );
    }

    col = col
        .push(
            text(room_summary)
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .push(
            text("Active Playback Output")
                .size(12.5)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
        )
        .push(device_row)
        .push(
            container(connect_pairing_card(state))
                .padding(12)
                .width(Length::Fill)
                .style(move |_| {
                    surface_card_style(
                        rgb_to_iced(tokens.surface_container, 1.0),
                        rgb_to_iced(tokens.outline_variant, 0.8),
                        12.0,
                    )
                }),
        )
        .push(
            toggler(state.settings.discord_presence)
                .label("Discord Rich Presence (Live track & elapsed time)")
                .on_toggle(Message::ToggleDiscordPresence)
                .size(18)
                .text_size(13),
        )
        .push(
            toggler(state.settings.lastfm_scrobbling)
                .label("Last.fm Scrobbling")
                .on_toggle(Message::ToggleLastFmScrobbling)
                .size(18)
                .text_size(13),
        )
        .push(
            text("Last.fm Account Handle")
                .size(12)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .push(
            text_input("Username", &state.settings.lastfm_username)
                .on_input(Message::LastFmUsernameChanged)
                .size(13)
                .padding([8, 12])
                .style(move |_, status| search_input_style(tokens, status)),
        );

    col.into()
}

pub(super) fn about_pane<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let (status_text, can_install_restart) = match &state.update_status {
        UpdateStatus::Idle => (
            "Minisign Ed25519 shadow update channel ready.".to_owned(),
            state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::Checking => ("Verifying signed update manifest\u{2026}".to_owned(), false),
        UpdateStatus::UpToDate { version } => (
            format!(
                "Up to date (v{version} \u{2022} {} channel).",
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
                "Signed update v{version} verified on {} channel.",
                state.banner.channel.label()
            ),
            *staged_ready || state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::OfflineVerified { version } => (
            format!(
                "Offline \u{2022} Running verified native build v{version} ({}).",
                state.banner.channel.label()
            ),
            state.os_runtime.verified_shadow_binary.is_some(),
        ),
        UpdateStatus::Error(err) => (format!("Update error: {err}"), false),
    };

    let shadow_note = match &state.os_runtime.verified_shadow_binary {
        Some(path) => format!("Staged Shadow Binary: {} (Minisign verified)", path.display()),
        None => format!(
            "Shadow Staging Root: {} (Zero deno / Zero yt-dlp)",
            state.banner.bin_dir().display()
        ),
    };

    let mut update_row = row![
        button(text(CHECK_FOR_UPDATES_LABEL).size(12.5).font(INTER_BOLD))
            .on_press(Message::CheckForUpdates)
            .padding([8, 18])
            .style(move |_, status| primary_cta_button_style(tokens, 14.0, status)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if can_install_restart {
        update_row = update_row.push(
            button(text("Install & Restart").size(12.5).font(INTER_BOLD))
                .on_press(Message::InstallAndRestartUpdate)
                .padding([8, 16])
                .style(move |_, status| ghost_button_style(tokens, true, 14.0, status)),
        );
    }

    column![
        // Sole place in the application showing `"Seaow Music"` brand text.
        text(ABOUT_BRAND_TITLE)
            .size(24)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(format!(
            "Version {} ({}) \u{2022} Tier B Native Single-Process Desktop",
            env!("CARGO_PKG_VERSION"),
            state.banner.channel.label()
        ))
        .size(13)
        .font(INTER_MEDIUM)
        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        update_row,
        text(status_text)
            .size(12)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        container(
            column![
                text(format!("Config Banner: {}", state.banner.config_dir.display()))
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!("Data Banner: {}", state.banner.local_dir.display()))
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(shadow_note)
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text("Updater Trust Anchor: Minisign Key 481DFBE96ADEDA3F (cdn.seaow.com)")
                    .size(11.5)
                    .color(rgb_to_iced(tokens.success, 0.95)),
                text("Copyright \u{00a9} 2026 Seaow \u{2022} PolyForm Noncommercial License 1.0.0")
                    .size(11.5)
                    .color(rgb_to_iced(tokens.on_surface_variant, 0.88)),
            ]
            .spacing(4),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| {
            surface_card_style(
                rgb_to_iced(tokens.surface_container_high, 1.0),
                rgb_to_iced(tokens.outline_variant, 1.0),
                12.0,
            )
        }),
    ]
    .spacing(12)
    .into()
}
