//! Settings-screen reducers: Last.fm sign-in, recommendation reset and download clean-up.

use crate::state::{AppState, Message};

/// Transient Settings UI state (never persisted).
#[derive(Debug, Clone, Default)]
pub struct SettingsUiState {
    pub lastfm_username: String,
    pub lastfm_password: String,
    pub lastfm_busy: bool,
    pub lastfm_error: bool,
    pub reco_reset_done: bool,
    pub confirm_purge_downloads: bool,
}

impl AppState {
    /// Returns `true` when Last.fm is available in this build (an app key is bundled).
    pub fn lastfm_available(&self) -> bool {
        self.runtime.lastfm_status().configured
    }

    /// Connected Last.fm username, if any.
    pub fn lastfm_connected_username(&self) -> Option<String> {
        self.runtime.lastfm_connected_username()
    }

    /// Handles Settings-only messages. Returns `true` when consumed.
    pub(crate) fn apply_settings_ui_message(&mut self, message: &Message) -> bool {
        match message {
            Message::LastFmUsernameChanged(name) => {
                self.settings_ui.lastfm_username = name.chars().take(64).collect();
                self.settings_ui.lastfm_error = false;
            }
            Message::LastFmPasswordChanged(pw) => {
                self.settings_ui.lastfm_password = pw.chars().take(128).collect();
                self.settings_ui.lastfm_error = false;
            }
            Message::LastFmSignIn => {
                self.settings_ui.lastfm_busy = true;
                self.settings_ui.lastfm_error = false;
            }
            Message::LastFmSignInFinished(result) => {
                self.settings_ui.lastfm_busy = false;
                self.settings_ui.lastfm_password.clear();
                match result {
                    Ok(username) => {
                        self.settings.lastfm_username = username.clone();
                        self.settings.lastfm_scrobbling = true;
                        self.persist_settings();
                    }
                    Err(()) => self.settings_ui.lastfm_error = true,
                }
            }
            Message::LastFmSignOut => {
                let _ = self.runtime.lastfm_disconnect();
                self.settings.lastfm_username.clear();
                self.settings.lastfm_scrobbling = false;
                self.persist_settings();
            }
            Message::ResetRecommendations => {
                self.settings_ui.reco_reset_done = self.runtime.reset_taste_profile().is_ok();
                self.refresh_for_you_now();
            }
            Message::RequestPurgeDownloads => self.settings_ui.confirm_purge_downloads = true,
            Message::CancelPurgeDownloads => self.settings_ui.confirm_purge_downloads = false,
            Message::SelectUpdateChannel(ch) => {
                self.settings.update_channel = ch.canonical_slug().to_owned();
                self.update_status = crate::state::UpdateStatus::Checking;
                self.persist_settings();
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::state::{AppState, Message};
    use crate::storage::{ReleaseChannel, StorageBanner};

    fn state() -> AppState {
        let root = std::env::temp_dir().join(format!("seaow_settings_ui_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        AppState::new(StorageBanner::sandboxed(&root, ReleaseChannel::Ptb), true)
    }

    #[test]
    fn purging_downloads_always_asks_for_confirmation_first() {
        let mut s = state();
        s.apply(Message::RequestPurgeDownloads);
        assert!(s.settings_ui.confirm_purge_downloads);
        s.apply(Message::CancelPurgeDownloads);
        assert!(!s.settings_ui.confirm_purge_downloads);
    }

    #[test]
    fn failed_lastfm_sign_in_shows_a_plain_error_and_forgets_the_password() {
        let mut s = state();
        s.apply(Message::LastFmUsernameChanged("someone".into()));
        s.apply(Message::LastFmPasswordChanged("secret".into()));
        s.apply(Message::LastFmSignIn);
        assert!(s.settings_ui.lastfm_busy);
        s.apply(Message::LastFmSignInFinished(Err(())));
        assert!(!s.settings_ui.lastfm_busy);
        assert!(s.settings_ui.lastfm_error);
        assert!(s.settings_ui.lastfm_password.is_empty());
    }

    #[test]
    fn resetting_recommendations_confirms_with_a_friendly_note() {
        let mut s = state();
        s.apply(Message::ResetRecommendations);
        assert!(s.settings_ui.reco_reset_done);
    }
}
