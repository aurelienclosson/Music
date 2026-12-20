//! Fullscreen Expanded Sanctuary Player (`src/ui/sanctuary.rs` — `NowPlayingDesktopSplit.svelte` 1:1).
//!
//! Renders the 4-plane borderless immersive stage:
//! - Plane 0: Full-window pre-blurred `64x64` GPU cover aura (`blurred_aura_backdrop`) + ambient field.
//! - Plane 1: True full-bleed left-half `1080p` sharp HD cover (`FillPortion(11)` / `FillPortion(11)`,
//!   edge-to-edge `top: 0, left: 0, bottom: 0`, zero border, zero rounded corners, zero `240x240` box!).
//! - Plane 2: `SanctuaryDissolveCanvas` horizontal center dissolve (`zero vertical seam`) + top/bottom WCAG scrims.
//! - Plane 3: `52px` header, lower-left dissolved controls with `52x52` ROUND Play/Pause circle + slim volume
//!   slider, right-side karaoke lyrics / `FILE D'ATTENTE` (`Vider la file` + `À SUIVRE`), and bottom-center
//!   symmetric 2-tab `[Paroles | File d'attente]` capsule.

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, column, container, horizontal_space, image as iced_image, mouse_area, row, scrollable,
    slider, stack, text, Column, Space,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};

use super::artwork::blurred_aura_backdrop;
use super::icons::{icon_rgb, Icon};
use super::sanctuary_stage::{
    adaptive_capsule_pair, queue_track_button, stage_icon_btn, stage_text_btn, CapsuleHalf,
    GreenDotCanvas, SanctuaryDissolveCanvas,
};
use super::topbar::frameless_window_controls;
use super::widgets::{
    m3_slider_style, m3_stage_play_fab_ink, m3_stage_play_fab_style, LivingCoverCanvas,
    PixelWaveScrubber, GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_LG,
    M3_SHAPE_MD,
};
use crate::state::player::{
    format_duration, DesktopPlayerTab, RepeatMode, SanctuaryMediaMode,
};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, CoverPaletteSamples};

/// Renders the Fullscreen Expanded Sanctuary Player (`NowPlayingDesktopSplit.svelte` 1:1).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let stage = state.current_stage_palette();

    let (title, artist, track_id, duration_secs, has_clip, cover_url, samples) =
        if let Some(cur) = state.player.current_track() {
            let resolved_samples = state
                .artwork
                .palette_for(cur.cover_url.as_deref(), cur.cover_samples());
            (
                cur.title.clone(),
                cur.artist.clone(),
                cur.id.clone(),
                cur.duration_secs,
                cur.has_video_clip,
                cur.cover_url.as_deref(),
                resolved_samples,
            )
        } else {
            (
                tr.player_no_track.to_owned(),
                "\u{2014}".into(),
                String::new(),
                0,
                false,
                None,
                CoverPaletteSamples::from_hue(28),
            )
        };

    let song_active = state.player.media_mode == SanctuaryMediaMode::Song;

    // Plane 0: Full-window pre-blurred 64x64 GPU cover aura + ambient LivingCoverCanvas field.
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

    // Plane 1: True full-bleed left-half `1080p` HD cover (`FillPortion(11)` / `FillPortion(11)`).
    let sharp_left_plane: Option<Element<'a, Message>> = if song_active {
        cover_url
            .and_then(|u| state.artwork.get(u))
            .map(|loaded| {
                let left_cover_container = container(
                    iced_image::Image::new(loaded.sharp.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .content_fit(ContentFit::Cover),
                )
                .width(Length::FillPortion(11))
                .height(Length::Fill);
                row![
                    left_cover_container,
                    Space::with_width(Length::FillPortion(11)),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            })
    } else {
        None
    };

    // Plane 2: Seamless center horizontal dissolve + top & bottom WCAG AA contrast scrims.
    let dissolve_plane: Element<'a, Message> = Canvas::new(SanctuaryDissolveCanvas {
        samples,
        stage,
        has_left_sharp_cover: sharp_left_plane.is_some(),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    // Plane 3 Header (`52px`): `[Collapse]` left, `[Titre | Clip]` dead-center, `[Hostname] [Mini] [- o x]` right.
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

    let clip_msg = has_clip
        .then_some(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::VideoClip));
    let titre_clip_pill = adaptive_capsule_pair(
        stage,
        160.0,
        CapsuleHalf {
            icon: None,
            label: tr.media_song,
            active: song_active,
            on_press: Some(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::Song)),
        },
        CapsuleHalf {
            icon: None,
            label: tr.media_clip,
            active: !song_active,
            on_press: clip_msg,
        },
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
            titre_clip_pill,
            row![
                right_drag,
                host_pill,
                mini_btn,
                frameless_window_controls(
                    stage.body_ink,
                    stage.muted_ink,
                    tokens.error,
                    state.window_maximized,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::FillPortion(1)),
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

    let upper_left: Element<'a, Message> = if song_active {
        Space::with_height(Length::Fill).into()
    } else {
        let surface = state.audio_engine.video_surface();
        let floating = state.os_runtime.video_binder.is_floating();
        let surface_status = match surface.wid {
            Some(wid) => format!(
                "{} (vo={} \u{2022} wid=0x{wid:x})",
                tr.video_surface_embedded, surface.vo
            ),
            None => tr.video_surface_awaiting.to_owned(),
        };
        let float_label = if floating {
            tr.video_dock
        } else {
            tr.video_float
        };
        let video_box = container(
            column![
                row![
                    icon_rgb(Icon::Play, 14.0, stage.pill_active_ink),
                    text(tr.video_stage_title)
                        .size(15)
                        .font(GOOGLE_SANS_BOLD)
                        .color(rgb_to_iced(stage.pill_active_ink, 1.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("{title} \u{2022} {artist}"))
                    .size(12)
                    .color(rgb_to_iced(stage.pill_inactive_ink, 1.0)),
                text(surface_status)
                    .size(11)
                    .font(GOOGLE_SANS_MEDIUM)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
                stage_text_btn(stage, float_label, floating, Message::ToggleFloatingVideoStage),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .max_width(420.0)
        .height(Length::Fixed(224.0))
        .center_x(Length::Fill)
        .center_y(Length::Fixed(224.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(stage.pill_bg.to_iced())),
            border: Border {
                radius: M3_SHAPE_LG.into(),
                width: 1.0,
                color: stage.pill_border.to_iced(),
            },
            ..container::Style::default()
        });
        column![
            Space::with_height(Length::Fill),
            video_box,
            Space::with_height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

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
                    .size(28)
                    .font(GOOGLE_SANS_BOLD)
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
            stage_icon_btn(
                stage,
                Icon::VolumeHigh,
                14.5,
                false,
                Some(Message::BoostVolume),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .max_width(452.0);

    let left_stage = container(
        column![
            upper_left,
            container(controls_stack)
                .width(Length::Fill)
                .center_x(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding([10, 32])
    .width(Length::FillPortion(10))
    .height(Length::Fill);

    // Right column (`FillPortion(11)`): Synced karaoke Lyrics OR `FILE D'ATTENTE` Queue.
    let right_content: Element<'a, Message> = match state.player.active_tab {
        DesktopPlayerTab::Lyrics => {
            let active_idx = state.player.active_lyric_index();
            let mut lines_col = Column::new().spacing(12);
            if let Some(cur) = state.player.current_track() {
                if cur.lyrics.lines.is_empty() {
                    let msg = if cur.lyrics_loaded {
                        tr.lyrics_none
                    } else {
                        tr.lyrics_loading
                    };
                    lines_col = lines_col.push(
                        text(msg)
                            .size(16)
                            .font(GOOGLE_SANS_MEDIUM)
                            .color(rgb_to_iced(stage.muted_ink, 1.0)),
                    );
                } else {
                    for (idx, line) in cur.lyrics.lines.iter().enumerate() {
                        let active = active_idx == Some(idx);
                        let fg = rgb_to_iced(
                            if active {
                                stage.active_row_ink
                            } else {
                                stage.muted_ink
                            },
                            1.0,
                        );
                        let mut btn = button(
                            text(line.text.clone())
                                .size(if active { 23.0 } else { 17.0 })
                                .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_SEMIBOLD })
                                .color(fg),
                        )
                        .width(Length::Fill)
                        .padding([10, 14])
                        .style(move |_, _| button::Style {
                            background: active
                                .then(|| Background::Color(stage.active_row_bg.to_iced())),
                            text_color: fg,
                            border: Border {
                                radius: M3_SHAPE_MD.into(),
                                width: 0.0,
                                color: Color::TRANSPARENT,
                            },
                            ..button::Style::default()
                        });
                        if let Some(ms) = line.start_ms {
                            btn = btn.on_press(Message::SeekTo((ms as f64) / 1000.0));
                        }
                        lines_col = lines_col.push(btn);
                    }
                    if let Some(src) = &cur.lyrics.source {
                        lines_col = lines_col.push(
                            text(src.clone())
                                .size(12)
                                .color(rgb_to_iced(stage.muted_ink, 0.85)),
                        );
                    }
                }
            } else {
                lines_col = lines_col.push(
                    text(tr.lyrics_empty_prompt)
                        .size(15)
                        .color(rgb_to_iced(stage.muted_ink, 1.0)),
                );
            }
            scrollable(lines_col).height(Length::Fill).into()
        }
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

            column![q_hdr, scrollable(q_list).height(Length::Fill)]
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

    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(5);
    if let Some(aura) = aura_layer {
        layers.push(aura);
    }
    layers.push(ambient_canvas);
    if let Some(left_sharp) = sharp_left_plane {
        layers.push(left_sharp);
    }
    layers.push(dissolve_plane);
    layers.push(foreground);

    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
