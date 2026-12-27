//! Fullscreen Expanded Player (`src/ui/sanctuary.rs`).
//!
//! Layers, back to front:
//! - Soft blurred cover light (`blurred_aura_backdrop`) + animated ambient wash with a readable scrim.
//! - Left: large rounded cover, then title, actions, progress and round Play/Pause controls.
//! - Right: centered synced lyrics (no highlight box, invisible scrollbar) or the queue.
//! - Bottom: 2-tab `[Paroles | File d'attente]` capsule. No clip toggle on Desktop.

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, column, container, horizontal_space, image as iced_image, mouse_area, row, scrollable,
    slider, stack, text, Column, Space,
};
use iced::widget::text::Wrapping;
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};

use super::artwork::{blurred_aura_backdrop, cover_art};
use super::lyrics_view::{invisible_vertical_scrollbar, lyrics_view, LyricsLook};
use super::icons::{icon_rgb, Icon};
use super::sanctuary_stage::{
    adaptive_capsule_pair, queue_track_button, stage_icon_btn, stage_text_btn, CapsuleHalf,
    GreenDotCanvas,
};
use super::topbar::frameless_window_controls;
use super::widgets::{
    m3_slider_style, m3_stage_play_fab_ink, m3_stage_play_fab_style, LivingCoverCanvas,
    PixelWaveScrubber, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL,
    M3_SHAPE_XL,
};
use crate::state::player::{format_duration, DesktopPlayerTab, RepeatMode};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Renders the fullscreen Expanded Player.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let stage = state.current_stage_palette();

    let (title, artist, track_id, duration_secs, cover_url, samples) =
        if let Some(cur) = state.player.current_track() {
            let resolved_samples = state
                .artwork
                .palette_for(cur.cover_url.as_deref(), cur.cover_samples());
            (
                cur.title.clone(),
                cur.artist.clone(),
                cur.id.clone(),
                cur.duration_secs,
                cur.cover_url.as_deref(),
                resolved_samples,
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

    // Back layer: soft blurred cover light + ambient wash with a readable scrim.
    let aura_layer = blurred_aura_backdrop(state, cover_url);
    let has_aura = aura_layer.is_some();
    let ambient_canvas: Element<'a, Message> = Canvas::new(LivingCoverCanvas {
        samples,
        stage,
        phase: state.player.wave_phase,
        parallax_x: state.player.parallax_x,
        parallax_y: state.player.parallax_y,
        has_aura_backdrop: has_aura,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    // Header (`52px`): `[Collapse]` left, `[Remote device] [Mini] [- o x]` right.
    let collapse_btn = button(
        container(icon_rgb(Icon::Collapse, 15.0, stage.pill_active_ink))
            .center_x(Length::Fixed(36.0))
            .center_y(Length::Fixed(36.0)),
    )
    .on_press(Message::SetExpandedSanctuary(false))
    .padding(0)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(stage.pill_bg.to_iced())),
        text_color: rgb_to_iced(stage.pill_active_ink, 1.0),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: stage.pill_border.to_iced(),
        },
        ..button::Style::default()
    });

    let remote_output = !matches!(
        state.network.active_output(),
        engine::connect::ActiveOutputTarget::Local
    );
    let green_dot = Canvas::new(GreenDotCanvas {
        rgb: tokens.success,
    })
    .width(Length::Fixed(7.0))
    .height(Length::Fixed(7.0));

    let host_pill = container(
        row![
            green_dot,
            text(state.active_connect_output_label().to_owned())
                .size(11.5)
                .font(GOOGLE_SANS_SEMIBOLD)
                .color(rgb_to_iced(stage.pill_active_ink, 1.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 11])
    .style(move |_| container::Style {
        background: Some(Background::Color(stage.pill_bg.to_iced())),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: stage.pill_border.to_iced(),
        },
        ..container::Style::default()
    });

    let mini_btn = stage_icon_btn(
        stage,
        Icon::MiniPlayer,
        15.0,
        state.os_runtime.window_modes.mode.is_mini(),
        Some(Message::ToggleMiniPlayer),
    );

    let left_drag = mouse_area(Space::with_width(Length::Fill).height(Length::Fixed(52.0)))
        .on_press(Message::WindowDragStart);
    let right_drag = mouse_area(Space::with_width(Length::Fill).height(Length::Fixed(52.0)))
        .on_press(Message::WindowDragStart);

    let top_header = container(
        row![
            row![collapse_btn, left_drag]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(1)),
            {
                let mut right = row![right_drag].spacing(8).align_y(Alignment::Center);
                if remote_output {
                    right = right.push(host_pill);
                }
                right
                    .push(mini_btn)
                    .push(frameless_window_controls(
                        stage.body_ink,
                        stage.muted_ink,
                        tokens.error,
                        state.window_maximized,
                    ))
                    .width(Length::FillPortion(1))
            },
        ]
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .padding([0, 14]),
    )
    .width(Length::Fill)
    .height(Length::Fixed(52.0))
    .center_y(Length::Fixed(52.0));

    let has_track = !track_id.is_empty();
    let liked = state.library.is_liked(&track_id);
    let in_playlist = state.library.is_in_playlist(&track_id);
    let downloaded = state.library.is_downloaded(&track_id);

    // Large rounded cover (pre-rounded HD texture, contained so all four corners stay visible).
    let cover_el: Element<'a, Message> = match cover_url.and_then(|u| state.artwork.get(u)) {
        Some(loaded) => iced_image::Image::new(
            loaded.sharp.clone().unwrap_or_else(|| loaded.card.clone()),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::Contain)
        .into(),
        None => cover_art(state, None, samples, 320.0, 320.0, M3_SHAPE_XL),
    };
    let upper_left: Element<'a, Message> = container(cover_el)
        .width(Length::Fill)
        .max_width(440.0)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into();

    let playing = state.player.playing;
    let scrubber = Canvas::new(PixelWaveScrubber {
        position_secs: state.player.position_secs,
        duration_secs: f64::from(duration_secs),
        playing,
        phase: state.player.wave_phase,
        active_rgb: stage.body_ink,
        rail_rgb: stage.muted_ink,
        rail_alpha: 0.34,
    })
    .width(Length::Fill)
    .height(Length::Fixed(22.0));

    let fab_ink = m3_stage_play_fab_ink(stage);
    let play_btn = button(
        container(icon_rgb(
            if playing { Icon::Pause } else { Icon::Play },
            20.0,
            fab_ink,
        ))
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(52.0))
        .center_x(Length::Fixed(52.0))
        .center_y(Length::Fixed(52.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, status| m3_stage_play_fab_style(stage, playing, status));

    let artist_line: Element<'a, Message> = if downloaded {
        row![
            container(icon_rgb(Icon::Check, 10.0, tokens.on_primary))
                .width(Length::Fixed(15.0))
                .height(Length::Fixed(15.0))
                .center_x(Length::Fixed(15.0))
                .center_y(Length::Fixed(15.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(rgb_to_iced(tokens.success, 1.0))),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..container::Style::default()
                }),
            text(artist)
                .size(14.5)
                .font(GOOGLE_SANS_MEDIUM)
                .color(rgb_to_iced(stage.muted_ink, 1.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        text(artist)
            .size(14.5)
            .font(GOOGLE_SANS_MEDIUM)
            .color(rgb_to_iced(stage.muted_ink, 1.0))
            .into()
    };

    let repeat_icon = if state.player.repeat == RepeatMode::One {
        Icon::RepeatOne
    } else {
        Icon::Repeat
    };
    let vol_icon = if state.player.effective_volume() == 0 {
        Icon::VolumeMuted
    } else {
        Icon::VolumeHigh
    };

    let controls_stack = column![
        row![
            column![
                text(title)
                    .size(26)
                    .font(GOOGLE_SANS_BOLD)
                    .wrapping(Wrapping::WordOrGlyph)
                    .color(rgb_to_iced(stage.body_ink, 1.0)),
                artist_line,
            ]
            .spacing(3)
            .width(Length::Fill),
            stage_icon_btn(
                stage,
                if liked {
                    Icon::HeartFilled
                } else {
                    Icon::HeartOutline
                },
                16.5,
                liked,
                has_track.then(|| Message::ToggleLike(track_id.clone())),
            ),
            stage_icon_btn(
                stage,
                if in_playlist {
                    Icon::PlaylistDone
                } else {
                    Icon::PlaylistAdd
                },
                16.5,
                in_playlist,
                has_track.then(|| Message::TogglePlaylistSave(track_id.clone())),
            ),
            stage_icon_btn(
                stage,
                Icon::MoreVert,
                16.5,
                false,
                has_track.then_some(Message::OpenTrackOverflow(track_id)),
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
        column![
            scrubber,
            row![
                text(format_duration(state.player.position_secs.round() as u32))
                    .size(11.5)
                    .font(GOOGLE_SANS_MEDIUM)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
                horizontal_space(),
                text(format_duration(duration_secs))
                    .size(11.5)
                    .font(GOOGLE_SANS_MEDIUM)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
            ],
        ]
        .spacing(2),
        row![
            horizontal_space(),
            stage_icon_btn(
                stage,
                Icon::Shuffle,
                16.5,
                state.player.shuffle,
                Some(Message::ToggleShuffle),
            ),
            stage_icon_btn(stage, Icon::SkipPrev, 18.0, false, Some(Message::PrevTrack)),
            play_btn,
            stage_icon_btn(stage, Icon::SkipNext, 18.0, false, Some(Message::NextTrack)),
            stage_icon_btn(
                stage,
                repeat_icon,
                16.5,
                state.player.repeat != RepeatMode::Off,
                Some(Message::CycleRepeat),
            ),
            horizontal_space(),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
        row![
            stage_icon_btn(
                stage,
                vol_icon,
                14.5,
                state.player.muted,
                Some(Message::ToggleMute),
            ),
            slider(0..=100, state.player.effective_volume(), Message::VolumeChanged)
                .width(Length::Fill)
                .style(move |_, status| {
                    m3_slider_style(tokens.primary, stage.muted_ink, 0.30, status)
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .max_width(452.0);

    let left_stage = container(
        column![
            upper_left,
            Space::with_height(24.0),
            container(controls_stack)
                .width(Length::Fill)
                .center_x(Length::Fill),
            Space::with_height(8.0),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding([12, 40])
    .width(Length::FillPortion(10))
    .height(Length::Fill);

    // Right column: synced lyrics or the queue.
    let right_content: Element<'a, Message> = match state.player.active_tab {
        DesktopPlayerTab::Lyrics => lyrics_view(
            state,
            LyricsLook {
                active_ink: stage.body_ink,
                idle_ink: stage.muted_ink,
                active_size: 27.0,
                idle_size: 20.0,
                centered: true,
                edge_space: 200.0,
            },
        ),
        DesktopPlayerTab::Queue => {
            let has_upcoming = state.player.current_index + 1 < state.player.queue.len();
            let mut q_hdr = row![
                text(tr.queue_heading_upper)
                    .size(12)
                    .font(GOOGLE_SANS_BOLD)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
                horizontal_space(),
            ]
            .align_y(Alignment::Center);

            if has_upcoming {
                q_hdr = q_hdr.push(stage_text_btn(
                    stage,
                    tr.queue_clear_cta,
                    false,
                    Message::ClearUpcomingQueue,
                ));
            }

            let mut q_list = Column::new().spacing(6);
            if state.player.queue.is_empty() {
                q_list = q_list.push(
                    text(tr.queue_empty)
                        .size(14)
                        .color(rgb_to_iced(stage.muted_ink, 1.0)),
                );
            } else {
                if let Some(cur) = state.player.current_track() {
                    q_list = q_list.push(queue_track_button(state, stage, cur, true));
                }
                if has_upcoming {
                    q_list = q_list.push(
                        container(
                            text(tr.queue_up_next_upper)
                                .size(11.5)
                                .font(GOOGLE_SANS_BOLD)
                                .color(rgb_to_iced(stage.muted_ink, 0.92)),
                        )
                        .padding([8, 4]),
                    );
                    for trk in &state.player.queue[(state.player.current_index + 1)..] {
                        q_list = q_list.push(queue_track_button(state, stage, trk, false));
                    }
                }
            }

            column![
                q_hdr,
                scrollable(q_list)
                    .direction(invisible_vertical_scrollbar())
                    .height(Length::Fill)
            ]
                .spacing(10)
                .height(Length::Fill)
                .into()
        }
    };

    let right_stage = container(right_content)
        .padding([20, 34])
        .width(Length::FillPortion(11))
        .height(Length::Fill);

    let lyrics_selected = state.player.active_tab == DesktopPlayerTab::Lyrics;
    let bottom_capsule = container(adaptive_capsule_pair(
        stage,
        316.0,
        CapsuleHalf {
            icon: Some(Icon::Lyrics),
            label: DesktopPlayerTab::Lyrics.label_for(tr),
            active: lyrics_selected,
            on_press: Some(Message::SelectDesktopTab(DesktopPlayerTab::Lyrics)),
        },
        CapsuleHalf {
            icon: Some(Icon::Queue),
            label: DesktopPlayerTab::Queue.label_for(tr),
            active: !lyrics_selected,
            on_press: Some(Message::SelectDesktopTab(DesktopPlayerTab::Queue)),
        },
    ))
    .width(Length::Fill)
    .center_x(Length::Fill)
    .padding([8, 0]);

    let foreground: Element<'a, Message> = column![
        top_header,
        row![left_stage, right_stage].height(Length::Fill),
        bottom_capsule,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(3);
    if let Some(aura) = aura_layer {
        layers.push(aura);
    }
    layers.push(ambient_canvas);
    layers.push(foreground);

    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
