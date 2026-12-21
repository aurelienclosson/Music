//! Unit tests exercising [`super::runtime::FfiSeaowRuntime`] end-to-end across auth migration,
//! offline-first stream resolution, encrypted cover reads, cached lyrics, error mapping, and
//! live loopback Listen Together E2E WebSocket send/poll/stop cycles.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{accept_async, tungstenite::Message};

use crate::catalog::model::{LyricLine, Lyrics};
use crate::connect::derive_high_entropy_room_key;
use crate::offline::seao::write_encrypted_blob;

use super::audio::FfiStreamQuality;
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::{FfiCoreError, FfiSubscriptionPlan};

fn temp_runtime_dirs(label: &str) -> (PathBuf, PathBuf) {
    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    let base = std::env::temp_dir().join(format!("seaow-ffi-runtime-{label}-{hex}"));
    (base.join("local"), base.join("config"))
}

fn write_legacy_v1_identity(local_dir: &Path) {
    fs::create_dir_all(local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x29u8; 32]).unwrap();
    let legacy = json!({
        "authuser": "0",
        "page_id": null,
        "cookie_header": "SAPISID=ffi_test_sap; SID=ok",
        "sapisid": "ffi_test_sap",
        "cookie_scope_version": 1,
        "name": "Seaow Tester"
    });
    fs::write(local_dir.join("identity.json"), legacy.to_string()).unwrap();
}

#[test]
fn ffi_runtime_migrates_v1_auth_resolves_offline_cover_lyrics_and_signs_out() {
    let (local_dir, config_dir) = temp_runtime_dirs("offline");
    write_legacy_v1_identity(&local_dir);

    let rt = FfiSeaowRuntime::open(
        local_dir.to_string_lossy().into_owned(),
        config_dir.to_string_lossy().into_owned(),
    )
    .expect("open FfiSeaowRuntime");

    let snap = rt.auth_snapshot();
    assert!(snap.signed_in);
    assert_eq!(snap.full_name, "Seaow Tester");
    assert_eq!(snap.plan, FfiSubscriptionPlan::Unknown);

    let vault_key_vec = rt.offline_vault_key().expect("v1 vault key present");
    assert_eq!(vault_key_vec.len(), 32);
    let vault_key: [u8; 32] = vault_key_vec.try_into().unwrap();

    // Seed encrypted `.seao` audio, cover, and cached lyrics.
    let inner = rt.inner_runtime();
    write_encrypted_blob(
        &inner.offline().track_path("FGBhQbmPwH8"),
        &vault_key,
        &[0x11u8; 8192],
        "audio/webm",
    )
    .unwrap();
    let cover_url = "https://lh3.googleusercontent.com/ffi_cover=w120-h120";
    inner
        .offline()
        .store_cover_bytes(cover_url, b"\x89PNG\r\n\x1a\nMOCK", "image/png", &vault_key)
        .unwrap();
    inner
        .offline()
        .write_cached_lyrics(
            "FGBhQbmPwH8",
            &Lyrics {
                lines: vec![LyricLine {
                    text: "One more time".into(),
                    start_ms: Some(12_500),
                }],
                synced: true,
                source: Some("Offline".into()),
            },
        )
        .unwrap();

    // Offline-first stream resolution returns strongly-typed local `.seao` metadata.
    let stream = rt
        .resolve_audio_stream("FGBhQbmPwH8".into(), FfiStreamQuality::High)
        .expect("offline stream resolved");
    assert!(stream.is_offline);
    assert_eq!(stream.track_id, "FGBhQbmPwH8");
    assert_eq!(stream.mime_type.as_deref(), Some("audio/webm"));
    assert_eq!(stream.total_bytes, Some(8192));
    assert!(stream.offline_seao_path.as_deref().unwrap().ends_with("FGBhQbmPwH8.seao"));
    assert!(stream.url.is_none());

    // Cover decryption & cached lyrics & offline snapshot JSON work cleanly.
    let cover = rt.read_offline_cover(cover_url.into()).unwrap();
    assert_eq!(cover.bytes, b"\x89PNG\r\n\x1a\nMOCK");
    assert_eq!(cover.mime_type, "image/png");

    let lyrics = rt
        .lyrics("FGBhQbmPwH8".into(), "en".into(), None, None, None, None)
        .unwrap();
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines[0].text, "One more time");

    let offline_json = rt.offline_snapshot_json().unwrap();
    let parsed_snap: Value = serde_json::from_str(&offline_json).unwrap();
    assert!(parsed_snap.get("generation").is_some());

    // Input validation errors surface typed FfiCoreError variants.
    assert!(matches!(
        rt.set_like("FGBhQbmPwH8".into(), "invalid_status".into(), "en".into()),
        Err(FfiCoreError::InvalidArgument { .. })
    ));
    assert!(matches!(
        rt.register_playback("https://127.0.0.1/api/stats/playback".into()),
        Err(FfiCoreError::InvalidArgument { .. })
    ));
    assert!(matches!(
        rt.connect_ws_send("{\"type\":\"ping\"}".into()),
        Err(FfiCoreError::Runtime { .. })
    ));
    assert!(matches!(
        rt.download_track_json("{bad json".into(), FfiStreamQuality::High),
        Err(FfiCoreError::InvalidJson { .. })
    ));

    // Sign-out wipes credentials and purges `.seao` offline files.
    let sign_out = rt.sign_out().unwrap();
    assert!(sign_out.purge_offline_vault);
    assert!(!rt.auth_snapshot().signed_in);
    assert!(rt.offline_vault_key().is_none());
    assert!(matches!(
        rt.resolve_audio_stream("FGBhQbmPwH8".into(), FfiStreamQuality::High),
        Err(FfiCoreError::SignInRequired { .. })
    ));

    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}

#[test]
fn ffi_runtime_together_ws_live_loopback_e2e_send_poll_and_stop() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(false).unwrap();

    // Spawn a minimal two-peer broadcast relay over loopback WebSocket.
    let relay_thread = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let std_a = listener.accept().unwrap().0;
            std_a.set_nonblocking(true).unwrap();
            let ws_a = accept_async(tokio::net::TcpStream::from_std(std_a).unwrap())
                .await
                .unwrap();
            let std_b = listener.accept().unwrap().0;
            std_b.set_nonblocking(true).unwrap();
            let ws_b = accept_async(tokio::net::TcpStream::from_std(std_b).unwrap())
                .await
                .unwrap();

            let (mut sink_a, mut stream_a) = ws_a.split();
            let (mut sink_b, mut stream_b) = ws_b.split();

            let forward_ab = tokio::spawn(async move {
                while let Some(Ok(msg)) = stream_a.next().await {
                    if matches!(msg, Message::Binary(_)) && sink_b.send(msg).await.is_err() {
                        break;
                    }
                }
            });
            let forward_ba = tokio::spawn(async move {
                while let Some(Ok(msg)) = stream_b.next().await {
                    if matches!(msg, Message::Binary(_)) && sink_a.send(msg).await.is_err() {
                        break;
                    }
                }
            });
            let _ = tokio::time::timeout(Duration::from_secs(3), async {
                let _ = tokio::join!(forward_ab, forward_ba);
            })
            .await;
        });
    });

    let (local_a, cfg_a) = temp_runtime_dirs("ws-leader");
    let (local_b, cfg_b) = temp_runtime_dirs("ws-peer");
    let leader = FfiSeaowRuntime::open(
        local_a.to_string_lossy().into_owned(),
        cfg_a.to_string_lossy().into_owned(),
    )
    .unwrap();
    let peer = FfiSeaowRuntime::open(
        local_b.to_string_lossy().into_owned(),
        cfg_b.to_string_lossy().into_owned(),
    )
    .unwrap();

    let short_code = leader.generate_together_short_code().unwrap();
    let derived = peer.derive_together_short_code(short_code.clone()).unwrap();
    assert_eq!(derived.canonical_code, short_code);
    let room_key =
        derive_high_entropy_room_key(&derived.room_key_base64url, &derived.room_id).unwrap();

    let relay_origin = format!("ws://{addr}");
    leader
        .together_ws_start(
            json!({
                "roomId": derived.room_id,
                "roomKeyBase64url": room_key.to_base64url(),
                "localSenderId": "leader_01",
                "role": "leader",
                "relayOverride": relay_origin,
                "allowLocalhost": true
            })
            .to_string(),
        )
        .unwrap();
    peer.together_ws_start(
        json!({
            "roomId": derived.room_id,
            "roomKeyBase64url": room_key.to_base64url(),
            "localSenderId": "peer_02",
            "role": "peer",
            "relayOverride": relay_origin,
            "allowLocalhost": true
        })
        .to_string(),
    )
    .unwrap();

    leader
        .together_ws_send(
            json!({
                "t": "track",
                "track": {
                    "id": "FGBhQbmPwH8",
                    "title": "One More Time",
                    "artist": "Daft Punk",
                    "album": "Discovery",
                    "duration": 320.0,
                    "hasVideoClip": true
                },
                "playing": true,
                "position": 12.0
            })
            .to_string(),
        )
        .unwrap();
    leader
        .together_ws_send(json!({"t": "seek", "position": 42.5}).to_string())
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut received_track = false;
    let mut received_seek = false;
    while Instant::now() < deadline && !(received_track && received_seek) {
        for raw in peer.together_ws_poll_events() {
            let val: Value = serde_json::from_str(&raw).unwrap();
            if val.get("event").and_then(Value::as_str) == Some("message") {
                match val.pointer("/message/t").and_then(Value::as_str) {
                    Some("track")
                        if val.pointer("/message/track/id").and_then(Value::as_str)
                            == Some("FGBhQbmPwH8") =>
                    {
                        received_track = true;
                    }
                    Some("seek")
                        if val.pointer("/message/position").and_then(Value::as_f64)
                            == Some(42.5) =>
                    {
                        received_seek = true;
                    }
                    _ => {}
                }
            }
        }
        if !(received_track && received_seek) {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    assert!(
        received_track && received_seek,
        "peer must receive decrypted track and seek messages via poll_events"
    );

    leader.together_ws_stop();
    peer.together_ws_stop();
    assert!(peer.together_ws_poll_events().is_empty());

    let _ = relay_thread.join();
    let _ = fs::remove_dir_all(local_a.parent().unwrap());
    let _ = fs::remove_dir_all(local_b.parent().unwrap());
}

#[test]
fn ffi_connect_ws_slot_live_loopback_welcome_send_and_poll_events() {
    use crate::connect::{ConnectClient, ConnectClientFrame, ConnectCredentials};
    use super::runtime_ws::{send_connect_frame, ConnectWsSlot};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let std_stream = listener.accept().unwrap().0;
            std_stream.set_nonblocking(true).unwrap();
            let ws = accept_async(tokio::net::TcpStream::from_std(std_stream).unwrap())
                .await
                .unwrap();
            let (mut sink, mut stream) = ws.split();
            // Expect auth frame first, reply with welcome.
            let _ = stream.next().await;
            let welcome = json!({
                "type": "welcome",
                "deviceId": "dev_android_01",
                "activeDeviceId": "dev_android_01",
                "devices": [],
                "serverTime": 1_760_000_000u64
            })
            .to_string();
            let _ = sink.send(Message::Text(welcome.into())).await;
            // Expect client ping, reply with pong.
            if let Some(Ok(Message::Text(txt))) = stream.next().await {
                if txt.contains("\"ping\"") {
                    let pong = json!({ "type": "pong", "ts": 1_760_000_001u64 }).to_string();
                    let _ = sink.send(Message::Text(pong.into())).await;
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        });
    });

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let client = ConnectClient::with_endpoints(
        &format!("http://{addr}"),
        &format!("ws://{addr}/v1/connect/ws"),
        true,
    )
    .unwrap();
    let creds = ConnectCredentials {
        group_id: "grp_test_01".into(),
        device_id: "dev_android_01".into(),
        device_token: "tok_0123456789abcdef0123456789".into(),
        device_name: Some("Pixel 9 Pro".into()),
    };

    let slot = ConnectWsSlot::start(&tokio_rt, &client, creds).unwrap();
    send_connect_frame(&tokio_rt, slot.sender(), ConnectClientFrame::Ping).unwrap();

    let deadline = Instant::now() + Duration::from_secs(3);
    let (mut saw_welcome, mut saw_pong) = (false, false);
    while Instant::now() < deadline && !(saw_welcome && saw_pong) {
        for raw in slot.poll_events() {
            let val: Value = serde_json::from_str(&raw).unwrap();
            if val.get("event").and_then(Value::as_str) == Some("frame") {
                match val.pointer("/frame/type").and_then(Value::as_str) {
                    Some("welcome") => saw_welcome = true,
                    Some("pong") => saw_pong = true,
                    _ => {}
                }
            }
        }
        if !(saw_welcome && saw_pong) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert!(saw_welcome && saw_pong, "ConnectWsSlot must queue welcome and pong JSON events");
    slot.stop();
    let _ = server.join();
}

#[test]
fn ffi_runtime_taste_signal_ranking_rerank_shelf_and_reset() {
    let (local_dir, config_dir) = temp_runtime_dirs("taste");
    let rt = FfiSeaowRuntime::open(
        local_dir.to_string_lossy().into_owned(),
        config_dir.to_string_lossy().into_owned(),
    )
    .expect("open FfiSeaowRuntime");

    // Cold start For You Now must be empty JSON array.
    let cold_shelf: Vec<Value> =
        serde_json::from_str(&rt.taste_for_you_now_json(12, 9).unwrap()).unwrap();
    assert!(cold_shelf.is_empty());

    // Record signals across two tracks to cross the cold-start threshold (including legacy carMode key ignored silently).
    let fav_track = json!({
        "id": "fav_1",
        "title": "Instant Crush",
        "artist": "Daft Punk",
        "album": "Random Access Memories",
        "durationSecs": 337
    });
    let skip_track = json!({
        "id": "skip_1",
        "title": "Noise Loop",
        "artist": "Skip DJ",
        "album": "Noise",
        "durationSecs": 190
    });

    rt.taste_record_signal(
        json!({
            "kind": "completed",
            "track": fav_track,
            "context": { "hourOfDay": 9 }
        })
        .to_string(),
    )
    .unwrap();
    rt.taste_record_signal(
        json!({
            "kind": "liked",
            "track": fav_track,
            "context": { "hourOfDay": 9, "carMode": true }
        })
        .to_string(),
    )
    .unwrap();
    for _ in 0..3 {
        rt.taste_record_signal(
            json!({
                "kind": "fastSkip",
                "track": skip_track,
                "context": { "hourOfDay": 9 }
            })
            .to_string(),
        )
        .unwrap();
    }
    assert!(local_dir.join("taste.json").exists());

    // Recommendation queue ranking prefers fav_1 over skip_1.
    let ranked_json = rt
        .taste_rank_queue_json(
            json!([skip_track, fav_track]).to_string(),
            None,
            Vec::new(),
            9,
        )
        .unwrap();
    let ranked: Vec<Value> = serde_json::from_str(&ranked_json).unwrap();
    assert_eq!(ranked[0]["id"], "fav_1");
    assert_eq!(ranked[1]["id"], "skip_1");

    // Non-destructive search re-ranking promotes fav_1 and demotes chronically skipped skip_1.
    let search_in = json!({
        "entries": [
            { "kind": "track", "id": "skip_1", "title": "Noise Loop", "artist": "Skip DJ" },
            { "kind": "track", "id": "fav_1", "title": "Instant Crush", "artist": "Daft Punk" }
        ]
    });
    let reranked: Value =
        serde_json::from_str(&rt.taste_rerank_search_json(search_in.to_string(), 9).unwrap())
            .unwrap();
    assert_eq!(reranked["entries"][0]["id"], "fav_1");
    assert_eq!(reranked["entries"][1]["id"], "skip_1");

    // Local For You Now shelf now returns fav_1 (excluding chronically skipped skip_1).
    let warm_shelf: Vec<Value> =
        serde_json::from_str(&rt.taste_for_you_now_json(12, 9).unwrap()).unwrap();
    assert_eq!(warm_shelf.len(), 1);
    assert_eq!(warm_shelf[0]["id"], "fav_1");

    // Invalid JSON / empty track ID surface typed FfiCoreError variants.
    assert!(matches!(
        rt.taste_record_signal("{bad".into()),
        Err(FfiCoreError::InvalidJson { .. })
    ));
    assert!(matches!(
        rt.taste_record_signal(json!({"kind": "liked", "track": {"id": ""}}).to_string()),
        Err(FfiCoreError::InvalidArgument { .. })
    ));

    // Explicit taste_reset removes taste.json and clears memory.
    rt.taste_reset().unwrap();
    assert!(!local_dir.join("taste.json").exists());
    let reset_shelf: Vec<Value> =
        serde_json::from_str(&rt.taste_for_you_now_json(12, 9).unwrap()).unwrap();
    assert!(reset_shelf.is_empty());

    // Last.fm FFI status, validation, and legacy session migration/logout roundtrip.
    let initial_lfm: Value = serde_json::from_str(&rt.lastfm_status_json().unwrap()).unwrap();
    assert_eq!(initial_lfm["connected"], false);
    assert!(matches!(
        rt.lastfm_login("".into(), "secret".into()),
        Err(FfiCoreError::InvalidArgument { .. })
    ));
    assert!(matches!(
        rt.lastfm_update_now_playing(
            "".into(),
            json!({"artist": "Daft Punk", "track": "Voyager"}).to_string()
        ),
        Err(FfiCoreError::SignInRequired { .. } | FfiCoreError::Runtime { .. })
    ));

    drop(rt);

    fs::write(
        local_dir.join("lastfm_session.json"),
        json!({"username": "AurelLfm", "sessionKey": "sk_persisted", "connectedAt": 1_760_000_000})
            .to_string(),
    )
    .unwrap();
    let rt_lfm = FfiSeaowRuntime::open(
        local_dir.to_string_lossy().into_owned(),
        config_dir.to_string_lossy().into_owned(),
    )
    .unwrap();
    let loaded_lfm: Value = serde_json::from_str(&rt_lfm.lastfm_status_json().unwrap()).unwrap();
    assert_eq!(loaded_lfm["connected"], true);
    assert_eq!(loaded_lfm["username"], "AurelLfm");
    rt_lfm.lastfm_logout().unwrap();
    let after_logout: Value = serde_json::from_str(&rt_lfm.lastfm_status_json().unwrap()).unwrap();
    assert_eq!(after_logout["connected"], false);
    assert!(!local_dir.join("lastfm_session.json").exists());

    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}
