//! Application, Downloads, and About panes for the Settings modal.
//!
//! `"Seaow Music"` brand text appears STRICTLY inside `draw_about_pane` alongside version
//! `2.5.0-nightly.2`.

use engine::desktop::storage::ReleaseChannel;
use mizu::geometry::{Corners, Rect};
use mizu::layout::HitTester;
use mizu::scene::{BorderStroke, FontWeight, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::icons::{draw_waveform_emblem, IconKind};

use crate::ids::{self, ActionMap, UiAction};
use crate::state::MusicApp;
use crate::system_tray;
use crate::views::settings_panes::{draw_choice_pills, draw_heading, draw_toggle_row, st};

pub fn draw_app_pane(
    app: &MusicApp,
    pane: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let start_y = pane.y - scroll_y;
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_app, s.sys_sub, scene);

    draw_toggle_row(
        app,
        ids::SET_AUTOSTART,
        Rect::new(pane.x, y, pane.width, 42.0),
        s.sys_autostart,
        app.settings.launch_at_startup,
        UiAction::ToggleAutostart,
        scene,
        hits,
        actions,
    );
    y += 48.0;

    if system_tray::is_supported() {
        draw_toggle_row(
            app,
            ids::SET_CLOSE_TRAY,
            Rect::new(pane.x, y, pane.width, 42.0),
            s.sys_close_tray,
            app.settings.close_to_tray,
            UiAction::ToggleCloseToTray,
            scene,
            hits,
            actions,
        );
        y += 52.0;
    }

    let mini_btn = Rect::new(pane.x, y, 210.0, 36.0);
    actions.bind(ids::SET_MINI_PLAYER, UiAction::ToggleMiniPlayer);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::SET_MINI_PLAYER,
            rect: mini_btn,
            variant: ButtonVariant::Tonal,
            icon: Some(IconKind::MiniPlayer),
            icon_size: 15.0,
            label: Some(s.sys_mini_player),
            badge_text: None,
            state: st(app, ids::SET_MINI_PLAYER, false, false),
            icon_color_override: None,
            collapsed: false,
        },
    );

    let quit_btn = Rect::new(mini_btn.right() + 12.0, y, 190.0, 36.0);
    actions.bind(ids::SET_QUIT_APP, UiAction::QuitApp);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::SET_QUIT_APP,
            rect: quit_btn,
            variant: ButtonVariant::Tonal,
            icon: Some(IconKind::SignOut),
            icon_size: 15.0,
            label: Some(s.sys_quit),
            badge_text: None,
            state: st(app, ids::SET_QUIT_APP, false, false),
            icon_color_override: Some(tokens.error),
            collapsed: false,
        },
    );
    y += 54.0;

    scene.text(
        Rect::new(pane.x, y, pane.width, 24.0),
        s.sys_shortcuts_hint,
        tokens.text_style(12.0, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        2,
        true,
    );
    (y - start_y) + 48.0
}

pub fn draw_downloads_pane(
    app: &MusicApp,
    pane: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let start_y = pane.y - scroll_y;
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_downloads, s.offline_sub, scene);

    let count = app.offline_tracks.len();
    scene.text(
        Rect::new(pane.x, y, pane.width, 28.0),
        format!("{count} {}", s.offline_stored_suffix),
        tokens.text_style(16.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 42.0;

    if app.purge_confirm_armed {
        scene.text(
            Rect::new(pane.x, y, pane.width, 24.0),
            s.offline_purge_confirm,
            tokens.text_style(13.5, FontWeight::SemiBold, tokens.error),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        y += 32.0;
        let confirm = Rect::new(pane.x, y, 160.0, 36.0);
        let cancel = Rect::new(confirm.right() + 10.0, y, 110.0, 36.0);
        actions.bind(ids::SET_PURGE_CONFIRM, UiAction::ConfirmPurgeOffline);
        actions.bind(ids::SET_PURGE_CANCEL, UiAction::CancelPurgeOffline);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::SET_PURGE_CONFIRM,
                confirm,
                None,
                s.offline_purge_confirm_cta,
                st(app, ids::SET_PURGE_CONFIRM, false, false),
            ),
        );
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::SET_PURGE_CANCEL,
                rect: cancel,
                variant: ButtonVariant::Tonal,
                icon: None,
                icon_size: 0.0,
                label: Some(s.common_cancel),
                badge_text: None,
                state: st(app, ids::SET_PURGE_CANCEL, false, false),
                icon_color_override: None,
                collapsed: false,
            },
        );
        y += 48.0;
    } else {
        let purge = Rect::new(pane.x, y, 250.0, 36.0);
        actions.bind(ids::SET_PURGE_OFFLINE, UiAction::RequestPurgeOffline);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::SET_PURGE_OFFLINE,
                rect: purge,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::Trash),
                icon_size: 14.0,
                label: Some(s.offline_purge),
                badge_text: None,
                state: st(app, ids::SET_PURGE_OFFLINE, false, count == 0),
                icon_color_override: Some(tokens.error),
                collapsed: false,
            },
        );
        y += 48.0;
    }

    (y - start_y) + 24.0
}

/// The SOLE view displaying `"Seaow Music"` brand text alongside version `2.5.0-nightly.2`,
/// update channel selector (`Production | Beta | Nightly`), and live signed OTA controls.
pub fn draw_about_pane(
    app: &MusicApp,
    pane: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let start_y = pane.y - scroll_y;
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_about, "", scene) - 18.0;

    let brand_card = Rect::new(pane.x, y, pane.width, 84.0);
    scene.rounded_rect(
        brand_card,
        tokens.shapes.corners_lg(),
        Some(tokens.surface_container_high.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );
    draw_waveform_emblem(
        scene,
        Rect::new(brand_card.x + 18.0, brand_card.y + 18.0, 48.0, 48.0),
        &tokens,
    );
    scene.text(
        Rect::new(brand_card.x + 80.0, brand_card.y + 18.0, brand_card.width - 96.0, 24.0),
        "Seaow Music",
        tokens.text_style(18.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(brand_card.x + 80.0, brand_card.y + 44.0, brand_card.width - 96.0, 20.0),
        format!("Version {}", env!("CARGO_PKG_VERSION")),
        tokens.text_style(13.0, FontWeight::Medium, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 102.0;

    scene.text(
        Rect::new(pane.x, y, pane.width, 22.0),
        s.about_channel_label,
        tokens.text_style(13.0, FontWeight::SemiBold, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 28.0;
    let ch = app.settings.update_channel.as_str();
    y = draw_choice_pills(
        app,
        pane.x,
        y,
        pane.width,
        &[
            (ids::SET_CHANNEL_RELEASE, s.channel_release, ch == "release", UiAction::SetUpdateChannel(ReleaseChannel::Release)),
            (ids::SET_CHANNEL_BETA, s.channel_beta, ch == "beta", UiAction::SetUpdateChannel(ReleaseChannel::Beta)),
            (ids::SET_CHANNEL_NIGHTLY, s.channel_nightly, ch == "nightly", UiAction::SetUpdateChannel(ReleaseChannel::Nightly)),
        ],
        scene,
        hits,
        actions,
    );
    y += 12.0;

    let status_text = match app.updater.stage.as_str() {
        "checking" | "verifying" | "installing" => s.about_update_checking.to_owned(),
        "downloading" => format!("{} ({}%)", s.about_update_downloading, app.updater.percent),
        "ready" => match app.updater.target_version.as_deref() {
            Some(v) => format!("{} ({v})", s.about_update_available),
            None => s.about_update_available.to_owned(),
        },
        "upToDate" | "up_to_date" => s.about_up_to_date.to_owned(),
        "error" => s.about_update_error.to_owned(),
        _ => s.about_up_to_date.to_owned(),
    };
    scene.text(
        Rect::new(pane.x, y, pane.width, 24.0),
        status_text,
        tokens.text_style(
            13.5,
            FontWeight::Medium,
            if app.updater.stage == "ready" {
                tokens.primary
            } else if app.updater.stage == "error" {
                tokens.error
            } else {
                tokens.on_surface
            },
        ),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    y += 30.0;

    if app.updater.stage == "downloading" {
        let bar = Rect::new(pane.x, y, pane.width, 6.0);
        scene.rounded_rect(bar, Corners::all(3.0), Some(tokens.surface_container_highest.into()), None);
        let fill_w = (bar.width * app.updater.progress.clamp(0.0, 1.0) as f32).max(6.0);
        scene.rounded_rect(
            Rect::new(bar.x, bar.y, fill_w, bar.height),
            Corners::all(3.0),
            Some(tokens.primary.into()),
            None,
        );
        y += 20.0;
    }

    if app.updater.stage == "ready" {
        let install_btn = Rect::new(pane.x, y, 240.0, 38.0);
        actions.bind(ids::SET_UPDATE_INSTALL, UiAction::InstallUpdateRestart);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::SET_UPDATE_INSTALL,
                install_btn,
                Some(IconKind::Download),
                s.about_install_restart,
                st(app, ids::SET_UPDATE_INSTALL, false, false),
            ),
        );
    } else {
        let check_btn = Rect::new(pane.x, y, 240.0, 38.0);
        actions.bind(ids::SET_UPDATE_CHECK, UiAction::CheckUpdates);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::SET_UPDATE_CHECK,
                rect: check_btn,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::Refresh),
                icon_size: 14.0,
                label: Some(s.about_check_updates),
                badge_text: None,
                state: st(app, ids::SET_UPDATE_CHECK, false, app.updater.checking),
                icon_color_override: None,
                collapsed: false,
            },
        );
    }
    y += 56.0;

    (y - start_y) + 24.0
}
