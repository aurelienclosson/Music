//! Zero-WebView2 Desktop Sign-In Onboarding, System Browser Cookie Import, and Seaow Connect
//! QR / 6-character device pairing (`src/ui/onboarding.rs`).
//!
//! Enforces strict design and security invariants:
//! - ZERO WebView2 or embedded Chromium browser ever spawned.
//! - ZERO `"Seaow"` / `"Seaow Music"` brand text in main chrome (uses Waveform Emblem only).
//! - Renders crisp scannable QR codes purely in Rust via `qrcode` + `iced::widget::Canvas`.

use iced::mouse;
use iced::widget::canvas::{Canvas, Frame, Geometry, Program};
use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, scrollable, text, text_input,
    Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Size, Theme};
use qrcode::{Color as QrColor, QrCode};
use seaowcore::connect::format_pair_code;

use super::topbar::frameless_window_controls;
use super::widgets::{
    ghost_button_style, primary_cta_button_style, search_input_style, surface_card_style,
    waveform_emblem, INTER_BOLD, INTER_MEDIUM, INTER_REGULAR, INTER_SEMIBOLD,
};
use crate::state::navigation::SettingsSection;
use crate::state::{AppState, Message};
use crate::theme::rgb_to_iced;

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
        let dark = Color::from_rgb8(12, 12, 16);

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
                radius: 12.0.into(),
                width: 1.0,
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.12),
            },
            ..container::Style::default()
        })
        .into()
    } else {
        Space::with_height(0).into()
    }
}

/// Reusable System Browser Sign-In + Cookie Import form (used on Onboarding and `Settings -> Connections`).
pub fn browser_cookie_form<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let ob = &state.onboarding;

    let open_browser_btn = button(
        text("Open music.youtube.com in Browser")
            .size(12.5)
            .font(INTER_SEMIBOLD),
    )
    .on_press(Message::OpenBrowserSignIn)
    .padding([8, 14])
    .style(move |_, status| ghost_button_style(tokens, true, 12.0, status));

    let cookie_input = text_input("Paste Cookie header from browser\u{2026}", &ob.cookie_input)
        .on_input(Message::AuthCookieInputChanged)
        .on_submit(Message::SubmitBrowserCookies)
        .secure(!ob.cookie_visible)
        .size(12.5)
        .font(INTER_MEDIUM)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let toggle_vis = button(
        text(if ob.cookie_visible { "Hide" } else { "Show" })
            .size(11.5)
            .font(INTER_MEDIUM),
    )
    .on_press(Message::ToggleAuthCookieVisibility)
    .padding([7, 10])
    .style(move |_, status| ghost_button_style(tokens, false, 10.0, status));

    let authuser_input = text_input("0", &ob.authuser_input)
        .on_input(Message::AuthUserInputChanged)
        .size(12)
        .font(INTER_MEDIUM)
        .padding([7, 10])
        .width(Length::Fixed(54.0))
        .style(move |_, status| search_input_style(tokens, status));

    let submit_label = if ob.auth_busy {
        "Verifying account\u{2026}"
    } else {
        "Verify & Sign In"
    };
    let mut submit_btn = button(text(submit_label).size(12.5).font(INTER_BOLD))
        .padding([8, 16])
        .style(move |_, status| primary_cta_button_style(tokens, 14.0, status));
    if !ob.auth_busy && !ob.cookie_input.trim().is_empty() {
        submit_btn = submit_btn.on_press(Message::SubmitBrowserCookies);
    }

    let mut form = column![
        open_browser_btn,
        text("1. Sign in with your YouTube Music account in your default browser.\n2. Open DevTools (F12) \u{2192} Network \u{2192} copy the Cookie header of any music.youtube.com request.\n3. Paste it below to verify directly with InnerTube (zero embedded WebView).")
            .size(11.5)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        row![cookie_input, toggle_vis]
            .spacing(6)
            .align_y(Alignment::Center),
        row![
            text("Account index (authuser):")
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
    .spacing(10);

    if let Some(err) = &ob.auth_error {
        form = form.push(
            text(err.clone())
                .size(11.5)
                .font(INTER_MEDIUM)
                .color(rgb_to_iced(tokens.error, 1.0)),
        );
    }
    form.into()
}

/// Reusable Connect QR + 6-char device pairing card (shared by Onboarding and `Settings -> Connections`).
pub fn connect_pairing_card<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();
    let ob = &state.onboarding;

    let gen_btn = {
        let b = button(
            text(if ob.pair_busy {
                "Generating code\u{2026}"
            } else {
                "Generate QR & 6-Char Code"
            })
            .size(12)
            .font(INTER_SEMIBOLD),
        )
        .padding([7, 14])
        .style(move |_, status| ghost_button_style(tokens, true, 12.0, status));
        if ob.pair_busy {
            b
        } else {
            b.on_press(Message::ConnectCreatePairCode)
        }
    };

    let code_input = text_input("6-char code or pair URI", &ob.pair_code_input)
        .on_input(Message::ConnectPairCodeInputChanged)
        .on_submit(Message::ConnectClaimPairCode)
        .size(12.5)
        .font(INTER_MEDIUM)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_, status| search_input_style(tokens, status));

    let claim_btn = {
        let b = button(text("Pair Device").size(12).font(INTER_BOLD))
            .padding([8, 14])
            .style(move |_, status| primary_cta_button_style(tokens, 12.0, status));
        if ob.pair_busy || ob.pair_code_input.trim().is_empty() {
            b
        } else {
            b.on_press(Message::ConnectClaimPairCode)
        }
    };

    let mut col = column![
        text("Pair with an existing phone or desktop device using a QR code or 6-character code for multi-device remote control and playback handoff.")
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
                qr_code_widget(uri, 136.0),
                column![
                    text("Scan from mobile app")
                        .size(12)
                        .font(INTER_SEMIBOLD)
                        .color(rgb_to_iced(tokens.on_surface, 1.0)),
                    text(display_code)
                        .size(22)
                        .font(INTER_BOLD)
                        .color(rgb_to_iced(tokens.primary, 1.0)),
                    text("Expires in 10 minutes")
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
            format!("Linked & live ({})", creds.device_id)
        } else {
            format!("Paired device linked ({})", creds.device_id)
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

/// Full signed-out welcome view (emblem only, zero brand text, Nocturne & Daylight parity).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tokens = state.tokens();

    let drag_bar = mouse_area(
        container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fixed(48.0)),
    )
    .on_press(Message::WindowDragStart);

    let settings_btn = button(text("\u{2699}").size(16))
        .on_press(Message::OpenSettings(SettingsSection::Appearance))
        .padding([6, 10])
        .style(move |_, status| ghost_button_style(tokens, false, 10.0, status));

    let top_bar = row![
        Space::with_width(14),
        waveform_emblem(tokens, 24.0),
        drag_bar,
        settings_btn,
        frameless_window_controls(
            tokens.on_surface,
            tokens.on_surface_variant,
            tokens.error,
            state.window_maximized,
        ),
        Space::with_width(10),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let browser_card = container(
        column![
            text("System Browser Sign-In")
                .size(16)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            browser_cookie_form(state),
        ]
        .spacing(12),
    )
    .padding(22)
    .width(Length::FillPortion(1))
    .style(move |_| {
        surface_card_style(
            rgb_to_iced(tokens.surface_container, 1.0),
            rgb_to_iced(tokens.outline_variant, 0.85),
            18.0,
        )
    });

    let pair_card = container(
        column![
            text("Connect QR & Code Pairing")
                .size(16)
                .font(INTER_BOLD)
                .color(rgb_to_iced(tokens.on_surface, 1.0)),
            connect_pairing_card(state),
        ]
        .spacing(12),
    )
    .padding(22)
    .width(Length::FillPortion(1))
    .style(move |_| {
        surface_card_style(
            rgb_to_iced(tokens.surface_container, 1.0),
            rgb_to_iced(tokens.outline_variant, 0.85),
            18.0,
        )
    });

    let center = column![
        waveform_emblem(tokens, 48.0),
        text("Sign in to listen")
            .size(26)
            .font(INTER_BOLD)
            .color(rgb_to_iced(tokens.on_surface, 1.0)),
        text("Connect your YouTube Music library directly inside a single native process.")
            .size(13)
            .font(INTER_REGULAR)
            .color(rgb_to_iced(tokens.on_surface_variant, 1.0)),
        Space::with_height(8),
        container(row![browser_card, pair_card].spacing(18)).max_width(920.0),
    ]
    .spacing(10)
    .align_x(Alignment::Center)
    .padding([24, 32]);

    container(
        column![
            top_bar,
            scrollable(
                container(center)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
            )
            .width(Length::Fill)
            .height(Length::Fill),
        ]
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
