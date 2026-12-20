//! Comprehensive unit tests for Listen Together E2E cryptography (`AES-256-GCM`, `HKDF-SHA256`,
//! 210,000-iteration `PBKDF2-HMAC-SHA256`, room-bound AAD, monotonic `ReplayWindow`) and the
//! Seaow Connect wire protocol & handoff state machine (`ConnectSessionState`).

use serde_json::json;

use super::*;

#[test]
fn together_aes256_gcm_roundtrip_wire_serialization_and_fresh_nonces() {
    let secret = generate_random_token(32).unwrap();
    let room_id = "room_alpha_0123456789ab".to_owned();
    let key = derive_high_entropy_room_key(&secret, &room_id).unwrap();
    assert_eq!(key.to_base64url().len(), 43);
    assert!(!key.to_base64url().contains('='));

    let mut leader = TogetherRoomSession::new(
        room_id.clone(),
        key.clone(),
        "peer_leader_01".into(),
        TogetherSenderRole::Leader,
    )
    .unwrap();
    let mut follower = TogetherRoomSession::new(
        room_id,
        key,
        "peer_guest_02".into(),
        TogetherSenderRole::Peer,
    )
    .unwrap();

    let env1 = leader
        .seal_message(TogetherMessagePayload::Transport {
            playing: true,
            position: 42.75,
        })
        .unwrap();
    let env2 = leader
        .seal_message(TogetherMessagePayload::Transport {
            playing: true,
            position: 42.75,
        })
        .unwrap();
    assert_eq!(env1.seq, 1);
    assert_eq!(env2.seq, 2);
    assert_ne!(env1.nonce, env2.nonce, "96-bit CSPRNG nonces must never repeat");
    assert_eq!(env1.nonce.len(), 12);
    assert_eq!(env1.auth_tag.len(), 16);

    let wire1 = env1.to_wire_bytes().unwrap();
    let parsed1 = TogetherEnvelope::from_wire_bytes(&wire1).unwrap();
    assert_eq!(parsed1, env1);

    let msg1 = follower.open_message(&parsed1).unwrap();
    assert_eq!(msg1.from, "peer_leader_01");
    assert_eq!(msg1.seq, 1);
    assert_eq!(
        msg1.payload,
        TogetherMessagePayload::Transport {
            playing: true,
            position: 42.75
        }
    );
}

#[test]
fn together_pbkdf2_210k_short_code_derivation_checksum_and_relay_binding() {
    assert_eq!(TOGETHER_PBKDF2_ITERATIONS, 210_000);

    let derived_a = derive_from_short_room_code("BN2G-XFRUN", None, false).unwrap();
    let derived_b =
        derive_from_short_room_code("  bn2g xfrun ", Some("together.seaow.com"), false).unwrap();
    let derived_uri =
        derive_together_short_code("seaow-listen://together.seaow.com/bn2g-xfrun").unwrap();
    assert_eq!(derived_a.canonical_code, "BN2G-XFRUN");
    assert_eq!(derived_a, derived_b);
    assert_eq!(derived_a, derived_uri);
    assert!(is_valid_room_id(&derived_a.room_id));
    assert_eq!(derived_a.room_id.len(), 22);
    assert_eq!(derived_a.room_key.to_base64url().len(), 43);

    // Unchecksummed legacy vector "BN2G-XFRUK" and ambiguous chars ('0', '1', 'I', 'O') fail closed
    for bad in ["BN2G-XFRUK", "BN2G-XFRUJ", "0N2G-XFRUN", "BN1G-XFRUN", "TOO-SHORT"] {
        assert_eq!(
            normalize_short_room_code(bad),
            Err(TogetherCryptoError::InvalidRoomCode),
            "{bad}"
        );
    }

    // Exhaustive single-character substitution & two-character transposition rejection on generated code
    let generated = generate_together_short_code().unwrap();
    assert_eq!(generated.len(), 10);
    assert_eq!(&generated[4..5], "-");
    assert_eq!(normalize_short_room_code(&generated).unwrap(), generated);
    let compact: Vec<u8> = generated.bytes().filter(|&b| b != b'-').collect();
    assert_eq!(compact.len(), 9);
    const ALPH: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    for pos in 0..9 {
        for &alt in ALPH {
            if alt == compact[pos] {
                continue;
            }
            let mut mutated = compact.clone();
            mutated[pos] = alt;
            let s = String::from_utf8(mutated).unwrap();
            assert_eq!(
                normalize_short_room_code(&s),
                Err(TogetherCryptoError::InvalidRoomCode),
                "single-char typo at {pos} ({s}) must fail checksum"
            );
        }
    }
    for i in 0..9 {
        for j in (i + 1)..9 {
            if compact[i] == compact[j] {
                continue;
            }
            let mut swapped = compact.clone();
            swapped.swap(i, j);
            let s = String::from_utf8(swapped).unwrap();
            assert_eq!(
                normalize_short_room_code(&s),
                Err(TogetherCryptoError::InvalidRoomCode),
                "transposition ({i}, {j}) -> {s} must fail checksum"
            );
        }
    }

    // Relay origin is mixed into the PBKDF2 salt so dev localhost rooms cannot collide with prod
    let dev_derived =
        derive_from_short_room_code("BN2G-XFRUN", Some("localhost:4100"), true).unwrap();
    assert_eq!(dev_derived.relay_server, "ws://localhost:4100");
    assert_ne!(dev_derived.room_id, derived_a.room_id);
    assert_ne!(dev_derived.room_key, derived_a.room_key);

    // Untrusted third-party relay origins must fail closed
    assert!(matches!(
        derive_from_short_room_code("BN2G-XFRUN", Some("evil.example.com"), true),
        Err(TogetherCryptoError::InvalidRelayOrigin(_))
    ));
    assert!(matches!(
        derive_together_short_code("seaow-listen://evil.example.com/BN2G-XFRUN"),
        Err(TogetherCryptoError::InvalidRelayOrigin(_))
    ));
}

#[test]
fn together_rejects_cross_room_aad_role_spoofing_and_ciphertext_or_tag_tampering() {
    let shared_raw_key = TogetherRoomKey::from_bytes([0x42; 32]);
    let room_a = "room_alpha_0123456789ab".to_owned();
    let room_b = "room_bravo_0123456789ab".to_owned();

    let mut sender_a = TogetherRoomSession::new(
        room_a.clone(),
        shared_raw_key.clone(),
        "peer_alice".into(),
        TogetherSenderRole::Peer,
    )
    .unwrap();
    let mut receiver_a = TogetherRoomSession::new(
        room_a,
        shared_raw_key.clone(),
        "peer_bob".into(),
        TogetherSenderRole::Leader,
    )
    .unwrap();
    let mut receiver_b = TogetherRoomSession::new(
        room_b,
        shared_raw_key,
        "peer_charlie".into(),
        TogetherSenderRole::Leader,
    )
    .unwrap();

    let valid_env = sender_a.seal_bytes(b"{\"t\":\"need\"}").unwrap();

    // 1. Cross-room replay into room_b (even under identical 256-bit key!) fails room-bound AAD
    assert_eq!(
        receiver_b.open_bytes(&valid_env),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // 2. Privilege escalation (Peer -> Leader in header) fails AAD authentication
    let mut role_tampered = valid_env.clone();
    role_tampered.sender_role = TogetherSenderRole::Leader;
    assert_eq!(
        receiver_a.open_bytes(&role_tampered),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // 3. Sender ID spoofing fails AAD authentication
    let mut sender_tampered = valid_env.clone();
    sender_tampered.sender_id = "peer_mallory".into();
    assert_eq!(
        receiver_a.open_bytes(&sender_tampered),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // 4. Ciphertext bit-flip fails AES-256-GCM tag check
    let mut ct_tampered = valid_env.clone();
    ct_tampered.ciphertext[0] ^= 0x01;
    assert_eq!(
        receiver_a.open_bytes(&ct_tampered),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // 5. Auth tag bit-flip fails AES-256-GCM tag check
    let mut tag_tampered = valid_env.clone();
    tag_tampered.auth_tag[15] ^= 0x80;
    assert_eq!(
        receiver_a.open_bytes(&tag_tampered),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // 6. Nonce bit-flip fails AES-256-GCM tag check
    let mut nonce_tampered = valid_env.clone();
    nonce_tampered.nonce[0] ^= 0x04;
    assert_eq!(
        receiver_a.open_bytes(&nonce_tampered),
        Err(TogetherCryptoError::AuthenticationFailed)
    );

    // Original untampered envelope still opens cleanly because failed decrypts never mutate ReplayWindow!
    assert_eq!(receiver_a.open_bytes(&valid_env).unwrap(), b"{\"t\":\"need\"}");
}

#[test]
fn together_monotonic_replay_window_rejects_zero_duplicate_regressed_and_unauthenticated_poisoning() {
    let room_id = "room_replay_0123456789ab".to_owned();
    let key = TogetherRoomKey::generate().unwrap();
    let mut alice = TogetherRoomSession::new(
        room_id.clone(),
        key.clone(),
        "alice_dev".into(),
        TogetherSenderRole::Leader,
    )
    .unwrap();
    let mut bob = TogetherRoomSession::new(
        room_id.clone(),
        key.clone(),
        "bob_dev".into(),
        TogetherSenderRole::Peer,
    )
    .unwrap();

    let e1 = alice.seal_bytes(b"frame-1").unwrap();
    let e2 = alice.seal_bytes(b"frame-2").unwrap();
    let e3 = alice.seal_bytes(b"frame-3").unwrap();

    // Deliver e1 then e3 (skipping e2 simulates packet loss / jump)
    assert_eq!(bob.open_bytes(&e1).unwrap(), b"frame-1");
    assert_eq!(bob.open_bytes(&e3).unwrap(), b"frame-3");

    // Duplicate replay of e3 must be rejected
    assert_eq!(
        bob.open_bytes(&e3),
        Err(TogetherCryptoError::InvalidSequence {
            sender_id: "alice_dev".into(),
            seq: 3,
            last_seen: Some(3),
        })
    );

    // Regressed / out-of-order replay of e2 (seq 2 < last_seen 3) must be rejected
    assert_eq!(
        bob.open_bytes(&e2),
        Err(TogetherCryptoError::InvalidSequence {
            sender_id: "alice_dev".into(),
            seq: 2,
            last_seen: Some(3),
        })
    );

    // Forged high-sequence frame (seq = 9999) must fail authentication AND must NOT poison seq=4!
    let mut forged_high = e3.clone();
    forged_high.seq = 9999;
    assert_eq!(
        bob.open_bytes(&forged_high),
        Err(TogetherCryptoError::AuthenticationFailed)
    );
    let e4 = alice.seal_bytes(b"frame-4").unwrap();
    assert_eq!(e4.seq, 4);
    assert_eq!(bob.open_bytes(&e4).unwrap(), b"frame-4");

    // Direct ReplayWindow zero-seq rejection & independent peer isolation
    let mut win = ReplayWindow::new(2);
    assert!(matches!(
        win.accept("peer_a", 0),
        Err(TogetherCryptoError::InvalidSequence { seq: 0, .. })
    ));
    win.accept("peer_a", 5).unwrap();
    win.accept("peer_b", 1).unwrap();
    assert_eq!(win.last_seen("peer_a"), Some(5));
    assert_eq!(win.last_seen("peer_b"), Some(1));
    // Adding 3rd peer evicts oldest ("peer_a") when capacity == 2
    win.accept("peer_c", 1).unwrap();
    assert_eq!(win.last_seen("peer_a"), None);
    assert_eq!(win.last_seen("peer_b"), Some(1));
}

#[test]
fn connect_protocol_sanitizes_hostnames_and_roundtrips_wire_frames() {
    // Strips C0 (\x00, \n, \t), DEL (\x7f), C1 (\u{0085}, \u{009f}), and bidi override (\u{202e}),
    // and enforces <= 64 Unicode chars without breaking multi-byte UTF-8 scalars.
    let dirty = format!(
        "  \x00\x1bAurélien's\t\n\x7f\u{0085}\u{202e} Studio Workstation {}  ",
        "X".repeat(80)
    );
    let clean = sanitize_device_name(&dirty);
    assert_eq!(clean.chars().count(), 64);
    assert!(clean.starts_with("Aurélien's Studio Workstation "));
    assert!(!clean.chars().any(char::is_control));

    assert_eq!(
        extract_pair_code("seaow://connect/pair?code=a7b-9k2"),
        Some("A7B9K2".into())
    );
    assert_eq!(format_pair_code("a7b9k2"), Some("A7B 9K2".into()));
    // Rejects ambiguous '0' / 'O' / '1' / 'I' outside PAIR_CODE_ALPHABET
    assert_eq!(extract_pair_code("000111"), None);

    let track = ConnectTrack {
        id: "FGBhQbmPwH8".into(),
        title: "One More Time".into(),
        artist: "Daft Punk".into(),
        album: "Discovery".into(),
        cover: Some("https://lh3.googleusercontent.com/cover123".into()),
        duration: 320,
        hue: 180,
    };

    let commands = vec![
        RemoteTransportCommand::Play,
        RemoteTransportCommand::Pause { superseded: false },
        RemoteTransportCommand::Pause { superseded: true },
        RemoteTransportCommand::Seek { position_seconds: 94.25 },
        RemoteTransportCommand::SkipNext,
        RemoteTransportCommand::SkipPrev,
        RemoteTransportCommand::SetVolume { volume_percent: 72 },
        RemoteTransportCommand::TransferHere {
            tracks: vec![track],
            index: 0,
            position_seconds: 42.5,
            playing: true,
            repeat: Some(ConnectRepeatMode::All),
        },
    ];

    for cmd in commands {
        let client_frame = ConnectClientFrame::Command {
            target_device_id: "dev_linux_studio".into(),
            command: cmd.clone(),
        };
        let encoded = serde_json::to_string(&client_frame).unwrap();
        let decoded: ConnectClientFrame = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, client_frame);

        let server_frame = ConnectServerFrame::Command {
            from_device_id: "dev_android_pixel".into(),
            command: cmd,
            ts: 1_765_000_123_000,
        };
        let srv_encoded = serde_json::to_string(&server_frame).unwrap();
        let srv_decoded: ConnectServerFrame = serde_json::from_str(&srv_encoded).unwrap();
        assert_eq!(srv_decoded, server_frame);
    }

    // Exact api.seaow.com (`connectHub.mjs`) raw JSON compatibility check
    let raw_welcome = json!({
        "type": "welcome",
        "deviceId": "dev_local_pc",
        "activeDeviceId": "dev_remote_phone",
        "serverTime": 1_765_000_000_500_u64,
        "devices": [{
            "deviceId": "dev_remote_phone",
            "deviceName": "Pixel\u{0007} 9 Pro",
            "platform": "android",
            "online": true,
            "playback": {
                "trackId": "FGBhQbmPwH8",
                "title": "One More Time",
                "playing": true,
                "position": 12.5,
                "duration": 320.0,
                "volume": 85,
                "shuffleMode": "smart",
                "repeat": "one",
                "updatedAt": 1_765_000_000_400_u64
            }
        }]
    });
    let parsed_welcome: ConnectServerFrame = serde_json::from_value(raw_welcome).unwrap();
    match parsed_welcome {
        ConnectServerFrame::Welcome { devices, .. } => {
            assert_eq!(devices[0].device_name, "Pixel 9 Pro");
            assert_eq!(devices[0].platform, DevicePlatform::Android);
        }
        other => panic!("unexpected frame: {other:?}"),
    }
}

#[test]
fn connect_session_state_switches_outputs_and_rejects_stale_remote_snapshots() {
    let mut state = ConnectSessionState::new(
        "dev_desktop_01".into(),
        "  \x07Aurélien Desktop  ",
        DevicePlatform::Linux,
    )
    .unwrap();
    assert_eq!(state.local_device_name(), "Aurélien Desktop");
    assert_eq!(state.active_output(), &ActiveOutputTarget::Local);

    let phone_pb_v1 = PlaybackSnapshot {
        track_id: Some("trk_1".into()),
        title: "Veridis Quo".into(),
        playing: true,
        position: 30.0,
        updated_at: 1_000,
        ..PlaybackSnapshot::default()
    };
    let phone_dev = DeviceDescriptor {
        device_id: "dev_phone_02".into(),
        device_name: "Pixel 9".into(),
        platform: DevicePlatform::Android,
        online: true,
        created_at: Some(900),
        last_seen_at: Some(1_000),
        playback: Some(phone_pb_v1),
    };

    // 1. Server welcome at t=1_000 with active remote phone switches output to Remote
    let outcome = state.apply_server_frame(ConnectServerFrame::Welcome {
        device_id: "dev_desktop_01".into(),
        active_device_id: Some("dev_phone_02".into()),
        devices: vec![phone_dev.clone()],
        server_time: 1_000,
    });
    assert_eq!(
        outcome,
        ConnectFrameOutcome::DevicesSynced {
            active_output: ActiveOutputTarget::Remote {
                device_id: "dev_phone_02".into(),
                name: "Pixel 9".into(),
            },
            stale_target_ignored: false,
        }
    );

    // 2. User presses Play locally at t=2_500 -> switches output to Local & sets watermark=2_500
    let local_frame = state.record_local_action(
        PlaybackSnapshot {
            track_id: Some("trk_local".into()),
            title: "Voyager".into(),
            playing: true,
            position: 0.0,
            ..PlaybackSnapshot::default()
        },
        true,
        2_500,
    );
    assert!(matches!(local_frame, ConnectClientFrame::State { claim_active: true, .. }));
    assert_eq!(state.active_output(), &ActiveOutputTarget::Local);

    // 3. Delayed server frame (server_time=2_600, but remote phone snapshot updated_at=1_000 < 2_500)
    // must NOT clobber the newer local user action!
    let delayed = state.apply_server_frame(ConnectServerFrame::DevicesUpdated {
        active_device_id: Some("dev_phone_02".into()),
        devices: vec![phone_dev.clone()],
        server_time: 2_600,
    });
    assert_eq!(
        delayed,
        ConnectFrameOutcome::DevicesSynced {
            active_output: ActiveOutputTarget::Local,
            stale_target_ignored: true,
        }
    );
    assert_eq!(state.active_output(), &ActiveOutputTarget::Local);

    // 4. Stale superseded pause command (ts=2_200 < 2_500) is also rejected
    let stale_pause = state.apply_server_frame(ConnectServerFrame::Command {
        from_device_id: "dev_phone_02".into(),
        command: RemoteTransportCommand::Pause { superseded: true },
        ts: 2_200,
    });
    assert!(matches!(stale_pause, ConnectFrameOutcome::StaleCommandRejected { .. }));

    // 5. Explicit switch to remote peer at t=3_000 succeeds, and peer going offline at t=3_500
    // cleanly falls back to Local!
    let switched = state.switch_output_to_remote("dev_phone_02", 3_000).unwrap();
    assert_eq!(
        switched,
        ActiveOutputTarget::Remote {
            device_id: "dev_phone_02".into(),
            name: "Pixel 9".into(),
        }
    );

    let mut offline_phone = phone_dev;
    offline_phone.online = false;
    offline_phone.playback = None;
    state.apply_server_frame(ConnectServerFrame::DevicesUpdated {
        active_device_id: None,
        devices: vec![offline_phone],
        server_time: 3_500,
    });
    assert_eq!(state.active_output(), &ActiveOutputTarget::Local);
    assert_eq!(
        state.switch_output_to_remote("dev_phone_02", 3_600),
        Err(ConnectProtocolError::PeerOffline("dev_phone_02".into()))
    );
}

#[test]
fn together_room_snapshot_tracks_queue_window_track_transport_seek_and_rejects_peer_playback_control() {
    let room_id = "room_state_0123456789abcd".to_owned();
    let key = TogetherRoomKey::generate().unwrap();
    let mut leader = TogetherRoomSession::new(
        room_id.clone(),
        key.clone(),
        "host_01".into(),
        TogetherSenderRole::Leader,
    )
    .unwrap();
    let mut peer = TogetherRoomSession::new(
        room_id,
        key,
        "guest_02".into(),
        TogetherSenderRole::Peer,
    )
    .unwrap();

    // 1. Peer Hello registers in leader snapshot
    let hello_env = peer
        .seal_message(TogetherMessagePayload::Hello {
            name: "  \x07Marie  ".into(),
        })
        .unwrap();
    leader.open_message(&hello_env).unwrap();
    assert_eq!(
        leader.snapshot().peers.get("guest_02").map(String::as_str),
        Some("Marie")
    );

    // 2. Leader shares 250-track queue at index 50 -> automatically windowed to 100 tracks (index 10)
    let large_queue: Vec<TogetherTrack> = (0..250)
        .map(|i| TogetherTrack {
            id: format!("trk_{i:03}"),
            title: format!("Song {i}"),
            artist: "Daft Punk".into(),
            album: "Discovery".into(),
            duration: 210.0,
            hue: 42,
            cover: Some("https://lh3.googleusercontent.com/cover=w544".into()),
            ..Default::default()
        })
        .collect();
    let q_env = leader
        .seal_message(TogetherMessagePayload::Queue {
            tracks: large_queue,
            index: 50,
            playing: true,
            position: 12.5,
        })
        .unwrap();
    peer.open_message(&q_env).unwrap();
    assert_eq!(peer.snapshot().queue.len(), TOGETHER_QUEUE_LIMIT);
    assert_eq!(peer.snapshot().current_index, TOGETHER_QUEUE_BEHIND);
    assert_eq!(
        peer.snapshot().current_track.as_ref().map(|t| t.id.as_str()),
        Some("trk_050")
    );
    assert!(peer.snapshot().playing);

    // 3. Leader sends single-track advancement (`Track`), `Seek`, and `Transport`
    let next_track = TogetherTrack {
        id: "trk_051".into(),
        title: "Song 51".into(),
        artist: "Daft Punk".into(),
        album: "Discovery".into(),
        duration: 195.0,
        has_video_clip: true,
        ..Default::default()
    };
    let tr_env = leader
        .seal_message(TogetherMessagePayload::Track {
            track: next_track,
            playing: true,
            position: 0.0,
        })
        .unwrap();
    let opened_tr = peer.open_message(&tr_env).unwrap();
    assert!(matches!(opened_tr.payload, TogetherMessagePayload::Track { .. }));
    assert_eq!(peer.snapshot().current_index, TOGETHER_QUEUE_BEHIND + 1);
    assert!(peer.snapshot().current_track.as_ref().unwrap().has_video_clip);

    let seek_env = leader
        .seal_message(TogetherMessagePayload::Seek { position: 88.25 })
        .unwrap();
    peer.open_message(&seek_env).unwrap();
    assert!((peer.snapshot().position - 88.25).abs() < 1e-6);

    // 4. Peer attempting to send Track, Queue, Transport, or Seek MUST be rejected by leader!
    for unauthorized in [
        TogetherMessagePayload::Transport {
            playing: false,
            position: 1.0,
        },
        TogetherMessagePayload::Seek { position: 5.0 },
        TogetherMessagePayload::Track {
            track: TogetherTrack {
                id: "trk_evil".into(),
                title: "Spoof".into(),
                ..Default::default()
            },
            playing: true,
            position: 0.0,
        },
        TogetherMessagePayload::Queue {
            tracks: Vec::new(),
            index: 0,
            playing: false,
            position: 0.0,
        },
    ] {
        let rogue_env = peer.seal_message(unauthorized).unwrap();
        assert!(matches!(
            leader.open_message(&rogue_env),
            Err(TogetherCryptoError::InvalidPayload(_))
        ));
    }

    // 5. Peer Bye removes guest_02 from snapshot
    let bye_env = peer.seal_message(TogetherMessagePayload::Bye).unwrap();
    leader.open_message(&bye_env).unwrap();
    assert!(!leader.snapshot().peers.contains_key("guest_02"));
}
