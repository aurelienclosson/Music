//! Unit tests for [`super::SeaowRuntime`] verifying v1.0.x identity migration, offline-first
//! stream resolution, encrypted cover decryption, 4-tier lyrics cache hits, and atomic cache +
//! resolver + vault purge on sign-out.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::audio::Quality;
use crate::catalog::model::{LyricLine, Lyrics, Page};
use crate::offline::seao::write_encrypted_blob;

use super::{ResolvedPlaybackSource, SeaowRuntime};

fn temp_dirs(label: &str) -> (PathBuf, PathBuf) {
    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    let base = std::env::temp_dir().join(format!("seaow-runtime-{label}-{hex}"));
    (base.join("local"), base.join("config"))
}

fn write_v1_identity(local_dir: &Path) {
    fs::create_dir_all(local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x42u8; 32]).unwrap();
    let legacy = json!({
        "authuser": "0",
        "page_id": null,
        "cookie_header": "SAPISID=legacy_sap_123; SID=abc",
        "sapisid": "legacy_sap_123",
        "cookie_scope_version": 1,
        "name": "Aurelien Closson"
    });
    fs::write(local_dir.join("identity.json"), legacy.to_string()).unwrap();
}

#[tokio::test]
async fn runtime_migrates_v1_identity_resolves_offline_first_and_purges_on_sign_out() {
    let (local_dir, config_dir) = temp_dirs("offline-first");
    write_v1_identity(&local_dir);

    let rt = SeaowRuntime::open(local_dir.clone(), config_dir.clone()).expect("open runtime");
    let snap = rt.auth_snapshot();
    assert!(snap.signed_in);
    assert_eq!(snap.full_name, "Aurelien Closson");
    let vault_key = rt.offline_vault_key().expect("v1 vault key derived");

    let audio_bytes = vec![0x5Au8; 4096];
    write_encrypted_blob(
        &rt.offline().track_path("dQw4w9WgXcQ"),
        &vault_key,
        &audio_bytes,
        "audio/mp4",
    )
    .unwrap();
    let cover_url = "https://lh3.googleusercontent.com/rt_cover=w120-h120";
    rt.offline()
        .store_cover_bytes(cover_url, b"\xff\xd8\xff\xe0COVER", "image/jpeg", &vault_key)
        .unwrap();
    rt.offline()
        .write_cached_lyrics(
            "dQw4w9WgXcQ",
            &Lyrics {
                lines: vec![LyricLine {
                    text: "Offline lyric".into(),
                    start_ms: Some(1000),
                }],
                synced: true,
                source: Some("Offline".into()),
            },
        )
        .unwrap();

    rt.ytm().set_cached_page("home:en".into(), Page::default());
    assert!(rt.ytm().get_cached_page("home:en").is_some());

    // Record local taste signal and verify taste.json persists inside local_dir.
    rt.taste_record_signal(crate::taste::TasteSignal {
        kind: crate::taste::TasteSignalKind::Completed,
        track: crate::taste::TasteTrackCandidate {
            id: "dQw4w9WgXcQ".into(),
            title: "Never Gonna Give You Up".into(),
            artist: "Rick Astley".into(),
            album: "Whenever You Need Somebody".into(),
            duration_secs: 213,
            cover_url: None,
            has_video_clip: false,
        },
        context: crate::taste::ListeningContext::new(10),
        listened_secs: Some(213),
        timestamp_secs: Some(1_760_000_000),
    })
    .unwrap();
    assert!(local_dir.join("taste.json").exists());
    assert_eq!(rt.taste().summary().total_signals, 1);

    // Explicit reset_taste_profile clears signals and removes taste.json; re-record to test sign_out wipe too.
    rt.reset_taste_profile().expect("reset taste profile");
    assert!(!local_dir.join("taste.json").exists());
    assert_eq!(rt.taste().summary().total_signals, 0);
    rt.taste_record_signal(crate::taste::TasteSignal {
        kind: crate::taste::TasteSignalKind::Liked,
        track: crate::taste::TasteTrackCandidate {
            id: "dQw4w9WgXcQ".into(),
            title: "Never Gonna Give You Up".into(),
            artist: "Rick Astley".into(),
            album: "Whenever You Need Somebody".into(),
            duration_secs: 213,
            cover_url: None,
            has_video_clip: false,
        },
        context: crate::taste::ListeningContext::new(10),
        listened_secs: None,
        timestamp_secs: Some(1_760_000_010),
    })
    .unwrap();
    assert!(local_dir.join("taste.json").exists());

    let resolved = rt
        .resolve_audio("dQw4w9WgXcQ", Quality::High)
        .await
        .expect("offline resolve succeeds");
    match resolved {
        ResolvedPlaybackSource::Offline {
            track_id,
            offline_seao_path,
            mime_type,
            total_bytes,
            ..
        } => {
            assert_eq!(track_id, "dQw4w9WgXcQ");
            assert_eq!(offline_seao_path, rt.offline().track_path("dQw4w9WgXcQ"));
            assert_eq!(mime_type, "audio/mp4");
            assert_eq!(total_bytes, 4096);
        }
        ResolvedPlaybackSource::Stream { .. } => panic!("expected offline playback source"),
    }

    let (cover_plain, cover_mime) = rt.read_offline_cover(cover_url).unwrap();
    assert_eq!(cover_plain, b"\xff\xd8\xff\xe0COVER");
    assert_eq!(cover_mime, "image/jpeg");

    let lyrics = rt.lyrics("dQw4w9WgXcQ", "en", None).await.unwrap();
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines[0].text, "Offline lyric");

    rt.sign_out().expect("sign out");
    assert!(!rt.auth_snapshot().signed_in);
    assert!(rt.offline_vault_key().is_none());
    assert!(rt.ytm().get_cached_page("home:en").is_none());
    assert!(!rt.offline().track_path("dQw4w9WgXcQ").exists());
    assert!(!local_dir.join("taste.json").exists());
    assert_eq!(rt.taste().summary().total_signals, 0);
    assert!(rt.resolve_audio("dQw4w9WgXcQ", Quality::High).await.is_err());

    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}

#[tokio::test]
async fn runtime_account_switch_flushes_cache_resets_resolver_and_purges_old_vault() {
    let (local_dir, config_dir) = temp_dirs("switch");
    let rt = SeaowRuntime::open(local_dir.clone(), config_dir.clone()).expect("open runtime");

    let menu_a = json!({
        "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Alice" }] },
            "channelId": "UCalice01234567890123456"
        },
        "paid": "https://www.youtube.com/paid_memberships"
    });
    let menu_b = json!({
        "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Bob" }] },
            "channelId": "UCbob0123456789012345678"
        },
        "paid": "https://www.youtube.com/paid_memberships"
    });

    rt.auth()
        .verify_and_commit_cookies_with(
            "SAPISID=sap_alice; SID=1".into(),
            Some("0".into()),
            None,
            1,
            |_| async move { Ok(menu_a) },
            |_| async move { Ok(json!({})) },
        )
        .await
        .expect("commit Alice");
    let key_a = rt.offline_vault_key().expect("Alice vault key");
    write_encrypted_blob(&rt.offline().track_path("aliceTrack"), &key_a, b"audioA", "audio/webm")
        .unwrap();
    rt.ytm().set_cached_page("home:en".into(), Page::default());
    rt.taste_record_signal(crate::taste::TasteSignal {
        kind: crate::taste::TasteSignalKind::Liked,
        track: crate::taste::TasteTrackCandidate {
            id: "aliceTrack".into(),
            title: "Alice Track".into(),
            artist: "Alice Artist".into(),
            album: String::new(),
            duration_secs: 180,
            cover_url: None,
            has_video_clip: false,
        },
        context: crate::taste::ListeningContext::new(20),
        listened_secs: None,
        timestamp_secs: Some(1_760_000_000),
    })
    .unwrap();
    assert!(rt.offline().track_path("aliceTrack").exists());
    assert!(local_dir.join("taste.json").exists());

    // Switch to Bob with a different authuser so vault key changes too.
    rt.auth()
        .verify_and_commit_cookies_with(
            "SAPISID=sap_bob; SID=2".into(),
            Some("1".into()),
            None,
            1,
            |_| async move { Ok(menu_b) },
            |_| async move { Ok(json!({})) },
        )
        .await
        .expect("commit Bob");

    let key_b = rt.offline_vault_key().expect("Bob vault key");
    assert_ne!(key_a, key_b);
    assert_eq!(rt.auth_snapshot().full_name, "Bob");
    assert!(rt.ytm().get_cached_page("home:en").is_none());
    assert!(!rt.offline().track_path("aliceTrack").exists());
    assert!(!local_dir.join("taste.json").exists());
    assert_eq!(rt.taste().summary().total_signals, 0);

    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}

#[test]
fn offline_collection_title_never_persists_or_serves_raw_youtube_ids() {
    use crate::offline::manager::{OfflineCollectionRecord, OfflineManager};
    use crate::offline::resolve_safe_collection_title;

    assert_eq!(
        resolve_safe_collection_title(Some("PLCsHQTaZQCjA"), None, None, "playlist", "PLCsHQTaZQCjA"),
        "Playlist"
    );
    assert_eq!(
        resolve_safe_collection_title(Some("VLPLCsHQTaZQCjA"), Some("Road Trip"), None, "playlist", "PLCsHQTaZQCjA"),
        "Road Trip"
    );
    assert_eq!(
        resolve_safe_collection_title(Some("OLAK5uy_1234567890"), None, Some("Discovery"), "album", "OLAK5uy_1234567890"),
        "Discovery"
    );
    assert_eq!(
        resolve_safe_collection_title(Some("MPREb_1234567890"), None, None, "album", "MPREb_1234567890"),
        "Album"
    );
    assert_eq!(
        resolve_safe_collection_title(Some("MPSP1234567890"), None, None, "podcast", "MPSP1234567890"),
        "Podcast"
    );
    assert_eq!(
        resolve_safe_collection_title(Some("RDAMVMdQw4w9WgXcQ"), None, None, "playlist", "RDAMVMdQw4w9WgXcQ"),
        "Playlist"
    );

    // Human titles starting with PL/RD/LL/OLAK/MPSP/UU must NEVER be mangled.
    for (title, kind, id) in [
        ("PLANET HER", "album", "MPREb_doja"),
        ("PLASTIC BEACH", "album", "MPREb_gorillaz"),
        ("PLayer One", "playlist", "PLabc1234567"),
        ("PLanet Earth", "playlist", "PLabc1234567"),
        ("PLAYLIST 2026", "playlist", "PLabc1234567"),
        ("PLUIE D'AUTOMNE", "playlist", "PLabc1234567"),
        ("PLAYGROUND", "album", "MPREb_12345"),
        ("RDV au soleil", "playlist", "PLabc1234567"),
        ("LL Cool J Hits", "playlist", "PLabc1234567"),
        ("OLAK Summer Vibes", "playlist", "PLabc1234567"),
        ("MPSP Fan Show", "podcast", "MPSP1234567"),
        ("UUU Symphony", "playlist", "PLabc1234567"),
    ] {
        assert_eq!(
            resolve_safe_collection_title(Some(title), None, None, kind, id),
            title,
            "human title {title:?} must stay intact"
        );
    }

    // Fresh upsert_collection refuses to persist raw IDs to disk or serve them via snapshot()/page().
    let (local_dir, _) = temp_dirs("heal-title");
    let offline_dir = local_dir.join("offline");
    let mgr = OfflineManager::new(offline_dir.clone());
    for (id, kind, raw_title, expected) in [
        ("VLVLPLCsHQTaZQCjA", "playlist", "PLCsHQTaZQCjA", "Playlist"),
        ("OLAK5uy_test", "album", "OLAK5uy_test", "Album"),
        ("RDAMVMtest", "playlist", "RDAMVMtest", "Playlist"),
        ("MPREb_test", "album", "MPREb_test", "Album"),
        ("MPSPtest", "podcast", "MPSPtest", "Podcast"),
        ("PLhuman001", "playlist", "PLayer One", "PLayer One"),
    ] {
        mgr.upsert_collection(OfflineCollectionRecord {
            id: id.into(),
            kind: kind.into(),
            title: raw_title.into(),
            subtitle: String::new(),
            artist: String::new(),
            artist_id: None,
            description: String::new(),
            cover: None,
            cover_hash: None,
            track_ids: Vec::new(),
            downloaded_at: 1_760_000_000,
            source_complete: true,
            last_synced_at: None,
        })
        .unwrap();
        let page = mgr.collection_page(kind, id).expect("offline collection page");
        assert_eq!(page.header.unwrap().title, expected);
    }

    let snap = mgr.snapshot();
    assert_eq!(
        snap.collections.iter().find(|c| c.id == "PLCsHQTaZQCjA").unwrap().title,
        "Playlist"
    );
    assert_eq!(
        snap.collections.iter().find(|c| c.id == "PLhuman001").unwrap().title,
        "PLayer One"
    );
    let persisted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(offline_dir.join("index.json")).unwrap()).unwrap();
    let persisted_pl = persisted["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "PLCsHQTaZQCjA")
        .unwrap();
    assert_eq!(persisted_pl["title"], "Playlist");
    drop(mgr);

    // Pre-existing legacy index.json with raw IDs heals on cold reload in snapshot(), page(), & disk.
    let legacy_index = json!({
        "tracks": [],
        "collections": [
            {
                "id": "VLPLCsHQTaZQCjA",
                "kind": "playlist",
                "title": "VLPLCsHQTaZQCjA",
                "trackIds": [],
                "downloadedAt": 1_760_000_000u64,
                "sourceComplete": true
            },
            {
                "id": "MPREb_doja",
                "kind": "album",
                "title": "PLANET HER",
                "trackIds": [],
                "downloadedAt": 1_760_000_001u64,
                "sourceComplete": true
            }
        ],
        "standaloneTrackIds": []
    });
    fs::write(offline_dir.join("index.json"), legacy_index.to_string()).unwrap();

    let reloaded = OfflineManager::new(offline_dir.clone());
    let reloaded_snap = reloaded.snapshot();
    assert_eq!(
        reloaded_snap
            .collections
            .iter()
            .find(|c| c.id == "PLCsHQTaZQCjA")
            .unwrap()
            .title,
        "Playlist"
    );
    assert_eq!(
        reloaded_snap
            .collections
            .iter()
            .find(|c| c.id == "MPREb_doja")
            .unwrap()
            .title,
        "PLANET HER"
    );
    assert_eq!(
        reloaded
            .collection_page("playlist", "PLCsHQTaZQCjA")
            .unwrap()
            .header
            .unwrap()
            .title,
        "Playlist"
    );
    let healed_disk: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(offline_dir.join("index.json")).unwrap()).unwrap();
    assert_eq!(
        healed_disk["collections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "PLCsHQTaZQCjA")
            .unwrap()["title"],
        "Playlist"
    );

    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}

#[tokio::test]
async fn runtime_page_falls_back_to_offline_collection_when_online_returns_empty_and_clean_error_on_miss() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::time::Duration;

    use crate::error::contains_jargon_or_sentinel;
    use crate::offline::manager::OfflineCollectionRecord;
    use crate::ytm::{AnonymousAuthProvider, YtmClient};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let body = json!({
            "responseContext": {},
            "microformat": { "microformatDataRenderer": { "noindex": true } }
        })
        .to_string();
        for stream in listener.incoming().take(4) {
            let Ok(mut stream) = stream else { break };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });

    let (local_dir, config_dir) = temp_dirs("page-fallback");
    let base_rt = SeaowRuntime::open(local_dir.clone(), config_dir.clone()).expect("open runtime");
    let mock_url = format!("http://{addr}");
    let mock_ytm = Arc::new(YtmClient::with_endpoints(
        Arc::new(AnonymousAuthProvider),
        &mock_url,
        &mock_url,
        &mock_url,
    ));
    let rt = SeaowRuntime {
        auth: Arc::clone(&base_rt.auth),
        ytm: mock_ytm,
        resolver: Arc::clone(&base_rt.resolver),
        offline: Arc::clone(&base_rt.offline),
        taste: Arc::clone(&base_rt.taste),
        connect: Arc::clone(&base_rt.connect),
        lastfm: Arc::clone(&base_rt.lastfm),
        lastfm_session: Arc::clone(&base_rt.lastfm_session),
        local_dir: base_rt.local_dir.clone(),
        config_dir: base_rt.config_dir.clone(),
        offline_dir: base_rt.offline_dir.clone(),
    };

    // Without offline copy: returns clean zero-jargon consumer error (never "not_found" storage copy).
    let err = rt.page("playlist", "PLCsHQTaZQCjA", "fr").await.unwrap_err();
    assert!(!contains_jargon_or_sentinel(&err), "error leaked jargon: {err:?}");
    assert_eq!(err, "This content is unavailable right now.");

    // Once saved offline: transparently falls back to offline collection with clean title.
    rt.offline
        .upsert_collection(OfflineCollectionRecord {
            id: "PLCsHQTaZQCjA".into(),
            kind: "playlist".into(),
            title: "My Offline Mix".into(),
            subtitle: String::new(),
            artist: String::new(),
            artist_id: None,
            description: String::new(),
            cover: None,
            cover_hash: None,
            track_ids: Vec::new(),
            downloaded_at: 1_760_000_000,
            source_complete: true,
            last_synced_at: None,
        })
        .unwrap();

    let fallback = rt
        .page("playlist", "VLPLCsHQTaZQCjA", "fr")
        .await
        .expect("should fall back to offline collection");
    assert_eq!(fallback.header.unwrap().title, "My Offline Mix");

    let _ = server.join();
    let _ = fs::remove_dir_all(local_dir.parent().unwrap());
}

