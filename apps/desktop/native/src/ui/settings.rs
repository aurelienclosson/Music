//! Desktop Settings Modal (`Appearance`, `Sound`, `Connections`, `Window & System`, `Offline`, `About`).
//!
//! Enforces three non-negotiable product invariants:
//! 1. `Settings -> About` is the **sole** surface in the application displaying `"Seaow Music"` text.
//! 2. `Settings -> About` provides a dedicated `Check for updates` button.
//! 3. Zero AI UI widgets and zero user-facing API key input fields exist anywhere in Settings.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, slider, text,
    text_input, toggler, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use seaowcore::audio::{BANDS, QUALITIES};

use super::widgets::{
    crimson_slider_style, floating_dock_style, ghost_button_style, primary_cta_button_style,
    search_input_style, surface_card_style, INTER_BOLD, INTER_MEDIUM, INTER_REGULAR,
    INTER_SEMIBOLD,
};
use crate::state::navigation::SettingsSection;
use crate::state::player::DensityMode;
use crate::state::{AppState, Message, UpdateStatus};
use crate::theme::{rgb_to_iced, ThemePreference};

pub const ABOUT_BRAND_TITLE: &str = "Seaow Music";
pub const CHECK_FOR_UPDATES_LABEL: &str = "Check for updates";

fn section_heading<'a>(
    state: &AppState,
    title: &'static str,
    subtitle: &'static str,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    column![
        text(title)
            .size(19)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(subtitle)
            .size(12.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    ]
    .spacing(4)
    .into()
}

fn appearance_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let mut theme_row = Row::new().spacing(8);
    for pref in [
        ThemePreference::System,
        ThemePreference::Daylight,
        ThemePreference::Nocturne,
    ] {
        let active = state.theme_pref == pref;
        theme_row = theme_row.push(
            button(
                text(pref.label())
                    .size(12.5)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SetThemePreference(pref))
            .padding([7, 16])
            .style(move |_, status| {
                if active {
                    primary_cta_button_style(tokens, 14.0, status)
                } else {
                    ghost_button_style(tokens, false, 14.0, status)
                }
            }),
        );
    }

    let mut density_row = Row::new().spacing(8);
    for mode in [DensityMode::Comfortable, DensityMode::Compact] {
        let active = state.density == mode;
        density_row = density_row.push(
            button(
                text(mode.label())
                    .size(12.5)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SetDensity(mode))
            .padding([7, 16])
            .style(move |_, status| {
                if active {
                    primary_cta_button_style(tokens, 14.0, status)
                } else {
                    ghost_button_style(tokens, false, 14.0, status)
                }
            }),
        );
    }

    column![
        section_heading(
            state,
            "Appearance",
            "Switch seamlessly between Nocturne (dark) and Daylight (light) WCAG AA surfaces."
        ),
        text("Color Theme")
            .size(13)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        theme_row,
        text("Interface Density")
            .size(13)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        density_row,
    ]
    .spacing(14)
    .into()
}

fn sound_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let audio = &state.settings.audio;

    let mut quality_row = Row::new().spacing(8);
    for q in QUALITIES {
        let active = audio.quality == q;
        let label = match q {
            "low" => "Low (80 kbps)",
            "normal" => "Normal (160 kbps)",
            _ => "High (Original)",
        };
        quality_row = quality_row.push(
            button(
                text(label)
                    .size(12)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SetAudioQuality(q.to_owned()))
            .padding([6, 14])
            .style(move |_, status| {
                if active {
                    primary_cta_button_style(tokens, 14.0, status)
                } else {
                    ghost_button_style(tokens, false, 14.0, status)
                }
            }),
        );
    }

    let mut eq_list = Column::new().spacing(6);
    for (idx, hz) in BANDS.iter().enumerate() {
        let gain = audio.bands.get(idx).copied().unwrap_or(0.0);
        let freq_lbl = if *hz >= 1000 {
            format!("{} kHz", hz / 1000)
        } else {
            format!("{hz} Hz")
        };
        eq_list = eq_list.push(
            row![
                container(
                    text(freq_lbl)
                        .size(11.5)
                        .font(INTER_MEDIUM)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
                )
                .width(Length::Fixed(64.0)),
                slider(-12.0..=12.0, gain, move |v| Message::SetEqBandGain(idx, v))
                    .step(0.5)
                    .width(Length::Fill)
                    .style(move |_, status| {
                        crimson_slider_style(tokens.primary, tokens.on_surface, 0.16, status)
                    }),
                container(
                    text(format!("{gain:+.1} dB"))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                        .color(rgb_to_iced(tokens.on_surface, 1.0))
                )
                .width(Length::Fixed(62.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    column![
        section_heading(
            state,
            "Sound",
            "10-band parametric equalizer, EBU R128 loudness normalization, and crossfade."
        ),
        text("Streaming Quality")
            .size(13)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        quality_row,
        toggler(audio.normalize)
            .label("Loudness Normalization (-14 LUFS EBU R128)")
            .on_toggle(Message::ToggleLoudnessNormalize)
            .size(18)
            .text_size(12.5),
        row![
            toggler(audio.crossfade)
                .label("Equal-Power Crossfade")
                .on_toggle(Message::ToggleCrossfade)
                .size(18)
                .text_size(12.5),
            horizontal_space(),
            slider(1..=12, audio.crossfade_seconds, Message::SetCrossfadeSeconds)
                .width(Length::Fixed(120.0))
                .style(move |_, status| {
                    crimson_slider_style(tokens.primary, tokens.on_surface, 0.16, status)
                }),
            text(format!("{} s", audio.crossfade_seconds))
                .size(12)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text("10-Band Equalizer")
                .size(13)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            horizontal_space(),
            button(text("Reset Flat").size(11.5).font(INTER_SEMIBOLD))
                .on_press(Message::ResetEqualizer)
                .padding([4, 10])
                .style(move |_, status| ghost_button_style(tokens, false, 10.0, status)),
        ]
        .align_y(Alignment::Center),
        eq_list,
        text(if state.audio_engine.active_filter_chain().is_empty() {
            "DSP Chain: Bit-transparent flat bypass".to_owned()
        } else {
            format!("DSP Chain: {}", state.audio_engine.active_filter_chain())
        })
        .size(11)
        .color(rgb_to_iced(tokens.on_surface_variant, 0.85)),
    ]
    .spacing(12)
    .into()
}

fn connections_pane<'a>(state: &AppState) -> Element<'a, Message> {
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
        let active = matches!(
            state.network.active_output(),
            seaowcore::connect::ActiveOutputTarget::Remote { device_id, .. } if device_id == &pid
        );
        device_row = device_row.push(
            button(
                text(peer.device_name.clone())
                    .size(12)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SelectConnectOutput(Some(pid)))
            .padding([6, 12])
            .style(move |_, status| ghost_button_style(tokens, active, 12.0, status)),
        );
    }

    let account_summary = match state.network.active_account() {
        Some(acct) => format!(
            "Verified Account: {} (epoch #{})",
            acct.display_name,
            state.network.account_session_epoch()
        ),
        None => format!(
            "Account Guard: Guest session (epoch #{})",
            state.network.account_session_epoch()
        ),
    };

    let room_summary = match state.network.active_together_room() {
        Some(room) => format!(
            "E2E Room {} active ({})",
            room.canonical_code, room.relay_server
        ),
        None => "Listen Together E2E: Idle".to_owned(),
    };

    column![
        section_heading(
            state,
            "Connections",
            "Native desktop presence, multi-device output handoff, and scrobbling (zero user API keys)."
        ),
        text(room_summary)
            .size(11.5)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        text("Active Playback Output")
            .size(12.5)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        device_row,
        row![
            text(account_summary)
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            horizontal_space(),
            button(text("Sign Out").size(11.5).font(INTER_SEMIBOLD))
                .on_press(Message::SignOutAccount)
                .padding([5, 12])
                .style(move |_, status| ghost_button_style(tokens, false, 10.0, status)),
        ]
        .align_y(Alignment::Center),
        toggler(state.settings.discord_presence)
            .label("Discord Rich Presence (Live track & elapsed time)")
            .on_toggle(Message::ToggleDiscordPresence)
            .size(18)
            .text_size(13),
        toggler(state.settings.lastfm_scrobbling)
            .label("Last.fm Scrobbling")
            .on_toggle(Message::ToggleLastFmScrobbling)
            .size(18)
            .text_size(13),
        text("Last.fm Account Handle")
            .size(12)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        text_input("Username", &state.settings.lastfm_username)
            .on_input(Message::LastFmUsernameChanged)
            .size(13)
            .padding([8, 12])
            .style(move |_, status| search_input_style(tokens, status)),
    ]
    .spacing(12)
    .into()
}

fn window_system_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let media_id = state.os_runtime.media_transport.identity();
    let video_cfg = state.audio_engine.video_surface();
    column![
        section_heading(
            state,
            "Window & System",
            "Single-process native windowing, tray behavior, and OS media session status."
        ),
        toggler(state.settings.close_to_tray)
            .label("Keep running in system tray when closing main window")
            .on_toggle(Message::ToggleCloseToTray)
            .size(18)
            .text_size(13),
        toggler(state.settings.launch_at_startup)
            .label("Launch minimized at OS login (--minimized)")
            .on_toggle(Message::ToggleLaunchAtStartup)
            .size(18)
            .text_size(13),
        row![
            button(
                text("Switch to Compact Mini-Player (372\u{00d7}128)")
                    .size(12.5)
                    .font(INTER_SEMIBOLD)
            )
            .on_press(Message::ToggleMiniPlayer)
            .padding([7, 14])
            .style(move |_, status| ghost_button_style(tokens, false, 12.0, status)),
            button(text("Quit Application").size(12.5).font(INTER_SEMIBOLD))
                .on_press(Message::QuitApplication)
                .padding([7, 14])
                .style(move |_, status| ghost_button_style(tokens, true, 12.0, status)),
        ]
        .spacing(8),
        container(
            column![
                text(format!(
                    "Connect Device Hostname: {} ({})",
                    state.os_hostname,
                    state.network.local_device_id()
                ))
                    .size(12.5)
                    .font(INTER_SEMIBOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text(format!(
                    "OS Media Session: {} ({} \u{2022} DesktopEntry: {})",
                    media_id.mpris_bus_name,
                    state.os_runtime.media_transport.backend_kind().label(),
                    media_id.desktop_entry
                ))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "Audio & Video Pipeline: {} \u{2022} vo={} (wid={})",
                    state.audio_engine.backend_kind().label(),
                    video_cfg.vo,
                    video_cfg
                        .wid
                        .map(|w| format!("0x{w:x}"))
                        .unwrap_or_else(|| "detached".into())
                ))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "Stream Resolver: {}",
                    state.catalog_runtime.solver_status_label()
                ))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text("Runtime Profile: Single Native Process (Zero WebView2 / Zero Deno)")
                    .size(12)
                    .color(rgb_to_iced(tokens.success, 1.0)),
            ]
            .spacing(5),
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
    .spacing(14)
    .into()
}

fn offline_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let count = state.library.downloaded_ids.len();
    column![
        section_heading(
            state,
            "Offline",
            "Authenticated .seao v2 encrypted containers (ChaCha20-Poly1305 64 KiB chunks, RAM-only decryption)."
        ),
        container(
            column![
                text(format!("{count} encrypted offline tracks stored"))
                    .size(13.5)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text(format!(
                    "Vault Path: {}",
                    state.banner.offline_dir().display()
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "Storage Ceiling: {} MiB (0700/0600 owner-only permissions)",
                    state.settings.offline_storage_limit_mib
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            ]
            .spacing(5),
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
        button(text("Purge Offline Cache").size(12.5).font(INTER_SEMIBOLD))
            .on_press(Message::PurgeOfflineCache)
            .padding([8, 16])
            .style(move |_, status| ghost_button_style(tokens, true, 12.0, status)),
    ]
    .spacing(14)
    .into()
}

fn about_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let status_text = match &state.update_status {
        UpdateStatus::Idle => "Minisign Ed25519 shadow update channel ready.".to_owned(),
        UpdateStatus::Checking => "Verifying signed update manifest\u{2026}".to_owned(),
        UpdateStatus::UpToDate { version } => {
            format!(
                "Up to date (v{version} \u{2022} {} channel).",
                state.banner.channel.label()
            )
        }
        UpdateStatus::Available { version, .. } => {
            format!(
                "Signed update v{version} verified on {} channel.",
                state.banner.channel.label()
            )
        }
        UpdateStatus::OfflineVerified { version } => {
            format!(
                "Offline \u{2022} Running verified native build v{version} ({}).",
                state.banner.channel.label()
            )
        }
    };

    let shadow_note = match &state.os_runtime.verified_shadow_binary {
        Some(path) => format!("Staged Shadow Binary: {} (Minisign verified)", path.display()),
        None => format!(
            "Shadow Staging Root: {} (Zero deno / Zero yt-dlp)",
            state.banner.bin_dir().display()
        ),
    };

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
        row![
            button(
                text(CHECK_FOR_UPDATES_LABEL)
                    .size(12.5)
                    .font(INTER_BOLD),
            )
            .on_press(Message::CheckForUpdates)
            .padding([8, 18])
            .style(move |_, status| primary_cta_button_style(tokens, 14.0, status)),
            text(status_text)
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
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
    .spacing(14)
    .into()
}

/// Renders the centered Settings Modal over a translucent backdrop.
pub fn modal<'a>(state: &'a AppState, active_section: SettingsSection) -> Element<'a, Message> {
    let tokens = state.tokens();

    let mut nav_rail = Column::new().spacing(4).width(Length::Fixed(172.0));
    for sec in SettingsSection::ALL {
        let selected = sec == active_section;
        nav_rail = nav_rail.push(
            button(
                text(sec.label())
                    .size(13)
                    .font(if selected { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .on_press(Message::SelectSettingsSection(sec))
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |_, status| ghost_button_style(tokens, selected, 10.0, status)),
        );
    }

    let detail: Element<'a, Message> = match active_section {
        SettingsSection::Appearance => appearance_pane(state),
        SettingsSection::Sound => sound_pane(state),
        SettingsSection::Connections => connections_pane(state),
        SettingsSection::WindowAndSystem => window_system_pane(state),
        SettingsSection::Offline => offline_pane(state),
        SettingsSection::About => about_pane(state),
    };

    let header = row![
        text("Settings")
            .size(15)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        button(text("\u{00d7}").size(16))
            .on_press(Message::CloseSettings)
            .padding([4, 9])
            .style(move |_, status| ghost_button_style(tokens, false, 8.0, status)),
    ]
    .align_y(Alignment::Center);

    let dialog_card = mouse_area(
        container(
            column![
                header,
                Space::with_height(6.0),
                row![
                    nav_rail,
                    scrollable(container(detail).padding([0, 8]))
                        .width(Length::Fill)
                        .height(Length::Fill),
                ]
                .spacing(16)
                .height(Length::Fill),
            ]
            .spacing(8),
        )
        .width(Length::Fixed(720.0))
        .height(Length::Fixed(480.0))
        .padding(20)
        .style(move |_| floating_dock_style(tokens, 20.0)),
    );

    mouse_area(
        container(dialog_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.56))),
                border: Border {
                    radius: 0.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
    )
    .on_press(Message::CloseSettings)
    .into()
}
