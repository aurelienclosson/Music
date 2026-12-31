//! Centered Settings modal (`840x580`) with 6-section left navigation rail (`Apparence`, `Son`,
//! `Compte`, `Application`, `Téléchargements`, `À propos`) delegating section content to
//! [`super::settings_panes`].

use mizu::color::Color;
use mizu::geometry::{Corners, Rect, Size};
use mizu::layout::{HitKind, HitTester, PointerCursor, ScrollRegistry, TextMeasurer};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::icons::IconKind;
use mizu::widgets::list::draw_vertical_scrollbar;
use mizu::widgets::InteractionState;

use crate::ids::{self, ActionMap, UiAction};
use crate::model::SettingsSection;
use crate::state::MusicApp;
use crate::views::{settings_panes, settings_system};

/// Renders the centered Settings modal over a dimmed backdrop.
#[allow(clippy::too_many_arguments)]
pub fn draw_settings_modal(
    app: &mut MusicApp,
    viewport: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    scrolls: &mut ScrollRegistry,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();

    // Scrim backdrop closes modal on outside click.
    scene.fill_rect(viewport, Color::rgba(0, 0, 0, 155));
    hits.register(ids::OVERLAY_BACKDROP, viewport, HitKind::Interactive, PointerCursor::Default);
    actions.bind(ids::OVERLAY_BACKDROP, UiAction::CloseOverlay);

    let modal_w = (viewport.width - 72.0).clamp(580.0, 860.0);
    let modal_h = (viewport.height - 72.0).clamp(420.0, 600.0);
    let rise = (1.0 - app.transitions.overlay.value()) * 16.0;
    let modal = Rect::new(
        viewport.x + (viewport.width - modal_w) * 0.5,
        viewport.y + (viewport.height - modal_h) * 0.5 + rise,
        modal_w,
        modal_h,
    );
    hits.register(ids::OVERLAY_CARD, modal, HitKind::Interactive, PointerCursor::Default);
    scene.rounded_rect(
        modal,
        Corners::all(20.0),
        Some(tokens.surface_container.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );

    // Left navigation rail (`204px`).
    let rail_w = 204.0;
    let rail = Rect::new(modal.x, modal.y, rail_w, modal.height);
    scene.rounded_rect(
        rail,
        Corners::new(20.0, 0.0, 0.0, 20.0),
        Some(tokens.surface_container_low.into()),
        None,
    );
    scene.fill_rect(
        Rect::new(rail.right() - 1.0, rail.y, 1.0, rail.height),
        tokens.sidebar_border,
    );

    scene.text(
        Rect::new(rail.x + 20.0, rail.y + 18.0, rail_w - 32.0, 28.0),
        s.settings_title,
        tokens.text_style(19.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    let sections = [
        (SettingsSection::Appearance, s.sec_appearance, IconKind::SparkFlow),
        (SettingsSection::Sound, s.sec_sound, IconKind::VolumeHigh),
        (SettingsSection::Account, s.sec_account, IconKind::User),
        (SettingsSection::App, s.sec_app, IconKind::Settings),
        (SettingsSection::Downloads, s.sec_downloads, IconKind::Download),
        (SettingsSection::About, s.sec_about, IconKind::Refresh),
    ];

    let mut sy = rail.y + 62.0;
    for (sec, label, icon) in sections {
        let id = ids::settings_section_id(sec.index());
        let active = app.settings_section == sec;
        let btn_rect = Rect::new(rail.x + 12.0, sy, rail_w - 24.0, 38.0);
        actions.bind(id, UiAction::SelectSettingsSection(sec));
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id,
                rect: btn_rect,
                variant: ButtonVariant::NavPill,
                icon: Some(icon),
                icon_size: 16.0,
                label: Some(label),
                badge_text: None,
                state: InteractionState {
                    hovered: app.hovered == Some(id),
                    pressed: app.pressed == Some(id),
                    active,
                    disabled: false,
                },
                icon_color_override: None,
                collapsed: false,
            },
        );
        sy += 42.0;
    }

    // Scrollable right content pane with a dedicated right scrollbar gutter cleanly separated
    // from controls and positioned strictly below the top-right `×` close button.
    let pane = Rect::new(
        rail.right() + 24.0,
        modal.y + 20.0,
        (modal.right() - rail.right() - 36.0).max(240.0),
        modal.height - 40.0,
    );
    let content_pane = Rect::new(pane.x, pane.y, (pane.width - 22.0).max(210.0), pane.height);
    let scrollbar_rect = Rect::new(
        pane.x,
        modal.y + 54.0,
        pane.width,
        (modal.height - 74.0).max(80.0),
    );
    hits.register(ids::SETTINGS_SCROLL, pane, HitKind::ScrollVertical, PointerCursor::Default);
    let cur_scroll = scrolls.get(ids::SETTINGS_SCROLL);

    hits.push_clip(pane);
    let mut content_h = pane.height;
    let mut updated_scroll = cur_scroll;
    let tab_t = app.transitions.settings_tab.value();
    scene.with_clip(pane, Corners::ZERO, |scene| {
        let mut draw_pane = |scene: &mut SceneBuilder| {
            content_h = match app.settings_section {
                SettingsSection::Appearance => settings_panes::draw_appearance_pane(
                    app, content_pane, cur_scroll.y, scene, hits, actions,
                ),
                SettingsSection::Sound => settings_panes::draw_sound_pane(
                    app, content_pane, cur_scroll.y, scene, hits, actions,
                ),
                SettingsSection::Account => settings_panes::draw_account_pane(
                    app, content_pane, cur_scroll.y, scene, hits, measurer, images, actions,
                ),
                SettingsSection::App => settings_system::draw_app_pane(
                    app, content_pane, cur_scroll.y, scene, hits, actions,
                ),
                SettingsSection::Downloads => settings_system::draw_downloads_pane(
                    app, content_pane, cur_scroll.y, scene, hits, actions,
                ),
                SettingsSection::About => settings_system::draw_about_pane(
                    app, content_pane, cur_scroll.y, scene, hits, actions,
                ),
            };
        };
        if tab_t < 0.995 {
            scene.with_opacity(0.30 + 0.70 * tab_t, |scene| {
                scene.with_transform(0.0, (1.0 - tab_t) * 10.0, draw_pane);
            });
        } else {
            draw_pane(scene);
        }
        updated_scroll = scrolls.set_bounds(
            ids::SETTINGS_SCROLL,
            pane.size(),
            Size::new(pane.width, content_h),
        );
    });
    hits.pop_clip();

    // Draw the vertical scrollbar outside the content column and strictly below the `×` button.
    draw_vertical_scrollbar(scene, scrollbar_rect, updated_scroll, &tokens);

    // Top-right Close button drawn last so scrolled content and scrollbar never overlap it.
    let close_rect = Rect::new(modal.right() - 44.0, modal.y + 14.0, 30.0, 30.0);
    actions.bind(ids::OVERLAY_CLOSE, UiAction::CloseOverlay);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps::icon_circle(
            ids::OVERLAY_CLOSE,
            close_rect,
            IconKind::Close,
            InteractionState {
                hovered: app.hovered == Some(ids::OVERLAY_CLOSE),
                ..InteractionState::default()
            },
        ),
    );
}
