//! OS shell runtime synchronization for `AppState` (`SMTC`/`MPRIS2`, Discord Rich Presence IPC,
//! single-banner autostart, `close_to_tray`, `372x128` Mini-Player mode, and `--wid` video stage).

use std::path::PathBuf;

use crate::platform::autostart::{
    resolve_window_close_action, sync_os_autostart, StartupArgs, WindowCloseAction,
};
use crate::platform::discord_ipc::{current_epoch_ms, DiscordIpcClient, DiscordPresenceInput};
use crate::platform::media_transport::{
    MediaMetadataInput, MediaTransportBridge, MediaTransportCommand,
};
use crate::platform::window_modes::{VideoSurfaceBinder, WindowModeController};
use crate::state::player::SanctuaryMediaMode;
use crate::state::AppState;
use crate::storage::ReleaseChannel;
use crate::updater::{
    verify_installed_shadow_binary_with_key, RemoteUpdateOutcome, SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
};

/// Live OS integration handles owned by the single-process Desktop runtime.
pub struct OsShellRuntime {
    pub media_transport: MediaTransportBridge,
    pub discord_ipc: DiscordIpcClient,
    pub window_modes: WindowModeController,
    pub video_binder: VideoSurfaceBinder,
    pub verified_shadow_binary: Option<PathBuf>,
    pub headless_mode: bool,
}

impl OsShellRuntime {
    pub fn new(
        channel: ReleaseChannel,
        startup_args: StartupArgs,
        verified_shadow_binary: Option<PathBuf>,
        headless_mode: bool,
    ) -> Self {
        Self {
            media_transport: MediaTransportBridge::new(channel, None, headless_mode),
            discord_ipc: DiscordIpcClient::new(headless_mode),
            window_modes: WindowModeController::new(
                startup_args.start_minimized,
                startup_args.start_mini_player,
            ),
            video_binder: VideoSurfaceBinder::new(),
            verified_shadow_binary,
            headless_mode,
        }
    }
}

impl AppState {
    /// Active Connect output device name (`Local` OS hostname or paired `Remote` peer name).
    pub fn active_connect_output_label(&self) -> &str {
        self.network.active_output_label()
    }

    /// Pushes current track metadata and playback state to OS SMTC/MPRIS2, Discord Rich Presence,
    /// Seaow Connect (`ConnectSessionState`), and any active Listen Together E2E (`AES-256-GCM`) room.
    pub fn sync_os_presence_and_media(&mut self) {
        let _ = self.network.record_local_player_state(&self.player, false);
        let _ = self
            .network
            .seal_together_transport(self.player.playing, self.player.position_secs);

        if let Some(track) = self.player.current_track() {
            let cover_url = Some(format!(
                "https://i.ytimg.com/vi/{}/hqdefault.jpg",
                track.id
            ));
            self.os_runtime
                .media_transport
                .publish(&MediaMetadataInput {
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    cover_url: cover_url.clone(),
                    position_secs: self.player.position_secs,
                    duration_secs: f64::from(track.duration_secs),
                    playing: self.player.playing,
                });

            let presence = DiscordPresenceInput {
                track_id: Some(track.id.clone()),
                title: track.title.clone(),
                artist: track.artist.clone(),
                album: Some(track.album.clone()),
                cover_url,
                position_secs: self.player.position_secs.max(0.0).round() as u32,
                duration_secs: track.duration_secs,
                paused: !self.player.playing,
                now_epoch_ms: current_epoch_ms(),
            };
            self.os_runtime.discord_ipc.sync_presence(
                self.settings.discord_presence,
                Some(&presence),
                &self.settings.discord_card,
            );
        } else {
            self.os_runtime.media_transport.stop();
            self.os_runtime.discord_ipc.sync_presence(
                self.settings.discord_presence,
                None,
                &self.settings.discord_card,
            );
        }
    }

    /// Recomputes whether the embedded `--wid` `libmpv` video surface should render (`vo=gpu` vs `vo=null`).
    pub fn sync_video_surface_binding(&mut self) {
        let track_has_clip = self
            .player
            .current_track()
            .is_some_and(|t| t.has_video_clip);
        let clip_active = !self.os_runtime.window_modes.mode.is_mini()
            && !self.os_runtime.window_modes.hidden_to_tray
            && self.player.media_mode == SanctuaryMediaMode::VideoClip
            && track_has_clip;

        let next_cfg = self.os_runtime.video_binder.set_clip_stage_active(clip_active);
        self.audio_engine.apply_video_surface(next_cfg);
    }

    /// Binds a resolved OS native window handle (`HWND` or X11 Window ID) to `VideoSurfaceBinder`.
    pub fn bind_native_window_handle(&mut self, wid: u64) {
        let next_cfg = self
            .os_runtime
            .video_binder
            .set_host_window_handle(Some(wid));
        self.audio_engine.apply_video_surface(next_cfg);
        self.sync_video_surface_binding();
    }

    /// Synchronizes OS autostart registration (`HKCU\...\Run` or `~/.config/autostart/*.desktop`).
    pub fn sync_autostart_registration(&self) {
        let _ = sync_os_autostart(
            self.banner.channel,
            self.settings.launch_at_startup,
            true,
            self.os_runtime.headless_mode,
        );
    }

    /// Applies pending OS SMTC / MPRIS2 transport commands (`Play`, `Pause`, `Toggle`, `Next`, `Previous`, `Seek`, `Stop`).
    pub fn drain_os_media_commands(&mut self) {
        let commands = self.os_runtime.media_transport.drain_commands();
        if commands.is_empty() {
            return;
        }
        for cmd in commands {
            match cmd {
                MediaTransportCommand::Play => {
                    self.player.playing = true;
                    self.audio_engine.set_playing(true);
                }
                MediaTransportCommand::Pause => {
                    self.player.playing = false;
                    self.audio_engine.set_playing(false);
                }
                MediaTransportCommand::Toggle => {
                    self.player.playing = !self.player.playing;
                    self.audio_engine.set_playing(self.player.playing);
                }
                MediaTransportCommand::Next => {
                    if self.player.advance_next(false) {
                        if let Some(t) = self.player.current_track() {
                            self.audio_engine
                                .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                            self.audio_engine.set_playing(self.player.playing);
                        }
                    }
                }
                MediaTransportCommand::Previous => {
                    if self.player.advance_prev() {
                        if let Some(t) = self.player.current_track() {
                            self.audio_engine
                                .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                            self.audio_engine.set_playing(self.player.playing);
                        }
                    }
                }
                MediaTransportCommand::Seek(secs) => {
                    let max = self
                        .player
                        .current_track()
                        .map(|t| f64::from(t.duration_secs))
                        .unwrap_or(0.0);
                    let clamped = secs.clamp(0.0, max);
                    self.player.position_secs = clamped;
                    self.audio_engine.seek(clamped);
                }
                MediaTransportCommand::Stop => {
                    self.player.playing = false;
                    self.player.position_secs = 0.0;
                    self.audio_engine.set_playing(false);
                    self.audio_engine.seek(0.0);
                }
            }
        }
        self.sync_video_surface_binding();
        self.sync_os_presence_and_media();
    }

    /// Evaluates `close_to_tray` policy and performs clean teardown when exiting.
    pub fn evaluate_window_close(&mut self, explicit_quit: bool) -> WindowCloseAction {
        let action = resolve_window_close_action(self.settings.close_to_tray, explicit_quit);
        match action {
            WindowCloseAction::HideToTray => {
                self.os_runtime.window_modes.hidden_to_tray = true;
                self.sync_video_surface_binding();
            }
            WindowCloseAction::ExitProcess => {
                let detached = self.os_runtime.video_binder.detach_to_headless_audio();
                self.audio_engine.apply_video_surface(detached);
                self.audio_engine.set_playing(false);
                self.os_runtime.media_transport.stop();
                self.os_runtime.discord_ipc.disconnect();
            }
        }
        action
    }

    /// Resolves an async `RemoteUpdateOutcome` into `UpdateStatus`.
    pub fn apply_remote_update_outcome(&mut self, outcome: RemoteUpdateOutcome) {
        self.update_status = match outcome {
            RemoteUpdateOutcome::UpToDate(version) => crate::state::UpdateStatus::UpToDate { version },
            RemoteUpdateOutcome::Available { version, url } => {
                crate::state::UpdateStatus::Available { version, url }
            }
            RemoteUpdateOutcome::OfflineVerified(version) => {
                crate::state::UpdateStatus::OfflineVerified { version }
            }
        };
    }

    /// Probes `Seaow/<channel>/bin` at startup for an existing Minisign-verified shadow update.
    pub fn detect_verified_shadow_binary(banner: &crate::storage::StorageBanner) -> Option<PathBuf> {
        verify_installed_shadow_binary_with_key(
            banner,
            env!("CARGO_PKG_VERSION"),
            SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
        )
    }

    /// Decrypts and applies an inbound Listen Together `AES-256-GCM` wire frame to `PlayerState`.
    pub fn receive_listen_together_frame(
        &mut self,
        wire_bytes: &[u8],
    ) -> Result<seaowcore::connect::TogetherMessage, seaowcore::connect::TogetherCryptoError> {
        use seaowcore::connect::TogetherMessagePayload;
        let msg = self.network.receive_together_wire_frame(wire_bytes)?;
        match &msg.payload {
            TogetherMessagePayload::Hello { .. } | TogetherMessagePayload::Here { .. } => {
                self.listen_together.peers_connected =
                    self.listen_together.peers_connected.saturating_add(1).max(2);
            }
            TogetherMessagePayload::Bye => {
                self.listen_together.peers_connected =
                    self.listen_together.peers_connected.saturating_sub(1).max(1);
            }
            TogetherMessagePayload::Transport { playing, position } => {
                self.player.playing = *playing;
                self.player.position_secs = position.max(0.0);
                self.audio_engine.seek(self.player.position_secs);
                self.audio_engine.set_playing(*playing);
            }
            TogetherMessagePayload::Seek { position } => {
                self.player.position_secs = position.max(0.0);
                self.audio_engine.seek(self.player.position_secs);
            }
            _ => {}
        }
        Ok(msg)
    }

    /// Applies an inbound Seaow Connect server frame and executes any accepted remote command.
    pub fn apply_connect_frame(
        &mut self,
        frame: seaowcore::connect::ConnectServerFrame,
    ) -> seaowcore::connect::ConnectFrameOutcome {
        use seaowcore::connect::{ConnectFrameOutcome, RemoteTransportCommand};
        let outcome = self.network.apply_connect_server_frame(frame);
        if let ConnectFrameOutcome::ExecuteCommand { ref command, .. } = outcome {
            match command {
                RemoteTransportCommand::Play | RemoteTransportCommand::Activate => {
                    self.player.playing = true;
                    self.audio_engine.set_playing(true);
                }
                RemoteTransportCommand::Pause { .. } => {
                    self.player.playing = false;
                    self.audio_engine.set_playing(false);
                }
                RemoteTransportCommand::Toggle => {
                    self.player.playing = !self.player.playing;
                    self.audio_engine.set_playing(self.player.playing);
                }
                RemoteTransportCommand::Seek { position_seconds } => {
                    let max = self
                        .player
                        .current_track()
                        .map(|t| f64::from(t.duration_secs))
                        .unwrap_or(0.0);
                    let clamped = position_seconds.clamp(0.0, max);
                    self.player.position_secs = clamped;
                    self.audio_engine.seek(clamped);
                }
                RemoteTransportCommand::SkipNext => {
                    let _ = self.player.advance_next(false);
                }
                RemoteTransportCommand::SkipPrev => {
                    let _ = self.player.advance_prev();
                }
                RemoteTransportCommand::SetVolume { volume_percent } => {
                    self.player.volume = (*volume_percent).min(100);
                    self.audio_engine
                        .set_volume(self.player.volume, self.player.muted);
                }
                _ => {}
            }
        }
        outcome
    }

    /// Stages and verifies candidate credentials through `AccountSessionGuard`, halting playback and
    /// purging `.seao` offline vaults automatically when switching accounts.
    #[cfg(test)]
    pub fn verify_and_sign_in_account<F>(
        &mut self,
        candidate: seaowcore::sync::CandidateCredentials,
        verifier: F,
    ) -> Result<seaowcore::sync::AccountCommitOutcome, seaowcore::sync::AccountGuardError>
    where
        F: FnOnce(
            &seaowcore::sync::StagedVerification,
        ) -> Result<seaowcore::sync::VerifiedAccountProfile, String>,
    {
        let outcome = self.network.verify_and_commit_account(candidate, verifier)?;
        self.apply_account_commit_effects(&outcome);
        Ok(outcome)
    }

    fn apply_account_commit_effects(&mut self, outcome: &seaowcore::sync::AccountCommitOutcome) {
        self.account_initials = self.network.account_initials();
        if outcome.halt_playback {
            self.player.playing = false;
            self.audio_engine.set_playing(false);
        }
        if outcome.purge_offline_vault {
            self.library.purge_offline();
            self.catalog_runtime.purge_offline_vault();
        }
        self.sync_os_presence_and_media();
    }

    /// Drains queued inbound Listen Together `AES-256-GCM` and Seaow Connect frames.
    pub fn drain_network_frames(&mut self) {
        while let Some(wire) = self.network.pop_inbound_together_frame() {
            let _ = self.receive_listen_together_frame(&wire);
        }
        while let Some(frame) = self.network.pop_inbound_connect_frame() {
            let _ = self.apply_connect_frame(frame);
        }
    }

    /// Consumes an optional one-time confined `account_bootstrap.json` inside `Seaow/<channel>/cache/`
    /// through `AccountSessionGuard` (`parse_innertube_account_menu` + atomic `identity.json` commit).
    pub fn hydrate_staged_account_bootstrap(&mut self) {
        let bootstrap_path = self.banner.cache_dir().join("account_bootstrap.json");
        if !self.banner.is_confined_path(&bootstrap_path) || !bootstrap_path.is_file() {
            return;
        }
        if let Ok(raw) = std::fs::read_to_string(&bootstrap_path) {
            let _ = std::fs::remove_file(&bootstrap_path);
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                let cookie = v
                    .get("cookieHeader")
                    .and_then(|c| c.as_str())
                    .unwrap_or_default()
                    .to_owned();
                let menu = v
                    .get("accountMenu")
                    .map(|m| m.to_string())
                    .unwrap_or_default();
                if let Ok(outcome) = self.network.verify_cookie_with_account_menu(cookie, &menu) {
                    self.apply_account_commit_effects(&outcome);
                }
            }
        }
    }

    /// Handles Stage 2 OS integration, Connect/Listen Together E2E, AccountGuard, audio DSP, and updater messages cleanly.
    pub(crate) fn apply_platform_or_settings_message(&mut self, message: &crate::state::Message) -> bool {
        use crate::state::Message;
        use seaowcore::audio::BANDS;

        match message {
            Message::StartListenTogetherRoom => {
                if let Ok((canonical_code, _wire)) = self.network.host_listen_together_room() {
                    self.listen_together.room_code = Some(canonical_code);
                    self.listen_together.peers_connected = 1;
                    self.listen_together.join_code_input.clear();
                }
            }
            Message::JoinListenTogetherInputChanged(raw) => {
                self.listen_together.join_code_input = raw.chars().take(24).collect();
            }
            Message::JoinListenTogetherRoom => {
                let candidate = self.listen_together.join_code_input.clone();
                if let Ok((canonical_code, _wire)) = self.network.join_listen_together_room(&candidate) {
                    self.listen_together.room_code = Some(canonical_code);
                    self.listen_together.peers_connected = 2;
                    self.listen_together.join_code_input.clear();
                }
            }
            Message::LeaveListenTogetherRoom => {
                let _ = self.network.leave_listen_together_room();
                self.listen_together.room_code = None;
                self.listen_together.peers_connected = 0;
            }
            Message::SelectConnectOutput(target_id) => {
                let _ = self.network.select_connect_output(target_id.as_deref());
                self.sync_os_presence_and_media();
            }
            Message::SignOutAccount => {
                if let Ok(outcome) = self.network.sign_out_account() {
                    self.account_initials = self.network.account_initials();
                    if outcome.halt_playback {
                        self.player.playing = false;
                        self.audio_engine.set_playing(false);
                    }
                    if outcome.purge_offline_vault {
                        self.library.purge_offline();
                        self.catalog_runtime.purge_offline_vault();
                    }
                    self.sync_os_presence_and_media();
                }
            }
            Message::ToggleMiniPlayer => {
                let (_, reopen_sanctuary) = self
                    .os_runtime
                    .window_modes
                    .toggle_mini_player(self.player.expanded_sanctuary);
                if self.os_runtime.window_modes.mode.is_mini() {
                    self.player.expanded_sanctuary = false;
                    self.settings_modal = None;
                    self.listen_together.popover_open = false;
                } else if reopen_sanctuary {
                    self.player.expanded_sanctuary = true;
                }
                self.sync_video_surface_binding();
            }
            Message::ToggleMiniAlwaysOnTop => {
                let _ = self.os_runtime.window_modes.toggle_mini_always_on_top();
            }
            Message::ToggleFloatingVideoStage => {
                let next_float = !self.os_runtime.video_binder.is_floating();
                let cfg = self.os_runtime.video_binder.set_floating_mode(next_float);
                self.audio_engine.apply_video_surface(cfg);
            }
            Message::BindNativeWindowHandle(wid) => {
                self.bind_native_window_handle(*wid);
            }
            Message::RestoreFromTray => {
                self.os_runtime.window_modes.hidden_to_tray = false;
                self.sync_video_surface_binding();
            }
            Message::QuitApplication => {
                let _ = self.evaluate_window_close(true);
            }
            Message::SetAudioQuality(q) => {
                self.settings.audio.quality = q.clone();
                self.settings.audio = self.settings.audio.clone().sanitized();
                self.audio_engine
                    .apply_audio_settings(self.settings.audio.clone());
                self.persist_settings();
            }
            Message::ToggleLoudnessNormalize(on) => {
                self.settings.audio.normalize = *on;
                self.audio_engine
                    .apply_audio_settings(self.settings.audio.clone());
                self.persist_settings();
            }
            Message::ToggleCrossfade(on) => {
                self.settings.audio.crossfade = *on;
                self.persist_settings();
            }
            Message::SetCrossfadeSeconds(secs) => {
                self.settings.audio.crossfade_seconds = (*secs).clamp(1, 12);
                self.persist_settings();
            }
            Message::SetEqBandGain(band_idx, gain_db) => {
                if self.settings.audio.bands.len() != BANDS.len() {
                    self.settings.audio.bands = vec![0.0; BANDS.len()];
                }
                if let Some(slot) = self.settings.audio.bands.get_mut(*band_idx) {
                    *slot = gain_db.clamp(-12.0, 12.0);
                }
                self.audio_engine
                    .apply_audio_settings(self.settings.audio.clone());
                self.persist_settings();
            }
            Message::ResetEqualizer => {
                self.settings.audio.bands = vec![0.0; BANDS.len()];
                self.audio_engine
                    .apply_audio_settings(self.settings.audio.clone());
                self.persist_settings();
            }
            Message::ToggleDiscordPresence(on) => {
                self.settings.discord_presence = *on;
                self.persist_settings();
                self.sync_os_presence_and_media();
            }
            Message::ToggleLastFmScrobbling(on) => {
                self.settings.lastfm_scrobbling = *on;
                self.persist_settings();
                if *on {
                    self.sync_scrobble_signature();
                }
            }
            Message::LastFmUsernameChanged(name) => {
                self.settings.lastfm_username = name.chars().take(64).collect();
                self.persist_settings();
            }
            Message::ToggleCloseToTray(on) => {
                self.settings.close_to_tray = *on;
                self.persist_settings();
            }
            Message::ToggleLaunchAtStartup(on) => {
                self.settings.launch_at_startup = *on;
                self.persist_settings();
                self.sync_autostart_registration();
            }
            Message::PurgeOfflineCache => {
                self.library.purge_offline();
                self.catalog_runtime.purge_offline_vault();
            }
            Message::CheckForUpdates => {
                self.update_status = crate::state::UpdateStatus::Checking;
            }
            Message::UpdateOutcomeResolved(outcome) => {
                self.apply_remote_update_outcome(outcome.clone());
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::platform::autostart::{StartupArgs, WindowCloseAction};
    use crate::platform::media_transport::{MediaTransportCommand, OsPlaybackStatus};
    use crate::platform::window_modes::{
        WindowMode, MINI_PLAYER_HEIGHT, MINI_PLAYER_WIDTH,
    };
    use crate::state::player::SanctuaryMediaMode;
    use crate::state::{AppState, Message};
    use crate::storage::{ReleaseChannel, StorageBanner};

    fn make_runtime_state(startup: StartupArgs) -> AppState {
        let root = std::env::temp_dir().join(format!(
            "seaow_os_runtime_test_{}_{}",
            std::process::id(),
            startup.start_minimized as u8
        ));
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        AppState::new_with_startup(banner, true, startup)
    }

    #[test]
    fn app_state_coordinates_mini_player_video_surface_wid_os_media_and_close_to_tray() {
        let mut state = make_runtime_state(StartupArgs::from_args(["--minimized"]));
        assert!(state.os_runtime.window_modes.hidden_to_tray);

        state.apply(Message::RestoreFromTray);
        assert!(!state.os_runtime.window_modes.hidden_to_tray);

        // Bind a native window handle and play a clip-capable track (`trk_silver_02`).
        state.apply(Message::BindNativeWindowHandle(0x00AA_5500));
        state.apply(Message::PlayTrackById("trk_silver_02".into()));
        assert_eq!(state.audio_engine.video_surface().vo, "null");
        assert_eq!(
            state.os_runtime.media_transport.playback_status(),
            OsPlaybackStatus::Playing
        );
        assert!(state.os_runtime.discord_ipc.last_activity_fingerprint().is_some());

        // Switching Song -> Clip promotes audio_engine to vo=gpu + wid=0x00AA_5500.
        state.apply(Message::SelectSanctuaryMediaMode(SanctuaryMediaMode::VideoClip));
        assert_eq!(state.audio_engine.video_surface().vo, "gpu");
        assert_eq!(state.audio_engine.video_surface().wid, Some(0x00AA_5500));

        // Toggling into 372x128 Mini-Player detaches video surface back to vo=null and pins on top.
        state.apply(Message::SetExpandedSanctuary(true));
        state.apply(Message::ToggleMiniPlayer);
        assert_eq!(
            state.os_runtime.window_modes.mode,
            WindowMode::MiniPlayer {
                always_on_top: true
            }
        );
        assert_eq!(state.os_runtime.window_modes.mode.geometry().width, MINI_PLAYER_WIDTH);
        assert_eq!(state.os_runtime.window_modes.mode.geometry().height, MINI_PLAYER_HEIGHT);
        assert_eq!(state.audio_engine.video_surface().vo, "null");

        // Restoring from Mini-Player re-enters Expanded Sanctuary and re-attaches --wid video output.
        state.apply(Message::ToggleMiniPlayer);
        assert_eq!(state.os_runtime.window_modes.mode, WindowMode::Standard);
        assert!(state.player.expanded_sanctuary);
        assert_eq!(state.audio_engine.video_surface().vo, "gpu");

        // Inject OS MPRIS/SMTC Seek and Pause commands and verify deterministic execution.
        state
            .os_runtime
            .media_transport
            .inject_command(MediaTransportCommand::Seek(33.5));
        state
            .os_runtime
            .media_transport
            .inject_command(MediaTransportCommand::Pause);
        state.drain_os_media_commands();
        assert!((state.player.position_secs - 33.5).abs() < 1e-6);
        assert!(!state.player.playing);

        // close_to_tray intercepts close without exiting; explicit quit exits cleanly.
        assert_eq!(state.evaluate_window_close(false), WindowCloseAction::HideToTray);
        assert!(state.os_runtime.window_modes.hidden_to_tray);
        assert_eq!(state.evaluate_window_close(true), WindowCloseAction::ExitProcess);
    }
}
