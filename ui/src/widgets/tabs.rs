//! Typographic mood tabs (with circular active indicator dot) and segmented 2-tab capsules.

use crate::geometry::{Corners, Point, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, TextMeasurer, WidgetId};
use crate::scene::{FontWeight, SceneBuilder, TextAlign, VerticalAlign};
use crate::theme::ThemeTokens;

const TAB_GAP: f32 = 20.0;

/// Measures the exact total width in DIPs consumed by [`draw_typographic_tabs`].
pub fn measure_typographic_tabs(
    measurer: &dyn TextMeasurer,
    tokens: &ThemeTokens,
    labels: &[&str],
    active_index: usize,
) -> f32 {
    if labels.is_empty() {
        return 0.0;
    }
    let mut total = 0.0f32;
    for (idx, &label) in labels.iter().enumerate() {
        let style = tokens.text_style(
            13.5,
            if idx == active_index {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            tokens.on_surface,
        );
        let w = measurer.measure(label, &style, None, 1).width.max(24.0) + 4.0;
        total += w;
        if idx + 1 < labels.len() {
            total += TAB_GAP;
        }
    }
    total
}

/// Renders pure typographic tabs (`label` + `5x5` circular primary dot below the active tab).
///
/// Returns the total horizontal width consumed.
#[allow(clippy::too_many_arguments)]
pub fn draw_typographic_tabs(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    tokens: &ThemeTokens,
    origin: Point,
    id_prefix: &str,
    labels: &[&str],
    active_index: usize,
    hovered_index: Option<usize>,
) -> f32 {
    let mut x = origin.x;
    for (idx, &label) in labels.iter().enumerate() {
        let active = idx == active_index;
        let hovered = hovered_index == Some(idx);
        let style = tokens.text_style(
            13.5,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            if active || hovered {
                tokens.on_surface
            } else {
                tokens.on_surface_variant
            },
        );
        let measured = measurer.measure(label, &style, None, 1);
        let w = measured.width.max(24.0) + 4.0;
        let tab_rect = Rect::new(x, origin.y, w, 28.0);
        hits.register(
            WidgetId::indexed(id_prefix, idx),
            tab_rect,
            HitKind::Interactive,
            PointerCursor::Pointer,
        );
        scene.text(
            Rect::new(x, origin.y, w, 20.0),
            label,
            style,
            TextAlign::Center,
            VerticalAlign::Center,
            1,
            false,
        );
        if active {
            let dot = Rect::new(x + w * 0.5 - 2.5, origin.y + 22.0, 5.0, 5.0);
            scene.rounded_rect(dot, Corners::FULL, Some(tokens.primary.into()), None);
        }
        x += w + TAB_GAP;
    }
    (x - origin.x - TAB_GAP).max(0.0)
}

/// Renders a symmetric segmented capsule (e.g. a 2-tab Lyrics / Queue switcher).
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_tabs(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    rect: Rect,
    id_prefix: &str,
    labels: &[&str],
    active_index: usize,
    hovered_index: Option<usize>,
) {
    if labels.is_empty() || rect.is_empty() {
        return;
    }
    scene.rounded_rect(
        rect,
        Corners::FULL,
        Some(tokens.surface_container_highest.into()),
        None,
    );
    let pad = 3.0;
    let inner_w = (rect.width - pad * 2.0).max(0.0);
    let seg_w = inner_w / labels.len() as f32;
    let seg_h = (rect.height - pad * 2.0).max(0.0);

    for (idx, &label) in labels.iter().enumerate() {
        let active = idx == active_index;
        let hovered = hovered_index == Some(idx);
        let seg_rect = Rect::new(rect.x + pad + idx as f32 * seg_w, rect.y + pad, seg_w, seg_h);
        hits.register(
            WidgetId::indexed(id_prefix, idx),
            seg_rect,
            HitKind::Interactive,
            PointerCursor::Pointer,
        );
        if active {
            scene.rounded_rect(
                seg_rect,
                Corners::FULL,
                Some(tokens.primary_container.into()),
                None,
            );
        } else if hovered {
            scene.rounded_rect(seg_rect, Corners::FULL, Some(tokens.hover_overlay().into()), None);
        }
        let fg = if active {
            tokens.on_primary_container
        } else {
            tokens.on_surface_variant
        };
        scene.text(
            seg_rect,
            label,
            tokens.text_style(
                12.5,
                if active {
                    FontWeight::Bold
                } else {
                    FontWeight::Medium
                },
                fg,
            ),
            TextAlign::Center,
            VerticalAlign::Center,
            1,
            true,
        );
    }
}
