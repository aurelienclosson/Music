//! Pure-Rust `iced` Desktop v3 root composer, live Connect & Listen Together WebSocket
//! subscriptions, global keyboard/pointer subscriptions (`Ctrl+K`, `Escape`, sidebar drag resize,
//! 120 Hz animation loop), and UI design-invariant test suite.

pub mod artwork;
mod catalog_tasks;
mod detail_views;
pub mod mini_player;
pub mod onboarding;
pub mod overlays;
pub mod player_bar;
pub mod sanctuary;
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
use iced::widget::{column, container, horizontal_space, row, stack, Space};
use iced::{event, mouse, time, window, Background, Element, Event, Length, Subscription, Task, Theme};

use crate::network::live_ws::{connect_ws_subscription, together_ws_subscription};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, ResolvedTheme};

pub use tasks::{bootstrap_signed_in_tasks, update};

/// Maps the active Seaow theme (`Nocturne` or `Daylight`) to `iced::Theme`.
pub fn theme(state: &AppState) -> Theme {
    match state.resolved_theme() {
        ResolvedTheme::Nocturne => Theme::Dark,
        ResolvedTheme::Daylight => Theme::Light,
    }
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
    if state.needs_high_rate_animation() {
        subs.push(time::every(Duration::from_millis(8)).map(Message::AnimationTick));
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
/// so automated tests enforce Zero App Name in Main Chrome and 2-tab Desktop invariants.
#[cfg(test)]
pub fn main_chrome_visible_labels(state: &AppState) -> Vec<String> {
    use crate::state::navigation::LibraryFilterTab;
    use crate::state::player::DesktopPlayerTab;

    let mut labels = mini_player::visible_labels(state);
    for nav in sidebar::SIDEBAR_NAV_LABELS {
        labels.push(nav.to_owned());
    }
    labels.push("Playlists".into());
    labels.push(topbar::SEARCH_PLACEHOLDER.into());
    labels.push(topbar::TOPBAR_LISTEN_TOGETHER_LABEL.into());
    for lib_tab in LibraryFilterTab::ALL {
        labels.push(lib_tab.label().to_owned());
    }
    for player_tab in DesktopPlayerTab::ALL {
        labels.push(player_tab.label().to_owned());
    }
    for media_lbl in sanctuary::SANCTUARY_MEDIA_LABELS {
        labels.push(media_lbl.to_owned());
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
    use crate::state::player::{DesktopPlayerTab, SanctuaryMediaMode};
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

        for label in main_chrome_visible_labels(&state) {
            let lower = label.to_ascii_lowercase();
            assert!(
                !lower.contains("seaow"),
                "main chrome must NEVER display Seaow brand text, found: {label}"
            );
            assert_ne!(lower, "focus", "Desktop must NEVER show Mobile Focus tab");
            assert!(
                !lower.contains("sleep timer"),
                "Desktop must NEVER show Sleep Timer: {label}"
            );
            assert!(!lower.contains("api key"), "Zero API key UI allowed: {label}");
        }

        assert_eq!(settings::ABOUT_BRAND_TITLE, "Seaow Music");
        assert_eq!(settings::CHECK_FOR_UPDATES_LABEL, "Check for updates");
    }

    #[test]
    fn settings_sections_expose_zero_ai_or_api_key_sections() {
        assert_eq!(SettingsSection::ALL.len(), 6);
        for sec in SettingsSection::ALL {
            let lower = sec.label().to_ascii_lowercase();
            assert!(!lower.contains("ai"));
            assert!(!lower.contains("api"));
        }
    }

    #[test]
    fn full_iced_view_tree_builds_cleanly_signed_out_and_signed_in_across_all_routes_and_overlays() {
        let mut state = make_test_app("view_tree");

        // Signed-out onboarding renders cleanly in Nocturne and Daylight.
        for pref in [ThemePreference::Nocturne, ThemePreference::Daylight] {
            state.apply(Message::SetThemePreference(pref));
            let _ = view(&state);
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

            // Track Overflow Menu (`⋮`), Playlist Picker (`≣+`), and Create Playlist modal.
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
            state.apply(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::VideoClip));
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
