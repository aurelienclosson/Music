//! Detailed content panes for all 6 Settings sections (`Apparence`, `Son`, `Compte`,
//! `Application`, `Téléchargements`, `À propos`).
//!
//! `"Seaow Music"` brand text appears STRICTLY inside `draw_about_pane` alongside version
//! `2.5.0-nightly.2`.

use engine::audio::{Quality, BANDS};
use mizu::geometry::{Corners, Rect};
use mizu::layout::{HitKind, HitTester, PointerCursor, TextMeasurer, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, ImageCache, ImageFit, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::icons::IconKind;
use mizu::widgets::scrubber::draw_linear_slider;
use mizu::widgets::text_input::draw_text_input;
use mizu::widgets::InteractionState;

use crate::covers::BUCKET_THUMB;
use crate::ids::{self, ActionMap, UiAction};
use crate::model::initials_from_name;
use crate::state::{ActiveDrag, MusicApp};

pub(crate) fn st(app: &MusicApp, id: WidgetId, active: bool, disabled: bool) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        active,
        disabled,
    }
}

pub(crate) fn draw_heading(app: &MusicApp, x: f32, y: f32, w: f32, title: &str, sub: &str, scene: &mut SceneBuilder) -> f32 {
    let tokens = app.tokens();
    scene.text(
        Rect::new(x, y, w - 34.0, 28.0),
        title,
        tokens.text_style(20.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(x, y + 28.0, w - 34.0, 20.0),
        sub,
        tokens.text_style(12.5, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    y + 62.0
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_toggle_row(
    app: &MusicApp,
    id: WidgetId,
    rect: Rect,
    label: &str,
    checked: bool,
    action: UiAction,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let hovered = app.hovered == Some(id);
    if hovered {
        scene.rounded_rect(rect, tokens.shapes.corners_md(), Some(tokens.hover_overlay().into()), None);
    }
    hits.register(id, rect, HitKind::Interactive, PointerCursor::Pointer);
    actions.bind(id, action);

    scene.text(
        Rect::new(rect.x + 8.0, rect.y, (rect.width - 66.0).max(80.0), rect.height),
        label,
        tokens.text_style(13.5, FontWeight::Medium, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    let track = Rect::new(rect.right() - 50.0, rect.center().y - 12.0, 42.0, 24.0);
    let track_bg = if checked { tokens.primary } else { tokens.surface_container_highest };
    scene.rounded_rect(
        track,
        Corners::all(12.0),
        Some(track_bg.into()),
        Some(BorderStroke::new(if checked { tokens.primary } else { tokens.outline }, 1.0)),
    );
    let knob_x = if checked { track.right() - 21.0 } else { track.x + 3.0 };
    let knob = Rect::new(knob_x, track.y + 3.0, 18.0, 18.0);
    scene.rounded_rect(
        knob,
        Corners::all(9.0),
        Some(if checked { tokens.on_primary } else { tokens.on_surface_variant }.into()),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_choice_pills(
    app: &MusicApp,
    x: f32,
    y: f32,
    w: f32,
    choices: &[(WidgetId, &str, bool, UiAction)],
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let gap = 8.0;
    let n = choices.len().max(1) as f32;
    let btn_w = ((w - gap * (n - 1.0)) / n).clamp(72.0, 180.0);
    for (i, (id, label, active, act)) in choices.iter().enumerate() {
        let bx = x + i as f32 * (btn_w + gap);
        let brect = Rect::new(bx, y, btn_w, 36.0);
        actions.bind(*id, act.clone());
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: *id,
                rect: brect,
                variant: if *active { ButtonVariant::Filled } else { ButtonVariant::Tonal },
                icon: None,
                icon_size: 0.0,
                label: Some(label),
                badge_text: None,
                state: st(app, *id, *active, false),
                icon_color_override: None,
                collapsed: false,
            },
        );
    }
    y + 46.0
}

pub fn draw_appearance_pane(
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
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_appearance, s.appearance_sub, scene);

    scene.text(
        Rect::new(pane.x, y, pane.width, 22.0),
        s.appearance_theme,
        tokens.text_style(13.0, FontWeight::SemiBold, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 28.0;
    y = draw_choice_pills(
        app,
        pane.x,
        y,
        pane.width,
        &[
            (ids::SET_THEME_ESPRESSO, s.theme_espresso, app.settings.theme_mode == "espresso", UiAction::SetThemeMode("espresso")),
            (ids::SET_THEME_CREMA, s.theme_crema, app.settings.theme_mode == "crema", UiAction::SetThemeMode("crema")),
            (ids::SET_THEME_SYSTEM, s.theme_system, app.settings.theme_mode == "system", UiAction::SetThemeMode("system")),
        ],
        scene,
        hits,
        actions,
    );
    y += 14.0;

    scene.text(
        Rect::new(pane.x, y, pane.width, 22.0),
        s.appearance_language,
        tokens.text_style(13.0, FontWeight::SemiBold, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 28.0;
    let is_en = app.settings.language.eq_ignore_ascii_case("en");
    y = draw_choice_pills(
        app,
        pane.x,
        y,
        pane.width,
        &[
            (ids::SET_LANG_FR, s.lang_fr, !is_en, UiAction::SetLanguage("fr")),
            (ids::SET_LANG_EN, s.lang_en, is_en, UiAction::SetLanguage("en")),
        ],
        scene,
        hits,
        actions,
    );
    (y - start_y) + 24.0
}

pub fn draw_sound_pane(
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
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_sound, s.sound_sub, scene);
    let cfg = &app.audio.audio_settings;

    // 1. Audio Quality.
    scene.text(
        Rect::new(pane.x, y, pane.width, 22.0),
        s.sound_quality,
        tokens.text_style(13.0, FontWeight::SemiBold, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 26.0;
    let q = cfg.quality_level();
    y = draw_choice_pills(
        app,
        pane.x,
        y,
        pane.width,
        &[
            (ids::SET_QUALITY_LOW, s.quality_low, q == Quality::Low, UiAction::SetQuality(Quality::Low)),
            (ids::SET_QUALITY_NORMAL, s.quality_normal, q == Quality::Normal, UiAction::SetQuality(Quality::Normal)),
            (ids::SET_QUALITY_HIGH, s.quality_high, q == Quality::High, UiAction::SetQuality(Quality::High)),
        ],
        scene,
        hits,
        actions,
    );
    y += 8.0;

    // 2. Loudness normalization toggle.
    draw_toggle_row(
        app,
        ids::SET_NORMALIZE,
        Rect::new(pane.x, y, pane.width, 42.0),
        s.sound_normalize,
        cfg.normalize,
        UiAction::ToggleNormalize,
        scene,
        hits,
        actions,
    );
    y += 50.0;

    // 3. Crossfade slider (`0..12 s`).
    let active_cf = if cfg.crossfade { cfg.crossfade_seconds } else { 0 };
    let cf_label = if active_cf == 0 {
        s.sound_crossfade_off.to_owned()
    } else {
        format!("{active_cf} s")
    };
    scene.text(
        Rect::new(pane.x, y, pane.width - 90.0, 22.0),
        s.sound_crossfade,
        tokens.text_style(13.5, FontWeight::Medium, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    scene.text(
        Rect::new(pane.right() - 88.0, y, 88.0, 22.0),
        cf_label,
        tokens.text_style(12.5, FontWeight::SemiBold, tokens.primary),
        TextAlign::End,
        VerticalAlign::Center,
        1,
        false,
    );
    y += 26.0;
    draw_linear_slider(
        scene,
        hits,
        &tokens,
        ids::SET_CROSSFADE,
        Rect::new(pane.x, y, pane.width, 22.0),
        (active_cf as f32) / 12.0,
        app.hovered == Some(ids::SET_CROSSFADE),
        app.active_drag == Some(ActiveDrag::Crossfade),
    );
    y += 38.0;

    // 4. 10-band Equalizer (`31 Hz .. 16 kHz`, `-12..+12 dB`) + Reset button.
    scene.text(
        Rect::new(pane.x, y, pane.width - 120.0, 28.0),
        s.sound_eq,
        tokens.text_style(14.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        false,
    );
    let reset_rect = Rect::new(pane.right() - 112.0, y, 112.0, 28.0);
    actions.bind(ids::SET_EQ_RESET, UiAction::ResetEq);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::SET_EQ_RESET,
            rect: reset_rect,
            variant: ButtonVariant::Tonal,
            icon: None,
            icon_size: 0.0,
            label: Some(s.sound_eq_reset),
            badge_text: None,
            state: st(app, ids::SET_EQ_RESET, false, false),
            icon_color_override: None,
            collapsed: false,
        },
    );
    y += 36.0;

    for (idx, &freq) in BANDS.iter().enumerate() {
        let freq_lbl = if freq >= 1000 {
            format!("{} kHz", freq / 1000)
        } else {
            format!("{freq} Hz")
        };
        let db = cfg.bands.get(idx).copied().unwrap_or(0.0).round() as i8;
        let db_lbl = if db > 0 { format!("+{db} dB") } else { format!("{db} dB") };
        let slider_id = ids::eq_band_slider(idx);

        scene.text(
            Rect::new(pane.x, y, 56.0, 24.0),
            freq_lbl,
            tokens.text_style(11.5, FontWeight::Medium, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            false,
        );
        let slider_rect = Rect::new(pane.x + 62.0, y + 2.0, (pane.width - 128.0).max(100.0), 20.0);
        draw_linear_slider(
            scene,
            hits,
            &tokens,
            slider_id,
            slider_rect,
            (f32::from(db) + 12.0) / 24.0,
            app.hovered == Some(slider_id),
            app.active_drag == Some(ActiveDrag::EqBand(idx)),
        );
        scene.text(
            Rect::new(pane.right() - 58.0, y, 58.0, 24.0),
            db_lbl,
            tokens.text_style(11.5, FontWeight::SemiBold, if db != 0 { tokens.primary } else { tokens.on_surface_variant }),
            TextAlign::End,
            VerticalAlign::Center,
            1,
            false,
        );
        y += 28.0;
    }

    (y - start_y) + 24.0
}

#[allow(clippy::too_many_arguments)]
pub fn draw_account_pane(
    app: &mut MusicApp,
    pane: Rect,
    scroll_y: f32,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    images: &mut ImageCache,
    actions: &mut ActionMap,
) -> f32 {
    let tokens = app.tokens();
    let s = app.strings();
    let start_y = pane.y - scroll_y;
    let mut y = draw_heading(app, pane.x, start_y, pane.width, s.sec_account, s.account_sub, scene);

    // 1. Google Account card.
    let card = Rect::new(pane.x, y, pane.width, 82.0);
    scene.rounded_rect(
        card,
        tokens.shapes.corners_lg(),
        Some(tokens.surface_container_high.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );
    let av = Rect::new(card.x + 16.0, card.y + 17.0, 48.0, 48.0);
    let av_url = app.auth.avatar_url.clone();
    let full_name = app.auth.full_name.clone();
    if let Some(img_id) = app.cover_for(images, av_url.as_deref(), BUCKET_THUMB) {
        scene.image(av, Corners::all(24.0), img_id, ImageFit::Cover);
    } else {
        scene.rounded_rect(av, Corners::all(24.0), Some(tokens.primary_container.into()), None);
        let init = initials_from_name(&full_name);
        scene.text(
            av,
            if init.is_empty() { "S".to_owned() } else { init },
            tokens.text_style(15.0, FontWeight::Bold, tokens.on_primary_container),
            TextAlign::Center,
            VerticalAlign::Center,
            1,
            false,
        );
    }

    let name_lbl = if app.auth.signed_in && !full_name.is_empty() {
        full_name.as_str()
    } else if app.auth.signed_in {
        s.account_signed_in
    } else {
        s.account_signed_out
    };
    scene.text(
        Rect::new(av.right() + 14.0, card.y + 18.0, card.width - 230.0, 22.0),
        name_lbl,
        tokens.text_style(15.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );
    scene.text(
        Rect::new(av.right() + 14.0, card.y + 42.0, card.width - 230.0, 18.0),
        if app.auth.signed_in { s.account_signed_in } else { s.account_signed_out },
        tokens.text_style(12.0, FontWeight::Regular, tokens.on_surface_variant),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    let act_btn = Rect::new(card.right() - 146.0, card.y + 23.0, 130.0, 36.0);
    if app.auth.signed_in {
        actions.bind(ids::SET_SIGN_OUT, UiAction::SignOut);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::SET_SIGN_OUT,
                rect: act_btn,
                variant: ButtonVariant::Tonal,
                icon: Some(IconKind::SignOut),
                icon_size: 14.0,
                label: Some(s.account_sign_out),
                badge_text: None,
                state: st(app, ids::SET_SIGN_OUT, false, false),
                icon_color_override: None,
                collapsed: false,
            },
        );
    } else {
        actions.bind(ids::SIGN_IN_BTN, UiAction::StartGoogleSignIn);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::SIGN_IN_BTN,
                act_btn,
                None,
                s.lastfm_sign_in,
                st(app, ids::SIGN_IN_BTN, false, app.sign_in_busy),
            ),
        );
    }
    y += 96.0;

    // Reset local recommendations button.
    let reset_reco = Rect::new(pane.x, y, 250.0, 34.0);
    actions.bind(ids::SET_RESET_RECO, UiAction::ResetRecommendations);
    draw_button(
        scene,
        hits,
        &tokens,
        ButtonProps {
            id: ids::SET_RESET_RECO,
            rect: reset_reco,
            variant: ButtonVariant::Tonal,
            icon: Some(IconKind::Refresh),
            icon_size: 14.0,
            label: Some(s.account_reset_reco),
            badge_text: None,
            state: st(app, ids::SET_RESET_RECO, false, false),
            icon_color_override: None,
            collapsed: false,
        },
    );
    y += 50.0;

    // 2. Discord Rich Presence toggle.
    draw_toggle_row(
        app,
        ids::SET_DISCORD,
        Rect::new(pane.x, y, pane.width, 42.0),
        s.conn_discord,
        app.settings.discord_presence,
        UiAction::ToggleDiscord,
        scene,
        hits,
        actions,
    );
    y += 52.0;

    // 3. Last.fm scrobbling & inline account connection.
    draw_toggle_row(
        app,
        ids::SET_LASTFM_TOGGLE,
        Rect::new(pane.x, y, pane.width, 42.0),
        s.conn_lastfm,
        app.settings.lastfm_scrobbling,
        UiAction::ToggleLastfm,
        scene,
        hits,
        actions,
    );
    y += 48.0;

    if app.lastfm.connected {
        let user = app.lastfm.username.as_deref().unwrap_or(&app.settings.lastfm_username);
        scene.text(
            Rect::new(pane.x + 8.0, y, pane.width - 150.0, 34.0),
            format!("{} {user}", s.lastfm_connected_as),
            tokens.text_style(13.0, FontWeight::Medium, tokens.primary),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let disc = Rect::new(pane.right() - 134.0, y, 134.0, 34.0);
        actions.bind(ids::SET_LASTFM_SIGNOUT, UiAction::DisconnectLastfm);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::SET_LASTFM_SIGNOUT,
                rect: disc,
                variant: ButtonVariant::Tonal,
                icon: None,
                icon_size: 0.0,
                label: Some(s.lastfm_sign_out),
                badge_text: None,
                state: st(app, ids::SET_LASTFM_SIGNOUT, false, false),
                icon_color_override: None,
                collapsed: false,
            },
        );
        y += 44.0;
    } else {
        let user_rect = Rect::new(pane.x, y, (pane.width - 10.0) * 0.5, 36.0);
        let pass_rect = Rect::new(user_rect.right() + 10.0, y, (pane.width - 10.0) * 0.5, 36.0);
        actions.bind(ids::SET_LASTFM_USER, UiAction::FocusTextInput(ids::SET_LASTFM_USER));
        actions.bind(ids::SET_LASTFM_PASS, UiAction::FocusTextInput(ids::SET_LASTFM_PASS));
        draw_text_input(
            scene,
            hits,
            measurer,
            &tokens,
            ids::SET_LASTFM_USER,
            WidgetId(0),
            user_rect,
            s.lastfm_username,
            &app.lastfm_user_input,
            app.hovered == Some(ids::SET_LASTFM_USER),
            false,
        );
        let mut masked_pass = app.lastfm_pass_input.clone();
        let raw_cursor = app
            .lastfm_pass_input
            .cursor_byte
            .min(app.lastfm_pass_input.value.len());
        let chars_before = app.lastfm_pass_input.value
            .get(..raw_cursor)
            .map_or(app.lastfm_pass_input.value.chars().count(), |s| s.chars().count());
        masked_pass.value = "\u{2022}".repeat(app.lastfm_pass_input.value.chars().count());
        masked_pass.cursor_byte = chars_before * '\u{2022}'.len_utf8();
        draw_text_input(
            scene,
            hits,
            measurer,
            &tokens,
            ids::SET_LASTFM_PASS,
            WidgetId(0),
            pass_rect,
            s.lastfm_password,
            &masked_pass,
            app.hovered == Some(ids::SET_LASTFM_PASS),
            false,
        );
        y += 44.0;

        let login_btn = Rect::new(pane.x, y, 148.0, 34.0);
        actions.bind(ids::SET_LASTFM_SUBMIT, UiAction::SubmitLastfmLogin);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::SET_LASTFM_SUBMIT,
                login_btn,
                None,
                if app.lastfm_busy { s.lastfm_signing_in } else { s.lastfm_sign_in },
                st(app, ids::SET_LASTFM_SUBMIT, false, app.lastfm_busy),
            ),
        );
        if let Some(ref err) = app.lastfm_error {
            scene.text(
                Rect::new(login_btn.right() + 12.0, y, pane.width - 160.0, 34.0),
                err,
                tokens.text_style(12.0, FontWeight::Medium, tokens.error),
                TextAlign::Start,
                VerticalAlign::Center,
                2,
                true,
            );
        }
        y += 44.0;
    }

    (y - start_y) + 24.0
}
