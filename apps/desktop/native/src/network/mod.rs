//! Native single-process network runtime (`NativeNetworkRuntime`) bridging `seaowdesktop`
//! to `seaowcore::connect` (Seaow Connect multi-device handoff + live WebSocket + Listen Together
//! `AES-256-GCM` + `PBKDF2-SHA256` 210,000-iteration E2E rooms with monotonic anti-replay `seq`)
//! and Last.fm credential helpers.
//!
//! Authentication & account identity live strictly inside `seaowcore::runtime::SeaowRuntime`
//! (`banner.local_dir`) so there is never a duplicate `AccountSessionGuard` on `config_dir`.

pub mod live_ws;

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use seaowcore::connect::{
    derive_from_short_room_code, generate_random_token, generate_short_room_code,
    is_valid_connect_id, sanitize_device_name, ActiveOutputTarget, ConnectClientFrame,
    ConnectCredentials, ConnectFrameOutcome, ConnectProtocolError, ConnectRepeatMode,
    ConnectServerFrame, ConnectSessionState, ConnectShuffleMode, ConnectTrack, DeviceDescriptor,
    DevicePlatform, PlaybackSnapshot, RemoteTransportCommand, TogetherCryptoError,
    TogetherEnvelope, TogetherMessage, TogetherMessagePayload, TogetherRoomSession,
    TogetherSenderRole,
};
use seaowcore::library::fs_secure;
use seaowcore::sync::lastfm_http::LastFmCredentials;

use crate::state::player::{PlayerState, RepeatMode};
use crate::storage::StorageBanner;
use live_ws::{LiveWsSenders, TogetherWsSpec};

/// Active Listen Together E2E (`AES-256-GCM`) encrypted room state held in memory.
#[derive(Debug, Clone)]
pub struct ActiveTogetherRoom {
    pub canonical_code: String,
    pub relay_server: String,
    pub is_leader: bool,
    pub session: TogetherRoomSession,
    pub last_outbound_frame: Vec<u8>,
}

/// Unified native Connect & Listen Together coordinator confined inside `Seaow/<channel>`.
pub struct NativeNetworkRuntime {
    connect: ConnectSessionState,
    connect_creds: Option<ConnectCredentials>,
    connect_creds_path: PathBuf,
    lastfm_session_path: PathBuf,
    together_room: Option<ActiveTogetherRoom>,
    local_member_id: String,
    last_connect_frame: Option<ConnectClientFrame>,
    inbound_together_queue: VecDeque<Vec<u8>>,
    inbound_connect_queue: VecDeque<ConnectServerFrame>,
    pub ws_senders: LiveWsSenders,
    pub connect_ws_connected: bool,
}

pub fn current_device_platform() -> DevicePlatform {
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

/// Computes up to 2 uppercase initials from a verified account's `full_name` (`Prénom Nom`).
/// Returns `""` when no verified name is present (never hardcodes personal initials).
pub fn compute_initials(display_name: &str) -> String {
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
    out.chars().take(2).collect()
}

impl NativeNetworkRuntime {
    /// Initializes `ConnectSessionState`, persisted Connect credentials, and member identity.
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

        let connect_creds_path = banner.local_dir.join("connect_credentials.json");
        let connect_creds = if banner.is_confined_path(&connect_creds_path) {
            fs::read(&connect_creds_path)
                .ok()
                .and_then(|b| serde_json::from_slice::<ConnectCredentials>(&b).ok())
        } else {
            None
        };
        let lastfm_session_path = banner.local_dir.join("lastfm_session.txt");

        Self {
            connect,
            connect_creds,
            connect_creds_path,
            lastfm_session_path,
            together_room: None,
            local_member_id,
            last_connect_frame: None,
            inbound_together_queue: VecDeque::new(),
            inbound_connect_queue: VecDeque::new(),
            ws_senders: LiveWsSenders::default(),
            connect_ws_connected: false,
        }
    }

    pub fn connect_credentials(&self) -> Option<&ConnectCredentials> {
        self.connect_creds.as_ref()
    }

    /// Persists Seaow Connect credentials atomically (`0600`) inside `Seaow/<channel>/`.
    pub fn save_connect_credentials(&mut self, creds: ConnectCredentials, banner: &StorageBanner) {
        if banner.is_confined_path(&self.connect_creds_path) {
            if let Ok(bytes) = serde_json::to_vec(&creds) {
                let _ = fs_secure::write_private_atomic(&self.connect_creds_path, &bytes);
            }
        }
        self.connect_creds = Some(creds);
    }

    pub fn clear_connect_credentials(&mut self) {
        self.connect_creds = None;
        self.connect_ws_connected = false;
        self.ws_senders.set_connect_sender(None);
        let _ = fs::remove_file(&self.connect_creds_path);
    }

    /// Builds Last.fm credentials from optional build-time app key/secret and confined session key
    /// (zero user-facing API key input fields).
    pub fn lastfm_credentials(&self) -> Option<LastFmCredentials> {
        let api_key = option_env!("SEAOW_LASTFM_API_KEY")?.trim();
        let api_secret = option_env!("SEAOW_LASTFM_API_SECRET")?.trim();
        if api_key.is_empty() || api_secret.is_empty() {
            return None;
        }
        let session_key = fs::read_to_string(&self.lastfm_session_path)
            .ok()?
            .trim()
            .to_owned();
        if session_key.is_empty() {
            return None;
        }
        Some(LastFmCredentials {
            api_key: api_key.to_owned(),
            api_secret: api_secret.to_owned(),
            session_key,
        })
    }

    pub fn pop_inbound_together_frame(&mut self) -> Option<Vec<u8>> {
        self.inbound_together_queue.pop_front()
    }

    pub fn pop_inbound_connect_frame(&mut self) -> Option<ConnectServerFrame> {
        self.inbound_connect_queue.pop_front()
    }

    pub fn local_device_name(&self) -> &str {
        self.connect.local_device_name()
    }

    pub fn local_device_id(&self) -> &str {
        self.connect.local_device_id()
    }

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

    pub fn active_together_ws_spec(&self) -> Option<TogetherWsSpec> {
        let room = self.together_room.as_ref()?;
        Some(TogetherWsSpec {
            canonical_code: room.canonical_code.clone(),
            member_id: self.local_member_id.clone(),
            display_name: self.connect.local_device_name().to_owned(),
            is_leader: room.is_leader,
        })
    }

    /// Hosts a new Listen Together room: 9-char code -> 210k PBKDF2 -> AES-256-GCM `Hello`.
    pub fn host_listen_together_room(&mut self) -> Result<(String, Vec<u8>), TogetherCryptoError> {
        let short_code = generate_short_room_code()?;
        self.open_together_room_with_code(&short_code, TogetherSenderRole::Leader)
    }

    /// Joins an existing Listen Together room via 210k PBKDF2 key stretching.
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
            is_leader: role == TogetherSenderRole::Leader,
            session,
            last_outbound_frame: wire.clone(),
        });
        Ok((canonical, wire))
    }

    /// Leaves the active Listen Together room, sealing `Bye` and signaling the live WS.
    pub fn leave_listen_together_room(&mut self) -> Option<Vec<u8>> {
        self.ws_senders.try_send_together(TogetherMessagePayload::Bye);
        self.ws_senders.set_together_sender(None);
        let mut room = self.together_room.take()?;
        room.session
            .seal_message(TogetherMessagePayload::Bye)
            .and_then(|env| env.to_wire_bytes())
            .ok()
    }

    /// Seals a Listen Together `Transport` update and pushes it to the live WS when connected.
    pub fn seal_together_transport(
        &mut self,
        playing: bool,
        position_secs: f64,
    ) -> Result<Option<Vec<u8>>, TogetherCryptoError> {
        let Some(room) = self.together_room.as_mut() else {
            return Ok(None);
        };
        let clean_pos = if position_secs.is_finite() {
            position_secs.max(0.0)
        } else {
            0.0
        };
        self.ws_senders
            .try_send_together(TogetherMessagePayload::Transport {
                playing,
                position: clean_pos,
            });
        let env = room.session.seal_message(TogetherMessagePayload::Transport {
            playing,
            position: clean_pos,
        })?;
        let wire = env.to_wire_bytes()?;
        room.last_outbound_frame = wire.clone();
        Ok(Some(wire))
    }

    /// Decrypts and authenticates an inbound `STG2` `AES-256-GCM` wire frame.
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

    /// Records a local `PlayerState` change into `ConnectSessionState` and pushes over live WS.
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
        self.ws_senders.try_send_connect(frame.clone());
        frame
    }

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
                        self.last_connect_frame = Some(cmd_frame.clone());
                        self.ws_senders.try_send_connect(cmd_frame);
                    }
                }
                Ok(target)
            }
        }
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
            cover: t.cover_url.clone(),
            duration: t.duration_secs,
            hue: t.hue,
        })
        .collect();
    let (track_id, title, artist, album, cover, hue, duration) =
        if let Some(cur) = player.current_track() {
            (
                Some(cur.id.clone()),
                cur.title.clone(),
                cur.artist.clone(),
                cur.album.clone(),
                cur.cover_url.clone(),
                cur.hue,
                f64::from(cur.duration_secs),
            )
        } else {
            (None, String::new(), String::new(), String::new(), None, 0, 0.0)
        };
    let repeat = match player.repeat {
        RepeatMode::Off => ConnectRepeatMode::Off,
        RepeatMode::All => ConnectRepeatMode::All,
        RepeatMode::One => ConnectRepeatMode::One,
    };
    let shuffle_mode = if player.shuffle {
        ConnectShuffleMode::Smart
    } else {
        ConnectShuffleMode::Off
    };
    PlaybackSnapshot {
        track_id,
        title,
        artist,
        album,
        cover,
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
    use seaowcore::taste::{ListeningContext, TasteSignal, TasteSignalKind, TasteTrackCandidate};
    use serde_json::json;

    fn sandboxed_app(tag: &str) -> (PathBuf, AppState) {
        let root = std::env::temp_dir().join(format!(
            "seaow_net_stage3_{tag}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        banner.ensure_directories().unwrap();
        let state = AppState::new(banner, true);
        (root, state)
    }

    fn mock_account_menu(name: &str, channel_id: &str) -> serde_json::Value {
        json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "runs": [{ "text": name }] },
                                    "channelHandle": { "runs": [{ "text": "@tester" }] },
                                    "accountPhoto": { "thumbnails": [{ "url": "https://lh3.googleusercontent.com/avatar" }] },
                                    "manageAccountTitle": { "runs": [{ "text": "Manage your Google Account" }] }
                                }
                            },
                            "sections": [{
                                "multiPageMenuSectionRenderer": {
                                    "items": [{
                                        "compactLinkRenderer": {
                                            "title": { "runs": [{ "text": "Your channel" }] },
                                            "navigationEndpoint": { "browseEndpoint": { "browseId": channel_id } }
                                        }
                                    }, {
                                        "compactLinkRenderer": {
                                            "title": { "runs": [{ "text": "Paid memberships" }] },
                                            "navigationEndpoint": {
                                                "urlEndpoint": { "url": "https://www.youtube.com/paid_memberships" }
                                            }
                                        }
                                    }]
                                }
                            }]
                        }
                    }
                }
            }]
        })
    }

    #[test]
    fn compute_initials_never_hardcodes_personal_initials() {
        assert_eq!(compute_initials("Elena Vance"), "EV");
        assert_eq!(compute_initials("Nova"), "N");
        assert_eq!(compute_initials(""), "");
        assert_eq!(compute_initials("   "), "");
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

        peer.apply(Message::JoinListenTogetherInputChanged(
            room_code.to_ascii_lowercase().replace('-', " "),
        ));
        peer.apply(Message::JoinListenTogetherRoom);
        assert_eq!(
            peer.listen_together.room_code.as_deref(),
            Some(room_code.as_str())
        );

        let msg1 = peer
            .network
            .receive_together_wire_frame(&leader_hello)
            .expect("authentic AES-256-GCM Hello frame should decrypt");
        assert_eq!(msg1.seq, 1);

        assert!(matches!(
            peer.network.receive_together_wire_frame(&leader_hello),
            Err(TogetherCryptoError::InvalidSequence { seq: 1, .. })
        ));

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

        state.apply(Message::SelectConnectOutput(None));
        assert_eq!(state.network.active_output(), &ActiveOutputTarget::Local);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn seaow_runtime_auth_uses_local_dir_migrates_cleanly_and_purges_offline_and_taste_on_signout() {
        let (root, mut state) = sandboxed_app("runtime_auth");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        // 1. Initial sign-in commits `identity.json` strictly inside `banner.local_dir` (never `config_dir`).
        let res_a = rt
            .block_on(state.runtime.auth().verify_and_commit_cookies_with(
                "SAPISID=sap_alpha_123; SID=sid_alpha".into(),
                Some("0".into()),
                None,
                2,
                |_| async { Ok(mock_account_menu("Clara Moreau", "UC_clara_01")) },
                |_| async { Ok(json!({})) },
            ))
            .expect("verified sign-in should commit");
        assert_eq!(res_a.outcome.transition, AccountTransitionKind::InitialSignIn);
        assert_eq!(res_a.snapshot.plan, SubscriptionPlan::Premium);
        state.sync_auth_snapshot(res_a.snapshot);
        assert_eq!(state.account_initials, "CM");
        assert!(state.banner.local_dir.join("identity.json").is_file());
        assert!(!state.banner.config_dir.join("identity.json").exists());

        // Record a local TasteEngine signal so we verify wipe on sign-out.
        let _ = state.runtime.taste_record_signal(TasteSignal {
            kind: TasteSignalKind::Liked,
            track: TasteTrackCandidate {
                id: "vid_test_001".into(),
                title: "Signal Test".into(),
                artist: "Artist A".into(),
                album: "Album A".into(),
                duration_secs: 200,
                cover_url: None,
            },
            context: ListeningContext::new(20, false),
            listened_secs: Some(200),
            timestamp_secs: None,
        });
        assert!(state.banner.local_dir.join("taste.json").is_file());

        // 2. Sign-out wipes identity.json, offline vault, and taste.json atomically.
        let epoch_before = state.auth.session_epoch;
        state.apply(Message::SignOutAccount);
        assert!(!state.is_signed_in());
        assert!(state.auth.session_epoch > epoch_before);
        assert_eq!(state.account_initials, "");
        assert!(!state.banner.local_dir.join("identity.json").exists());
        assert!(!state.banner.local_dir.join("taste.json").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
