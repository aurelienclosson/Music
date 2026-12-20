//! Minimalist 1-Click Ephemeral Browser Google Sign-In Onboarding, Connect QR / 6-character
//! pairing, and collapsible advanced manual cookie import (`src/ui/onboarding.rs`).
//!
//! Enforces strict design and security invariants:
//! - ZERO WebView2 or embedded Chromium ever spawned permanently.
//! - ZERO `"Seaow"` / `"Seaow Music"` brand text in main chrome (uses Waveform Emblem only).
//! - Renders crisp vector icons via `src/ui/icons.rs` and QR codes via `qrcode` + `Canvas`.

use iced::mouse;
use iced::widget::canvas::{Canvas, Frame, Geometry, Path, Program};
use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, stack, text,
    text_input, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Shadow, Size, Theme,
    Vector,
};
use qrcode::{Color as QrColor, QrCode};
use seaowcore::connect::format_pair_code;

use super::icons::{icon_rgb, Icon};
use super::topbar::frameless_window_controls;
use super::widgets::{
    m3_card_style, m3_filled_button_style, m3_icon_button_style, m3_outlined_button_style,
    m3_text_button_style, m3_tonal_button_style, search_input_style, waveform_emblem, INTER_BOLD,
    INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD, M3_SHAPE_FULL, M3_SHAPE_MD,
};
use crate::state::navigation::SettingsSection;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, Rgb};

/// Pure-Rust GPU Canvas renderer for a QR matrix (`qrcode` crate) with a 2-module quiet zone.
#[derive(Debug, Clone)]
struct QrCodeCanvas {
    size: usize,
    modules: Vec<bool>,
}

impl QrCodeCanvas {
    fn from_uri(uri: &str) -> Option<Self> {
        let code = QrCode::new(uri.as_bytes()).ok()?;
        let size = code.width();
        let modules = code
            .into_colors()
            .into_iter()
            .map(|c| matches!(c, QrColor::Dark))
            .collect();
        Some(Self { size, modules })
    }
}

impl Program<Message> for QrCodeCanvas {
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
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::WHITE);
        if self.size == 0 {
            return vec![frame.into_geometry()];
        }
        let quiet = 2usize;
        let total = (self.size + quiet * 2) as f32;
        let side = bounds.width.min(bounds.height);
        let cell = side / total;
        let origin_x = (bounds.width - side) * 0.5;
        let origin_y = (bounds.height - side) * 0.5;
        let dark = Color::from_rgb8(0x21, 0x1A, 0x16);

        for y in 0..self.size {
            for x in 0..self.size {
                if self.modules[y * self.size + x] {
                    frame.fill_rectangle(
                        Point::new(
                            origin_x + ((x + quiet) as f32) * cell,
                            origin_y + ((y + quiet) as f32) * cell,
                        ),
                        Size::new(cell + 0.35, cell + 0.35),
                        dark,
                    );
                }
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Renders a crisp scannable QR code widget for `uri`, or a clean empty fallback if encoding fails.
pub fn qr_code_widget<'a>(uri: &str, size: f32) -> Element<'a, Message> {
    if let Some(canvas) = QrCodeCanvas::from_uri(uri) {
        container(
            Canvas::new(canvas)
                .width(Length::Fixed(size))
                .height(Length::Fixed(size)),
        )
        .padding(8)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                radius: M3_SHAPE_MD.into(),
                width: 1.0,
                color: Color::from_rgba(0.13, 0.10, 0.08, 0.14),
            },
            ..container::Style::default()
        })
        .into()
    } else {
        Space::with_height(0).into()
    }
}

/// Reusable advanced manual Cookie import form (hidden by default; expanded on explicit click or fallback).
pub fn browser_cookie_form<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let ob = &state.onboarding;

    let open_browser_btn = button(
        row![
            icon_rgb(Icon::ArrowRight, 13.0, tokens.primary),
            text(tr.auth_open_browser).size(12).font(INTER_SEMIBOLD),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenBrowserSignIn)
    .padding([8, 14])
    .style(move |_, status| m3_outlined_button_style(tokens, status));

    let cookie_input = text_input(tr.auth_cookie_placeholder, &ob.cookie_input)
        .on_input(Message::AuthCookieInputChanged)
        .on_submit(Message::SubmitBrowserCookies)
        .secure(!ob.cookie_visible)
        .size(12.5)
        .font(INTER_MEDIUM)
        .padding([8, 14])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let toggle_vis = button(
        text(if ob.cookie_visible {
            tr.auth_hide
        } else {
            tr.auth_show
        })
        .size(11.5)
        .font(INTER_MEDIUM),
    )
    .on_press(Message::ToggleAuthCookieVisibility)
    .padding([8, 12])
    .style(move |_, status| m3_text_button_style(tokens, status));

    let authuser_input = text_input("0", &ob.authuser_input)
        .on_input(Message::AuthUserInputChanged)
        .size(12)
        .font(INTER_MEDIUM)
        .padding([7, 12])
        .width(Length::Fixed(56.0))
        .style(move |_, status| search_input_style(tokens, status));

    let submit_label = if ob.auth_busy {
        tr.auth_verifying
    } else {
        tr.auth_verify_signin
    };
    let mut submit_btn = button(text(submit_label).size(12).font(INTER_BOLD))
        .padding([9, 18])
        .style(move |_, status| m3_filled_button_style(tokens, status));
    if !ob.auth_busy && !ob.cookie_input.trim().is_empty() {
        submit_btn = submit_btn.on_press(Message::SubmitBrowserCookies);
    }

    column![
        text(tr.auth_manual_hint)
            .size(11.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        open_browser_btn,
        row![cookie_input, toggle_vis]
            .spacing(6)
            .align_y(Alignment::Center),
        row![
            text(tr.auth_user_index)
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
            authuser_input,
            horizontal_space(),
            submit_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .into()
}

/// Reusable Connect QR + 6-char device pairing card (shared by Onboarding and `Settings -> Connections`).
pub fn connect_pairing_card<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let ob = &state.onboarding;

    let gen_btn = {
        let b = button(
            row![
                icon_rgb(Icon::Refresh, 13.0, tokens.on_secondary_container),
                text(if ob.pair_busy {
                    tr.pair_generating
                } else {
                    tr.pair_generate_btn
                })
                .size(12)
                .font(INTER_SEMIBOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 16])
        .style(move |_, status| m3_tonal_button_style(tokens, status));
        if ob.pair_busy {
            b
        } else {
            b.on_press(Message::ConnectCreatePairCode)
        }
    };

    let code_input = text_input(tr.pair_input_placeholder, &ob.pair_code_input)
        .on_input(Message::ConnectPairCodeInputChanged)
        .on_submit(Message::ConnectClaimPairCode)
        .size(12.5)
        .font(INTER_MEDIUM)
        .padding([8, 14])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let claim_btn = {
        let b = button(text(tr.pair_submit).size(12).font(INTER_BOLD))
            .padding([8, 16])
            .style(move |_, status| m3_filled_button_style(tokens, status));
        if ob.pair_busy || ob.pair_code_input.trim().is_empty() {
            b
        } else {
            b.on_press(Message::ConnectClaimPairCode)
        }
    };

    let mut col = column![
        text(tr.pair_desc)
            .size(11.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        gen_btn,
    ]
    .spacing(10);

    if let Some(uri) = &ob.active_pair_qr_uri {
        let display_code = ob
            .active_pair_code
            .as_deref()
            .and_then(format_pair_code)
            .or_else(|| ob.active_pair_code.clone())
            .unwrap_or_default();
        col = col.push(
            row![
                qr_code_widget(uri, 128.0),
                column![
                    text(tr.pair_scan_hint)
                        .size(12)
                        .font(INTER_SEMIBOLD)
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                    text(display_code)
                        .size(20)
                        .font(INTER_BOLD)
                        .color(rgb_to_iced(tokens.primary, 1.0)),
                    text(tr.pair_expires)
                        .size(11)
                        .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
                ]
                .spacing(4),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        );
    }

    col = col.push(
        row![code_input, claim_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    );

    if let Some(creds) = state.network.connect_credentials() {
        let status = if state.network.connect_ws_connected {
            format!("{} ({})", tr.pair_linked_live, creds.device_id)
        } else {
            format!("{} ({})", tr.pair_linked, creds.device_id)
        };
        col = col.push(
            text(status)
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.success, 1.0)),
        );
    }

    if let Some(err) = &ob.pair_error {
        col = col.push(
            text(err.clone())
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }

    col.into()
}

/// Subtle warm top-center radial ambient glow matching 22h `LoginPage.svelte`.
#[derive(Debug, Clone, Copy)]
struct OnboardingAmbientGlow {
    primary: Rgb,
}

impl Program<Message> for OnboardingAmbientGlow {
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
        let center = Point::new(bounds.width * 0.5, 36.0);
        let max_r = (bounds.width * 0.36).clamp(240.0, 420.0);
        // 16 concentric translucent circles create a smooth `0.14 -> 0.0` radial ambient halo.
        let rings = 16usize;
        let per_ring_alpha = 0.14 / (rings as f32);
        for idx in 0..rings {
            let frac = 1.0 - (idx as f32) / (rings as f32);
            let r = max_r * frac;
            frame.fill(
                &Path::circle(center, r),
                rgb_to_iced(self.primary, per_ring_alpha),
            );
        }
        vec![frame.into_geometry()]
    }
}

fn feature_pill_chip<'a>(tokens: &'static crate::theme::DesignTokens, label: &'static str) -> Element<'a, Message> {
    container(
        text(label)
            .size(11.5)
            .font(INTER_MEDIUM)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    )
    .padding([6, 14])
    .style(move |_| container::Style {
        background: Some(Background::Color(rgb_to_iced(
            tokens.surface_container_low,
            0.92,
        ))),
        border: Border {
            radius: M3_SHAPE_FULL.into(),
            width: 1.0,
            color: rgb_to_iced(tokens.outline_variant, 0.72),
        },
        ..container::Style::default()
    })
    .into()
}

/// Minimalist frameless 22h `LoginPage` view (emblem only, zero brand text, single Google CTA pill).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let tr = state.tr();
    let ob = &state.onboarding;

    let drag_spacer = mouse_area(Space::with_width(Length::Fill).height(Length::Fixed(48.0)))
        .on_press(Message::WindowDragStart);

    let settings_btn = button(icon_rgb(Icon::Settings, 16.0, tokens.on_surface_variant))
        .on_press(Message::OpenSettings(SettingsSection::Appearance))
        .padding([6, 8])
        .style(move |_, status| m3_icon_button_style(tokens, false, status));

    let top_bar = container(
        row![
            waveform_emblem(tokens, 24.0),
            drag_spacer,
            settings_btn,
            frameless_window_controls(
                tokens.on_surface,
                tokens.on_surface_variant,
                tokens.error,
                state.window_maximized,
            ),
        ]
        .width(Length::Fill)
        .padding([0, 14])
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(48.0))
    .center_y(Length::Fixed(48.0));

    let emblem_badge = container(waveform_emblem(tokens, 44.0))
        .width(Length::Fixed(72.0))
        .height(Length::Fixed(72.0))
        .center_x(Length::Fixed(72.0))
        .center_y(Length::Fixed(72.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(
                tokens.surface_container_high,
                1.0,
            ))),
            border: Border {
                radius: 22.0.into(),
                width: 1.0,
                color: rgb_to_iced(tokens.primary, 0.28),
            },
            shadow: Shadow {
                color: rgb_to_iced(tokens.primary, if tokens.is_dark() { 0.22 } else { 0.14 }),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 28.0,
            },
            ..container::Style::default()
        });

    let google_cta: Element<'a, Message> = if ob.google_auth_in_progress {
        row![
            container(
                row![
                    icon_rgb(Icon::Refresh, 15.0, tokens.on_primary),
                    text(tr.onboarding_google_busy)
                        .size(13.5)
                        .font(INTER_BOLD)
                        .color(rgb_to_iced(tokens.on_primary, 1.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(248.0))
            .height(Length::Fixed(48.0))
            .center_x(Length::Fixed(248.0))
            .center_y(Length::Fixed(48.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(rgb_to_iced(tokens.primary, 0.82))),
                border: Border {
                    radius: M3_SHAPE_FULL.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..container::Style::default()
            }),
            button(
                container(text(tr.common_cancel).size(12.5).font(INTER_SEMIBOLD))
                    .center_y(Length::Fixed(48.0)),
            )
            .on_press(Message::CancelGoogleSignIn)
            .height(Length::Fixed(48.0))
            .padding([0, 18])
            .style(move |_, status| m3_tonal_button_style(tokens, status)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    } else {
        let label = if ob.auth_busy {
            tr.auth_verifying
        } else {
            tr.onboarding_google_cta
        };
        let mut btn = button(
            container(
                row![
                    icon_rgb(Icon::User, 16.5, tokens.on_primary),
                    text(label).size(14).font(INTER_BOLD),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .width(Length::Fixed(296.0))
        .height(Length::Fixed(48.0))
        .padding(0)
        .style(move |_, status| m3_filled_button_style(tokens, status));
        if !ob.auth_busy {
            btn = btn.on_press(Message::StartGoogleSignIn);
        }
        btn.into()
    };

    let mut stack_col = column![
        emblem_badge,
        Space::with_height(14.0),
        text(tr.onboarding_title)
            .size(32)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text(tr.onboarding_subtitle)
            .size(14.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
    ]
    .spacing(8)
    .max_width(440.0)
    .align_x(Alignment::Center);

    if let Some(err) = &ob.auth_error {
        let err_banner = container(
            text(err.clone())
                .size(12.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.error, 1.0)),
        )
        .padding([10, 16])
        .max_width(440.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb_to_iced(tokens.error, 0.11))),
            border: Border {
                radius: 14.0.into(),
                width: 1.0,
                color: rgb_to_iced(tokens.error, 0.32),
            },
            ..container::Style::default()
        });
        stack_col = stack_col.push(Space::with_height(8.0)).push(err_banner);
        if !ob.show_manual_import {
            let fallback_btn = button(
                row![
                    text(tr.onboarding_manual_link)
                        .size(11.5)
                        .font(INTER_MEDIUM)
                        .color(rgb_to_iced(tokens.on_surface_variant, 0.88)),
                    icon_rgb(Icon::ChevronDown, 12.0, tokens.on_surface_variant),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleOnboardingManualImport)
            .padding([4, 12])
            .style(move |_, status| m3_text_button_style(tokens, status));
            stack_col = stack_col.push(fallback_btn);
        }
    }

    stack_col = stack_col.push(Space::with_height(16.0)).push(google_cta);

    if ob.show_manual_import {
        let manual_card = container(browser_cookie_form(state))
            .padding(18)
            .width(Length::Fill)
            .max_width(440.0)
            .style(move |_| m3_card_style(tokens, false));
        stack_col = stack_col.push(Space::with_height(10.0)).push(manual_card);
    }

    let pills_row = row![
        feature_pill_chip(tokens, tr.onboarding_pill_hifi),
        feature_pill_chip(tokens, tr.onboarding_pill_offline),
        feature_pill_chip(tokens, tr.onboarding_pill_lyrics),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    stack_col = stack_col.push(Space::with_height(18.0)).push(pills_row);

    let stage_body: Element<'a, Message> = if ob.show_manual_import {
        scrollable(
            container(stack_col)
                .width(Length::Fill)
                .padding([24, 24])
                .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        container(stack_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0, 24])
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    };

    let glow_canvas: Element<'a, Message> = Canvas::new(OnboardingAmbientGlow {
        primary: tokens.primary,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    let foreground: Element<'a, Message> = column![top_bar, stage_body, Space::with_height(24.0)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    container(
        stack![glow_canvas, foreground]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(rgb_to_iced(tokens.background, 1.0))),
        ..container::Style::default()
    })
    .into()
}
