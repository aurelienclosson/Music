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
