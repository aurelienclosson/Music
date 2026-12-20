//! Expanded Sanctuary GPU dissolve veil, live-output dot, WCAG AA capsule pills, and queue row
//! primitives (`src/ui/sanctuary_stage.rs`).

use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Program};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Size, Theme};

use super::artwork::cover_art;
use super::icons::{icon_rgb, Icon};
use super::widgets::{INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_MD};
use crate::state::player::{format_duration, TrackItem};
use crate::state::{AppState, Message};
use crate::theme::{mix_rgb, rgb_to_iced, AdaptiveStagePalette, CoverPaletteSamples, Rgb};

/// Plane 2 full-window seamless horizontal dissolve & multi-zone WCAG AA veil (`zero vertical seam`).
#[derive(Debug, Clone, Copy)]
pub struct SanctuaryDissolveCanvas {
    pub samples: CoverPaletteSamples,
    pub stage: AdaptiveStagePalette,
    pub has_left_sharp_cover: bool,
}

impl Program<Message> for SanctuaryDissolveCanvas {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    if bounds.width > 1.0 && bounds.height > 1.0 {
                        let nx = ((pos.x / bounds.width) - 0.5) * 2.0;
                        let ny = ((pos.y / bounds.height) - 0.5) * 2.0;
                        return (
                            canvas::event::Status::Ignored,
                            Some(Message::SanctuaryPointerMoved(nx, ny)),
                        );
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                return (
                    canvas::event::Status::Ignored,
                    Some(Message::SanctuaryPointerLeft),
                );
            }
            _ => {}
        }
        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(16.0);
        let h = bounds.height.max(16.0);

        let scrim_rgb = self.stage.scrim.rgb;
        let seam_rgb = mix_rgb(
            self.samples.right,
            scrim_rgb,
            self.stage.scrim.alpha.clamp(0.38, 0.76),
        );
        let right_veil_alpha = self
            .stage
            .scrim
            .alpha
            .max(if self.stage.uses_dark_ink { 0.52 } else { 0.42 });

        // 1. Horizontal dissolve (`35% -> 50% -> 68%`) reaching alpha = 1.0 at `x = 50%` so the
        //    right edge of the sharp left-half cover melts with mathematically ZERO vertical seam.
        if self.has_left_sharp_cover {
            let x_start = w * 0.35;
            let x_mid = w * 0.50;
            let x_end = w * 0.68;

            let left_strips = 48usize;
            let ls_w = (x_mid - x_start) / (left_strips as f32);
            for i in 0..left_strips {
                let t = ((i + 1) as f32) / (left_strips as f32);
                let alpha = t * t * (3.0 - 2.0 * t);
                frame.fill_rectangle(
                    Point::new(x_start + (i as f32) * ls_w, 0.0),
                    Size::new(ls_w + 1.2, h),
                    rgb_to_iced(seam_rgb, alpha),
                );
            }

            let right_strips = 36usize;
            let rs_w = (x_end - x_mid) / (right_strips as f32);
            for i in 0..right_strips {
                let t = (i as f32) / ((right_strips - 1) as f32);
                let smooth = t * t * (3.0 - 2.0 * t);
                let alpha = 1.0 - (1.0 - right_veil_alpha) * smooth;
                frame.fill_rectangle(
                    Point::new(x_mid + (i as f32) * rs_w, 0.0),
                    Size::new(rs_w + 1.2, h),
                    rgb_to_iced(seam_rgb, alpha),
                );
            }

            frame.fill_rectangle(
                Point::new(x_end, 0.0),
                Size::new((w - x_end).max(0.0), h),
                rgb_to_iced(seam_rgb, right_veil_alpha),
            );
        }

        // 2. Top header WCAG AA veil (`0% -> 18%`).
        let top_h = h * 0.18;
        let top_strips = 18usize;
        let ts_h = top_h / (top_strips as f32);
        let top_peak = if self.stage.uses_dark_ink { 0.52 } else { 0.44 };
        for i in 0..top_strips {
            let t = 1.0 - (i as f32) / ((top_strips - 1) as f32);
            let smooth = t * t * (3.0 - 2.0 * t);
            frame.fill_rectangle(
                Point::new(0.0, (i as f32) * ts_h),
                Size::new(w, ts_h + 1.0),
                rgb_to_iced(scrim_rgb, top_peak * smooth),
            );
        }

        // 3. Bottom stage WCAG AA veil (`50% -> 100%`).
        let bot_y0 = h * 0.50;
        let bot_h = h - bot_y0;
        let bot_strips = 32usize;
        let bs_h = bot_h / (bot_strips as f32);
        let bot_peak = if self.stage.uses_dark_ink { 0.88 } else { 0.84 };
        for i in 0..bot_strips {
            let t = (i as f32) / ((bot_strips - 1) as f32);
            let smooth = t * t * (3.0 - 2.0 * t);
            frame.fill_rectangle(
                Point::new(0.0, bot_y0 + (i as f32) * bs_h),
                Size::new(w, bs_h + 1.2),
                rgb_to_iced(scrim_rgb, bot_peak * smooth),
            );
        }

        vec![frame.into_geometry()]
    }
}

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
                    .font(if active { INTER_BOLD } else { INTER_MEDIUM }),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(half.label)
                .size(12.5)
                .font(if active { INTER_BOLD } else { INTER_MEDIUM })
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
    button(text(label).size(12).font(INTER_SEMIBOLD))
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
                    .font(if active { INTER_BOLD } else { INTER_SEMIBOLD })
                    .color(fg_title),
                text(trk.artist.clone()).size(12).color(fg_sub),
            ]
            .spacing(2)
            .width(Length::Fill),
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
