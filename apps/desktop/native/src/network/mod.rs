//! Native single-process network & identity runtime (`NativeNetworkRuntime`) bridging `seaowdesktop`
//! to `seaowcore::connect` (Listen Together `AES-256-GCM` + `PBKDF2-SHA256` 210,000-iteration E2E
//! rooms, monotonic anti-replay `seq`, and Seaow Connect active device routing) and
//! `seaowcore::sync::AccountSessionGuard` (atomic staged account verification and `.seao` purge).

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use seaowcore::connect::{
    derive_from_short_room_code, generate_random_token, generate_short_room_code,
    is_valid_connect_id, sanitize_device_name, ActiveOutputTarget, ConnectClientFrame,
    ConnectFrameOutcome, ConnectProtocolError, ConnectRepeatMode, ConnectServerFrame,
    ConnectSessionState, ConnectShuffleMode, ConnectTrack, DeviceDescriptor, DevicePlatform,
    PlaybackSnapshot, RemoteTransportCommand, TogetherCryptoError, TogetherEnvelope,
    TogetherMessage, TogetherMessagePayload, TogetherRoomSession, TogetherSenderRole,
};
use seaowcore::library::fs_secure;
use seaowcore::sync::{
    purge_offline_seao_files, AccountCommitOutcome, AccountGuardError, AccountSessionGuard,
    CandidateCredentials, PersistedAccountIdentity, SignOutOutcome, StagedVerification,
    VerifiedAccountProfile,
};

use crate::state::player::{PlayerState, RepeatMode};
use crate::storage::StorageBanner;

/// Active Listen Together E2E (`AES-256-GCM`) encrypted room state held in memory.
#[derive(Debug, Clone)]
pub struct ActiveTogetherRoom {
    pub canonical_code: String,
    pub relay_server: String,
    pub session: TogetherRoomSession,
    pub last_outbound_frame: Vec<u8>,
}

/// Unified native network & account guard coordinator confined inside `Seaow/<channel>`.
pub struct NativeNetworkRuntime {
    connect: ConnectSessionState,
    together_room: Option<ActiveTogetherRoom>,
    local_member_id: String,
    account_guard: AccountSessionGuard,
    offline_dir: PathBuf,
    last_connect_frame: Option<ConnectClientFrame>,
    inbound_together_queue: VecDeque<Vec<u8>>,
    inbound_connect_queue: VecDeque<ConnectServerFrame>,
}

fn current_device_platform() -> DevicePlatform {
    #[cfg(target_os = "windows")]
    {
        DevicePlatform::Windows
    }
    #[cfg(target_os = "linux")]
    {
        DevicePlatform::Linux
    }
    #[cfg(target_os = "macos")]
    {
        DevicePlatform::Macos
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        DevicePlatform::Web
    }
}

fn load_or_create_device_id(banner: &StorageBanner) -> String {
    let id_path = banner.config_dir.join("device_id.txt");
    if let Ok(existing) = fs::read_to_string(&id_path) {
        let trimmed = existing.trim();
        if is_valid_connect_id(trimmed) {
            return trimmed.to_owned();
        }
    }
    let generated = generate_random_token(12)
        .map(|tok| format!("desk_{tok}"))
        .unwrap_or_else(|_| "desk_seaow_native".to_owned());
    if banner.is_confined_path(&id_path) {
        if let Some(parent) = id_path.parent() {
            let _ = fs_secure::ensure_private_dir(parent);
        }
        let _ = fs_secure::write_private_atomic(&id_path, generated.as_bytes());
    }
    generated
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn compute_initials(display_name: &str) -> String {
    let mut out = String::new();
    for word in display_name.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            if out.chars().count() >= 2 {
                break;
            }
        }
    }
    if out.is_empty() {
        "AC".into()
    } else {
        out.chars().take(2).collect()
    }
}

impl NativeNetworkRuntime {
    /// Initializes `ConnectSessionState`, `AccountSessionGuard`, and member identity inside `banner`.
    pub fn new(banner: &StorageBanner, raw_os_hostname: &str) -> Self {
        let device_id = load_or_create_device_id(banner);
        let clean_host = {
            let s = sanitize_device_name(raw_os_hostname);
            if s.is_empty() {
                "Desktop".to_owned()
            } else {
                s
            }
        };
        let platform = current_device_platform();
        let connect = ConnectSessionState::new(device_id.clone(), &clean_host, platform)
            .unwrap_or_else(|_| {
                ConnectSessionState::new("desk_seaow_native".into(), "Desktop", platform)
                    .expect("static fallback ConnectSessionState is valid")
            });

        let local_member_id = generate_random_token(12)
            .map(|t| format!("mbr_{t}"))
            .unwrap_or_else(|_| device_id);

        let account_guard = AccountSessionGuard::open(&banner.config_dir)
            .unwrap_or_else(|_| AccountSessionGuard::in_memory());

        Self {
            connect,
            together_room: None,
            local_member_id,
            account_guard,
            offline_dir: banner.offline_dir(),
            last_connect_frame: None,
            inbound_together_queue: VecDeque::new(),
            inbound_connect_queue: VecDeque::new(),
        }
    }

    pub fn pop_inbound_together_frame(&mut self) -> Option<Vec<u8>> {
        self.inbound_together_queue.pop_front()
    }

    pub fn pop_inbound_connect_frame(&mut self) -> Option<ConnectServerFrame> {
        self.inbound_connect_queue.pop_front()
    }

    /// Sanitized local device hostname (`<= 64` chars, zero C0/C1/DEL/bidi controls).
    pub fn local_device_name(&self) -> &str {
        self.connect.local_device_name()
    }

    pub fn local_device_id(&self) -> &str {
        self.connect.local_device_id()
    }

    /// Label rendered inside the `PlayerBar` and `Sanctuary` `● <Output>` Connect pill.
    pub fn active_output_label(&self) -> &str {
        match self.connect.active_output() {
            ActiveOutputTarget::Local => self.connect.local_device_name(),
            ActiveOutputTarget::Remote { name, .. } => name.as_str(),
        }
    }

    pub fn active_output(&self) -> &ActiveOutputTarget {
        self.connect.active_output()
    }

    pub fn paired_peers(&self) -> Vec<&DeviceDescriptor> {
        self.connect.peers().values().collect()
    }

    pub fn active_together_room(&self) -> Option<&ActiveTogetherRoom> {
        self.together_room.as_ref()
    }

    pub fn active_account(&self) -> Option<PersistedAccountIdentity> {
        self.account_guard.active_identity()
    }

    pub fn account_session_epoch(&self) -> u64 {
        self.account_guard.session_epoch()
    }

    pub fn account_initials(&self) -> String {
        self.active_account()
            .map(|id| compute_initials(&id.display_name))
            .unwrap_or_else(|| "AC".into())
    }

    /// Hosts a new Listen Together room: generates a 9-char code, stretches it via `210,000`
    /// `PBKDF2-HMAC-SHA256` iterations, initializes `TogetherRoomSession` as `Leader`, and seals an
    /// authenticated `AES-256-GCM` `Hello` wire frame.
    pub fn host_listen_together_room(&mut self) -> Result<(String, Vec<u8>), TogetherCryptoError> {
        let short_code = generate_short_room_code()?;
        self.open_together_room_with_code(&short_code, TogetherSenderRole::Leader)
    }

    /// Joins an existing Listen Together room by stretching `raw_code` via `210,000`
    /// `PBKDF2-HMAC-SHA256` iterations and sealing an `AES-256-GCM` `Hello` wire frame as `Peer`.
    pub fn join_listen_together_room(
        &mut self,
        raw_code: &str,
    ) -> Result<(String, Vec<u8>), TogetherCryptoError> {
        self.open_together_room_with_code(raw_code, TogetherSenderRole::Peer)
    }

    fn open_together_room_with_code(
        &mut self,
        raw_code: &str,
        role: TogetherSenderRole,
    ) -> Result<(String, Vec<u8>), TogetherCryptoError> {
        let derived = derive_from_short_room_code(raw_code, None, false)?;
        let mut session = TogetherRoomSession::new(
            derived.room_id,
            derived.room_key,
            self.local_member_id.clone(),
            role,
        )?;
        let hello = session.seal_message(TogetherMessagePayload::Hello {
            name: self.connect.local_device_name().to_owned(),
        })?;
        let wire = hello.to_wire_bytes()?;
        let canonical = derived.canonical_code.clone();
        let relay = derived.relay_server.clone();
        log::info!("Listen Together E2E room {canonical} active on {relay}");
        self.together_room = Some(ActiveTogetherRoom {
            canonical_code: derived.canonical_code,
            relay_server: derived.relay_server,
            session,
            last_outbound_frame: wire.clone(),
        });
        Ok((canonical, wire))
    }

    /// Leaves the active Listen Together room, sealing an authenticated `AES-256-GCM` `Bye` frame.
    pub fn leave_listen_together_room(&mut self) -> Option<Vec<u8>> {
        let mut room = self.together_room.take()?;
        room.session
            .seal_message(TogetherMessagePayload::Bye)
            .and_then(|env| env.to_wire_bytes())
            .ok()
    }

    /// Encrypts a Listen Together `Transport` update into a binary `STG2` `AES-256-GCM` wire frame.
    pub fn seal_together_transport(
        &mut self,
        playing: bool,
        position_secs: f64,
    ) -> Result<Option<Vec<u8>>, TogetherCryptoError> {
        let Some(room) = self.together_room.as_mut() else {
            return Ok(None);
        };
        let env = room.session.seal_message(TogetherMessagePayload::Transport {
            playing,
            position: if position_secs.is_finite() {
                position_secs.max(0.0)
            } else {
                0.0
            },
        })?;
        let wire = env.to_wire_bytes()?;
        room.last_outbound_frame = wire.clone();
        Ok(Some(wire))
    }

    /// Decrypts and authenticates an inbound `STG2` `AES-256-GCM` wire frame, enforcing room-bound
    /// AAD and monotonic `ReplayWindow` anti-replay `seq`.
    pub fn receive_together_wire_frame(
        &mut self,
        wire_bytes: &[u8],
    ) -> Result<TogetherMessage, TogetherCryptoError> {
        let room = self.together_room.as_mut().ok_or(
            TogetherCryptoError::InvalidKeyMaterial("no active Listen Together room"),
        )?;
        let envelope = TogetherEnvelope::from_wire_bytes(wire_bytes)?;
        room.session.open_message(&envelope)
    }

    /// Records a local `PlayerState` change into `ConnectSessionState` with a monotonic timestamp.
    pub fn record_local_player_state(
        &mut self,
        player: &PlayerState,
        claim_active: bool,
    ) -> ConnectClientFrame {
        let snapshot = build_playback_snapshot(player, self.active_output_label());
        let frame = self
            .connect
            .record_local_action(snapshot, claim_active, now_epoch_ms());
        self.last_connect_frame = Some(frame.clone());
        frame
    }

    /// Applies an inbound `ConnectServerFrame` (`Welcome`, `DevicesUpdated`, `Command`, etc.).
    pub fn apply_connect_server_frame(&mut self, frame: ConnectServerFrame) -> ConnectFrameOutcome {
        self.connect.apply_server_frame(frame)
    }

    /// Switches Seaow Connect active output to `Local` (`None`) or an online paired peer device.
    pub fn select_connect_output(
        &mut self,
        target_device_id: Option<&str>,
    ) -> Result<ActiveOutputTarget, ConnectProtocolError> {
        let ts = now_epoch_ms();
        match target_device_id {
            None => {
                self.connect.switch_output_to_local(ts);
                Ok(ActiveOutputTarget::Local)
            }
            Some(device_id) => {
                let target = self.connect.switch_output_to_remote(device_id, ts)?;
                if matches!(target, ActiveOutputTarget::Remote { .. }) {
                    if let Ok(cmd_frame) = self
                        .connect
                        .build_remote_command(device_id, RemoteTransportCommand::Activate)
                    {
                        self.last_connect_frame = Some(cmd_frame);
                    }
                }
                Ok(target)
            }
        }
    }

    /// Stages candidate credentials in memory and commits atomically to `Seaow/<channel>/identity.json`
    /// only after `verifier` succeeds; purges `.seao` offline files on account switch.
    pub fn verify_and_commit_account<F>(
        &self,
        candidate: CandidateCredentials,
        verifier: F,
    ) -> Result<AccountCommitOutcome, AccountGuardError>
    where
        F: FnOnce(&StagedVerification) -> Result<VerifiedAccountProfile, String>,
    {
        let outcome = self.account_guard.verify_and_commit(candidate, verifier)?;
        if outcome.purge_offline_vault {
            let _ = purge_offline_seao_files(&self.offline_dir);
        }
        Ok(outcome)
    }

    /// Verifies a candidate cookie header against an InnerTube `account_menu` JSON payload and commits.
    pub fn verify_cookie_with_account_menu(
        &self,
        cookie_header: String,
        account_menu_json: &str,
    ) -> Result<AccountCommitOutcome, AccountGuardError> {
        let parsed: serde_json::Value = serde_json::from_str(account_menu_json)
            .map_err(|e| AccountGuardError::VerificationFailed(e.to_string()))?;
        let candidate = CandidateCredentials {
            cookie_header,
            sapisid: None,
            authuser: "0".into(),
            page_id: None,
            cookie_scope_version: 2,
        };
        self.verify_and_commit_account(candidate, |staged| {
            seaowcore::sync::parse_innertube_account_menu(
                &parsed,
                staged.authuser(),
                staged.page_id(),
            )
            .map_err(|e| e.to_string())
        })
    }

    /// Signs out atomically via `AccountSessionGuard`, rotating `session_epoch`, removing
    /// `identity.json`, and purging `.seao` offline files.
    pub fn sign_out_account(&self) -> Result<SignOutOutcome, AccountGuardError> {
        let outcome = self.account_guard.sign_out()?;
        if outcome.purge_offline_vault {
            let _ = purge_offline_seao_files(&self.offline_dir);
        }
        Ok(outcome)
    }
}

fn build_playback_snapshot(player: &PlayerState, output_name: &str) -> PlaybackSnapshot {
    let queue: Vec<ConnectTrack> = player
        .queue
        .iter()
        .take(25)
        .map(|t| ConnectTrack {
            id: t.id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            cover: None,
            duration: t.duration_secs,
            hue: t.hue,
        })
        .collect();
    let (track_id, title, artist, album, hue, duration) =
        if let Some(cur) = player.current_track() {
            (
                Some(cur.id.clone()),
                cur.title.clone(),
                cur.artist.clone(),
                cur.album.clone(),
                cur.hue,
                f64::from(cur.duration_secs),
            )
        } else {
            (None, String::new(), String::new(), String::new(), 0, 0.0)
        };
    let repeat = match player.repeat {
        RepeatMode::Off => ConnectRepeatMode::Off,
        RepeatMode::All => ConnectRepeatMode::All,
        RepeatMode::One => ConnectRepeatMode::One,
    };
    let shuffle_mode = if player.shuffle {
        ConnectShuffleMode::Shuffle
    } else {
        ConnectShuffleMode::Off
    };
    PlaybackSnapshot {
        track_id,
        title,
        artist,
        album,
        cover: None,
        hue,
        playing: player.playing,
        position: player.position_secs,
        duration,
        volume: player.effective_volume(),
        shuffle_mode,
        repeat,
        output_name: output_name.to_owned(),
        queue,
        queue_index: player.current_index,
        priority_count: 0,
        updated_at: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppState, Message};
    use crate::storage::ReleaseChannel;
    use seaowcore::sync::{AccountTransitionKind, SubscriptionPlan};

    fn sandboxed_app(tag: &str) -> (PathBuf, AppState) {
        let root = std::env::temp_dir().join(format!(
            "seaow_net_stage2b_{tag}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        banner.ensure_directories().unwrap();
        let state = AppState::new(banner, true);
        (root, state)
    }

    #[test]
    fn desktop_listen_together_encrypts_decrypts_aes_256_gcm_frames_and_blocks_replayed_seq() {
        let (root_a, mut leader) = sandboxed_app("leader");
        let (root_b, mut peer) = sandboxed_app("peer");

        leader.apply(Message::StartListenTogetherRoom);
        let room_code = leader
            .listen_together
            .room_code
            .clone()
            .expect("PBKDF2 room code should be generated");
        assert_eq!(room_code.len(), 10);
        assert_eq!(&room_code[4..5], "-");

        let leader_hello = leader
            .network
            .active_together_room()
            .unwrap()
            .last_outbound_frame
            .clone();

        // Peer joins using unformatted lowercase input of the exact same room code.
        peer.apply(Message::JoinListenTogetherInputChanged(
            room_code.to_ascii_lowercase().replace('-', " "),
        ));
        peer.apply(Message::JoinListenTogetherRoom);
        assert_eq!(
            peer.listen_together.room_code.as_deref(),
            Some(room_code.as_str())
        );

        // Peer authenticates Leader's initial Hello frame (seq = 1).
        let msg1 = peer
            .network
            .receive_together_wire_frame(&leader_hello)
            .expect("authentic AES-256-GCM Hello frame should decrypt");
        assert_eq!(msg1.seq, 1);

        // Replaying seq = 1 must be rejected by Peer's ReplayWindow!
        assert!(matches!(
            peer.network.receive_together_wire_frame(&leader_hello),
            Err(TogetherCryptoError::InvalidSequence { seq: 1, .. })
        ));

        // Leader seals a real Transport frame (seq = 2); tampered ciphertext fails AEAD, intact passes.
        let transport_wire = leader
            .network
            .seal_together_transport(true, 74.25)
            .unwrap()
            .unwrap();
        let mut tampered = transport_wire.clone();
        let last_idx = tampered.len() - 1;
        tampered[last_idx] ^= 0x80;
        assert_eq!(
            peer.network.receive_together_wire_frame(&tampered),
            Err(TogetherCryptoError::AuthenticationFailed)
        );

        // Failed AEAD must not poison seq = 2; authentic frame still succeeds and synchronizes Peer.
        peer.receive_listen_together_frame(&transport_wire)
            .expect("authentic seq=2 transport frame should apply");
        assert!(peer.player.playing);
        assert!((peer.player.position_secs - 74.25).abs() < 1e-6);

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn desktop_connect_session_sanitizes_peer_names_and_switches_active_output_target() {
        let (root, mut state) = sandboxed_app("connect");
        assert_eq!(state.network.active_output(), &ActiveOutputTarget::Local);

        let outcome = state.apply_connect_frame(ConnectServerFrame::Welcome {
            device_id: state.network.local_device_id().to_owned(),
            active_device_id: None,
            devices: vec![DeviceDescriptor {
                device_id: "dev_living_room_01".into(),
                device_name: "  Salon\u{202E}\u{0007} Hi-Fi  ".into(),
                platform: DevicePlatform::Linux,
                online: true,
                created_at: Some(1_000),
                last_seen_at: Some(1_000),
                playback: None,
            }],
            server_time: 1_500,
        });
        assert!(matches!(outcome, ConnectFrameOutcome::DevicesSynced { .. }));
        assert_eq!(state.network.paired_peers().len(), 1);
        assert_eq!(state.network.paired_peers()[0].device_name, "Salon Hi-Fi");

        state.apply(Message::SelectConnectOutput(Some(
            "dev_living_room_01".into(),
        )));
        assert_eq!(
            state.network.active_output(),
            &ActiveOutputTarget::Remote {
                device_id: "dev_living_room_01".into(),
                name: "Salon Hi-Fi".into(),
            }
        );
        assert_eq!(state.active_connect_output_label(), "Salon Hi-Fi");

        // Remote command execution updates local transport deterministically.
        state.apply_connect_frame(ConnectServerFrame::Command {
            from_device_id: "dev_living_room_01".into(),
            command: RemoteTransportCommand::Seek {
                position_seconds: 58.0,
            },
            ts: u64::MAX - 1,
        });
        assert!((state.player.position_secs - 58.0).abs() < 1e-6);

        state.apply(Message::SelectConnectOutput(None));
        assert_eq!(state.network.active_output(), &ActiveOutputTarget::Local);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn account_guard_stages_atomically_preserves_vault_on_refresh_and_purges_seao_on_switch() {
        let (root, mut state) = sandboxed_app("account_guard");

        // 1. Initial sign-in for Account A commits identity.json (0600) under Seaow/<channel>.
        let cand_a = CandidateCredentials {
            cookie_header: "SAPISID=sap_alpha_123; SID=sid_alpha".into(),
            sapisid: None,
            authuser: "0".into(),
            page_id: None,
            cookie_scope_version: 2,
        };
        let out_a = state
            .verify_and_sign_in_account(cand_a.clone(), |_staged| {
                Ok(VerifiedAccountProfile {
                    account_id: "acct_alpha".into(),
                    display_name: "Aurelien Closson".into(),
                    avatar_url: Some("https://lh3.googleusercontent.com/avatar_a".into()),
                    channel_id: Some("UC_alpha".into()),
                    plan: SubscriptionPlan::Premium,
                })
            })
            .unwrap();
        assert_eq!(out_a.transition, AccountTransitionKind::InitialSignIn);
        assert!(!out_a.purge_offline_vault);
        assert_eq!(state.account_initials, "AC");
        assert!(state.banner.config_dir.join("identity.json").is_file());

        // Seal an encrypted .seao v2 track inside Seaow/<channel>/offline.
        state.apply(Message::ToggleOfflineDownload("trk_silver_02".into()));
        let seao_path = state.banner.offline_dir().join("trk_silver_02.seao");
        assert!(seao_path.is_file());

        // 2. Failed candidate verification rolls back atomically without purging .seao or identity.json.
        let bad_cand = CandidateCredentials {
            cookie_header: "SAPISID=sap_broken; SID=sid_broken".into(),
            sapisid: None,
            authuser: "0".into(),
            page_id: None,
            cookie_scope_version: 2,
        };
        assert!(state
            .verify_and_sign_in_account(bad_cand, |_| Err("upstream 401".into()))
            .is_err());
        assert_eq!(
            state.network.active_account().unwrap().account_id,
            "acct_alpha"
        );
        assert!(seao_path.is_file());

        // 3. Same-account credential refresh preserves the .seao offline vault.
        let refresh = state
            .verify_and_sign_in_account(cand_a, |_| {
                Ok(VerifiedAccountProfile {
                    account_id: "acct_alpha".into(),
                    display_name: "Aurelien Closson".into(),
                    avatar_url: None,
                    channel_id: None,
                    plan: SubscriptionPlan::Premium,
                })
            })
            .unwrap();
        assert_eq!(refresh.transition, AccountTransitionKind::SameAccountRefresh);
        assert!(!refresh.purge_offline_vault);
        assert!(seao_path.is_file());

        // 4. Switching to Account B rotates session_epoch, halts playback, and purges .seao files!
        state.apply(Message::PlayTrackById("trk_silver_02".into()));
        assert!(state.player.playing);

        let cand_b = CandidateCredentials {
            cookie_header: "SAPISID=sap_beta_999; SID=sid_beta".into(),
            sapisid: None,
            authuser: "1".into(),
            page_id: None,
            cookie_scope_version: 2,
        };
        let switched = state
            .verify_and_sign_in_account(cand_b, |_| {
                Ok(VerifiedAccountProfile {
                    account_id: "acct_beta".into(),
                    display_name: "Nova Studio".into(),
                    avatar_url: None,
                    channel_id: None,
                    plan: SubscriptionPlan::Premium,
                })
            })
            .unwrap();
        assert!(switched.purge_offline_vault);
        assert_eq!(state.account_initials, "NS");
        assert!(!state.player.playing, "account switch must halt active playback");
        assert!(state.library.downloaded_ids.is_empty());
        assert!(!seao_path.exists(), ".seao offline file must be purged on account switch");

        // 5. Explicit sign-out removes identity.json and increments session_epoch.
        let epoch_before = state.network.account_session_epoch();
        state.apply(Message::SignOutAccount);
        assert!(state.network.active_account().is_none());
        assert!(state.network.account_session_epoch() > epoch_before);
        assert!(!state.banner.config_dir.join("identity.json").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
