//! Pure-Rust `iced` Desktop v3 root composer, runtime task dispatcher, global keyboard/pointer
//! subscriptions (`Ctrl+K` Search, `Escape`, sidebar drag resize, 120 Hz animation loop), and
//! UI design-invariant test suite.

pub mod mini_player;
pub mod player_bar;
pub mod sanctuary;
pub mod settings;
pub mod sidebar;
pub mod topbar;
pub mod views;
pub mod widgets;

use std::time::Duration;

use iced::keyboard::{self, key};
use iced::widget::{column, container, horizontal_space, row, stack, text_input, Space};
use iced::{
    event, mouse, time, window, Background, Element, Event, Length, Size, Subscription, Task, Theme,
};

use crate::platform::autostart::WindowCloseAction;
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, ResolvedTheme};
use crate::updater::check_remote_updates;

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
            RawWindowHandle::Xlib(h) => h.window,
            RawWindowHandle::Xcb(h) => u64::from(h.window.get()),
            _ => 0,
        }
    })
    .map(Message::BindNativeWindowHandle)
}

fn sync_window_geometry_task(state: &AppState) -> Task<Message> {
    let geo = state.os_runtime.window_modes.mode.geometry();
    let level = if geo.always_on_top {
        window::Level::AlwaysOnTop
    } else {
        window::Level::Normal
    };
    window::get_latest().and_then(move |id| {
        Task::batch([
            window::resize(id, Size::new(geo.width, geo.height)),
            window::change_level(id, level),
        ])
    })
}

/// Processes `Message` updates and returns native window / focus / async update-check `Task`s.
pub fn update(state: &mut AppState, message: Message) -> Task<Message> {
    match message {
        Message::FocusSearchShortcut => {
            state.apply(Message::FocusSearchShortcut);
            text_input::focus(topbar::search_input_id())
        }
        Message::WindowMinimize => {
            window::get_latest().and_then(|id| window::minimize(id, true))
        }
        Message::WindowToggleMaximize => {
            if state.os_runtime.window_modes.mode.is_mini() {
                state.apply(Message::ToggleMiniPlayer);
                return sync_window_geometry_task(state);
            }
            state.apply(Message::WindowToggleMaximize);
            window::get_latest().and_then(window::toggle_maximize)
        }
        Message::WindowClose => match state.evaluate_window_close(false) {
            WindowCloseAction::HideToTray => {
                window::get_latest().and_then(|id| window::change_mode(id, window::Mode::Hidden))
            }
            WindowCloseAction::ExitProcess => window::get_latest().and_then(window::close),
        },
        Message::QuitApplication => {
            let _ = state.evaluate_window_close(true);
            window::get_latest().and_then(window::close)
        }
        Message::RestoreFromTray => {
            state.apply(Message::RestoreFromTray);
            window::get_latest().and_then(|id| {
                Task::batch([
                    window::change_mode(id, window::Mode::Windowed),
                    window::gain_focus(id),
                ])
            })
        }
        Message::WindowDragStart => window::get_latest().and_then(window::drag),
        Message::ToggleMiniPlayer => {
            state.apply(Message::ToggleMiniPlayer);
            sync_window_geometry_task(state)
        }
        Message::ToggleMiniAlwaysOnTop => {
            state.apply(Message::ToggleMiniAlwaysOnTop);
            let level = if state.os_runtime.window_modes.mode.always_on_top() {
                window::Level::AlwaysOnTop
            } else {
                window::Level::Normal
            };
            window::get_latest().and_then(move |id| window::change_level(id, level))
        }
        Message::CheckForUpdates => {
            state.apply(Message::CheckForUpdates);
            let banner = state.banner.clone();
            Task::perform(
                async move { check_remote_updates(banner, env!("CARGO_PKG_VERSION")).await },
                Message::UpdateOutcomeResolved,
            )
        }
        other => {
            let was_mini = state.os_runtime.window_modes.mode.is_mini();
            state.apply(other);
            if was_mini != state.os_runtime.window_modes.mode.is_mini() {
                sync_window_geometry_task(state)
            } else {
                Task::none()
            }
        }
    }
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

/// Subscribes to global keyboard shortcuts (`Ctrl+K`, `Ctrl+Shift+M`, `Escape`), OS close requests
/// (`close_to_tray` policy), horizontal sidebar drag events, and an on-demand 120 Hz (`8 ms`) frame clock.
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
    Subscription::batch(subs)
}

/// Composes the full pure-Rust Desktop v3 UI tree (routing `372x128` Mini-Player when active).
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    if state.os_runtime.window_modes.mode.is_mini() {
        return mini_player::view(state);
    }

    let tokens = state.tokens();

    let base_shell: Element<'a, Message> = if state.player.expanded_sanctuary {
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

    if state.listen_together.popover_open && !state.player.expanded_sanctuary {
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

/// Collects every visible chrome label in the main Desktop window and Mini-Player (excluding `Settings -> About`)
/// so automated tests enforce the Zero App Name in Main Chrome and 2-tab Desktop invariants.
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
    for pl in &state.library.playlists {
        labels.push(pl.title.clone());
        labels.push(pl.subtitle.clone());
    }
    for alb in &state.library.albums {
        labels.push(alb.title.clone());
        labels.push(alb.subtitle.clone());
    }
    for trk in &state.library.on_rotation {
        labels.push(trk.title.clone());
        labels.push(trk.artist.clone());
        labels.push(trk.album.clone());
        if let Some(src) = &trk.lyrics.source {
            labels.push(src.clone());
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::navigation::{LibraryFilterTab, SettingsSection, ViewRoute};
    use crate::state::player::{DesktopPlayerTab, SanctuaryMediaMode};
    use crate::storage::{ReleaseChannel, StorageBanner};
    use crate::theme::ThemePreference;

    fn make_test_app() -> AppState {
        let root = std::env::temp_dir().join(format!("seaow_ui_test_{}", std::process::id()));
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        AppState::new(banner, true)
    }

    #[test]
    fn main_chrome_contains_zero_brand_text_focus_mode_sleep_timer_or_ai_labels() {
        let mut state = make_test_app();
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

        // Brand title & dedicated update action live exclusively in `Settings -> About`.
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
    fn full_iced_view_tree_builds_cleanly_across_all_routes_themes_and_sanctuary_modes() {
        let mut state = make_test_app();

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
                ViewRoute::Collection("alb_silver".into()),
                ViewRoute::Artist("art_nova".into()),
                ViewRoute::Search("Argent".into()),
            ] {
                state.apply(Message::Navigate(route));
                let _element = view(&state);
            }

            state.apply(Message::Navigate(ViewRoute::Library));
            for tab in LibraryFilterTab::ALL {
                state.apply(Message::SelectLibraryTab(tab));
                let _element = view(&state);
            }

            // Docked 340px right panel (Lyrics and Queue).
            state.apply(Message::ToggleDockTab(DesktopPlayerTab::Lyrics));
            let _ = view(&state);
            state.apply(Message::ToggleDockTab(DesktopPlayerTab::Queue));
            let _ = view(&state);

            // Listen Together popover.
            state.apply(Message::ToggleListenTogetherPopover);
            let _ = view(&state);
            state.apply(Message::ToggleListenTogetherPopover);

            // Fullscreen Expanded Sanctuary over bright silver cover [205, 208, 212].
            state.apply(Message::PlayTrackById("trk_silver_02".into()));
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

            // Compact 372x128 always-on-top Mini-Player mode.
            state.apply(Message::ToggleMiniPlayer);
            let _ = view(&state);
            state.apply(Message::ToggleMiniPlayer);
        }
    }
}
