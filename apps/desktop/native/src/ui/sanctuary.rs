//! Fullscreen Expanded Sanctuary Player (`src/ui/sanctuary.rs`).
//!
//! Renders the pre-blurred `64x64` GPU cover aura backdrop underneath a zero-seam `LivingCoverCanvas`
//! WCAG AA scrim spanning 100% of the window, real GPU focal cover art, mathematically centered
//! `Titre | Clip` top pill, WCAG AA contrast-adapted (`>= 4.5:1`) synced karaoke lyrics & queue,
//! vector Canvas transport icons, and the symmetric 2-tab `Lyrics | Queue` bottom capsule (zero
//! Focus mode, zero Sleep Timer, zero brand text).

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, slider, stack, text,
    Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length};

use super::artwork::{blurred_aura_backdrop, cover_art};
use super::icons::{icon_rgb, Icon};
use super::topbar::frameless_window_controls;
use super::widgets::{
    m3_slider_style, m3_stage_play_fab_style, LivingCoverCanvas, PixelWaveScrubber, INTER_BOLD,
    INTER_MEDIUM, INTER_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_LG, M3_SHAPE_MD,
};
use crate::state::player::{
    format_duration, DesktopPlayerTab, RepeatMode, SanctuaryMediaMode,
};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, AdaptiveStagePalette, CoverPaletteSamples};

struct CapsuleHalf {
    label: &'static str,
    active: bool,
    on_press: Option<Message>,
}

fn adaptive_capsule_pair<'a>(
    stage: AdaptiveStagePalette,
    width: f32,
    left: CapsuleHalf,
    right: CapsuleHalf,
) -> Element<'a, Message> {
    let make_half = |half: CapsuleHalf| {
        let enabled = half.on_press.is_some();
        let active = half.active;
        let btn = button(
            container(
                text(half.label)
                    .size(12.5)
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .width(Length::FillPortion(1))
        .padding([7, 14])
        .style(move |_, _| {
            if active {
                button::Style {
                    background: Some(Background::Color(stage.pill_thumb.to_iced())),
                    text_color: rgb_to_iced(stage.pill_active_ink, 1.0),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }
            } else {
                button::Style {
                    background: None,
                    text_color: rgb_to_iced(
                        stage.pill_inactive_ink,
                        if enabled { 1.0 } else { 0.45 },
                    ),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }
            }
        });
        if let Some(m) = half.on_press {
            btn.on_press(m)
        } else {
            btn
        }
    };

    container(
        row![make_half(left), make_half(right)]
            .spacing(4)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(width))
    .padding(4)
    .style(move |_| container::Style {
        background: Some(Background::Color(stage.pill_bg.to_iced())),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: stage.pill_border.to_iced(),
        },
        ..container::Style::default()
    })
    .into()
}

fn stage_btn_style(
    stage: AdaptiveStagePalette,
    active: bool,
    status: button::Status,
) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let bg = if active {
        Some(Background::Color(stage.active_row_bg.to_iced()))
    } else if hovered {
        Some(Background::Color(rgb_to_iced(stage.body_ink, 0.10)))
    } else {
        None
    };
    let fg = if active {
        rgb_to_iced(stage.active_row_ink, 1.0)
    } else if hovered {
        rgb_to_iced(stage.body_ink, 1.0)
    } else {
        rgb_to_iced(stage.muted_ink, 1.0)
    };
    button::Style {
        background: bg,
        text_color: fg,
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

fn stage_icon_btn<'a>(
    stage: AdaptiveStagePalette,
    kind: Icon,
    size: f32,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    let color = if active {
        stage.active_row_ink
    } else {
        stage.body_ink
    };
    button(icon_rgb(kind, size, color))
        .on_press(msg)
        .padding([7, 9])
        .style(move |_, status| stage_btn_style(stage, active, status))
        .into()
}

fn stage_text_btn<'a>(
    stage: AdaptiveStagePalette,
    label: &'static str,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    button(text(label).size(12.5).font(INTER_SEMIBOLD))
        .on_press(msg)
        .padding([6, 12])
        .style(move |_, status| stage_btn_style(stage, active, status))
        .into()
}

/// Renders the Fullscreen Expanded Sanctuary Player over the pre-blurred cover aura + WCAG AA scrim.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let stage = state.current_stage_palette();

    let (title, artist, album, track_id, duration_secs, has_clip, cover_url, samples) =
        if let Some(cur) = state.player.current_track() {
            let resolved_samples = state
                .artwork
                .palette_for(cur.cover_url.as_deref(), cur.cover_samples());
            (
                cur.title.clone(),
                cur.artist.clone(),
                cur.album.clone(),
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
                String::new(),
                0,
                false,
                None,
                CoverPaletteSamples::from_hue(28),
            )
        };

    // Plane 0: Optional pre-blurred 64x64 GPU cover aura + WCAG AA contrast-verified LivingCoverCanvas.
    let aura_layer = blurred_aura_backdrop(state, cover_url);
    let has_aura = aura_layer.is_some();
    let background_canvas: Element<'a, Message> = Canvas::new(LivingCoverCanvas {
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

    let song_active = state.player.media_mode == SanctuaryMediaMode::Song;
    let clip_msg = has_clip
        .then_some(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::VideoClip));
    let titre_clip_pill = adaptive_capsule_pair(
        stage,
        164.0,
        CapsuleHalf {
            label: tr.media_song,
            active: song_active,
            on_press: Some(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::Song)),
        },
        CapsuleHalf {
            label: tr.media_clip,
            active: !song_active,
            on_press: clip_msg,
        },
    );

    let host_pill = container(
        row![
            icon_rgb(Icon::Devices, 12.5, tokens.success),
            text(state.active_connect_output_label().to_owned())
                .size(11.5)
                .font(INTER_SEMIBOLD)
                .color(rgb_to_iced(stage.pill_active_ink, 1.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 12])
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
        Message::ToggleMiniPlayer,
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

    let liked = state.library.is_liked(&track_id);
    let in_playlist = state.library.is_in_playlist(&track_id);

    let focal_visual: Element<'a, Message> = if song_active {
        cover_art(state, cover_url, samples, 240.0, 240.0, 20.0)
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
        container(
            column![
                row![
                    icon_rgb(Icon::Play, 14.0, stage.pill_active_ink),
                    text(tr.video_stage_title)
                        .size(15)
                        .font(INTER_BOLD)
                        .color(rgb_to_iced(stage.pill_active_ink, 1.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("{title} \u{2022} {artist}"))
                    .size(12)
                    .color(rgb_to_iced(stage.pill_inactive_ink, 1.0)),
                text(surface_status)
                    .size(11)
                    .font(INTER_MEDIUM)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
                stage_text_btn(stage, float_label, floating, Message::ToggleFloatingVideoStage),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(360.0))
        .height(Length::Fixed(202.0))
        .center_x(Length::Fixed(360.0))
        .center_y(Length::Fixed(202.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(stage.pill_bg.to_iced())),
            border: Border {
                radius: M3_SHAPE_LG.into(),
                width: 1.0,
                color: stage.pill_border.to_iced(),
            },
            ..container::Style::default()
        })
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
    .height(Length::Fixed(24.0));

    // Material 3 Expressive Morphing Play/Pause FAB (circle paused -> rounded square playing).
    let play_btn = button(
        container(icon_rgb(
            if playing { Icon::Pause } else { Icon::Play },
            18.5,
            stage.pill_active_ink,
        ))
        .center_x(Length::Fixed(48.0))
        .center_y(Length::Fixed(48.0)),
    )
    .on_press(Message::TogglePlayPause)
    .padding(0)
    .style(move |_, status| m3_stage_play_fab_style(stage, playing, status));

    let subline = if album.is_empty() {
        artist.clone()
    } else {
        format!("{artist} \u{2022} {album}")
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

    let left_stage = column![
        Space::with_height(Length::Fill),
        focal_visual,
        Space::with_height(14.0),
        row![
            column![
                text(title)
                    .size(26)
                    .font(INTER_BOLD)
                    .color(rgb_to_iced(stage.body_ink, 1.0)),
                text(subline)
                    .size(14)
                    .font(INTER_MEDIUM)
                    .color(rgb_to_iced(stage.muted_ink, 1.0)),
            ]
            .spacing(3),
            horizontal_space(),
            stage_icon_btn(
                stage,
                if liked {
                    Icon::HeartFilled
                } else {
                    Icon::HeartOutline
                },
                16.0,
                liked,
                Message::ToggleLike(track_id.clone()),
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
                Message::TogglePlaylistSave(track_id),
            ),
        ]
        .align_y(Alignment::Center),
        row![
            text(format_duration(state.player.position_secs.round() as u32))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(stage.muted_ink, 1.0)),
            scrubber,
            text(format_duration(duration_secs))
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(stage.muted_ink, 1.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            stage_icon_btn(stage, Icon::Shuffle, 16.0, state.player.shuffle, Message::ToggleShuffle),
            stage_icon_btn(stage, Icon::SkipPrev, 17.0, false, Message::PrevTrack),
            play_btn,
            stage_icon_btn(stage, Icon::SkipNext, 17.0, false, Message::NextTrack),
            stage_icon_btn(
                stage,
                repeat_icon,
                16.0,
                state.player.repeat != RepeatMode::Off,
                Message::CycleRepeat,
            ),
            horizontal_space(),
            stage_icon_btn(stage, vol_icon, 16.0, state.player.muted, Message::ToggleMute),
            slider(
                0..=100,
                state.player.effective_volume(),
                Message::VolumeChanged
            )
            .width(Length::Fixed(104.0))
            .style(move |_, status| {
                m3_slider_style(stage.body_ink, stage.muted_ink, 0.34, status)
            }),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .padding([12, 28])
    .width(Length::FillPortion(5));

    let stage_row_style = move |active: bool, fg: Color| button::Style {
        background: active.then(|| Background::Color(stage.active_row_bg.to_iced())),
        text_color: fg,
        border: Border {
            radius: M3_SHAPE_MD.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    };

    // Right stage: WCAG AA contrast-verified synced karaoke Lyrics OR Queue.
    let right_content: Element<'a, Message> = match state.player.active_tab {
        DesktopPlayerTab::Lyrics => {
            let active_idx = state.player.active_lyric_index();
            let mut lines_col = Column::new().spacing(12);
            if let Some(cur) = state.player.current_track() {
                if cur.lyrics.lines.is_empty() {
                    let msg = if cur.lyrics_loaded { tr.lyrics_none } else { tr.lyrics_loading };
                    lines_col = lines_col.push(
                        text(msg)
                            .size(16)
                            .font(INTER_MEDIUM)
                            .color(rgb_to_iced(stage.muted_ink, 1.0)),
                    );
                } else {
                    for (idx, line) in cur.lyrics.lines.iter().enumerate() {
                        let active = active_idx == Some(idx);
                        let fg = rgb_to_iced(if active { stage.active_row_ink } else { stage.muted_ink }, 1.0);
                        let mut btn = button(
                            text(line.text.clone())
                                .size(if active { 22.0 } else { 16.5 })
                                .font(if active { INTER_BOLD } else { INTER_SEMIBOLD })
                                .color(fg),
                        )
                        .width(Length::Fill)
                        .padding([10, 14])
                        .style(move |_, _| stage_row_style(active, fg));
                        if let Some(ms) = line.start_ms {
                            btn = btn.on_press(Message::SeekTo((ms as f64) / 1000.0));
                        }
                        lines_col = lines_col.push(btn);
                    }
                    if let Some(src) = &cur.lyrics.source {
                        lines_col = lines_col.push(
                            text(src.clone()).size(12).color(rgb_to_iced(stage.muted_ink, 0.85)),
                        );
                    }
                }
            }
            scrollable(lines_col).height(Length::Fill).into()
        }
        DesktopPlayerTab::Queue => {
            let mut q_col = Column::new().spacing(6);
            for (idx, trk) in state.player.queue.iter().enumerate() {
                let active = idx == state.player.current_index;
                let id = trk.id.clone();
                let fg_title = rgb_to_iced(if active { stage.active_row_ink } else { stage.body_ink }, 1.0);
                let fg_sub = if active {
                    rgb_to_iced(stage.active_row_ink, 0.85)
                } else {
                    rgb_to_iced(stage.muted_ink, 1.0)
                };
                q_col = q_col.push(
                    button(
                        row![
                            cover_art(state, trk.cover_url.as_deref(), trk.cover_samples(), 40.0, 40.0, 8.0),
                            column![
                                text(trk.title.clone())
                                    .size(14)
                                    .font(if active { INTER_BOLD } else { INTER_SEMIBOLD })
                                    .color(fg_title),
                                text(if trk.album.is_empty() {
                                    trk.artist.clone()
                                } else {
                                    format!("{} \u{2022} {}", trk.artist, trk.album)
                                })
                                .size(12)
                                .color(fg_sub),
                            ]
                            .spacing(2),
                            horizontal_space(),
                            text(format_duration(trk.duration_secs))
                                .size(12)
                                .font(INTER_MEDIUM)
                                .color(fg_sub),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PlayTrackById(id))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(move |_, _| stage_row_style(active, fg_title)),
                );
            }
            scrollable(q_col).height(Length::Fill).into()
        }
    };

    let right_stage = container(right_content)
        .padding([16, 28])
        .width(Length::FillPortion(6))
        .height(Length::Fill);

    let lyrics_selected = state.player.active_tab == DesktopPlayerTab::Lyrics;
    let bottom_capsule = container(adaptive_capsule_pair(
        stage,
        304.0,
        CapsuleHalf {
            label: DesktopPlayerTab::Lyrics.label_for(tr),
            active: lyrics_selected,
            on_press: Some(Message::SelectDesktopTab(DesktopPlayerTab::Lyrics)),
        },
        CapsuleHalf {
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
    layers.push(background_canvas);
    layers.push(foreground);

    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
