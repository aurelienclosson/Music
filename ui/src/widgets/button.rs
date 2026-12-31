//! Reusable button widgets (Filled, Tonal, Ghost, Circle Icon, Nav Pill, Play FAB, Window Control).

use crate::color::Color;
use crate::geometry::{Corners, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, WidgetId};
use crate::scene::{BorderStroke, FontWeight, SceneBuilder, TextAlign, VerticalAlign};
use crate::theme::ThemeTokens;
use crate::widgets::icons::{draw_icon, IconKind};
use crate::widgets::InteractionState;

/// Visual styling variant for [`draw_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Solid primary pill CTA (e.g. "Listen").
    Filled,
    /// Soft tonal pill button (e.g. Shuffle / secondary actions).
    Tonal,
    /// Frosted translucent pill over imagery (e.g. Hero shuffle button).
    Frosted,
    /// Transparent pill button gaining a subtle hover surface.
    Ghost,
    /// Circular icon button (topbar / player transport controls).
    IconCircle,
    /// Sidebar pill navigation entry.
    NavPill,
    /// 100% round Material 3 Play/Pause CTA button.
    PlayFab,
    /// Frameless window control button (`is_close = true` uses danger hover tint).
    WindowControl { is_close: bool },
}

/// Configuration for [`draw_button`].
#[derive(Debug, Clone, Copy)]
pub struct ButtonProps<'a> {
    pub id: WidgetId,
    pub rect: Rect,
    pub variant: ButtonVariant,
    pub icon: Option<IconKind>,
    pub icon_size: f32,
    pub label: Option<&'a str>,
    pub badge_text: Option<&'a str>,
    pub state: InteractionState,
    pub icon_color_override: Option<Color>,
    pub collapsed: bool,
}

impl<'a> ButtonProps<'a> {
    pub fn icon_circle(id: WidgetId, rect: Rect, icon: IconKind, state: InteractionState) -> Self {
        Self {
            id,
            rect,
            variant: ButtonVariant::IconCircle,
            icon: Some(icon),
            icon_size: 17.0,
            label: None,
            badge_text: None,
            state,
            icon_color_override: None,
            collapsed: false,
        }
    }

    pub fn filled_cta(
        id: WidgetId,
        rect: Rect,
        icon: Option<IconKind>,
        label: &'a str,
        state: InteractionState,
    ) -> Self {
        Self {
            id,
            rect,
            variant: ButtonVariant::Filled,
            icon,
            icon_size: 15.0,
            label: Some(label),
            badge_text: None,
            state,
            icon_color_override: None,
            collapsed: false,
        }
    }
}

/// Draws a button into `scene` and registers its hit region into `hits`.
pub fn draw_button(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    tokens: &ThemeTokens,
    props: ButtonProps<'_>,
) {
    if props.rect.is_empty() {
        return;
    }
    if !props.state.disabled {
        hits.register(props.id, props.rect, HitKind::Interactive, PointerCursor::Pointer);
    }

    let (bg, fg, icon_fg, corners, border) = resolve_button_colors(tokens, props);
    if let Some(fill) = bg {
        scene.rounded_rect(props.rect, corners, Some(fill.into()), border);
    } else if border.is_some() {
        scene.rounded_rect(props.rect, corners, None, border);
    }

    let icon_color = props.icon_color_override.unwrap_or(icon_fg);

    match props.variant {
        ButtonVariant::NavPill if !props.collapsed => {
            let mut x = props.rect.x + 14.0;
            if let Some(kind) = props.icon {
                let icon_rect = Rect::new(
                    x,
                    props.rect.y + (props.rect.height - props.icon_size) * 0.5,
                    props.icon_size,
                    props.icon_size,
                );
                draw_icon(scene, kind, icon_rect, icon_color);
                x += props.icon_size + 12.0;
            }
            let badge_w = props
                .badge_text
                .map_or(0.0, |b| (b.chars().count() as f32 * 8.0).max(20.0));
            if let Some(label) = props.label {
                let text_w = (props.rect.right() - x - 12.0 - badge_w).max(0.0);
                let style = tokens.text_style(
                    13.5,
                    if props.state.active {
                        FontWeight::SemiBold
                    } else {
                        FontWeight::Medium
                    },
                    fg,
                );
                scene.text(
                    Rect::new(x, props.rect.y, text_w, props.rect.height),
                    label,
                    style,
                    TextAlign::Start,
                    VerticalAlign::Center,
                    1,
                    true,
                );
            }
            if let Some(badge) = props.badge_text {
                let style = tokens.text_style(
                    11.5,
                    FontWeight::Medium,
                    if props.state.active {
                        tokens.on_secondary_container.with_alpha(0.85)
                    } else {
                        tokens.on_surface_variant
                    },
                );
                scene.text(
                    Rect::new(
                        props.rect.right() - badge_w - 12.0,
                        props.rect.y,
                        badge_w,
                        props.rect.height,
                    ),
                    badge,
                    style,
                    TextAlign::End,
                    VerticalAlign::Center,
                    1,
                    false,
                );
            }
        }
        ButtonVariant::Filled
        | ButtonVariant::Tonal
        | ButtonVariant::Frosted
        | ButtonVariant::Ghost
            if props.label.is_some() =>
        {
            let label = props.label.unwrap_or_default();
            let weight = if matches!(props.variant, ButtonVariant::Filled) {
                FontWeight::Bold
            } else {
                FontWeight::SemiBold
            };
            let style = tokens.text_style(13.5, weight, fg);
            if let Some(kind) = props.icon {
                let gap = 7.0;
                let max_inner = (props.rect.width - 20.0).max(props.icon_size);
                let est_text_w = estimate_label_width(label, style.size);
                let content_w = (props.icon_size + gap + est_text_w).min(max_inner);
                let start_x = props.rect.x + (props.rect.width - content_w) * 0.5;
                let icon_rect = Rect::new(
                    start_x,
                    props.rect.y + (props.rect.height - props.icon_size) * 0.5,
                    props.icon_size,
                    props.icon_size,
                );
                draw_icon(scene, kind, icon_rect, icon_color);
                let tx = icon_rect.right() + gap;
                let text_w = (props.rect.right() - tx - 8.0).max(0.0);
                scene.text(
                    Rect::new(tx, props.rect.y, text_w, props.rect.height),
                    label,
                    style,
                    TextAlign::Start,
                    VerticalAlign::Center,
                    1,
                    true,
                );
            } else {
                scene.text(
                    props.rect,
                    label,
                    style,
                    TextAlign::Center,
                    VerticalAlign::Center,
                    1,
                    true,
                );
            }
        }
        _ => {
            if let Some(kind) = props.icon {
                let icon_rect = Rect::new(
                    props.rect.x + (props.rect.width - props.icon_size) * 0.5,
                    props.rect.y + (props.rect.height - props.icon_size) * 0.5,
                    props.icon_size,
                    props.icon_size,
                );
                draw_icon(scene, kind, icon_rect, icon_color);
            }
            if props.state.active && matches!(props.variant, ButtonVariant::IconCircle) {
                let dot = Rect::new(props.rect.center().x - 2.0, props.rect.bottom() - 5.0, 4.0, 4.0);
                scene.rounded_rect(dot, Corners::FULL, Some(tokens.primary.into()), None);
            }
        }
    }
}

fn resolve_button_colors(
    tokens: &ThemeTokens,
    props: ButtonProps<'_>,
) -> (Option<Color>, Color, Color, Corners, Option<BorderStroke>) {
    let s = props.state;
    match props.variant {
        ButtonVariant::Filled => {
            let base = if s.disabled {
                tokens.surface_container_high
            } else if s.pressed {
                tokens.primary.mix(tokens.on_primary, 0.14)
            } else if s.hovered {
                tokens.primary.mix(Color::WHITE, if tokens.is_dark { 0.08 } else { 0.06 })
            } else {
                tokens.primary
            };
            let fg = if s.disabled {
                tokens.on_surface_variant
            } else {
                tokens.on_primary
            };
            (Some(base), fg, fg, Corners::FULL, None)
        }
        ButtonVariant::Tonal => {
            let base = if s.pressed {
                tokens.secondary_container.mix(tokens.on_surface, 0.14)
            } else if s.hovered {
                tokens.secondary_container.mix(tokens.on_surface, 0.08)
            } else {
                tokens.secondary_container
            };
            (
                Some(base),
                tokens.on_secondary_container,
                tokens.on_secondary_container,
                Corners::FULL,
                None,
            )
        }
        ButtonVariant::Frosted => {
            let alpha = if s.pressed {
                0.30
            } else if s.hovered {
                0.24
            } else {
                0.16
            };
            (
                Some(Color::WHITE.with_alpha(alpha)),
                Color::WHITE,
                Color::WHITE,
                Corners::FULL,
                Some(BorderStroke::new(Color::WHITE.with_alpha(0.24), 1.0)),
            )
        }
        ButtonVariant::PlayFab => {
            let bg = if s.disabled {
                tokens.surface_container_high
            } else if s.pressed {
                tokens.primary.mix(tokens.on_primary, 0.15)
            } else if s.hovered {
                tokens.primary.mix(Color::WHITE, 0.08)
            } else {
                tokens.primary
            };
            let fg = if s.disabled {
                tokens.on_surface_variant
            } else {
                tokens.on_primary
            };
            (Some(bg), fg, fg, Corners::FULL, None)
        }
        ButtonVariant::NavPill => {
            let bg = if s.active {
                Some(tokens.secondary_container)
            } else if s.pressed {
                Some(tokens.press_overlay())
            } else if s.hovered {
                Some(tokens.hover_overlay())
            } else {
                None
            };
            let fg = if s.active {
                tokens.on_secondary_container
            } else {
                tokens.on_surface
            };
            let icon_fg = if s.active {
                tokens.primary
            } else {
                tokens.on_surface_variant
            };
            (bg, fg, icon_fg, Corners::FULL, None)
        }
        ButtonVariant::IconCircle => {
            let bg = if s.active {
                Some(tokens.secondary_container)
            } else if s.pressed {
                Some(tokens.press_overlay())
            } else if s.hovered {
                Some(tokens.hover_overlay())
            } else {
                None
            };
            let fg = if s.disabled {
                tokens.on_surface_variant.with_alpha(0.36)
            } else if s.active {
                tokens.primary
            } else if s.hovered {
                tokens.on_surface
            } else {
                tokens.on_surface_variant
            };
            (bg, fg, fg, Corners::FULL, None)
        }
        ButtonVariant::Ghost => {
            let bg = if s.pressed {
                Some(tokens.press_overlay())
            } else if s.hovered {
                Some(tokens.hover_overlay())
            } else {
                None
            };
            let fg = if s.hovered || s.active {
                tokens.on_surface
            } else {
                tokens.on_surface_variant
            };
            (bg, fg, fg, Corners::FULL, None)
        }
        ButtonVariant::WindowControl { is_close } => {
            let bg = if (s.hovered || s.pressed) && is_close {
                Some(tokens.error.with_alpha(if s.pressed { 0.34 } else { 0.24 }))
            } else if s.pressed {
                Some(tokens.press_overlay())
            } else if s.hovered {
                Some(tokens.hover_overlay())
            } else {
                None
            };
            let fg = if is_close && s.hovered {
                tokens.on_surface
            } else {
                tokens.on_surface_variant
            };
            (bg, fg, fg, Corners::all(8.0), None)
        }
    }
}

/// Proportional advance estimator matching Google Sans metrics for crisp centered icon+label pills.
fn estimate_label_width(label: &str, font_size: f32) -> f32 {
    let mut w = 0.0f32;
    for ch in label.chars() {
        let factor = if ch == ' ' {
            0.28
        } else if matches!(ch, 'i' | 'l' | 'I' | 'j' | 't' | 'f' | 'r' | '1' | '.' | ',' | '\'' | ':') {
            0.36
        } else if matches!(ch, 'm' | 'w' | 'M' | 'W') {
            0.82
        } else if ch.is_uppercase() {
            0.66
        } else {
            0.55
        };
        w += font_size * factor;
    }
    w
}
