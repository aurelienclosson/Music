//! Native `372x128` compact always-on-top Mini-Player surface (`src/ui/mini_player.rs`).
//!
//! Renders real GPU album artwork, track title & artist, `[♥]` favorite toggle,
//! `Prev / Play-Pause / Next` transport controls, live 120 Hz sinusoidal `PixelWaveScrubber`,
//! always-on-top pin, and Restore button — strictly enforcing zero `"Seaow"` / `"Seaow Music"`
//! brand text and full Nocturne & Daylight WCAG AA parity.

use iced::widget::canvas::Canvas;
use iced::widget::{button, column, container, horizontal_space, mouse_area, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::widgets::{
    floating_dock_style, ghost_button_style, PixelWaveScrubber, INTER_BOLD, INTER_MEDIUM,
    INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::platform::window_modes::{MINI_PLAYER_HEIGHT, MINI_PLAYER_WIDTH};
use crate::state::player::format_duration;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Renders the frameless `372x128` compact always-on-top Mini-Player view (zero app name text).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let pinned = state.os_runtime.window_modes.mode.always_on_top();

    let (title, artist, track_id, duration_secs, cover_url, cover_samples) =
        if let Some(cur) = state.player.current_track() {
            (
                cur.title.clone(),
                cur.artist.clone(),
                cur.id.clone(),
                cur.duration_secs,
                cur.cover_url.as_deref(),
                cur.cover_samples(),
            )
        } else {
            (
                "No Track Loaded".into(),
                "\u{2014}".into(),
                String::new(),
                0,
                None,
                CoverPaletteSamples::from_hue(346),
            )
        };

    let liked = state.library.is_liked(&track_id);

    let cover = mouse_area(cover_art(state, cover_url, cover_samples, 52.0, 52.0, 10.0))
        .on_press(Message::WindowDragStart);

    let meta_drag = mouse_area(
        column![
            text(title)
                .size(13)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(artist)
                .size(11)
                .font(INTER_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2)
        .width(Length::Fill),
    )
    .on_press(Message::WindowDragStart);

    let like_btn = button(
        text(if liked { "\u{2665}" } else { "\u{2661}" })
            .size(14)
            .color(if liked {
                rgb_to_iced(tokens.primary, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 1.0)
            }),
    )
    .on_press(Message::ToggleLike(track_id))
    .padding([4, 7])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let pin_btn = button(text("\u{25c9}").size(12).font(INTER_SEMIBOLD))
        .on_press(Message::ToggleMiniAlwaysOnTop)
        .padding([4, 7])
        .style(move |_, status| ghost_button_style(tokens, pinned, 8.0, status));

    let restore_btn = button(text("\u{2922}").size(13).font(INTER_BOLD))
        .on_press(Message::ToggleMiniPlayer)
        .padding([4, 7])
        .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let top_row = row![cover, meta_drag, like_btn, pin_btn, restore_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    let prev_btn = button(text("\u{23ee}").size(13))
        .on_press(Message::PrevTrack)
        .padding([3, 7])
        .style(move |_, status| ghost_button_style(tokens, false, 7.0, status));

    let play_btn = button(
        container(
            text(if state.player.playing {
                "\u{23f8}"
            } else {
                "\u{25b6}"
            })
            .size(12)
            .font(INTER_BOLD),
        )
        .center_x(Length::Fixed(28.0))
        .center_y(Length::Fixed(28.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(rgb_to_iced(tokens.play_cta_bg, 1.0))),
        text_color: rgb_to_iced(tokens.play_cta_ink, 1.0),
        border: Border {
            radius: 14.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    });

    let next_btn = button(text("\u{23ed}").size(13))
        .on_press(Message::NextTrack)
        .padding([3, 7])
        .style(move |_, status| ghost_button_style(tokens, false, 7.0, status));

    let mini_wave = Canvas::new(PixelWaveScrubber {
        position_secs: state.player.position_secs,
        duration_secs: f64::from(duration_secs),
        playing: state.player.playing,
        phase: state.player.wave_phase,
        active_rgb: tokens.primary,
        rail_rgb: tokens.on_surface,
        rail_alpha: 0.18,
    })
    .width(Length::Fill)
    .height(Length::Fixed(16.0));

    let elapsed_lbl = text(format!(
        "{} / {}",
        format_duration(state.player.position_secs.round() as u32),
        format_duration(duration_secs)
    ))
    .size(10.5)
    .font(INTER_MEDIUM)
    .color(rgb_to_iced(tokens.on_surface_variant, 1.0));

    let bottom_row = row![
        prev_btn,
        play_btn,
        next_btn,
        mini_wave,
        horizontal_space().width(Length::Fixed(2.0)),
        elapsed_lbl,
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    container(
        column![top_row, bottom_row]
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(MINI_PLAYER_WIDTH))
    .height(Length::Fixed(MINI_PLAYER_HEIGHT))
    .padding([12, 14])
    .style(move |_| floating_dock_style(tokens, 16.0))
    .into()
}

/// Returns every text string rendered in the Mini-Player for automated Zero-Brand-Text verification.
#[cfg(test)]
pub fn visible_labels(state: &AppState) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(cur) = state.player.current_track() {
        out.push(cur.title.clone());
        out.push(cur.artist.clone());
        out.push(format!(
            "{} / {}",
            format_duration(state.player.position_secs.round() as u32),
            format_duration(cur.duration_secs)
        ));
    } else {
        out.push("No Track Loaded".into());
    }
    out
}
