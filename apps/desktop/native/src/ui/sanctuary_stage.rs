//! Expanded Player live-output dot, WCAG AA capsule pills, and queue row
//! primitives (`src/ui/sanctuary_stage.rs`).

use iced::mouse;
use iced::widget::canvas::{Frame, Geometry, Path, Program};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Theme};

use super::artwork::cover_art;
use super::icons::{icon_rgb, Icon};
use super::widgets::{GOOGLE_SANS_BOLD, GOOGLE_SANS_MEDIUM, GOOGLE_SANS_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_MD};
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, AdaptiveStagePalette, Rgb};

/// Crisp `6x6` green live-output dot inside the `[Hostname]` Sanctuary pill.
#[derive(Debug, Clone, Copy)]
pub struct GreenDotCanvas {
    pub rgb: Rgb,
}

impl Program<Message> for GreenDotCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        frame.fill(&Path::circle(center, 3.0), rgb_to_iced(self.rgb, 1.0));
        vec![frame.into_geometry()]
    }
}

pub struct CapsuleHalf {
    pub icon: Option<Icon>,
    pub label: &'static str,
    pub active: bool,
    pub on_press: Option<Message>,
}

pub fn adaptive_capsule_pair<'a>(
    stage: AdaptiveStagePalette,
    width: f32,
    left: CapsuleHalf,
    right: CapsuleHalf,
) -> Element<'a, Message> {
    let make_half = |half: CapsuleHalf| {
        let enabled = half.on_press.is_some();
        let active = half.active;
        let ink_rgb = if active {
            stage.pill_active_ink
        } else {
            stage.pill_inactive_ink
        };
        let label_el: Element<'a, Message> = if let Some(ic) = half.icon {
            row![
                icon_rgb(ic, 13.5, ink_rgb),
                text(half.label)
                    .size(12.5)
                    .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_MEDIUM }),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(half.label)
                .size(12.5)
                .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_MEDIUM })
                .into()
        };

        let btn = button(
            container(label_el)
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

pub fn stage_icon_btn<'a>(
    stage: AdaptiveStagePalette,
    kind: Icon,
    size: f32,
    active: bool,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let color = if active {
        stage.active_row_ink
    } else {
        stage.body_ink
    };
    let b = button(icon_rgb(kind, size, color))
        .padding([7, 8])
        .style(move |_, status| stage_btn_style(stage, active, status));
    if let Some(m) = msg {
        b.on_press(m).into()
    } else {
        b.into()
    }
}

pub fn stage_text_btn<'a>(
    stage: AdaptiveStagePalette,
    label: &'static str,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    button(text(label).size(12).font(GOOGLE_SANS_SEMIBOLD))
        .on_press(msg)
        .padding([6, 12])
        .style(move |_, status| stage_btn_style(stage, active, status))
        .into()
}

pub fn queue_track_button<'a>(
    state: &'a AppState,
    stage: AdaptiveStagePalette,
    trk: &TrackItem,
    active: bool,
) -> Element<'a, Message> {
    let id = trk.id.clone();
    let fg_title = rgb_to_iced(
        if active {
            stage.active_row_ink
        } else {
            stage.body_ink
        },
        1.0,
    );
    let fg_sub = if active {
        rgb_to_iced(stage.active_row_ink, 0.86)
    } else {
        rgb_to_iced(stage.muted_ink, 1.0)
    };
    button(
        row![
            cover_art(
                state,
                trk.cover_url.as_deref(),
                trk.cover_samples(),
                40.0,
                40.0,
                8.0,
            ),
            column![
                text(trk.title.clone())
                    .size(14)
                    .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_SEMIBOLD })
                    .color(fg_title),
                text(trk.artist.clone()).size(12).color(fg_sub),
            ]
            .spacing(2)
            .width(Length::Fill),
            text(format_duration(trk.duration_secs))
                .size(12)
                .font(GOOGLE_SANS_MEDIUM)
                .color(fg_sub),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayTrackById(id))
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                Some(Background::Color(stage.active_row_bg.to_iced()))
            } else if hovered {
                Some(Background::Color(rgb_to_iced(stage.body_ink, 0.08)))
            } else {
                None
            },
            text_color: fg_title,
            border: Border {
                radius: M3_SHAPE_MD.into(),
                width: if active { 1.0 } else { 0.0 },
                color: if active {
                    stage.pill_border.to_iced()
                } else {
                    Color::TRANSPARENT
                },
            },
            ..button::Style::default()
        }
    })
    .into()
}
