//! Floating Espresso Material 3 Expressive `PlayerBar` and docked `340px` right `Lyrics | Queue`
//! panel (`src/ui/player_bar.rs`).
//!
//! Enforces the Desktop Player Rule:
//! - Strictly 2 player panel tabs (`Lyrics` and `Queue`) -- zero Focus mode and zero Sleep Timer.
//! - Real GPU cover art (`cover_art`) + real synced lyrics (4-tier + LRCLIB).
//! - Material 3 Expressive morphing Play/Pause FAB (circle paused -> rounded square playing).
//! - 120 Hz Material 3 Expressive wavy Canvas scrubber + round interactive thumb.
//! - Real OS hostname / Connect peer in the output pill (vector Devices icon + output name).

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, text, Column,
};
use iced::{Alignment, Background, Border, Element, Length};

use super::artwork::cover_art;
use super::icons::{icon_rgb, Icon};
use super::widgets::{
    floating_dock_style, ghost_button_style, m3_filter_chip_style, m3_icon_button_style,
    m3_play_fab_style, m3_segmented_group_style, m3_segmented_item_style, m3_slider_style,
    PixelWaveScrubber, INTER_BOLD, INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD, M3_SHAPE_FULL,
    M3_SHAPE_MD, M3_SHAPE_SM, M3_SHAPE_XS,
};
use crate::state::navigation::{SettingsSection, ViewRoute};
use crate::state::player::{format_duration, DesktopPlayerTab, RepeatMode};
use crate::state::{AppState, Message, RIGHT_DOCK_WIDTH};
use crate::theme::rgb_to_iced;

/// Renders the symmetric 2-tab (`50% / 50%`) M3 segmented `Lyrics | Queue` capsule for the dock.
fn two_tab_capsule<'a>(state: &AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let active_tab = state.player.active_tab;

    let tab_btn = |tab: DesktopPlayerTab| {
        let selected = active_tab == tab;
        button(
            container(
                text(tab.label_for(tr))
                    .size(12.5)
                    .font(if selected { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .on_press(Message::SelectDesktopTab(tab))
        .width(Length::FillPortion(1))
        .padding([7, 10])
        .style(move |_, status| m3_segmented_item_style(tokens, selected, status))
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
    .padding(3)
    .style(move |_| m3_segmented_group_style(tokens))
    .into()
}

/// Renders the docked `340px` right `Lyrics | Queue` side panel.
pub fn docked_right_panel<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let active_tab = state.player.active_tab;

    let close_btn = button(icon_rgb(Icon::Close, 14.0, tokens.on_surface_variant))
        .on_press(Message::ToggleDockTab(active_tab))
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let header = row![two_tab_capsule(state), close_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    let body: Element<'a, Message> = match active_tab {
        DesktopPlayerTab::Lyrics => {
            let active_idx = state.player.active_lyric_index();
            let mut lyric_col = Column::new().spacing(8);
            if let Some(track) = state.player.current_track() {
                if track.lyrics.lines.is_empty() {
                    let msg = if track.lyrics_loaded {
                        tr.lyrics_none
                    } else {
                        tr.lyrics_loading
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
                                rgb_to_iced(tokens.on_secondary_container, 1.0)
                            } else {
                                rgb_to_iced(tokens.on_surface_variant, 0.84)
                            });
                        let mut btn = button(line_txt)
                            .width(Length::Fill)
                            .padding([8, 12])
                            .style(move |_, status| {
                                ghost_button_style(tokens, is_active, M3_SHAPE_MD, status)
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
                    text(tr.lyrics_empty_prompt)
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
                    text(tr.queue_empty)
                        .size(13)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                );
            } else {
                for (idx, trk) in state.player.queue.iter().enumerate() {
                    let is_playing = idx == state.player.current_index;
                    let id = trk.id.clone();
                    let title_color = if is_playing {
                        rgb_to_iced(tokens.on_secondary_container, 1.0)
                    } else {
                        rgb_to_iced(tokens.on_surface, 1.0)
                    };
                    let artist_color = if is_playing {
                        rgb_to_iced(tokens.on_secondary_container, 0.86)
                    } else {
                        rgb_to_iced(tokens.on_surface_variant, 1.0)
                    };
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
                                        M3_SHAPE_SM,
                                    ),
                                    column![
                                        text(trk.title.clone())
                                            .size(12.5)
                                            .font(if is_playing {
                                                INTER_BOLD
                                            } else {
                                                INTER_SEMIBOLD
                                            })
                                            .color(title_color),
                                        text(trk.artist.clone()).size(11).color(artist_color),
                                    ]
                                    .spacing(1),
                                ]
                                .spacing(9)
                                .align_y(Alignment::Center),
                            )
                            .on_press(Message::PlayTrackById(id))
                            .width(Length::Fill)
                            .padding([6, 8])
                            .style(move |_, status| {
                                ghost_button_style(tokens, is_playing, M3_SHAPE_MD, status)
                            }),
                            button(icon_rgb(Icon::Close, 12.0, tokens.on_surface_variant))
                                .on_press(Message::RemoveQueueIndex(idx))
                                .padding([6, 7])
                                .style(move |_, status| m3_icon_button_style(tokens, false, status)),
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

/// Renders the floating Espresso Material 3 Expressive `PlayerBar`.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let bar_height = state.density.player_bar_height();
    let playing = state.player.playing;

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
                tr.player_no_track.to_owned(),
                "\u{2014}".into(),
                String::new(),
                String::new(),
                0,
                None,
                crate::theme::CoverPaletteSamples::from_hue(28),
            )
        };

    let has_track = !track_id.is_empty();
    let liked = state.library.is_liked(&track_id);
    let in_playlist = state.library.is_in_playlist(&track_id);

    let cover_btn = button(cover_art(
        state,
        cover_url,
        cover_samples,
        48.0,
        48.0,
        M3_SHAPE_MD,
    ))
    .on_press(Message::ToggleExpandedSanctuary)
    .padding(0)
    .style(move |_, status| ghost_button_style(tokens, false, M3_SHAPE_MD, status));

    let artist_el: Element<'a, Message> = if !artist_id.is_empty() {
        button(
            text(artist)
                .size(11.5)
                .font(INTER_REGULAR)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        )
        .on_press(Message::Navigate(ViewRoute::Artist(artist_id)))
        .padding(0)
        .style(move |_, status| ghost_button_style(tokens, false, M3_SHAPE_XS, status))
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
    let mut like_btn = button(icon_rgb(
        if liked {
            Icon::HeartFilled
        } else {
            Icon::HeartOutline
        },
        15.0,
        if liked {
            tokens.primary
        } else {
            tokens.on_surface_variant
        },
    ))
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, false, status));
    if has_track {
        like_btn = like_btn.on_press(Message::ToggleLike(like_id));
    }

    let mut pl_btn = button(icon_rgb(
        if in_playlist {
            Icon::PlaylistDone
        } else {
            Icon::PlaylistAdd
        },
        15.5,
        if in_playlist {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, in_playlist, status));
    if has_track {
        pl_btn = pl_btn.on_press(Message::TogglePlaylistSave(track_id));
    }

    let left_cluster = row![cover_btn, meta_col, like_btn, pl_btn]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

    let shuffle_on = state.player.shuffle;
    let shuffle_btn = button(icon_rgb(
        Icon::Shuffle,
        15.0,
        if shuffle_on {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::ToggleShuffle)
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, shuffle_on, status));

    let prev_btn = button(icon_rgb(Icon::SkipPrev, 15.5, tokens.on_surface))
        .on_press(Message::PrevTrack)
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    // Material 3 Expressive Morphing Play/Pause FAB (circle when paused -> rounded-square when playing).
    let play_cta = button(
        container(icon_rgb(
            if playing { Icon::Pause } else { Icon::Play },
            15.5,
            tokens.play_cta_ink,
        ))
        .center_x(Length::Fixed(38.0))
        .center_y(Length::Fixed(38.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, status| m3_play_fab_style(tokens, playing, false, status));

    let next_btn = button(icon_rgb(Icon::SkipNext, 15.5, tokens.on_surface))
        .on_press(Message::NextTrack)
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let repeat_active = state.player.repeat != RepeatMode::Off;
    let repeat_icon = if state.player.repeat == RepeatMode::One {
        Icon::RepeatOne
    } else {
        Icon::Repeat
    };
    let repeat_btn = button(icon_rgb(
        repeat_icon,
        15.0,
        if repeat_active {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::CycleRepeat)
    .padding([6, 8])
    .style(move |_, status| m3_icon_button_style(tokens, repeat_active, status));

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
        playing,
        phase: state.player.wave_phase,
        active_rgb: tokens.primary,
        rail_rgb: tokens.surface_container_highest,
        rail_alpha: 1.0,
    })
    .width(Length::Fill)
    .height(Length::Fixed(22.0));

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

    let mut tab_toggles = iced::widget::Row::new().spacing(5).align_y(Alignment::Center);
    for tab in DesktopPlayerTab::ALL {
        let is_open = state.player.right_dock_open && state.player.active_tab == tab;
        let tab_icon = match tab {
            DesktopPlayerTab::Lyrics => Icon::Lyrics,
            DesktopPlayerTab::Queue => Icon::Queue,
        };
        let ic_rgb = if is_open {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        };
        tab_toggles = tab_toggles.push(
            button(
                row![
                    icon_rgb(tab_icon, 13.0, ic_rgb),
                    text(tab.label_for(tr))
                        .size(11.5)
                        .font(if is_open { INTER_SEMIBOLD } else { INTER_MEDIUM }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleDockTab(tab))
            .padding([5, 10])
            .style(move |_, status| m3_filter_chip_style(tokens, is_open, status)),
        );
    }

    let hostname_pill = button(
        row![
            icon_rgb(Icon::Devices, 13.0, tokens.success),
            text(state.active_connect_output_label().to_owned())
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface, 0.94)),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenSettings(SettingsSection::Connections))
    .padding([5, 10])
    .style(move |_, status| {
        let mut s = m3_icon_button_style(tokens, false, status);
        s.background = Some(Background::Color(rgb_to_iced(
            tokens.surface_container_high,
            1.0,
        )));
        s.border = Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: rgb_to_iced(tokens.outline_variant, 0.65),
        };
        s
    });

    let mute_icon = if state.player.effective_volume() == 0 {
        Icon::VolumeMuted
    } else {
        Icon::VolumeHigh
    };
    let muted = state.player.muted;
    let mute_btn = button(icon_rgb(
        mute_icon,
        15.0,
        if muted {
            tokens.on_secondary_container
        } else {
            tokens.on_surface_variant
        },
    ))
    .on_press(Message::ToggleMute)
    .padding([6, 7])
    .style(move |_, status| m3_icon_button_style(tokens, muted, status));

    let vol_slider = slider(0..=100, state.player.effective_volume(), Message::VolumeChanged)
        .width(Length::Fixed(80.0))
        .style(move |_, status| {
            m3_slider_style(tokens.primary, tokens.surface_container_highest, 1.0, status)
        });

    let expand_btn = button(icon_rgb(Icon::Expand, 14.5, tokens.on_surface_variant))
        .on_press(Message::ToggleExpandedSanctuary)
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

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
                .spacing(14)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(bar_height))
        .padding([8, 16])
        .style(move |_| floating_dock_style(tokens, 24.0)),
    )
    .padding([6, 12])
    .width(Length::Fill)
    .into()
}
