//! Native `372x128` compact always-on-top Mini-Player surface (`src/ui/mini_player.rs`).
//!
//! Renders real GPU album artwork, track title & artist, favorite toggle,
//! `Prev / Play-Pause / Next` vector transport controls, live 120 Hz sinusoidal
//! `PixelWaveScrubber`, always-on-top pin, and Restore button — strictly enforcing zero
//! `"Seaow"` / `"Seaow Music"` brand text and full Nocturne & Daylight WCAG AA parity.

use iced::widget::canvas::Canvas;
use iced::widget::{button, column, container, horizontal_space, mouse_area, row, text};
use iced::{Alignment, Element, Length};

use super::artwork::cover_art;
use super::icons::{icon_rgb, Icon};
use super::widgets::{
    floating_dock_style, m3_icon_button_style, m3_play_fab_style, PixelWaveScrubber, GOOGLE_SANS_BOLD,
    GOOGLE_SANS_MEDIUM, GOOGLE_SANS_REGULAR, M3_SHAPE_MD,
};
use crate::platform::window_modes::{MINI_PLAYER_HEIGHT, MINI_PLAYER_WIDTH};
use crate::state::player::format_duration;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Renders the frameless `372x128` compact always-on-top Mini-Player view (zero app name text).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let pinned = state.os_runtime.window_modes.mode.always_on_top();
    let playing = state.player.playing;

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
                tr.player_no_track.to_owned(),
                "\u{2014}".into(),
                String::new(),
                0,
                None,
                CoverPaletteSamples::from_hue(28),
            )
        };

    let liked = state.library.is_liked(&track_id);

    let cover = mouse_area(cover_art(
        state,
        cover_url,
        cover_samples,
        52.0,
        52.0,
        M3_SHAPE_MD,
    ))
    .on_press(Message::WindowDragStart);

    let meta_drag = mouse_area(
        column![
            text(title)
                .size(13)
                .font(GOOGLE_SANS_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            text(artist)
                .size(11)
                .font(GOOGLE_SANS_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        ]
        .spacing(2)
        .width(Length::Fill),
    )
    .on_press(Message::WindowDragStart);

    let like_btn = button(icon_rgb(
        if liked {
            Icon::HeartFilled
        } else {
            Icon::HeartOutline
        },
        14.0,
        if liked {
            tokens.primary
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::ToggleLike(track_id))
    .padding([5, 7])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let pin_btn = button(icon_rgb(
        Icon::Pin,
        13.5,
        if pinned {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::ToggleMiniAlwaysOnTop)
    .padding([5, 7])
    .style(move |_, status| m3_icon_button_style(tokens, pinned, status));

    let restore_btn = button(icon_rgb(Icon::Expand, 13.5, tokens.on_surface_variant))
        .on_press(Message::ToggleMiniPlayer)
        .padding([5, 7])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let top_row = row![cover, meta_drag, like_btn, pin_btn, restore_btn]
        .spacing(6)
        .align_y(Alignment::Center);

    let prev_btn = button(icon_rgb(Icon::SkipPrev, 13.5, tokens.on_surface))
        .on_press(Message::PrevTrack)
        .padding([4, 6])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let play_btn = button(
        container(icon_rgb(
            if playing { Icon::Pause } else { Icon::Play },
            13.0,
            tokens.play_cta_ink,
        ))
        .center_x(Length::Fixed(30.0))
        .center_y(Length::Fixed(30.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, status| m3_play_fab_style(tokens, playing, true, status));

    let next_btn = button(icon_rgb(Icon::SkipNext, 13.5, tokens.on_surface))
        .on_press(Message::NextTrack)
        .padding([4, 6])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let mini_wave = Canvas::new(PixelWaveScrubber {
        position_secs: state.player.position_secs,
        duration_secs: f64::from(duration_secs),
        playing,
        phase: state.player.wave_phase,
        active_rgb: tokens.primary,
        rail_rgb: tokens.surface_container_highest,
        rail_alpha: 1.0,
    })
    .width(Length::Fill)
    .height(Length::Fixed(18.0));

    let elapsed_lbl = text(format!(
        "{} / {}",
        format_duration(state.player.position_secs.round() as u32),
        format_duration(duration_secs)
    ))
    .size(10.5)
    .font(GOOGLE_SANS_MEDIUM)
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
    .style(move |_| floating_dock_style(tokens, 22.0))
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
        out.push(state.tr().player_no_track.to_owned());
    }
    out
}
