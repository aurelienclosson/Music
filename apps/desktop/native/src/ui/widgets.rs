//! Custom GPU Canvas widgets (`WaveformEmblemCanvas`, `PixelWaveScrubber`, `LivingCoverCanvas`,
//! `ArtworkSwatchCanvas`) and reusable Nocturne & Daylight styling helpers.
//!
//! Uses the `Inter` font family exclusively (never `Inter Tight`) and enforces zero text branding
//! inside the sidebar emblem badge.

use std::f32::consts::TAU;

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Event, Frame, Geometry, Path, Program, Stroke};
use iced::widget::{button, container, slider, text_input};
use iced::{
    font, Background, Border, Color, Element, Font, Length, Point, Rectangle, Shadow, Size, Theme,
    Vector,
};

use crate::state::Message;
use crate::theme::{
    mix_rgb, rgb_to_iced, AdaptiveStagePalette, CoverPaletteSamples, DesignTokens, Rgb,
};

pub const INTER_REGULAR: Font = Font {
    family: font::Family::Name("Inter"),
    weight: font::Weight::Normal,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const INTER_MEDIUM: Font = Font {
    family: font::Family::Name("Inter"),
    weight: font::Weight::Medium,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const INTER_SEMIBOLD: Font = Font {
    family: font::Family::Name("Inter"),
    weight: font::Weight::Semibold,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

pub const INTER_BOLD: Font = Font {
    family: font::Family::Name("Inter"),
    weight: font::Weight::Bold,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

/// Pictogram-only waveform disc emblem rendered in the Sidebar header (zero app name text).
#[derive(Debug, Clone, Copy)]
pub struct WaveformEmblemCanvas {
    pub disc_rgb: Rgb,
    pub wave_rgb: Rgb,
    pub accent_rgb: Rgb,
}

impl Program<Message> for WaveformEmblemCanvas {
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
        let side = bounds.width.min(bounds.height);
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = side * 0.46;

        frame.fill(
            &Path::circle(center, radius),
            rgb_to_iced(self.disc_rgb, 1.0),
        );

        let heights = [0.28_f32, 0.48, 0.66, 0.48, 0.28];
        let bar_w = (side * 0.085).max(1.8);
        let step = side * 0.145;
        for (i, h_ratio) in heights.iter().enumerate() {
            let offset_x = (i as f32 - 2.0) * step;
            let bar_h = (side * h_ratio).max(3.0);
            let top = Point::new(center.x + offset_x, center.y - bar_h * 0.5);
            let bottom = Point::new(center.x + offset_x, center.y + bar_h * 0.5);
            let color = if i == 2 {
                rgb_to_iced(self.accent_rgb, 1.0)
            } else {
                rgb_to_iced(self.wave_rgb, 1.0)
            };
            frame.stroke(
                &Path::line(top, bottom),
                Stroke::default()
                    .with_width(bar_w)
                    .with_color(color)
                    .with_line_cap(canvas::LineCap::Round),
            );
        }

        vec![frame.into_geometry()]
    }
}

pub fn waveform_emblem<'a>(tokens: &DesignTokens, size: f32) -> Element<'a, Message> {
    Canvas::new(WaveformEmblemCanvas {
        disc_rgb: tokens.on_surface,
        wave_rgb: tokens.background,
        accent_rgb: tokens.primary,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

/// Rounded album/playlist cover artwork swatch drawn from `CoverPaletteSamples`.
#[derive(Debug, Clone, Copy)]
pub struct ArtworkSwatchCanvas {
    pub samples: CoverPaletteSamples,
    pub radius: f32,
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

        // Draw layered horizontal bands approximating a smooth vertical atmospheric cover gradient.
        let bands = 8usize;
        let band_h = h / (bands as f32);
        for idx in 0..bands {
            let t = (idx as f32) / ((bands - 1) as f32);
            let c = if t < 0.5 {
                mix_rgb(self.samples.top, self.samples.right, t * 2.0)
            } else {
                mix_rgb(self.samples.right, self.samples.bottom, (t - 0.5) * 2.0)
            };
            frame.fill_rectangle(
                Point::new(0.0, (idx as f32) * band_h),
                Size::new(w, band_h + 0.8),
                rgb_to_iced(c, 1.0),
            );
        }

        // Inner vinyl/aura accent motif.
        let center = Point::new(w * 0.52, h * 0.48);
        let orb_r = w.min(h) * 0.30;
        frame.fill(
            &Path::circle(center, orb_r),
            rgb_to_iced(self.samples.vibrant, 0.42),
        );
        frame.stroke(
            &Path::circle(center, orb_r * 0.62),
            Stroke::default()
                .with_width((self.radius * 0.14).clamp(1.0, 2.2))
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.24)),
        );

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
        Canvas::new(ArtworkSwatchCanvas { samples, radius })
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
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(12.0);
        let center_y = bounds.height * 0.5;
        let ratio = if self.duration_secs > 0.0 {
            ((self.position_secs / self.duration_secs) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let playhead_x = (w * ratio).clamp(2.0, w - 2.0);

        // Remaining unplayed track rail.
        if playhead_x + 4.0 < w {
            frame.stroke(
                &Path::line(
                    Point::new(playhead_x + 4.0, center_y),
                    Point::new(w - 2.0, center_y),
                ),
                Stroke::default()
                    .with_width(2.6)
                    .with_color(rgb_to_iced(self.rail_rgb, self.rail_alpha))
                    .with_line_cap(canvas::LineCap::Round),
            );
        }

        // Played sinusoidal PixelWave path (24 px fixed wavelength, animated at 120 Hz while playing).
        let amp = if self.playing { 3.6 } else { 0.0 };
        let wave_path = Path::new(|builder| {
            builder.move_to(Point::new(2.0, center_y));
            let mut x = 2.0_f32;
            while x <= playhead_x {
                let theta = (x / 24.0) * TAU - self.phase;
                let y = center_y + amp * theta.sin();
                builder.line_to(Point::new(x, y));
                x += 2.0;
            }
            let end_theta = (playhead_x / 24.0) * TAU - self.phase;
            builder.line_to(Point::new(playhead_x, center_y + amp * end_theta.sin()));
        });
        frame.stroke(
            &wave_path,
            Stroke::default()
                .with_width(2.8)
                .with_color(rgb_to_iced(self.active_rgb, 1.0))
                .with_line_cap(canvas::LineCap::Round),
        );

        // Vertical rounded playhead pill thumb.
        frame.stroke(
            &Path::line(
                Point::new(playhead_x, center_y - 6.0),
                Point::new(playhead_x, center_y + 6.0),
            ),
            Stroke::default()
                .with_width(3.6)
                .with_color(rgb_to_iced(self.active_rgb, 1.0))
                .with_line_cap(canvas::LineCap::Round),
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

        // 1. When no GPU pre-blurred aura image is loaded yet, draw a smooth full-bleed base gradient.
        if !self.has_aura_backdrop {
            let strips = 18usize;
            let strip_h = h / (strips as f32);
            for idx in 0..strips {
                let t = (idx as f32) / ((strips - 1) as f32);
                let row_rgb = if t < 0.45 {
                    mix_rgb(self.samples.top, self.samples.right, t / 0.45)
                } else {
                    mix_rgb(self.samples.right, self.samples.bottom, (t - 0.45) / 0.55)
                };
                frame.fill_rectangle(
                    Point::new(-4.0, (idx as f32) * strip_h),
                    Size::new(w + 8.0, strip_h + 1.5),
                    rgb_to_iced(row_rgb, 1.0),
                );
            }
        }

        // 2. Counter-flowing overscanned liquid aura orbs driven by `phase` + 3D pointer parallax.
        let orb_alpha_a = if self.has_aura_backdrop { 0.16 } else { 0.34 };
        let orb_alpha_b = if self.has_aura_backdrop { 0.14 } else { 0.28 };
        let orb_a = Point::new(
            w * 0.28 + self.phase.cos() * 26.0 - self.parallax_x * 16.0,
            h * 0.36 + self.phase.sin() * 20.0 - self.parallax_y * 12.0,
        );
        let orb_b = Point::new(
            w * 0.72 - (self.phase * 0.8).sin() * 30.0 + self.parallax_x * 14.0,
            h * 0.64 + (self.phase * 0.8).cos() * 22.0 + self.parallax_y * 10.0,
        );
        frame.fill(
            &Path::circle(orb_a, w.max(h) * 0.34),
            rgb_to_iced(self.samples.vibrant, orb_alpha_a),
        );
        frame.fill(
            &Path::circle(orb_b, w.max(h) * 0.38),
            rgb_to_iced(self.samples.top, orb_alpha_b),
        );

        // 3. WCAG AA contrast-verified atmospheric scrim veil across the entire stage.
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            self.stage.scrim.to_iced(),
        );

        vec![frame.into_geometry()]
    }
}

pub fn surface_card_style(bg: Color, border_color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: border_color,
        },
        ..container::Style::default()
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
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens == &crate::theme::NOCTURNE_TOKENS { 0.48 } else { 0.12 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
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
    let is_dark = tokens.background[0] < 32;
    let hover_alpha = if is_dark { 0.08 } else { 0.06 };
    let bg = if active {
        Some(Background::Color(tokens.primary_container.to_iced()))
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        Some(Background::Color(rgb_to_iced(tokens.on_surface, hover_alpha)))
    } else {
        None
    };
    let ink = if active || matches!(status, button::Status::Hovered | button::Status::Pressed) {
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

pub fn primary_cta_button_style(
    tokens: &DesignTokens,
    radius: f32,
    status: button::Status,
) -> button::Style {
    let alpha = match status {
        button::Status::Hovered => 0.90,
        button::Status::Pressed => 0.82,
        _ => 1.0,
    };
    button::Style {
        background: Some(Background::Color(rgb_to_iced(tokens.primary, alpha))),
        text_color: rgb_to_iced(tokens.on_primary, 1.0),
        border: Border {
            radius: radius.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

pub fn crimson_slider_style(
    accent_rgb: Rgb,
    rail_rgb: Rgb,
    rail_alpha: f32,
    status: slider::Status,
) -> slider::Style {
    let radius = match status {
        slider::Status::Hovered | slider::Status::Dragged => 6.5,
        slider::Status::Active => 5.0,
    };
    let accent = rgb_to_iced(accent_rgb, 1.0);
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(accent),
                Background::Color(rgb_to_iced(rail_rgb, rail_alpha)),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Background::Color(accent),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn search_input_style(tokens: &DesignTokens, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused => rgb_to_iced(tokens.primary, 0.72),
        text_input::Status::Hovered => rgb_to_iced(tokens.on_surface, 0.18),
        _ => tokens.v3_search_border.to_iced(),
    };
    text_input::Style {
        background: Background::Color(tokens.v3_search_bg.to_iced()),
        border: Border {
            radius: 18.0.into(),
            width: 1.0,
            color: border_color,
        },
        icon: rgb_to_iced(tokens.on_surface_variant, 1.0),
        placeholder: rgb_to_iced(tokens.on_surface_variant, 0.78),
        value: rgb_to_iced(tokens.on_surface, 1.0),
        selection: tokens.primary_container.to_iced(),
    }
}
