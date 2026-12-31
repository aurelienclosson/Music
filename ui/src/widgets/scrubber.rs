//! Interactive sinusoidal `PixelWave` audio scrubber and linear slider widget.

use std::f32::consts::TAU;

use crate::geometry::{Corners, Point, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, WidgetId};
use crate::scene::{LineCap, LineJoin, PathBuilder, PathStroke, SceneBuilder};
use crate::theme::ThemeTokens;

/// Configuration for [`draw_pixel_wave_scrubber`].
#[derive(Debug, Clone, Copy)]
pub struct PixelWaveProps {
    pub id: WidgetId,
    pub rect: Rect,
    pub progress: f32,
    pub playing: bool,
    pub phase: f32,
    pub hovered: bool,
    pub dragging: bool,
}

/// Converts a pointer X coordinate inside `rect` to a clamped `[0.0..=1.0]` scrubber ratio.
#[inline]
pub fn scrubber_ratio_at_x(rect: Rect, x: f32) -> f32 {
    if rect.width <= 1.0 {
        return 0.0;
    }
    ((x - rect.x) / rect.width).clamp(0.0, 1.0)
}

/// Renders the Material 3 Expressive sinusoidal `PixelWave` scrubber.
///
/// Requests on-demand animation frames strictly while `props.playing` is `true` so paused/idle
/// playback consumes `0%` CPU.
pub fn draw_pixel_wave_scrubber(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    props: PixelWaveProps,
) {
    let r = props.rect;
    if r.width < 12.0 || r.height < 6.0 {
        return;
    }
    let cursor = if props.dragging {
        PointerCursor::Grabbing
    } else {
        PointerCursor::Pointer
    };
    hits.register(props.id, r, HitKind::Interactive, cursor);

    if props.playing {
        scene.request_animation();
    }

    let ratio = props.progress.clamp(0.0, 1.0);
    let cy = r.center().y;
    let active_focus = props.hovered || props.dragging;
    let thumb_r = if active_focus { 6.0 } else { 5.0 };
    let left_edge = r.x + thumb_r + 1.0;
    let right_edge = (r.right() - thumb_r - 1.0).max(left_edge);
    let playhead_x = left_edge + (right_edge - left_edge) * ratio;
    let gap = thumb_r + 2.5;

    // Unplayed flat rail.
    if playhead_x + gap < r.right() - 2.0 {
        let mut rail = PathBuilder::new();
        rail.move_to(Point::new(playhead_x + gap, cy))
            .line_to(Point::new(r.right() - 2.0, cy));
        scene.path(
            rail.build(),
            None,
            Some(PathStroke {
                color: tokens.surface_container_highest,
                width: 3.5,
                cap: LineCap::Round,
                join: LineJoin::Round,
            }),
        );
    }

    // Played sinusoidal wave (animated when playing, crisp flat active track when paused).
    let wave_start = r.x + 2.0;
    let wave_end = (playhead_x - gap).max(wave_start);
    if wave_end > wave_start + 1.5 {
        let amp = if props.playing { 3.1 } else { 0.0 };
        let mut wave = PathBuilder::new();
        wave.move_to(Point::new(wave_start, cy));
        let mut x = wave_start;
        while x <= wave_end {
            let theta = ((x - wave_start) / 24.0) * TAU - props.phase;
            let edge_t = ((x - wave_start) / 8.0)
                .min((wave_end - x) / 8.0)
                .clamp(0.0, 1.0);
            let y = cy + amp * edge_t * theta.sin();
            wave.line_to(Point::new(x, y));
            x += 2.0;
        }
        wave.line_to(Point::new(wave_end, cy));
        scene.path(
            wave.build(),
            None,
            Some(PathStroke {
                color: tokens.primary,
                width: 3.1,
                cap: LineCap::Round,
                join: LineJoin::Round,
            }),
        );
    }

    // Circular Material 3 thumb + hover halo.
    if active_focus {
        let halo_r = thumb_r + 3.5;
        scene.rounded_rect(
            Rect::new(playhead_x - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0),
            Corners::FULL,
            Some(tokens.primary.with_alpha(0.22).into()),
            None,
        );
    }
    scene.rounded_rect(
        Rect::new(playhead_x - thumb_r, cy - thumb_r, thumb_r * 2.0, thumb_r * 2.0),
        Corners::FULL,
        Some(tokens.primary.into()),
        None,
    );
}

/// Renders a compact linear slider (used for inline volume control).
#[allow(clippy::too_many_arguments)]
pub fn draw_linear_slider(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    id: WidgetId,
    rect: Rect,
    value: f32,
    hovered: bool,
    dragging: bool,
) {
    if rect.width < 12.0 || rect.height < 6.0 {
        return;
    }
    hits.register(
        id,
        rect,
        HitKind::Interactive,
        if dragging {
            PointerCursor::Grabbing
        } else {
            PointerCursor::Pointer
        },
    );
    let v = value.clamp(0.0, 1.0);
    let cy = rect.center().y;
    let thumb_r = if hovered || dragging { 5.5 } else { 4.5 };
    let x0 = rect.x + thumb_r;
    let x1 = (rect.right() - thumb_r).max(x0);
    let tx = x0 + (x1 - x0) * v;

    let rail = Rect::new(x0, cy - 1.8, (x1 - x0).max(0.0), 3.6);
    scene.rounded_rect(rail, Corners::FULL, Some(tokens.surface_container_highest.into()), None);

    let active = Rect::new(x0, cy - 1.8, (tx - x0).max(0.0), 3.6);
    if active.width > 0.5 {
        scene.rounded_rect(active, Corners::FULL, Some(tokens.primary.into()), None);
    }

    scene.rounded_rect(
        Rect::new(tx - thumb_r, cy - thumb_r, thumb_r * 2.0, thumb_r * 2.0),
        Corners::FULL,
        Some(tokens.primary.into()),
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::theme::ThemePreset;

    #[test]
    fn pixel_wave_requests_animation_only_when_playing() {
        let tokens = ThemePreset::EspressoDark.tokens();
        let rect = Rect::new(0.0, 0.0, 240.0, 22.0);
        let id = WidgetId::from_label("wave");

        let mut hits = HitTester::default();
        let mut paused_scene = SceneBuilder::new(Color::BLACK);
        draw_pixel_wave_scrubber(
            &mut paused_scene,
            &mut hits,
            &tokens,
            PixelWaveProps {
                id,
                rect,
                progress: 0.4,
                playing: false,
                phase: 0.0,
                hovered: false,
                dragging: false,
            },
        );
        assert!(!paused_scene.finish().needs_animation);

        let mut playing_scene = SceneBuilder::new(Color::BLACK);
        draw_pixel_wave_scrubber(
            &mut playing_scene,
            &mut hits,
            &tokens,
            PixelWaveProps {
                id,
                rect,
                progress: 0.4,
                playing: true,
                phase: 1.2,
                hovered: false,
                dragging: false,
            },
        );
        assert!(playing_scene.finish().needs_animation);
    }
}
