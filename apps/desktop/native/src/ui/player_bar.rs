//! Floating Desktop v3 `PlayerBar` and docked `340px` right `Lyrics | Queue` panel.
//!
//! Enforces the Desktop Player Rule:
//! - Strictly 2 player panel tabs (`Lyrics` and `Queue`) — zero Focus mode and zero Sleep Timer.
//! - Real GPU cover art (`cover_art`) + real synced lyrics (4-tier + LRCLIB).
//! - 120 Hz sinusoidal `PixelWave` interactive Canvas scrubber.
//! - Real OS hostname / Connect peer in the output pill (`● <Output>`).
//! - Inline crimson volume slider directly in `PlayerBar`.

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, text, Column,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::cover_art;
use super::widgets::{
    crimson_slider_style, floating_dock_style, ghost_button_style, PixelWaveScrubber, INTER_BOLD,
    INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::state::navigation::ViewRoute;
use crate::state::player::{format_duration, DesktopPlayerTab, RepeatMode};
use crate::state::{AppState, Message, RIGHT_DOCK_WIDTH};
use crate::theme::rgb_to_iced;

/// Renders the symmetric 2-tab (`50% / 50%`) `Lyrics | Queue` capsule used in the right dock.
fn two_tab_capsule<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let active_tab = state.player.active_tab;

    let tab_btn = |tab: DesktopPlayerTab| {
        let selected = active_tab == tab;
        button(
            container(
                text(tab.label())
                    .size(12.5)
                    .font(if selected { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .on_press(Message::SelectDesktopTab(tab))
        .width(Length::FillPortion(1))
        .padding([7, 10])
        .style(move |_, _| {
            if selected {
                button::Style {
                    background: Some(Background::Color(tokens.v3_pill_thumb.to_iced())),
                    text_color: rgb_to_iced(tokens.on_surface, 1.0),
                    border: Border {
                        radius: 16.0.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }
            } else {
                button::Style {
                    background: None,
                    text_color: rgb_to_iced(tokens.on_surface_variant, 1.0),
                    border: Border {
                        radius: 16.0.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }
            }
        })
    };

    container(
        row![
            tab_btn(DesktopPlayerTab::Lyrics),
            tab_btn(DesktopPlayerTab::Queue),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(4)
    .style(move |_| container::Style {
        background: Some(Background::Color(tokens.v3_pill_bg.to_iced())),
        border: Border {
            radius: 20.0.into(),
            width: 1.0,
            color: tokens.v3_pill_border.to_iced(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Renders the docked `340px` right `Lyrics | Queue` side panel.
pub fn docked_right_panel<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let active_tab = state.player.active_tab;

    let close_btn = button(text("\u{00d7}").size(16))
        .on_press(Message::ToggleDockTab(active_tab))
        .padding([4, 9])
        .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let header = row![two_tab_capsule(state), close_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    let body: Element<'a, Message> = match active_tab {
        DesktopPlayerTab::Lyrics => {
            let active_idx = state.player.active_lyric_index();
            let mut lyric_col = Column::new().spacing(10);
            if let Some(track) = state.player.current_track() {
                if track.lyrics.lines.is_empty() {
                    let msg = if track.lyrics_loaded {
                        "No lyrics available for this track."
                    } else {
                        "Fetching synced lyrics\u{2026}"
                    };
                    lyric_col = lyric_col.push(
                        text(msg)
                            .size(13)
                            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                    );
                } else {
                    for (idx, line) in track.lyrics.lines.iter().enumerate() {
                        let is_active = active_idx == Some(idx);
                        let line_txt = text(line.text.clone())
                            .size(if is_active { 16.0 } else { 13.5 })
                            .font(if is_active { INTER_BOLD } else { INTER_MEDIUM })
                            .color(if is_active {
                                rgb_to_iced(tokens.on_surface, 1.0)
                            } else {
                                rgb_to_iced(tokens.on_surface_variant, 0.78)
                            });
                        let mut btn = button(line_txt)
                            .width(Length::Fill)
                            .padding([8, 10])
                            .style(move |_, status| {
                                ghost_button_style(tokens, is_active, 10.0, status)
                            });
                        if let Some(ms) = line.start_ms {
                            btn = btn.on_press(Message::SeekTo((ms as f64) / 1000.0));
                        }
                        lyric_col = lyric_col.push(btn);
                    }
                    if let Some(source) = &track.lyrics.source {
                        lyric_col = lyric_col.push(
                            text(source.clone())
                                .size(11)
                                .color(rgb_to_iced(tokens.outline, 0.9)),
                        );
                    }
                }
            } else {
                lyric_col = lyric_col.push(
                    text("Play a track to display synced lyrics.")
                        .size(13)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                );
            }
            scrollable(lyric_col).height(Length::Fill).into()
        }
        DesktopPlayerTab::Queue => {
            let mut queue_col = Column::new().spacing(4);
            if state.player.queue.is_empty() {
                queue_col = queue_col.push(
                    text("Queue is empty.")
                        .size(13)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                );
            } else {
                for (idx, trk) in state.player.queue.iter().enumerate() {
                    let is_playing = idx == state.player.current_index;
                    let id = trk.id.clone();
                    queue_col = queue_col.push(
                        row![
                            button(
                                row![
                                    cover_art(
                                        state,
                                        trk.cover_url.as_deref(),
                                        trk.cover_samples(),
                                        34.0,
                                        34.0,
                                        6.0,
                                    ),
                                    column![
                                        text(trk.title.clone())
                                            .size(12.5)
                                            .font(if is_playing {
                                                INTER_BOLD
                                            } else {
                                                INTER_SEMIBOLD
                                            })
                                            .color(if is_playing {
                                                rgb_to_iced(tokens.primary, 1.0)
                                            } else {
                                                rgb_to_iced(tokens.on_surface, 1.0)
                                            }),
                                        text(trk.artist.clone())
                                            .size(11)
                                            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                                    ]
                                    .spacing(1),
                                ]
                                .spacing(9)
                                .align_y(Alignment::Center),
                            )
                            .on_press(Message::PlayTrackById(id))
                            .width(Length::Fill)
                            .padding([5, 7])
                            .style(move |_, status| {
                                ghost_button_style(tokens, is_playing, 9.0, status)
                            }),
                            button(text("\u{00d7}").size(13))
                                .on_press(Message::RemoveQueueIndex(idx))
                                .padding([4, 7])
                                .style(move |_, status| {
                                    ghost_button_style(tokens, false, 7.0, status)
                                }),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    );
                }
            }
            scrollable(queue_col).height(Length::Fill).into()
        }
    };

    container(column![header, body].spacing(12))
        .width(Length::Fixed(RIGHT_DOCK_WIDTH))
        .height(Length::Fill)
        .padding(14)
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(
                tokens.surface_container_low,
                1.0,
            ))),
            border: Border {
                radius: 0.0.into(),
                width: 1.0,
                color: tokens.v3_sidebar_border.to_iced(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Renders the floating Desktop v3 `PlayerBar`.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let bar_height = state.density.player_bar_height();

    let (title, artist, artist_id, track_id, duration_secs, cover_url, cover_samples) =
        if let Some(cur) = state.player.current_track() {
            (
                cur.title.clone(),
                cur.artist.clone(),
                cur.artist_id.clone(),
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
                String::new(),
                0,
                None,
                crate::theme::CoverPaletteSamples::from_hue(346),
            )
        };

    let has_track = !track_id.is_empty();
    let liked = state.library.is_liked(&track_id);
    let in_playlist = state.library.is_in_playlist(&track_id);

    let cover_btn = button(cover_art(state, cover_url, cover_samples, 48.0, 48.0, 10.0))
        .on_press(Message::ToggleExpandedSanctuary)
        .padding(0)
        .style(move |_, status| ghost_button_style(tokens, false, 10.0, status));

    let artist_el: Element<'a, Message> = if !artist_id.is_empty() {
        button(
            text(artist)
                .size(11.5)
                .font(INTER_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .on_press(Message::Navigate(ViewRoute::Artist(artist_id)))
        .padding(0)
        .style(move |_, status| ghost_button_style(tokens, false, 4.0, status))
        .into()
    } else {
        text(artist)
            .size(11.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0))
            .into()
    };

    let meta_col = column![
        text(title)
            .size(13.5)
            .font(INTER_SEMIBOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        artist_el,
    ]
    .spacing(2);

    let like_id = track_id.clone();
    let mut like_btn = button(
        text(if liked { "\u{2665}" } else { "\u{2661}" })
            .size(15)
            .color(if liked {
                rgb_to_iced(tokens.primary, 1.0)
            } else {
                rgb_to_iced(tokens.on_surface_variant, 1.0)
            }),
    )
    .padding([5, 8])
    .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));
    if has_track {
        like_btn = like_btn.on_press(Message::ToggleLike(like_id));
    }

    let mut pl_btn = button(
        text(if in_playlist {
            "\u{2263}\u{2713}"
        } else {
            "\u{2263}+"
        })
        .size(12)
        .font(INTER_SEMIBOLD)
        .color(if in_playlist {
            rgb_to_iced(tokens.success, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        }),
    )
    .padding([5, 8])
    .style(move |_, status| ghost_button_style(tokens, in_playlist, 8.0, status));
    if has_track {
        pl_btn = pl_btn.on_press(Message::TogglePlaylistSave(track_id));
    }

    let left_cluster = row![cover_btn, meta_col, like_btn, pl_btn]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

    let shuffle_btn = button(text("\u{292e}").size(14))
        .on_press(Message::ToggleShuffle)
        .padding([4, 8])
        .style(move |_, status| ghost_button_style(tokens, state.player.shuffle, 8.0, status));

    let prev_btn = button(text("\u{23ee}").size(15))
        .on_press(Message::PrevTrack)
        .padding([4, 8])
        .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let play_cta = button(
        container(
            text(if state.player.playing {
                "\u{23f8}"
            } else {
                "\u{25b6}"
            })
            .size(14)
            .font(INTER_BOLD),
        )
        .center_x(Length::Fixed(34.0))
        .center_y(Length::Fixed(34.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(rgb_to_iced(tokens.play_cta_bg, 1.0))),
        text_color: rgb_to_iced(tokens.play_cta_ink, 1.0),
        border: Border {
            radius: 17.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    });

    let next_btn = button(text("\u{23ed}").size(15))
        .on_press(Message::NextTrack)
        .padding([4, 8])
        .style(move |_, status| ghost_button_style(tokens, false, 8.0, status));

    let repeat_active = state.player.repeat != RepeatMode::Off;
    let repeat_btn = button(text(state.player.repeat.glyph()).size(14))
        .on_press(Message::CycleRepeat)
        .padding([4, 8])
        .style(move |_, status| ghost_button_style(tokens, repeat_active, 8.0, status));

    let transport_row = row![
        horizontal_space(),
        shuffle_btn,
        prev_btn,
        play_cta,
        next_btn,
        repeat_btn,
        horizontal_space(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let wave_canvas = Canvas::new(PixelWaveScrubber {
        position_secs: state.player.position_secs,
        duration_secs: f64::from(duration_secs),
        playing: state.player.playing,
        phase: state.player.wave_phase,
        active_rgb: tokens.primary,
        rail_rgb: tokens.on_surface,
        rail_alpha: 0.18,
    })
    .width(Length::Fill)
    .height(Length::Fixed(20.0));

    let scrubber_row = row![
        text(format_duration(state.player.position_secs.round() as u32))
            .size(11)
            .font(INTER_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        wave_canvas,
        text(format_duration(duration_secs))
            .size(11)
            .font(INTER_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let center_cluster = column![transport_row, scrubber_row]
        .spacing(4)
        .width(Length::FillPortion(5));

    let mut tab_toggles = iced::widget::Row::new().spacing(4).align_y(Alignment::Center);
    for tab in DesktopPlayerTab::ALL {
        let is_open = state.player.right_dock_open && state.player.active_tab == tab;
        tab_toggles = tab_toggles.push(
            button(text(tab.label()).size(12).font(INTER_MEDIUM))
                .on_press(Message::ToggleDockTab(tab))
                .padding([5, 10])
                .style(move |_, status| ghost_button_style(tokens, is_open, 12.0, status)),
        );
    }

    let hostname_pill = container(
        row![
            text("\u{25cf}")
                .size(9)
                .color(rgb_to_iced(tokens.success, 1.0)),
            text(state.active_connect_output_label().to_owned())
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 0.92)),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([4, 9])
    .style(move |_| container::Style {
        background: Some(Background::Color(tokens.v3_pill_bg.to_iced())),
        border: Border {
            radius: 12.0.into(),
            width: 1.0,
            color: tokens.v3_pill_border.to_iced(),
        },
        ..container::Style::default()
    });

    let mute_glyph = if state.player.effective_volume() == 0 {
        "\u{1f507}"
    } else {
        "\u{1f50a}"
    };
    let mute_btn = button(text(mute_glyph).size(13))
        .on_press(Message::ToggleMute)
        .padding([4, 6])
        .style(move |_, status| ghost_button_style(tokens, state.player.muted, 8.0, status));

    let vol_slider = slider(0..=100, state.player.effective_volume(), Message::VolumeChanged)
        .width(Length::Fixed(86.0))
        .style(move |_, status| {
            crimson_slider_style(tokens.primary, tokens.on_surface, 0.18, status)
        });

    let expand_btn = button(text("\u{2922}").size(15).font(INTER_BOLD))
        .on_press(Message::ToggleExpandedSanctuary)
        .padding([5, 9])
        .style(move |_, status| ghost_button_style(tokens, false, 9.0, status));

    let right_cluster = row![
        horizontal_space(),
        tab_toggles,
        hostname_pill,
        mute_btn,
        vol_slider,
        expand_btn,
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(4));

    container(
        container(
            row![left_cluster, center_cluster, right_cluster]
                .spacing(16)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(bar_height))
        .padding([8, 16])
        .style(move |_| floating_dock_style(tokens, 18.0)),
    )
    .padding([6, 12])
    .width(Length::Fill)
    .into()
}
