//! Custom GPU Canvas widgets (`WaveformEmblemCanvas`, `PixelWaveScrubber`, `LivingCoverCanvas`,
//! `ArtworkSwatchCanvas`) and reusable Espresso x Material 3 Expressive styling helpers.
//!
//! Uses the `Google Sans` font family exclusively (SIL OFL 1.1) and enforces zero text branding
//! inside the sidebar emblem badge.

use std::f32::consts::TAU;

use iced::mouse;
use iced::widget::canvas::{
    self, gradient::Linear, Canvas, Event, Frame, Geometry, Path, Program, Stroke,
};
use iced::widget::{button, container, text_input, Row, Space};
use iced::{
    font, Alignment, Background, Border, Color, Element, Font, Length, Point, Rectangle, Shadow,
    Size, Theme, Vector,
};

pub use super::m3::*;
use crate::state::Message;
use crate::theme::{rgb_to_iced, AdaptiveStagePalette, CoverPaletteSamples, DesignTokens, Rgb};

pub const GOOGLE_SANS_REGULAR: Font = Font {
    family: font::Family::Name("Google Sans"),
    weight: font::Weight::Normal,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const GOOGLE_SANS_MEDIUM: Font = Font {
    family: font::Family::Name("Google Sans"),
    weight: font::Weight::Medium,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const GOOGLE_SANS_SEMIBOLD: Font = Font {
    family: font::Family::Name("Google Sans"),
    weight: font::Weight::Semibold,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const GOOGLE_SANS_BOLD: Font = Font {
    family: font::Family::Name("Google Sans"),
    weight: font::Weight::Bold,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

/// Bare 5-bar rounded waveform emblem rendered with analytical GPU SDF capsules (`M3_SHAPE_FULL`),
/// guaranteeing razor-sharp subpixel anti-aliasing at any HiDPI scale factor (zero inner ring).
pub fn waveform_bars_emblem<'a>(tokens: &DesignTokens, size: f32) -> Element<'a, Message> {
    let heights = [0.34_f32, 0.62, 0.88, 0.62, 0.34];
    let bar_w = (size * 0.115).max(2.2);
    let gap = (size * 0.088).max(1.8);
    let wave_rgb = tokens.on_surface;
    let accent_rgb = tokens.primary;

    let mut bars = Row::new().spacing(gap).align_y(Alignment::Center);
    for (i, &ratio) in heights.iter().enumerate() {
        let bar_h = (size * ratio).max(bar_w);
        let bar_color = if i == 2 { accent_rgb } else { wave_rgb };
        let bar = container(Space::new(Length::Fixed(bar_w), Length::Fixed(bar_h)))
            .width(Length::Fixed(bar_w))
            .height(Length::Fixed(bar_h))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(bar_color, 1.0))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            });
        bars = bars.push(bar);
    }

    container(bars)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .into()
}

/// Pictogram-only Espresso circular waveform disc emblem rendered with analytical GPU SDF rounded
/// borders and capsules (zero app name text, zero coarse Canvas circle tessellation).
pub fn waveform_emblem<'a>(tokens: &DesignTokens, size: f32) -> Element<'a, Message> {
    let disc_rgb = tokens.surface_container_high;
    let ring_rgb = tokens.outline_variant;
    container(waveform_bars_emblem(tokens, size * 0.64))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(disc_rgb, 1.0))),
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 1.0,
                color: rgb_to_iced(ring_rgb, 0.72),
            },
            ..container::Style::default()
        })
        .into()
}

/// Rounded album/playlist cover artwork swatch drawn with smooth native GPU linear gradients.
#[derive(Debug, Clone, Copy)]
pub struct ArtworkSwatchCanvas {
    pub samples: CoverPaletteSamples,
}

impl Program<Message> for ArtworkSwatchCanvas {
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
        let w = bounds.width.max(4.0);
        let h = bounds.height.max(4.0);

        let base = Linear::new(Point::ORIGIN, Point::new(w * 0.35, h))
            .add_stop(0.00, rgb_to_iced(self.samples.top, 1.0))
            .add_stop(0.52, rgb_to_iced(self.samples.right, 1.0))
            .add_stop(1.00, rgb_to_iced(self.samples.bottom, 1.0));
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), base);

        let sheen = Linear::new(Point::new(0.0, 0.0), Point::new(w, h))
            .add_stop(0.00, rgb_to_iced(self.samples.vibrant, 0.30))
            .add_stop(0.55, rgb_to_iced(self.samples.vibrant, 0.06))
            .add_stop(1.00, Color::TRANSPARENT);
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), sheen);

        vec![frame.into_geometry()]
    }
}

pub fn artwork_swatch<'a>(
    samples: CoverPaletteSamples,
    width: f32,
    height: f32,
    radius: f32,
) -> Element<'a, Message> {
    container(
        Canvas::new(ArtworkSwatchCanvas { samples })
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .clip(true)
    .style(move |_| container::Style {
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
        },
        ..container::Style::default()
    })
    .into()
}

/// 120 Hz sinusoidal `PixelWave` interactive progress bar and sub-pixel scrubber (`0.001s` precision).
#[derive(Debug, Clone, Copy)]
pub struct PixelWaveScrubber {
    pub position_secs: f64,
    pub duration_secs: f64,
    pub playing: bool,
    pub phase: f32,
    pub active_rgb: Rgb,
    pub rail_rgb: Rgb,
    pub rail_alpha: f32,
}

#[derive(Debug, Default)]
pub struct ScrubberDragState {
    dragging: bool,
}

impl PixelWaveScrubber {
    fn seek_at_x(&self, x: f32, width: f32) -> f64 {
        if width <= 1.0 || self.duration_secs <= 0.0 {
            return 0.0;
        }
        let ratio = f64::from((x / width).clamp(0.0, 1.0));
        ((ratio * self.duration_secs) * 1000.0).round() / 1000.0
    }
}

impl Program<Message> for PixelWaveScrubber {
    type State = ScrubberDragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.dragging = true;
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::SeekTo(self.seek_at_x(pos.x, bounds.width))),
                    );
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(global_pos) = cursor.position() {
                    let local_x = global_pos.x - bounds.x;
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::SeekTo(self.seek_at_x(local_x, bounds.width))),
                    );
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                return (canvas::event::Status::Captured, None);
            }
            _ => {}
        }
        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(16.0);
        let center_y = bounds.height * 0.5;
        let ratio = if self.duration_secs > 0.0 {
            ((self.position_secs / self.duration_secs) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let hovered = state.dragging || cursor.is_over(bounds);
        let thumb_r = if hovered { 6.2 } else { 5.2 };
        let playhead_x = (w * ratio).clamp(thumb_r + 1.0, w - thumb_r - 1.0);
        let gap = thumb_r + 2.5;

        // Remaining unplayed M3 track rail (`surface_container_highest` in player bar).
        if playhead_x + gap < w - 2.0 {
            frame.stroke(
                &Path::line(
                    Point::new(playhead_x + gap, center_y),
                    Point::new(w - 2.0, center_y),
                ),
                Stroke::default()
                    .with_width(3.6)
                    .with_color(rgb_to_iced(self.rail_rgb, self.rail_alpha))
                    .with_line_cap(canvas::LineCap::Round),
            );
        }

        // Played M3 Expressive sinusoidal wave segment (24 px wavelength, 120 Hz when playing).
        let wave_end_x = (playhead_x - gap).max(2.0);
        if wave_end_x > 3.0 {
            let amp = if self.playing { 3.2 } else { 0.0 };
            let wave_path = Path::new(|builder| {
                builder.move_to(Point::new(2.0, center_y));
                let mut x = 2.0_f32;
                while x <= wave_end_x {
                    let theta = (x / 24.0) * TAU - self.phase;
                    // Smooth taper near the start and thumb so endpoints sit flush on center_y.
                    let edge_t = ((x - 2.0) / 8.0)
                        .min((wave_end_x - x) / 8.0)
                        .clamp(0.0, 1.0);
                    let y = center_y + amp * edge_t * theta.sin();
                    builder.line_to(Point::new(x, y));
                    x += 2.0;
                }
                builder.line_to(Point::new(wave_end_x, center_y));
            });
            frame.stroke(
                &wave_path,
                Stroke::default()
                    .with_width(3.2)
                    .with_color(rgb_to_iced(self.active_rgb, 1.0))
                    .with_line_cap(canvas::LineCap::Round),
            );
        }

        // Crisp Material 3 circular thumb with subtle state halo when hovered or dragging.
        let thumb_center = Point::new(playhead_x, center_y);
        if hovered {
            frame.fill(
                &Path::circle(thumb_center, thumb_r + 3.2),
                rgb_to_iced(self.active_rgb, 0.22),
            );
        }
        frame.fill(
            &Path::circle(thumb_center, thumb_r),
            rgb_to_iced(self.active_rgb, 1.0),
        );

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Overscanned zero-seam animated Living Cover Canvas spanning 100% of the Expanded Sanctuary Player.
#[derive(Debug, Clone, Copy)]
pub struct LivingCoverCanvas {
    pub samples: CoverPaletteSamples,
    pub stage: AdaptiveStagePalette,
    pub phase: f32,
    pub parallax_x: f32,
    pub parallax_y: f32,
    pub has_aura_backdrop: bool,
}

impl Program<Message> for LivingCoverCanvas {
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
        let w = bounds.width.max(10.0);
        let h = bounds.height.max(10.0);

        // 1. When no GPU pre-blurred aura image is loaded yet, draw a smooth full-bleed GPU gradient.
        if !self.has_aura_backdrop {
            let base = Linear::new(Point::ORIGIN, Point::new(0.0, h))
                .add_stop(0.00, rgb_to_iced(self.samples.top, 1.0))
                .add_stop(0.45, rgb_to_iced(self.samples.right, 1.0))
                .add_stop(1.00, rgb_to_iced(self.samples.bottom, 1.0));
            frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), base);
        }

        // 2. Subtle animated diagonal light washes driven by `phase` + pointer parallax (zero hard edges).
        let wash_a = if self.has_aura_backdrop { 0.14 } else { 0.28 };
        let wash_b = if self.has_aura_backdrop { 0.12 } else { 0.22 };
        let drift_x = self.phase.cos() * (w * 0.08) - self.parallax_x * (w * 0.05);
        let drift_y = self.phase.sin() * (h * 0.08) - self.parallax_y * (h * 0.05);
        let grad_a = Linear::new(
            Point::new(drift_x, drift_y),
            Point::new(w * 0.78 + drift_x, h * 0.85 + drift_y),
        )
        .add_stop(0.00, rgb_to_iced(self.samples.vibrant, wash_a))
        .add_stop(0.55, rgb_to_iced(self.samples.vibrant, wash_a * 0.22))
        .add_stop(1.00, Color::TRANSPARENT);
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), grad_a);

        let grad_b = Linear::new(
            Point::new(w - drift_x * 0.8, h - drift_y * 0.8),
            Point::new(w * 0.20 - drift_x * 0.8, h * 0.15 - drift_y * 0.8),
        )
        .add_stop(0.00, rgb_to_iced(self.samples.top, wash_b))
        .add_stop(0.55, rgb_to_iced(self.samples.top, wash_b * 0.20))
        .add_stop(1.00, Color::TRANSPARENT);
        frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), grad_b);

        // 3. WCAG AA contrast-verified atmospheric scrim veil across the entire stage.
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            self.stage.scrim.to_iced(),
        );

        vec![frame.into_geometry()]
    }
}


pub fn floating_dock_style(tokens: &DesignTokens, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(tokens.v3_dock_bg.to_iced())),
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: tokens.v3_dock_border.to_iced(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.46 } else { 0.11 }),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 26.0,
        },
        text_color: Some(rgb_to_iced(tokens.on_surface, 1.0)),
    }
}

pub fn ghost_button_style(
    tokens: &DesignTokens,
    active: bool,
    radius: f32,
    status: button::Status,
) -> button::Style {
    let hover_alpha = if tokens.is_dark() { 0.08 } else { 0.06 };
    let bg = if active {
        Some(Background::Color(rgb_to_iced(
            tokens.secondary_container,
            1.0,
        )))
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        Some(Background::Color(rgb_to_iced(tokens.on_surface, hover_alpha)))
    } else {
        None
    };
    let ink = if active {
        rgb_to_iced(tokens.on_secondary_container, 1.0)
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        rgb_to_iced(tokens.on_surface, 1.0)
    } else {
        rgb_to_iced(tokens.on_surface_variant, 1.0)
    };
    button::Style {
        background: bg,
        text_color: ink,
        border: Border {
            radius: radius.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

pub fn search_input_style(tokens: &DesignTokens, status: text_input::Status) -> text_input::Style {
    let (border_color, border_width) = match status {
        text_input::Status::Focused => (rgb_to_iced(tokens.primary, 0.90), 1.5),
        text_input::Status::Hovered => (rgb_to_iced(tokens.outline, 0.72), 1.0),
        _ => (tokens.v3_search_border.to_iced(), 1.0),
    };
    text_input::Style {
        background: Background::Color(tokens.v3_search_bg.to_iced()),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: border_width,
            color: border_color,
        },
        icon: rgb_to_iced(tokens.on_surface_variant, 1.0),
        placeholder: rgb_to_iced(tokens.on_surface_variant, 0.76),
        value: rgb_to_iced(tokens.on_surface, 1.0),
        selection: tokens.primary_container_soft.to_iced(),
    }
}
