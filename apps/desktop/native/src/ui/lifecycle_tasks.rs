//! Window lifecycle helpers: bringing the window back to front after a relaunch or a tray click.

use std::sync::Arc;

use iced::{window, Task};

use crate::platform::instance_wakeup;
use crate::platform::system_tray::TrayRequest;
use crate::state::{AppState, Message};

/// Shows, un-minimizes and focuses the main window.
pub fn bring_window_to_front() -> Task<Message> {
    window::get_latest().and_then(|id| {
        Task::batch([
            window::change_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ])
    })
}

/// Handles a pending relaunch wake-up token or tray icon click.
pub fn poll_wakeup_and_tray(state: &mut AppState) -> Task<Message> {
    let mut wake = instance_wakeup::take_wakeup_request(&state.banner);
    if let Some(request) = state.os_runtime.tray.as_ref().and_then(|tray| tray.poll()) {
        match request {
            TrayRequest::Quit => {
                let _ = state.evaluate_window_close(true);
                std::process::exit(0);
            }
            TrayRequest::Show => wake = true,
        }
    }
    if !wake {
        return Task::none();
    }
    state.apply(Message::RestoreFromTray);
    bring_window_to_front()
}

/// Silent update check shortly after launch, so music starts first.
pub fn delayed_update_check() -> Task<Message> {
    Task::perform(
        async { tokio::time::sleep(std::time::Duration::from_secs(4)).await },
        |()| Message::CheckForUpdates,
    )
}

/// Signs into Last.fm with the username and password typed in Settings.
pub fn lastfm_sign_in(state: &AppState) -> Task<Message> {
    let runtime = Arc::clone(&state.runtime);
    let username = state.settings_ui.lastfm_username.trim().to_owned();
    let password = state.settings_ui.lastfm_password.clone();
    Task::perform(
        async move {
            runtime
                .lastfm_authenticate(&username, &password)
                .await
                .map_err(|_| ())
        },
        Message::LastFmSignInFinished,
    )
}
