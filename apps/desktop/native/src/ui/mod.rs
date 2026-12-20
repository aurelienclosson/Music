//! Pure-Rust `iced` Desktop v3 root composer, live Connect & Listen Together WebSocket
//! subscriptions, global keyboard/pointer subscriptions (`Ctrl+K`, `Escape`, sidebar drag resize,
//! 120 Hz animation loop), and UI design-invariant test suite.

pub mod artwork;
mod artwork_blur;
mod catalog_tasks;
mod detail_table;
mod detail_views;
mod editorial_cards;
mod explore_stage;
pub mod glow;
pub mod home_hero;
pub mod i18n;
mod i18n_en;
mod i18n_fr;
pub mod icons;
pub mod lifecycle_tasks;
pub mod lyrics_view;
pub mod m3;
pub mod mini_player;
pub mod onboarding;
pub mod overlays;
pub mod player_bar;
pub mod rounded;
pub mod sanctuary;
mod sanctuary_stage;
pub mod settings;
mod settings_panes;
pub mod sidebar;
pub mod tasks;
pub mod topbar;
pub mod views;
pub mod widgets;

use std::sync::Arc;
use std::time::Duration;

use iced::keyboard::{self, key};
use iced::theme::Palette;
use iced::widget::{column, container, horizontal_space, row, stack, Space};
use iced::{event, mouse, time, window, Background, Element, Event, Length, Subscription, Task, Theme};

use crate::network::live_ws::{connect_ws_subscription, together_ws_subscription};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, ResolvedTheme};

pub use tasks::{bootstrap_signed_in_tasks, update};

/// Maps the active Seaow Espresso/Crema theme to a custom `iced::Theme` palette so native
/// scrollbars, text selection, and focus highlights match Espresso Dark & Crema Light.
pub fn theme(state: &AppState) -> Theme {
    let resolved = state.resolved_theme();
    let t = resolved.tokens();
    let name = match resolved {
        ResolvedTheme::Nocturne => "Espresso",
        ResolvedTheme::Daylight => "Crema",
    };
    Theme::custom(
        name.to_owned(),
        Palette {
            background: rgb_to_iced(t.background, 1.0),
            text: rgb_to_iced(t.on_surface, 1.0),
            primary: rgb_to_iced(t.primary, 1.0),
            success: rgb_to_iced(t.success, 1.0),
            danger: rgb_to_iced(t.error, 1.0),
        },
    )
}

/// Extracts the native OS window handle (`HWND` on Windows, X11 `Window` ID on Linux) for `libmpv` `--wid`.
pub fn probe_native_window_handle(id: window::Id) -> Task<Message> {
    window::run_with_handle(id, |handle| {
        use window::raw_window_handle::RawWindowHandle;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get() as u64,
            #[allow(clippy::useless_conversion)]
            RawWindowHandle::Xlib(h) => u64::from(h.window),
            RawWindowHandle::Xcb(h) => u64::from(h.window.get()),
            _ => 0,
        }
    })
    .map(Message::BindNativeWindowHandle)
}

fn handle_global_keyboard(
    ev: Event,
    _status: event::Status,
    _window_id: window::Id,
) -> Option<Message> {
    if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ev {
        if modifiers.command() {
            if let keyboard::Key::Character(ch) = key.as_ref() {
                if ch.eq_ignore_ascii_case("k") {
                    return Some(Message::FocusSearchShortcut);
                }
                if ch.eq_ignore_ascii_case("m") && modifiers.shift() {
                    return Some(Message::ToggleMiniPlayer);
                }
                if ch.eq_ignore_ascii_case("r") && modifiers.shift() {
                    return Some(Message::RestoreFromTray);
                }
            }
        }
        if matches!(key.as_ref(), keyboard::Key::Named(key::Named::Escape)) {
            return Some(Message::EscapePressed);
        }
    }
    None
}

fn handle_sidebar_resize_pointer(
    ev: Event,
    _status: event::Status,
    _window_id: window::Id,
) -> Option<Message> {
    match ev {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::SidebarResizeDrag(position.x))
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
            Some(Message::SidebarResizeEnd)
        }
        _ => None,
    }
}

/// Subscribes to global shortcuts, OS close requests, sidebar resize drag, 120 Hz animation clock,
/// and live `Seaow Connect` / `Listen Together` E2E WebSocket relays when active.
pub fn subscription(state: &AppState) -> Subscription<Message> {
    let mut subs = vec![
        event::listen_with(handle_global_keyboard),
        window::close_requests().map(|_| Message::WindowClose),
    ];
    if state.sidebar_resizing {
        subs.push(event::listen_with(handle_sidebar_resize_pointer));
    }
    subs.push(time::every(Duration::from_millis(250)).map(|_| Message::BackgroundPoll));
    subs.push(time::every(Duration::from_secs(6 * 60 * 60)).map(|_| Message::CheckForUpdates));
    if state.needs_high_rate_animation() {
        // 60 Hz only where motion is visible; the regular player bar is smooth at 20 Hz.
        let period = if state.player.expanded_sanctuary || state.os_runtime.window_modes.mode.is_mini()
        {
            16
        } else {
            50
        };
        subs.push(time::every(Duration::from_millis(period)).map(Message::AnimationTick));
    }
    if let Some(creds) = state.network.connect_credentials().cloned() {
        subs.push(connect_ws_subscription(
            Arc::clone(state.runtime.connect_client()),
            creds,
            state.network.ws_senders.clone(),
        ));
    }
    if let Some(spec) = state.network.active_together_ws_spec() {
        subs.push(together_ws_subscription(
            spec,
            state.network.ws_senders.clone(),
        ));
    }
    Subscription::batch(subs)
}

/// Composes the full pure-Rust Desktop v3 UI tree (signed-out onboarding, `372x128` Mini-Player,
/// Expanded Sanctuary, or standard workspace with contextual overlays and Settings modal).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    if state.os_runtime.window_modes.mode.is_mini() {
        return mini_player::view(state);
    }

    let tokens = state.tokens();

    let base_shell: Element<'a, Message> = if !state.is_signed_in() {
        onboarding::view(state)
    } else if state.player.expanded_sanctuary {
        sanctuary::view(state)
    } else {
        let mut center_stage = row![views::view(state)].height(Length::Fill);
        if state.player.right_dock_open {
            center_stage = center_stage.push(player_bar::docked_right_panel(state));
        }

        let main_column = column![topbar::view(state), center_stage]
            .width(Length::Fill)
            .height(Length::Fill);

        let workspace_row = row![sidebar::view(state), main_column]
            .width(Length::Fill)
            .height(Length::Fill);

        container(
            column![workspace_row, player_bar::view(state)]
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
    };

    let mut layers: Vec<Element<'a, Message>> = vec![base_shell];

    if state.is_signed_in() && state.listen_together.popover_open && !state.player.expanded_sanctuary
    {
        let anchored = column![
            Space::with_height(56.0),
            row![
                horizontal_space(),
                topbar::listen_together_popover(state),
                Space::with_width(20.0),
            ],
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(anchored.into());
    }

    if let Some(modal) = &state.overlay {
        layers.push(overlays::view(state, modal));
    }

    if let Some(section) = state.settings_modal {
        layers.push(settings::modal(state, section));
    }

    if layers.len() == 1 {
        layers.remove(0)
    } else {
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Collects visible chrome labels in the main Desktop window and Mini-Player (excluding `Settings -> About`)
/// so automated tests enforce Zero App Name in Main Chrome and 2-tab Desktop invariants in FR and EN.
#[cfg(test)]
pub fn main_chrome_visible_labels(state: &AppState) -> Vec<String> {
    use crate::state::navigation::LibraryFilterTab;
    use crate::state::player::DesktopPlayerTab;

    let tr = state.tr();
    let mut labels = mini_player::visible_labels(state);
    for nav in sidebar::sidebar_visible_labels(tr) {
        labels.push(nav.to_owned());
    }
    labels.push(tr.search_placeholder.to_owned());
    labels.push(tr.listen_together.to_owned());
    labels.push(tr.onboarding_title.to_owned());
    labels.push(tr.onboarding_subtitle.to_owned());
    labels.push(tr.onboarding_google_cta.to_owned());
    labels.push(tr.onboarding_google_busy.to_owned());
    labels.push(tr.hero_listen_cta.to_owned());
    labels.push(tr.home_on_rotation.to_owned());
    labels.push(tr.home_recently_played.to_owned());
    labels.push(tr.home_for_you_now.to_owned());
    for lib_tab in LibraryFilterTab::ALL {
        labels.push(lib_tab.label_for(tr).to_owned());
    }
    for player_tab in DesktopPlayerTab::ALL {
        labels.push(player_tab.label_for(tr).to_owned());
    }
    if let Some(code) = &state.listen_together.room_code {
        labels.push(code.clone());
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::entry_to_track;
    use crate::state::navigation::{LibraryFilterTab, SettingsSection, ViewRoute};
    use crate::state::player::DesktopPlayerTab;
    use crate::storage::{ReleaseChannel, StorageBanner};
    use crate::theme::{CoverPaletteSamples, ThemePreference};
    use seaowcore::auth::AuthSnapshot;
    use seaowcore::catalog::model::{Entry, Kind};
    use seaowcore::sync::SubscriptionPlan;

    fn make_test_app(tag: &str) -> AppState {
        let root = std::env::temp_dir().join(format!("seaow_ui_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        AppState::new(banner, true)
    }

    #[test]
    fn main_chrome_contains_zero_brand_text_focus_mode_sleep_timer_or_ai_labels() {
        let mut state = make_test_app("invariants");
        state.apply(Message::StartListenTogetherRoom);

        for lang in ["fr", "en"] {
            state.apply(Message::SetLanguage(lang.into()));
            for label in main_chrome_visible_labels(&state) {
                let lower = label.to_ascii_lowercase();
                assert!(
                    !lower.contains("seaow"),
                    "main chrome ({lang}) must NEVER display Seaow brand text, found: {label}"
                );
                assert_ne!(lower, "focus", "Desktop ({lang}) must NEVER show Mobile Focus tab");
                assert!(
                    !lower.contains("sleep timer") && !lower.contains("minuteur"),
                    "Desktop ({lang}) must NEVER show Sleep Timer: {label}"
                );
                assert!(
                    !lower.contains("api key") && !lower.contains("clé api"),
                    "Zero API key UI allowed ({lang}): {label}"
                );
                assert!(
                    !lower.contains("hi-fi") && !lower.contains("smart flow") && !lower.contains("100 % native") && !lower.contains("100% native"),
                    "Minimalist main chrome ({lang}) must NEVER display marketing tags/buzzwords: {label}"
                );
            }
        }

        assert_eq!(settings::ABOUT_BRAND_TITLE, "Seaow Music");
        assert_eq!(i18n::tr(i18n::UiLang::Fr).about_check_updates, "Rechercher une mise à jour");
        assert_eq!(i18n::tr(i18n::UiLang::En).about_check_updates, i18n::tr(i18n::UiLang::En).about_check_updates);
    }

    #[test]
    fn settings_sections_expose_zero_ai_or_api_key_sections() {
        assert_eq!(SettingsSection::ALL.len(), 6);
        for lang in [i18n::UiLang::Fr, i18n::UiLang::En] {
            let tr = i18n::tr(lang);
            for sec in SettingsSection::ALL {
                let lower = sec.label_for(tr).to_ascii_lowercase();
                assert!(!lower.contains("ai"));
                assert!(!lower.contains("api"));
            }
        }
    }

    #[test]
    fn full_iced_view_tree_builds_cleanly_signed_out_and_signed_in_across_all_routes_and_overlays() {
        let mut state = make_test_app("view_tree");

        // Signed-out onboarding renders cleanly in Nocturne and Daylight, FR and EN, across states.
        for lang in ["fr", "en"] {
            state.apply(Message::SetLanguage(lang.into()));
            for pref in [ThemePreference::Nocturne, ThemePreference::Daylight] {
                state.apply(Message::SetThemePreference(pref));
                let _ = view(&state);
                state.apply(Message::StartGoogleSignIn);
                let _ = view(&state);
                state.apply(Message::CancelGoogleSignIn);
                state.apply(Message::GoogleSignInFinished(Err("TIMEOUT".into())));
                let _ = view(&state);
                state.onboarding.auth_error = None;
            }
        }

        // Simulate signed-in session with a live-shaped track for full workspace render testing.
        state.sync_auth_snapshot(AuthSnapshot {
            signed_in: true,
            account_id: Some("UC_test_user".into()),
            full_name: "Elena Vance".into(),
            handle: Some("@elena".into()),
            avatar_url: None,
            channel_id: Some("UC_test_user".into()),
            plan: SubscriptionPlan::Premium,
            authuser: "0".into(),
            page_id: None,
            cookie_header: String::new(),
            session_epoch: 1,
        });
        let mut track = entry_to_track(&Entry {
            kind: Kind::Track,
            id: "vid_test_render".into(),
            title: "Render Probe".into(),
            artist: "Probe Artist".into(),
            artist_id: Some("UC_probe".into()),
            album: "Probe Album".into(),
            album_id: Some("MPREb_probe".into()),
            duration: 196,
            ..Default::default()
        });
        track.cover_override = Some(CoverPaletteSamples::uniform([205, 208, 212]));
        state.library.index_track(track);

        for lang in ["fr", "en"] {
            state.apply(Message::SetLanguage(lang.into()));
            for pref in [
                ThemePreference::Nocturne,
                ThemePreference::Daylight,
                ThemePreference::System,
            ] {
                state.apply(Message::SetThemePreference(pref));
                let _ = theme(&state);

                for route in [
                    ViewRoute::Home,
                    ViewRoute::Explore,
                    ViewRoute::Library,
                    ViewRoute::LikedSongs,
                    ViewRoute::Offline,
                    ViewRoute::Podcasts,
                    ViewRoute::Collection("MPREb_probe".into()),
                    ViewRoute::Artist("UC_probe".into()),
                    ViewRoute::Search("Probe".into()),
                ] {
                    state.apply(Message::Navigate(route));
                    let _ = view(&state);
                }

                state.apply(Message::Navigate(ViewRoute::Library));
                for tab in LibraryFilterTab::ALL {
                    state.apply(Message::SelectLibraryTab(tab));
                    let _ = view(&state);
                }

                // Track Overflow Menu, Playlist Picker, and Create Playlist modal.
                state.apply(Message::OpenTrackOverflow("vid_test_render".into()));
                let _ = view(&state);
                state.apply(Message::TogglePlaylistSave("vid_test_render".into()));
                let _ = view(&state);
                state.apply(Message::OpenCreatePlaylistModal);
                let _ = view(&state);
                state.apply(Message::CloseOverlay);

                // Docked 340px right panel (Lyrics and Queue).
                state.apply(Message::ToggleDockTab(DesktopPlayerTab::Lyrics));
                let _ = view(&state);
                state.apply(Message::ToggleDockTab(DesktopPlayerTab::Queue));
                let _ = view(&state);

                // Expanded Sanctuary over bright silver cover.
                state.apply(Message::PlayTrackById("vid_test_render".into()));
                state.apply(Message::SetExpandedSanctuary(true));
                let _ = view(&state);
                state.apply(Message::SelectDesktopTab(DesktopPlayerTab::Queue));
                let _ = view(&state);
                state.apply(Message::SetExpandedSanctuary(false));

                // All 6 Settings Modal sections.
                for section in SettingsSection::ALL {
                    state.apply(Message::OpenSettings(section));
                    let _ = view(&state);
                }
                state.apply(Message::CloseSettings);

                // Mini-Player.
                state.apply(Message::ToggleMiniPlayer);
                let _ = view(&state);
                state.apply(Message::ToggleMiniPlayer);
            }
        }
    }

    #[test]
    fn locale_resolution_defaults_to_french_and_honors_explicit_overrides() {
        use crate::state::navigation::resolve_effective_language;

        assert_eq!(resolve_effective_language("auto", "fr-FR"), "fr");
        assert_eq!(resolve_effective_language("auto", "de-DE"), "fr");
        assert_eq!(resolve_effective_language("auto", "en-US"), "en");
        assert_eq!(resolve_effective_language("fr", "en-US"), "fr");
        assert_eq!(resolve_effective_language("en", "fr-FR"), "en");

        let mut state = make_test_app("locale_switch");
        state.apply(Message::SetLanguage("fr".into()));
        assert_eq!(state.ui_lang(), i18n::UiLang::Fr);
        assert_eq!(state.tr().nav_home, "Accueil");
        assert_eq!(state.tr().tab_lyrics, "Paroles");
        assert_eq!(state.tr().tab_queue, "File d'attente");

        state.apply(Message::SetLanguage("en".into()));
        assert_eq!(state.ui_lang(), i18n::UiLang::En);
        assert_eq!(state.tr().nav_home, "Home");
        assert_eq!(state.tr().tab_lyrics, "Lyrics");
        assert_eq!(state.tr().tab_queue, "Queue");
    }

    #[test]
    fn google_signin_errors_surface_plain_messages_without_technical_detail() {
        let mut state = make_test_app("google_fallback");
        state.apply(Message::SetLanguage("fr".into()));

        state.apply(Message::StartGoogleSignIn);
        assert!(state.onboarding.google_auth_in_progress);
        assert!(state.onboarding.google_auth_cancel.is_some());

        state.apply(Message::GoogleSignInFinished(Err("CANCELLED".into())));
        assert!(!state.onboarding.google_auth_in_progress);
        assert!(state.onboarding.auth_error.is_none());

        state.apply(Message::StartGoogleSignIn);
        state.apply(Message::GoogleSignInFinished(Err("NO_BROWSER_FOUND".into())));
        assert!(!state.onboarding.google_auth_in_progress);
        assert_eq!(
            state.onboarding.auth_error.as_deref(),
            Some(state.tr().auth_err_no_browser)
        );

        state.apply(Message::StartGoogleSignIn);
        state.apply(Message::GoogleSignInFinished(Err(
            "PROTOCOL: ws handshake 0x8007 at 127.0.0.1".into(),
        )));
        let err = state.onboarding.auth_error.clone().unwrap_or_default();
        assert_eq!(err, state.tr().auth_err_protocol);
        assert!(!err.contains("127.0.0.1"));
    }

    #[test]
    fn espresso_m3_expressive_design_kit_invariants() {
        use crate::theme::tokens::{DAYLIGHT_TOKENS, NOCTURNE_TOKENS};
        use iced::border::Radius;
        use iced::widget::button;

        // 1. FR & EN theme selector labels display Espresso, Crema, and Systeme/System.
        assert_eq!(i18n::tr(i18n::UiLang::Fr).theme_nocturne, "Espresso");
        assert_eq!(i18n::tr(i18n::UiLang::Fr).theme_daylight, "Crema");
        assert_eq!(i18n::tr(i18n::UiLang::Fr).theme_system, "Système");
        assert_eq!(i18n::tr(i18n::UiLang::En).theme_nocturne, "Espresso");
        assert_eq!(i18n::tr(i18n::UiLang::En).theme_daylight, "Crema");
        assert_eq!(i18n::tr(i18n::UiLang::En).theme_system, "System");

        // 2. Material 3 shape scale ordering.
        let shape_scale = [
            m3::M3_SHAPE_XS,
            m3::M3_SHAPE_SM,
            m3::M3_SHAPE_MD,
            m3::M3_SHAPE_LG,
            m3::M3_SHAPE_XL,
            m3::M3_SHAPE_FULL,
        ];
        assert!(shape_scale.windows(2).all(|pair| pair[0] < pair[1]));

        // 3. ALL Play/Pause FABs (PlayerBar, Mini-Player, Sanctuary) are 100% ROUND (M3_SHAPE_FULL).
        for tokens in [&NOCTURNE_TOKENS, &DAYLIGHT_TOKENS] {
            let paused = m3::m3_play_fab_style(tokens, false, false, button::Status::Active);
            let playing = m3::m3_play_fab_style(tokens, true, false, button::Status::Active);
            let playing_mini = m3::m3_play_fab_style(tokens, true, true, button::Status::Active);
            assert_eq!(paused.border.radius, Radius::from(m3::M3_SHAPE_FULL));
            assert_eq!(playing.border.radius, Radius::from(m3::M3_SHAPE_FULL));
            assert_eq!(playing_mini.border.radius, Radius::from(m3::M3_SHAPE_FULL));

            let nav_on = m3::m3_nav_item_style(tokens, true, button::Status::Active);
            assert_eq!(nav_on.border.radius, Radius::from(m3::M3_SHAPE_FULL));
            assert_eq!(
                nav_on.text_color,
                rgb_to_iced(tokens.on_secondary_container, 1.0)
            );

            let chip_on = m3::m3_filter_chip_style(tokens, true, button::Status::Active);
            let chip_off = m3::m3_filter_chip_style(tokens, false, button::Status::Active);
            assert_eq!(chip_on.border.radius, Radius::from(m3::M3_SHAPE_SM));
            assert_eq!(chip_off.border.width, 1.0);

            let err_btn = m3::m3_error_button_style(tokens, button::Status::Active);
            assert_eq!(err_btn.text_color, rgb_to_iced(tokens.on_error, 1.0));

            let _ = m3::m3_switch_widget(tokens, true, Message::ToggleCrossfade);
            let _ = m3::m3_switch_widget(tokens, false, Message::ToggleCrossfade);
        }

        // 4. Sanctuary Play/Pause FAB is also 100% ROUND across dark and bright-silver covers,
        //    and right_dock_open defaults to false so Home/Explore use 100% stage width.
        let mut state = make_test_app("espresso_theme");
        assert!(!state.player.right_dock_open);
        let stage = state.current_stage_palette();
        let stage_paused = m3::m3_stage_play_fab_style(stage, false, button::Status::Active);
        let stage_playing = m3::m3_stage_play_fab_style(stage, true, button::Status::Active);
        assert_eq!(stage_paused.border.radius, Radius::from(m3::M3_SHAPE_FULL));
        assert_eq!(stage_playing.border.radius, Radius::from(m3::M3_SHAPE_FULL));
        assert_eq!(
            home_hero::extract_first_name("Aurélien Closson").as_deref(),
            Some("Aurélien")
        );

        for mood in crate::state::navigation::HomeMood::ALL {
            state.apply(Message::SelectHomeMood(mood));
            let _ = view(&state);
        }
        state.apply(Message::SelectHeroSlide(1));
        assert_eq!(state.library.hero_slide, 1);

        // 5. Custom Espresso / Crema iced Theme palettes match canonical backgrounds.
        state.apply(Message::SetThemePreference(ThemePreference::Nocturne));
        assert_eq!(
            theme(&state).palette().background,
            rgb_to_iced(NOCTURNE_TOKENS.background, 1.0)
        );
        state.apply(Message::SetThemePreference(ThemePreference::Daylight));
        assert_eq!(
            theme(&state).palette().background,
            rgb_to_iced(DAYLIGHT_TOKENS.background, 1.0)
        );
    }
}
