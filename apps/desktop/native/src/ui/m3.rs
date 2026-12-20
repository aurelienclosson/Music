//! Material 3 Expressive & Design Kit component styles and widgets for Seaow Music Desktop.
//!
//! Provides the canonical M3 shape scale (`XS`..`FULL`), filled/tonal/outlined/text/error/icon
//! button kits, navigation rail/drawer indicator pills, filter chips, tonal cards & dialogs,
//! connected segmented button groups, morphing Play/Pause FAB styles, expressive sliders,
//! and an authentic Material 3 52x32 Switch (`m3_switch_widget` / `m3_switch_row`).

use iced::widget::{button, container, horizontal_space, row, slider, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};

use super::icons::{icon_rgb, Icon};
use super::widgets::INTER_MEDIUM;
use crate::state::Message;
use crate::theme::{mix_rgb, rgb_to_iced, AdaptiveStagePalette, DesignTokens, Rgb};

/// Material 3 Extra Small shape radius (`4px`).
pub const M3_SHAPE_XS: f32 = 4.0;
/// Material 3 Small shape radius (`8px` — FilterChips, compact controls).
pub const M3_SHAPE_SM: f32 = 8.0;
/// Material 3 Medium shape radius (`12px` — playing FAB morph, active rows).
pub const M3_SHAPE_MD: f32 = 12.0;
/// Material 3 Large shape radius (`16px` — filled cards, media artwork).
pub const M3_SHAPE_LG: f32 = 16.0;
/// Material 3 Extra Large shape radius (`28px` — dialogs, hero onboarding card, floating dock).
pub const M3_SHAPE_XL: f32 = 28.0;
/// Material 3 Full pill / stadium shape radius (`999px`).
pub const M3_SHAPE_FULL: f32 = 999.0;

fn state_layer_mix(base: Rgb, ink: Rgb, status: button::Status) -> Rgb {
    match status {
        button::Status::Hovered => mix_rgb(base, ink, 0.08),
        button::Status::Pressed => mix_rgb(base, ink, 0.14),
        _ => base,
    }
}

/// Material 3 Filled Button (`primary` + `on_primary`, full stadium radius, zero border).
pub fn m3_filled_button_style(tokens: &DesignTokens, status: button::Status) -> button::Style {
    if matches!(status, button::Status::Disabled) {
        return button::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.12))),
            text_color: rgb_to_iced(tokens.on_surface, 0.38),
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        };
    }
    let bg = state_layer_mix(tokens.primary, tokens.on_primary, status);
    let shadow = if matches!(status, button::Status::Hovered) {
        Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.32 } else { 0.14 }),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 8.0,
        }
    } else {
        Shadow::default()
    };
    button::Style {
        background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
        text_color: rgb_to_iced(tokens.on_primary, 1.0),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        shadow,
    }
}

/// Material 3 Filled Tonal Button (`secondary_container` + `on_secondary_container`, full pill).
pub fn m3_tonal_button_style(tokens: &DesignTokens, status: button::Status) -> button::Style {
    if matches!(status, button::Status::Disabled) {
        return button::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.12))),
            text_color: rgb_to_iced(tokens.on_surface, 0.38),
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        };
    }
    let bg = state_layer_mix(
        tokens.secondary_container,
        tokens.on_secondary_container,
        status,
    );
    button::Style {
        background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
        text_color: rgb_to_iced(tokens.on_secondary_container, 1.0),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

/// Material 3 Outlined Button (transparent + `1px` `outline` border + `primary` ink, full pill).
pub fn m3_outlined_button_style(tokens: &DesignTokens, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.primary, 0.08))),
        button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.primary, 0.14))),
        _ => None,
    };
    let border_color = match status {
        button::Status::Hovered | button::Status::Pressed => rgb_to_iced(tokens.primary, 0.72),
        button::Status::Disabled => rgb_to_iced(tokens.on_surface, 0.12),
        button::Status::Active => rgb_to_iced(tokens.outline, 0.90),
    };
    let text_color = if matches!(status, button::Status::Disabled) {
        rgb_to_iced(tokens.on_surface, 0.38)
    } else {
        rgb_to_iced(tokens.primary, 1.0)
    };
    button::Style {
        background: bg,
        text_color,
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: border_color,
        },
        ..button::Style::default()
    }
}

/// Material 3 Text Button (transparent + `primary` ink + subtle state layer, full pill).
pub fn m3_text_button_style(tokens: &DesignTokens, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.primary, 0.08))),
        button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.primary, 0.14))),
        _ => None,
    };
    button::Style {
        background: bg,
        text_color: rgb_to_iced(tokens.primary, 1.0),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

/// Material 3 Destructive / Error Filled Button (`error` + `on_error`, full pill).
pub fn m3_error_button_style(tokens: &DesignTokens, status: button::Status) -> button::Style {
    let bg = state_layer_mix(tokens.error, tokens.on_error, status);
    button::Style {
        background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
        text_color: rgb_to_iced(tokens.on_error, 1.0),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..button::Style::default()
    }
}

/// Material 3 Standard / Filled-Tonal Icon Button (full circle pill).
pub fn m3_icon_button_style(
    tokens: &DesignTokens,
    active: bool,
    status: button::Status,
) -> button::Style {
    if active {
        m3_tonal_button_style(tokens, status)
    } else {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.08))),
            button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.14))),
            _ => None,
        };
        let ink = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            rgb_to_iced(tokens.on_surface, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };
        button::Style {
            background: bg,
            text_color: ink,
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    }
}

/// Material 3 Navigation Rail / Drawer Item (`secondary_container` + `on_secondary_container` active pill).
pub fn m3_nav_item_style(
    tokens: &DesignTokens,
    active: bool,
    status: button::Status,
) -> button::Style {
    if active {
        let bg = state_layer_mix(
            tokens.secondary_container,
            tokens.on_secondary_container,
            status,
        );
        button::Style {
            background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
            text_color: rgb_to_iced(tokens.on_secondary_container, 1.0),
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    } else {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.08))),
            button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.12))),
            _ => None,
        };
        let ink = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            rgb_to_iced(tokens.on_surface, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };
        button::Style {
            background: bg,
            text_color: ink,
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    }
}

/// Material 3 FilterChip (`M3_SHAPE_SM = 8px`, `secondary_container` when selected, `outline_variant` 1px when unselected).
pub fn m3_filter_chip_style(
    tokens: &DesignTokens,
    selected: bool,
    status: button::Status,
) -> button::Style {
    if selected {
        let bg = state_layer_mix(
            tokens.secondary_container,
            tokens.on_secondary_container,
            status,
        );
        button::Style {
            background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
            text_color: rgb_to_iced(tokens.on_secondary_container, 1.0),
            border: Border {
                radius: M3_SHAPE_SM.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    } else {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.08))),
            button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.12))),
            _ => None,
        };
        let border_color = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            rgb_to_iced(tokens.outline, 0.85)
        } else {
            rgb_to_iced(tokens.outline_variant, 1.0)
        };
        button::Style {
            background: bg,
            text_color: rgb_to_iced(tokens.on_surface_variant, 1.0),
            border: Border {
                radius: M3_SHAPE_SM.into(),
                width: 1.0,
                color: border_color,
            },
            ..button::Style::default()
        }
    }
}

/// Material 3 Tonal / Elevated Card (`surface_container` or `surface_container_low`, `M3_SHAPE_LG`).
pub fn m3_card_style(tokens: &DesignTokens, elevated: bool) -> container::Style {
    m3_card_style_radius(tokens, elevated, M3_SHAPE_LG)
}

/// Material 3 Tonal / Elevated Card with explicit M3 corner scale radius (`M3_SHAPE_LG` / `M3_SHAPE_XL`).
pub fn m3_card_style_radius(
    tokens: &DesignTokens,
    elevated: bool,
    radius: f32,
) -> container::Style {
    let bg = if elevated {
        tokens.surface_container_low
    } else {
        tokens.surface_container
    };
    let shadow = if elevated {
        Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.36 } else { 0.10 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        }
    } else {
        Shadow::default()
    };
    container::Style {
        background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: rgb_to_iced(tokens.outline_variant, 0.45),
        },
        shadow,
        text_color: Some(rgb_to_iced(tokens.on_surface, 1.0)),
    }
}

/// Material 3 Dialog / Popover Surface (`surface_container_high`, `M3_SHAPE_XL = 28px`).
pub fn m3_dialog_style(tokens: &DesignTokens, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb_to_iced(
            tokens.surface_container_high,
            0.98,
        ))),
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: rgb_to_iced(tokens.outline_variant, 0.55),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.54 } else { 0.16 }),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        text_color: Some(rgb_to_iced(tokens.on_surface, 1.0)),
    }
}

/// Material 3 Expressive Connected Segmented Group outer capsule (`M3_SHAPE_FULL`).
pub fn m3_segmented_group_style(tokens: &DesignTokens) -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb_to_iced(
            tokens.surface_container_highest,
            1.0,
        ))),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: rgb_to_iced(tokens.outline_variant, 0.65),
        },
        ..container::Style::default()
    }
}

/// Material 3 Expressive Segmented Button item (`secondary_container` + `on_secondary_container` when selected).
pub fn m3_segmented_item_style(
    tokens: &DesignTokens,
    selected: bool,
    status: button::Status,
) -> button::Style {
    if selected {
        let bg = state_layer_mix(
            tokens.secondary_container,
            tokens.on_secondary_container,
            status,
        );
        button::Style {
            background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
            text_color: rgb_to_iced(tokens.on_secondary_container, 1.0),
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    } else {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.07))),
            button::Status::Pressed => Some(Background::Color(rgb_to_iced(tokens.on_surface, 0.12))),
            _ => None,
        };
        let ink = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            rgb_to_iced(tokens.on_surface, 1.0)
        } else {
            rgb_to_iced(tokens.on_surface_variant, 1.0)
        };
        button::Style {
            background: bg,
            text_color: ink,
            border: Border {
                radius: M3_SHAPE_FULL.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..button::Style::default()
        }
    }
}

/// Material 3 Expressive Morphing Play/Pause FAB:
/// - Paused: circular (`M3_SHAPE_FULL`)
/// - Playing: expressive rounded-square (`14.0px`, or `10.0px` in compact Mini-Player)
pub fn m3_play_fab_style(
    tokens: &DesignTokens,
    playing: bool,
    compact: bool,
    status: button::Status,
) -> button::Style {
    let radius = if playing {
        if compact { 10.0 } else { 14.0 }
    } else {
        M3_SHAPE_FULL
    };
    let bg = state_layer_mix(tokens.play_cta_bg, tokens.play_cta_ink, status);
    button::Style {
        background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
        text_color: rgb_to_iced(tokens.play_cta_ink, 1.0),
        border: Border {
            radius: radius.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if tokens.is_dark() { 0.34 } else { 0.14 }),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 8.0,
        },
    }
}

/// Material 3 Expressive Morphing Play/Pause FAB adapted to Sanctuary's dynamic WCAG AA stage palette.
pub fn m3_stage_play_fab_style(
    stage: AdaptiveStagePalette,
    playing: bool,
    status: button::Status,
) -> button::Style {
    let radius = if playing { 16.0 } else { M3_SHAPE_FULL };
    let base = stage.pill_thumb;
    let bg = match status {
        button::Status::Hovered => {
            let mixed = mix_rgb(base.rgb, stage.pill_active_ink, 0.08);
            rgb_to_iced(mixed, base.alpha)
        }
        button::Status::Pressed => {
            let mixed = mix_rgb(base.rgb, stage.pill_active_ink, 0.14);
            rgb_to_iced(mixed, base.alpha)
        }
        _ => base.to_iced(),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: rgb_to_iced(stage.pill_active_ink, 1.0),
        border: Border {
            radius: radius.into(),
            width: 1.0,
            color: stage.pill_border.to_iced(),
        },
        ..button::Style::default()
    }
}

/// Material 3 Expressive Switch control (`52x32` track):
/// - ON: `primary` fill, `24px` `on_primary` circular thumb with crisp check icon (`primary`)
/// - OFF: `surface_container_highest` fill, `2px` `outline` border, `16px` `outline` circular thumb
pub fn m3_switch_widget<'a>(
    tokens: &'static DesignTokens,
    enabled: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let thumb: Element<'a, Message> = if enabled {
        container(icon_rgb(Icon::Check, 13.0, tokens.primary))
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(24.0))
            .center_x(Length::Fixed(24.0))
            .center_y(Length::Fixed(24.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.on_primary, 1.0))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            })
            .into()
    } else {
        container(Space::with_width(0.0))
            .width(Length::Fixed(16.0))
            .height(Length::Fixed(16.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.outline, 1.0))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            })
            .into()
    };

    let track_inner: Element<'a, Message> = if enabled {
        row![horizontal_space(), thumb]
            .padding([0, 4])
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        row![thumb, horizontal_space()]
            .padding([0, 8])
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    button(track_inner)
        .on_press(on_toggle(!enabled))
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(32.0))
        .padding(0)
        .style(move |_, status| {
            if enabled {
                let bg = state_layer_mix(tokens.primary, tokens.on_primary, status);
                button::Style {
                    background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
                    text_color: rgb_to_iced(tokens.on_primary, 1.0),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..button::Style::default()
                }
            } else {
                let bg = state_layer_mix(tokens.surface_container_highest, tokens.on_surface, status);
                button::Style {
                    background: Some(Background::Color(rgb_to_iced(bg, 1.0))),
                    text_color: rgb_to_iced(tokens.outline, 1.0),
                    border: Border {
                        radius: M3_SHAPE_FULL.into(),
                        width: 2.0,
                        color: rgb_to_iced(tokens.outline, 1.0),
                    },
                    ..button::Style::default()
                }
            }
        })
        .into()
}

/// Labeled Material 3 Switch row for Settings panes (label on the left, 52x32 Switch on the right).
pub fn m3_switch_row<'a>(
    tokens: &'static DesignTokens,
    label: &'static str,
    enabled: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label)
            .size(13)
            .font(INTER_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        horizontal_space(),
        m3_switch_widget(tokens, enabled, on_toggle),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

/// Material 3 Expressive Slider with active accent rail, surface track, and crisp round handle.
pub fn m3_slider_style(
    accent_rgb: Rgb,
    rail_rgb: Rgb,
    rail_alpha: f32,
    status: slider::Status,
) -> slider::Style {
    let radius = match status {
        slider::Status::Hovered | slider::Status::Dragged => 7.0,
        slider::Status::Active => 5.5,
    };
    let accent = rgb_to_iced(accent_rgb, 1.0);
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(accent),
                Background::Color(rgb_to_iced(rail_rgb, rail_alpha)),
            ),
            width: 4.5,
            border: Border {
                radius: M3_SHAPE_FULL.into(),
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
