//! Pure-Rust `iced` Desktop v3 root composer, runtime task dispatcher, global keyboard/pointer
//! subscriptions (`Ctrl+K` Search, `Escape`, sidebar drag resize, 120 Hz animation loop), and
//! UI design-invariant test suite.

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
use iced::{event, mouse, time, window, Background, Element, Event, Length, Subscription, Task, Theme};

use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, ResolvedTheme};

/// Maps the active Seaow theme (`Nocturne` or `Daylight`) to `iced::Theme`.
pub fn theme(state: &AppState) -> Theme {
    match state.resolved_theme() {
        ResolvedTheme::Nocturne => Theme::Dark,
        ResolvedTheme::Daylight => Theme::Light,
    }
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
            state.apply(Message::WindowToggleMaximize);
            window::get_latest().and_then(window::toggle_maximize)
        }
        Message::WindowClose => window::get_latest().and_then(window::close),
        Message::WindowDragStart => window::get_latest().and_then(window::drag),
        Message::CheckForUpdates => {
            state.apply(Message::CheckForUpdates);
            Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(180)).await;
                    env!("CARGO_PKG_VERSION").to_owned()
                },
                Message::UpdateCheckCompleted,
            )
        }
        other => {
            state.apply(other);
            Task::none()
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

/// Subscribes to global keyboard shortcuts (`Ctrl+K`, `Escape`), horizontal sidebar drag events,
/// and an on-demand 120 Hz (`8 ms`) frame clock when audio or the Sanctuary canvas is animating.
pub fn subscription(state: &AppState) -> Subscription<Message> {
    let mut subs = vec![event::listen_with(handle_global_keyboard)];
    if state.sidebar_resizing {
        subs.push(event::listen_with(handle_sidebar_resize_pointer));
    }
    if state.needs_high_rate_animation() {
        subs.push(time::every(Duration::from_millis(8)).map(Message::AnimationTick));
    }
    Subscription::batch(subs)
}

/// Composes the full pure-Rust Desktop v3 UI tree.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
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

/// Collects every visible chrome label in the main Desktop window (excluding `Settings -> About`)
/// so automated tests enforce the Zero App Name in Main Chrome and 2-tab Desktop invariants.
#[cfg(test)]
pub fn main_chrome_visible_labels(state: &AppState) -> Vec<String> {
    use crate::state::navigation::LibraryFilterTab;
    use crate::state::player::DesktopPlayerTab;

    let mut labels = Vec::new();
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
        }
    }
}
