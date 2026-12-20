//! Desktop Settings Modal (`Appearance`, `Audio & Playback`, `Connections`, `System & Updates`,
//! `Offline`, `About`) (`src/ui/settings.rs`).
//!
//! Enforces three non-negotiable product invariants:
//! 1. `Settings -> About` is the **sole** surface in the application displaying `"Seaow Music"` text.
//! 2. `Settings -> About` provides a dedicated update-check button and `"Install & Restart"`.
//! 3. Zero AI UI widgets and zero user-facing API key input fields exist anywhere in Settings.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, slider, text,
    Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use seaowcore::audio::{BANDS, QUALITIES};

use super::icons::{icon_rgb, Icon};
use super::settings_panes::{about_pane, connections_pane};
#[cfg(test)]
pub use super::settings_panes::ABOUT_BRAND_TITLE;
use super::widgets::{
    m3_card_style, m3_dialog_style, m3_icon_button_style, m3_nav_item_style,
    m3_outlined_button_style, m3_segmented_group_style, m3_segmented_item_style, m3_slider_style,
    m3_switch_row, m3_switch_widget, m3_tonal_button_style, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM,
    GOOGLE_SANS_REGULAR, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_XL,
};
use crate::catalog::solver_status_label;
use crate::state::navigation::SettingsSection;
use crate::state::player::DensityMode;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, DesignTokens, ThemePreference};

pub(super) fn section_heading<'a>(
    state: &AppState,
    title: &'static str,
    subtitle: &'static str,
) -> Element<'a, Message> {
    let tokens = state.tokens();
    column![
        text(title)
            .size(19)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(subtitle)
            .size(12.5)
            .font(GOOGLE_SANS_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    ]
    .spacing(4)
    .into()
}

fn segmented_group<'a>(
    tokens: &'static DesignTokens,
    items: Vec<(&'static str, bool, Message)>,
) -> Element<'a, Message> {
    let mut r = Row::new().spacing(4).align_y(Alignment::Center);
    for (label, active, msg) in items {
        let content: Element<'a, Message> = if active {
            row![
                icon_rgb(Icon::Check, 12.5, tokens.on_secondary_container),
                text(label).size(12.5).font(GOOGLE_SANS_BOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(label).size(12.5).font(GOOGLE_SANS_MEDIUM).into()
        };
        r = r.push(
            button(container(content).width(Length::Fill).center_x(Length::Fill))
                .on_press(msg)
                .width(Length::FillPortion(1))
                .padding([7, 14])
                .style(move |_, status| m3_segmented_item_style(tokens, active, status)),
        );
    }
    container(r)
        .width(Length::Fill)
        .padding(3)
        .style(move |_| m3_segmented_group_style(tokens))
        .into()
}

fn appearance_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let theme_items = [
        ThemePreference::System,
        ThemePreference::Daylight,
        ThemePreference::Nocturne,
    ]
    .into_iter()
    .map(|pref| {
        let label = match pref {
            ThemePreference::System => tr.theme_system,
            ThemePreference::Daylight => {
                let _ = pref.label();
                tr.theme_daylight
            }
            ThemePreference::Nocturne => tr.theme_nocturne,
        };
        (label, state.theme_pref == pref, Message::SetThemePreference(pref))
    })
    .collect();

    let density_items = [DensityMode::Comfortable, DensityMode::Compact]
        .into_iter()
        .map(|mode| (mode.label_for(tr), state.density == mode, Message::SetDensity(mode)))
        .collect();

    let lang_items = [
        ("auto", tr.lang_auto),
        ("fr", tr.lang_fr),
        ("en", tr.lang_en),
    ]
    .into_iter()
    .map(|(code, label)| {
        (
            label,
            state.settings.language.eq_ignore_ascii_case(code),
            Message::SetLanguage(code.to_owned()),
        )
    })
    .collect();

    column![
        section_heading(state, tr.sec_appearance, tr.appearance_sub),
        text(tr.appearance_theme)
            .size(13)
            .font(GOOGLE_SANS_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        segmented_group(tokens, theme_items),
        text(tr.appearance_density)
            .size(13)
            .font(GOOGLE_SANS_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        segmented_group(tokens, density_items),
        text(tr.appearance_language)
            .size(13)
            .font(GOOGLE_SANS_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        segmented_group(tokens, lang_items),
    ]
    .spacing(14)
    .into()
}

fn sound_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let audio = &state.settings.audio;

    let quality_items = QUALITIES
        .iter()
        .map(|q| {
            let label = match *q {
                "low" => tr.quality_low,
                "normal" => tr.quality_normal,
                _ => tr.quality_high,
            };
            (
                label,
                audio.quality == *q,
                Message::SetAudioQuality((*q).to_owned()),
            )
        })
        .collect();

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
                        .font(GOOGLE_SANS_MEDIUM)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
                )
                .width(Length::Fixed(64.0)),
                slider(-12.0..=12.0, gain, move |v| Message::SetEqBandGain(idx, v))
                    .step(0.5)
                    .width(Length::Fill)
                    .style(move |_, status| {
                        m3_slider_style(
                            tokens.primary,
                            tokens.surface_container_highest,
                            1.0,
                            status,
                        )
                    }),
                container(
                    text(format!("{gain:+.1} dB"))
                        .size(11.5)
                        .font(GOOGLE_SANS_MEDIUM)
                        .color(rgb_to_iced(tokens.on_surface, 1.0))
                )
                .width(Length::Fixed(62.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    column![
        section_heading(state, tr.sec_sound, tr.sound_sub),
        text(tr.sound_quality)
            .size(13)
            .font(GOOGLE_SANS_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        segmented_group(tokens, quality_items),
        m3_switch_row(
            tokens,
            tr.sound_normalize,
            audio.normalize,
            Message::ToggleLoudnessNormalize,
        ),
        row![
            text(tr.sound_crossfade)
                .size(13)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            m3_switch_widget(tokens, audio.crossfade, Message::ToggleCrossfade),
            horizontal_space(),
            slider(1..=12, audio.crossfade_seconds, Message::SetCrossfadeSeconds)
                .width(Length::Fixed(116.0))
                .style(move |_, status| {
                    m3_slider_style(
                        tokens.primary,
                        tokens.surface_container_highest,
                        1.0,
                        status,
                    )
                }),
            text(format!("{} s", audio.crossfade_seconds))
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text(tr.sound_eq)
                .size(13)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            horizontal_space(),
            button(text(tr.sound_eq_reset).size(11.5).font(GOOGLE_SANS_SEMIBOLD))
                .on_press(Message::ResetEqualizer)
                .padding([5, 12])
                .style(move |_, status| m3_tonal_button_style(tokens, status)),
        ]
        .align_y(Alignment::Center),
        eq_list,
        text(if state.audio_engine.active_filter_chain().is_empty() {
            tr.sound_dsp_flat.to_owned()
        } else {
            format!(
                "{}: {}",
                tr.sound_dsp_prefix,
                state.audio_engine.active_filter_chain()
            )
        })
        .size(11)
        .color(rgb_to_iced(tokens.on_surface_variant, 0.85)),
    ]
    .spacing(12)
    .into()
}

fn window_system_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let media_id = state.os_runtime.media_transport.identity();
    let video_cfg = state.audio_engine.video_surface();
    column![
        section_heading(state, tr.sec_system, tr.sys_sub),
        m3_switch_row(
            tokens,
            tr.sys_close_tray,
            state.settings.close_to_tray,
            Message::ToggleCloseToTray,
        ),
        m3_switch_row(
            tokens,
            tr.sys_autostart,
            state.settings.launch_at_startup,
            Message::ToggleLaunchAtStartup,
        ),
        row![
            button(text(tr.sys_mini_player).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                .on_press(Message::ToggleMiniPlayer)
                .padding([8, 16])
                .style(move |_, status| m3_tonal_button_style(tokens, status)),
            button(text(tr.sys_quit).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
                .on_press(Message::QuitApplication)
                .padding([8, 16])
                .style(move |_, status| m3_outlined_button_style(tokens, status)),
        ]
        .spacing(10),
        text(tr.sys_shortcuts_hint)
            .size(11.5)
            .font(GOOGLE_SANS_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 0.92)),
        container(
            column![
                text(format!(
                    "{}: {} ({})",
                    tr.sys_device_host,
                    state.os_hostname,
                    state.network.local_device_id()
                ))
                .size(12.5)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text(format!(
                    "{}: {} ({} \u{2022} DesktopEntry: {})",
                    tr.sys_media_session,
                    media_id.mpris_bus_name,
                    state.os_runtime.media_transport.backend_kind().label(),
                    media_id.desktop_entry
                ))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "{}: {} \u{2022} vo={} (wid={})",
                    tr.sys_pipeline,
                    state.audio_engine.backend_kind().label(),
                    video_cfg.vo,
                    video_cfg
                        .wid
                        .map(|w| format!("0x{w:x}"))
                        .unwrap_or_else(|| tr.sys_detached.to_owned())
                ))
                .size(12)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!("{}: {}", tr.sys_resolver, solver_status_label()))
                    .size(12)
                    .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(tr.sys_runtime_profile)
                    .size(12)
                    .color(rgb_to_iced(tokens.success, 1.0)),
            ]
            .spacing(5),
        )
        .padding(14)
        .width(Length::Fill)
        .style(move |_| m3_card_style(tokens, false)),
    ]
    .spacing(14)
    .into()
}

fn offline_pane<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let count = state.library.downloaded_ids.len();
    column![
        section_heading(state, tr.sec_offline, tr.offline_sub),
        container(
            column![
                text(format!("{count} {}", tr.offline_stored_suffix))
                    .size(13.5)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(tokens.on_surface, 1.0)),
                text(format!(
                    "{}: {}",
                    tr.offline_vault_path,
                    state.banner.offline_dir().display()
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                text(format!(
                    "{}: {} MiB ({})",
                    tr.offline_ceiling, state.settings.offline_storage_limit_mib, tr.offline_perms_note
                ))
                .size(11.5)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            ]
            .spacing(5),
        )
        .padding(14)
        .width(Length::Fill)
        .style(move |_| m3_card_style(tokens, false)),
        button(text(tr.offline_purge).size(12.5).font(GOOGLE_SANS_SEMIBOLD))
            .on_press(Message::PurgeOfflineCache)
            .padding([9, 18])
            .style(move |_, status| m3_outlined_button_style(tokens, status)),
    ]
    .spacing(14)
    .into()
}

/// Renders the centered Material 3 Settings Modal over a translucent Espresso scrim.
pub fn modal<'a>(state: &'a AppState, active_section: SettingsSection) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();

    let mut nav_rail = Column::new().spacing(4).width(Length::Fixed(176.0));
    for sec in SettingsSection::ALL {
        let selected = sec == active_section;
        nav_rail = nav_rail.push(
            button(
                text(sec.label_for(tr))
                    .size(13)
                    .font(if selected { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_MEDIUM }),
            )
            .on_press(Message::SelectSettingsSection(sec))
            .width(Length::Fill)
            .padding([9, 14])
            .style(move |_, status| m3_nav_item_style(tokens, selected, status)),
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
        text(tr.settings_title)
            .size(16)
            .font(GOOGLE_SANS_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        button(icon_rgb(Icon::Close, 14.0, tokens.on_surface_variant))
            .on_press(Message::CloseSettings)
            .padding([6, 8])
            .style(move |_, status| m3_icon_button_style(tokens, false, status)),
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
        .width(Length::Fixed(748.0))
        .height(Length::Fixed(492.0))
        .padding(22)
        .style(move |_| m3_dialog_style(tokens, M3_SHAPE_XL)),
    );

    mouse_area(
        container(dialog_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.06, 0.04, 0.03, 0.60))),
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
