//! Unit tests for offline track ownership, orphan cleanup, monotonic snapshot revisions, race
//! guards, `.seao` v2 container persistence/purge, cover GC, and HTTP range/UA helpers.

use std::collections::HashSet;
use std::fs;
use std::time::Duration;

use serde_json::json;

use seaowcore::offline::seao::{read_encrypted_blob, write_encrypted_blob};

use crate::auth::Auth;
use crate::ytm::model::{Entry, Kind, Lyrics};
use crate::ytm::USER_AGENT;

use super::download::{content_range_starts_at, is_browser_user_agent, stream_download_error};
use super::model::{OfflineCollectionRecord, OfflineTrackRecord};
use super::queue::{
    locked, PendingCollectionRequest, PendingDownload, QueueState, MAX_CONCURRENT_DOWNLOADS,
};
use super::store::OfflineStore;
use super::tests_sync::DownloadFixture;

#[test]
fn overlapping_collections_reserve_each_missing_track_once_and_keep_stable_batches() {
    let fixture = DownloadFixture::new("dedup");
    fixture.cache("saved");
    fixture.enqueue("A", &["saved", "shared", "shared", "onlyA", "../invalid"]);
    let shared_job = fixture.start("shared");
    fixture.enqueue("B", &["saved", "shared", "onlyA", "onlyB", "onlyB"]);
    let state = fixture.store.state_view(None);
    let a = state
        .collections
        .iter()
        .find(|collection| collection.id == "A")
        .unwrap();
    let b = state
        .collections
        .iter()
        .find(|collection| collection.id == "B")
        .unwrap();
    assert_eq!(a.track_ids, vec!["saved", "shared", "onlyA"]);
    assert_eq!(
        a.transfer_track_ids.as_deref(),
        Some(["shared".to_owned(), "onlyA".to_owned()].as_slice())
    );
    assert_eq!(
        b.transfer_track_ids.as_deref(),
        Some(["onlyB".to_owned()].as_slice())
    );
    assert_eq!((b.downloaded_count, b.total_count), (1, 4));
    assert_eq!(state.queue.len(), 3);
    assert_eq!(state.queue.iter().collect::<HashSet<_>>().len(), 3);
    fixture.cache("shared");
    locked(&fixture.store.queue).finish_job("shared", state.generation, shared_job);
    assert_eq!(
        fixture
            .store
            .state_view(None)
            .collections
            .iter()
            .find(|c| c.id == "A")
            .unwrap()
            .transfer_track_ids,
        a.transfer_track_ids
    );
    fixture.enqueue("B", &["saved", "shared", "onlyA", "onlyB"]);
    assert_eq!(
        fixture
            .store
            .state_view(None)
            .collections
            .iter()
            .find(|c| c.id == "B")
            .unwrap()
            .transfer_track_ids,
        Some(Vec::new())
    );
}

#[test]
fn removing_one_collection_keeps_shared_files_and_solo_ownership_survives_restart() {
    let fixture = DownloadFixture::new("solo");
    fixture.cache("shared");
    fixture.enqueue("A", &["shared"]);
    fixture.enqueue("B", &["shared"]);
    fixture.solo("shared");
    let original = fs::read(fixture.store.track_path("shared")).unwrap();
    fixture.store.remove_collection_data("VLA");
    assert_eq!(fs::read(fixture.store.track_path("shared")).unwrap(), original);
    fixture.store.remove_collection_data("B");
    assert_eq!(fixture.store.state_view(None).tracks.len(), 1);
    let reopened = OfflineStore::new(fixture.store.base_dir.clone(), fixture.store.auth.clone());
    assert!(reopened.get_encrypted_source("shared").is_some());
    assert!(locked(&reopened.index).owns_track("shared"));
    reopened.remove_track_data("shared");
    assert!(!reopened.track_path("shared").exists());
    assert!(!locked(&reopened.index).owns_track("shared"));
}

#[test]
fn last_collection_removal_deletes_only_unowned_files_and_cancels_only_orphan_jobs() {
    let fixture = DownloadFixture::new("remove");
    fixture.cache("saved");
    fixture.enqueue("A", &["saved", "shared", "onlyA", "solo"]);
    fixture.enqueue("B", &["saved", "shared", "onlyB"]);
    fixture.solo("solo");
    let shared = fixture.start("shared");
    let orphan = fixture.start("onlyA");
    fixture.store.remove_collection_data("A");
    assert!(fixture.store.track_path("saved").is_file());
    assert!(locked(&fixture.store.queue).is_current("shared", 0, shared));
    assert!(!locked(&fixture.store.queue).is_current("onlyA", 0, orphan));
    let stale_path = fixture.store.track_path("onlyA");
    assert_eq!(
        fixture
            .store
            .write_if_current(0, &fixture.key, Some(("onlyA", orphan)), || {
                fs::write(&stale_path, b"stale").map_err(|e| e.to_string())
            }),
        Err("aborted".into())
    );
    assert!(!stale_path.exists());
    fixture.store.remove_collection_data("B");
    assert!(!fixture.store.track_path("saved").exists());
    assert!(!locked(&fixture.store.queue).is_current("shared", 0, shared));
    assert_eq!(fixture.store.state_view(None).queue, vec!["solo"]);
    fixture.store.remove_track_data("solo");
    assert!(fixture.store.state_view(None).queue.is_empty());
}

#[test]
fn replacing_a_collection_detaches_its_old_orphans_and_preserves_other_collections() {
    let fixture = DownloadFixture::new("replace");
    fixture.cache("oldSaved");
    fixture.cache("sharedSaved");
    fixture.enqueue("A", &["oldSaved", "sharedSaved", "oldJob"]);
    fixture.enqueue("B", &["sharedSaved", "otherJob"]);
    let old_job = fixture.start("oldJob");
    fixture.enqueue("A", &["sharedSaved", "newJob"]);
    assert!(!fixture.store.track_path("oldSaved").exists());
    assert!(fixture.store.track_path("sharedSaved").is_file());
    assert!(!locked(&fixture.store.queue).is_current("oldJob", 0, old_job));
    let state = fixture.store.state_view(None);
    assert!(state.queue.contains(&"otherJob".to_owned()) && state.queue.contains(&"newJob".to_owned()));
    assert_eq!(
        state
            .collections
            .iter()
            .find(|c| c.id == "A")
            .unwrap()
            .transfer_track_ids,
        Some(vec!["newJob".to_owned()])
    );
    fixture.store.remove_track_data("sharedSaved");
    assert!(!fixture.store.track_path("sharedSaved").exists());
    assert!(fixture
        .store
        .state_view(None)
        .collections
        .iter()
        .all(|c| c.downloaded_count == 0));
}

#[test]
fn late_collection_resolution_cannot_restore_removed_or_purged_downloads() {
    let fixture = DownloadFixture::new("late");
    let stale = fixture
        .store
        .begin_collection_request("A", 0, &fixture.key)
        .unwrap();
    fixture.store.remove_collection_data("A");
    let enqueue = |generation, request| {
        fixture.store.prepare_enqueue(
            vec![DownloadFixture::entry("track")],
            "en",
            generation,
            &fixture.key,
            Some((DownloadFixture::collection("A"), request)),
        )
    };
    assert_eq!(enqueue(0, stale), Err("aborted".into()));
    assert!(fixture.store.state_view(None).collections.is_empty());
    let current = fixture
        .store
        .begin_collection_request("A", 0, &fixture.key)
        .unwrap();
    let old_guard = PendingCollectionRequest {
        queue: &fixture.store.queue,
        id: "A".into(),
        request: stale,
    };
    drop(old_guard);
    assert_eq!(enqueue(0, stale), Err("aborted".into()));
    enqueue(0, current).unwrap();
    let before_purge = fixture.store.state_view(None);
    fixture.store.purge_all(None);
    let after_purge = fixture.store.state_view(None);
    assert!(after_purge.generation > before_purge.generation && after_purge.revision > before_purge.revision);
    assert_eq!(enqueue(0, current), Err("aborted".into()));
    assert!(after_purge.queue.is_empty() && after_purge.collections.is_empty());
    fixture.enqueue("A", &["track"]);
    assert_eq!(fixture.store.state_view(None).queue, vec!["track"]);
}

#[test]
fn snapshots_and_current_progress_share_monotonic_revisions_and_reject_stale_jobs() {
    let fixture = DownloadFixture::new("revision");
    fixture.enqueue("A", &["track"]);
    let queued = fixture.store.state_view(None);
    let job = fixture.start("track");
    let progress_revision = locked(&fixture.store.queue)
        .set_progress("track", queued.generation, job, 55)
        .unwrap();
    let current = fixture.store.state_view(None);
    assert!(progress_revision > queued.revision);
    assert_eq!(current.revision, progress_revision);
    assert_eq!(current.progress.get("track"), Some(&55));
    let encoded = serde_json::to_value(&current).unwrap();
    assert_eq!(encoded["generation"], queued.generation);
    assert_eq!(encoded["revision"], progress_revision);
    assert_eq!(encoded["collections"][0]["transferTrackIds"], json!(["track"]));
    fixture.store.remove_collection_data("A");
    let removed = fixture.store.state_view(None);
    assert!(removed.revision > progress_revision);
    assert_eq!(
        locked(&fixture.store.queue).set_progress("track", queued.generation, job, 99),
        None
    );
    assert_eq!(fixture.store.state_view(None).revision, removed.revision);
}

#[test]
fn snapshots_wait_for_a_complete_mutation_before_observing_its_revision() {
    use std::sync::mpsc;
    let fixture = DownloadFixture::new("snapshot");
    fixture.enqueue("A", &["track"]);
    let job = fixture.start("track");
    let store = fixture.store.clone();
    let key = fixture.key;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mutation = std::thread::spawn(move || {
        store
            .write_if_current(0, &key, Some(("track", job)), || {
                locked(&store.queue).set_progress("track", 0, job, 80);
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(2)).unwrap();
                locked(&store.index).collections.clear();
                locked(&store.queue).changed();
                Ok(())
            })
            .unwrap();
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let store = fixture.store.clone();
    let (snapshot_tx, snapshot_rx) = mpsc::channel();
    let reader = std::thread::spawn(move || snapshot_tx.send(store.state_view(None)).unwrap());
    assert!(matches!(
        snapshot_rx.recv_timeout(Duration::from_millis(30)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    release_tx.send(()).unwrap();
    mutation.join().unwrap();
    let snapshot = snapshot_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    reader.join().unwrap();
    assert!(snapshot.collections.is_empty());
    assert_eq!(snapshot.revision, fixture.store.state_view(None).revision);
}

#[test]
fn older_indexes_migrate_unreferenced_solo_tracks_and_forget_only_unknown_batch_baselines() {
    let fixture = DownloadFixture::new("legacy");
    fixture.cache("solo");
    fixture.cache("shared");
    fixture.enqueue("A", &["shared", "shared"]);
    {
        let mut index = locked(&fixture.store.index);
        index.standalone_track_ids = None;
        index.collections[0].track_ids.push("shared".into());
        let mut duplicate = index.collections[0].clone();
        duplicate.id = "VLA".into();
        index.collections.push(duplicate);
        fixture.store.save_index(&index);
    }
    let reopened = OfflineStore::new(fixture.store.base_dir.clone(), fixture.store.auth.clone());
    let state = reopened.state_view(None);
    assert_eq!(state.collections.len(), 1);
    assert_eq!(state.collections[0].track_ids, vec!["shared"]);
    assert_eq!(state.collections[0].transfer_track_ids, None);
    assert!(serde_json::to_value(&state).unwrap()["collections"][0]
        .get("transferTrackIds")
        .is_none());
    reopened.remove_collection_data("A");
    assert!(reopened.track_path("solo").is_file());
    assert!(!reopened.track_path("shared").exists());
    assert_eq!(reopened.state_view(None).tracks.len(), 1);
}

#[test]
fn stream_errors_keep_http_status_without_the_signed_url() {
    let response: reqwest::Response = tauri::http::Response::builder()
        .status(403)
        .body("")
        .unwrap()
        .into();
    let error = response.error_for_status().unwrap_err().with_url(
        reqwest::Url::parse("https://media.example/videoplayback?ip=192.0.2.1&sig=private-signature")
            .unwrap(),
    );
    assert!(error.to_string().contains("private-signature"));
    let message = stream_download_error(error);
    assert!(message.contains("403"), "{message}");
    assert!(
        !message.contains("media.example")
            && !message.contains("192.0.2.1")
            && !message.contains("private-signature"),
        "{message}"
    );
}

#[test]
fn cancelling_then_restarting_a_track_keeps_the_new_job_alive() {
    let mut queue = QueueState::default();
    let old = queue.start_job("track");
    queue.cancel("track");
    assert!(!queue.is_current("track", 0, old));
    let new = queue.start_job("track");
    queue.in_progress.insert("track".into(), 55);
    queue.finish_job("track", 0, old);
    assert!(queue.is_current("track", 0, new));
    assert_eq!(queue.in_progress.get("track"), Some(&55));
    queue.finish_job("track", 0, new);
    assert!(queue.in_progress.is_empty());
}

#[test]
fn purging_releases_worker_slots_and_invalidates_old_jobs() {
    let mut queue = QueueState {
        active_workers: MAX_CONCURRENT_DOWNLOADS,
        ..Default::default()
    };
    let old_generation = queue.generation;
    let old = queue.start_job("track");
    queue.reset();
    assert_eq!(queue.active_workers, 0);
    let new = queue.start_job("track");
    queue.finish_job("track", old_generation, old);
    assert!(queue.is_current("track", queue.generation, new));
    assert!(!queue.is_current("track", old_generation, old));
}

#[test]
fn cancelled_and_purged_downloads_cannot_commit_files() {
    let dir = std::env::temp_dir().join(format!("seao-race-test-{}", std::process::id()));
    fs::create_dir_all(dir.join("auth")).unwrap();
    fs::write(
        dir.join("auth/identity.json"),
        r#"{"authuser":"0","cookie_header":"SAPISID=test","sapisid":"test"}"#,
    )
    .unwrap();
    let auth = Auth::new(dir.join("auth"));
    let key = auth.offline_key().unwrap();
    let store = OfflineStore::new(dir.join("offline"), auth);
    let old = locked(&store.queue).start_job("track");
    locked(&store.queue).cancel("track");
    let path = store.lyrics_path("track");
    let write = || fs::write(&path, b"lyrics").map_err(|e| e.to_string());
    assert_eq!(
        store.write_if_current(0, &key, Some(("track", old)), write),
        Err("aborted".into())
    );
    assert!(!path.exists());
    let new = locked(&store.queue).start_job("track");
    store
        .write_if_current(0, &key, Some(("track", new)), write)
        .unwrap();
    assert!(path.exists());
    store.purge_all(None);
    assert!(!path.exists());
    // Both track commits and a collection/cover response started before logout are rejected.
    assert_eq!(
        store.write_if_current(0, &key, Some(("track", new)), write),
        Err("aborted".into())
    );
    assert_eq!(
        store.write_if_current(0, &key, None, write),
        Err("aborted".into())
    );
    assert!(!path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn failed_download_cleanup_only_removes_its_own_temporary_file() {
    let dir = std::env::temp_dir().join(format!("seao-pending-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old_path = dir.join("track.seao.0.1.tmp");
    let new_path = dir.join("track.seao.0.2.tmp");
    fs::write(&old_path, b"old").unwrap();
    fs::write(&new_path, b"new").unwrap();
    drop(PendingDownload(old_path.clone()));
    assert!(!old_path.exists());
    assert_eq!(fs::read(&new_path).unwrap(), b"new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn removing_track_garbage_collects_unreferenced_covers() {
    let fixture = DownloadFixture::new("cover-gc");
    let cover_a = "aaaa1111aaaa1111aaaa1111";
    let cover_shared = "bbbb2222bbbb2222bbbb2222";
    write_encrypted_blob(&fixture.store.cover_path(cover_a), &fixture.key, b"img-a", "image/jpeg")
        .unwrap();
    write_encrypted_blob(
        &fixture.store.cover_path(cover_shared),
        &fixture.key,
        b"img-s",
        "image/jpeg",
    )
    .unwrap();
    fixture.cache("t1");
    fixture.cache("t2");
    {
        let mut idx = locked(&fixture.store.index);
        idx.tracks[0].cover_hash = Some(cover_a.into());
        idx.tracks[1].cover_hash = Some(cover_shared.into());
        fixture.store.save_index(&idx);
    }
    fixture.store.remove_track_data("t1");
    assert!(!fixture.store.cover_path(cover_a).exists());
    assert!(fixture.store.cover_path(cover_shared).is_file());
}

#[test]
fn offline_store_persists_encrypted_tracks_covers_lyrics_and_purges_on_logout() {
    let dir = std::env::temp_dir().join(format!("seao-store-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let auth = Auth::new(dir.join("auth"));
    let store = OfflineStore::new(dir.clone(), auth);
    let account_key = [0x5Au8; 32];
    let other_account_key = [0x11u8; 32];

    let track_id = "dQw4w9WgXcQ";
    let cover_hash = "0123456789abcdef0123456789abcdef01234567";
    let audio_bytes = b"simulated-opus-audio-stream-payload";
    let cover_bytes = b"simulated-jpeg-cover-bytes";

    let track_disk_len =
        write_encrypted_blob(&store.track_path(track_id), &account_key, audio_bytes, "audio/webm")
            .unwrap();
    write_encrypted_blob(&store.cover_path(cover_hash), &account_key, cover_bytes, "image/jpeg")
        .unwrap();

    let lyrics = Lyrics {
        lines: vec![
            crate::shared::ytm::model::LyricLine {
                text: "Line 1".into(),
                start_ms: Some(1000),
            },
            crate::shared::ytm::model::LyricLine {
                text: "Line 2".into(),
                start_ms: Some(2500),
            },
        ],
        synced: true,
        source: Some("LRCLIB".into()),
    };
    fs::write(store.lyrics_path(track_id), serde_json::to_vec(&lyrics).unwrap()).unwrap();

    {
        let mut idx = locked(&store.index);
        idx.tracks.push(OfflineTrackRecord {
            entry: Entry {
                kind: Kind::Track,
                id: track_id.into(),
                title: "Test Song".into(),
                artist: "Test Artist".into(),
                artist_id: None,
                artists: vec![],
                album: "Test Album".into(),
                album_id: Some("MPREb_test".into()),
                duration: 210,
                explicit: false,
                cover: Some("https://lh3.googleusercontent.com/test".into()),
                subtitle: String::new(),
                set_video_id: None,
                has_video_clip: false,
            },
            size_bytes: track_disk_len,
            mime_type: "audio/webm".into(),
            cover_hash: Some(cover_hash.into()),
            has_lyrics: true,
            downloaded_at: 1_700_000_000,
        });
        idx.collections.push(OfflineCollectionRecord {
            id: "MPREb_test".into(),
            kind: "album".into(),
            title: "Test Album".into(),
            subtitle: "2026".into(),
            artist: "Test Artist".into(),
            artist_id: None,
            description: "Offline album description".into(),
            cover: None,
            cover_hash: Some(cover_hash.into()),
            track_ids: vec![track_id.into()],
            downloaded_at: 1_700_000_000,
            source_complete: true,
            last_synced_at: None,
        });
        store.save_index(&idx);
    }

    // Verify cover decryption with matching account key and rejection with another account key
    let (dec_cover, cover_mime) =
        read_encrypted_blob(&store.cover_path(cover_hash), &account_key)
            .expect("cover should decrypt");
    assert_eq!(dec_cover, cover_bytes);
    assert_eq!(cover_mime, "image/jpeg");
    assert!(read_encrypted_blob(&store.cover_path(cover_hash), &other_account_key).is_err());

    // Verify cached lyrics and offline collection page
    let loaded_lyrics = store.get_lyrics(track_id).expect("lyrics should load");
    assert_eq!(loaded_lyrics.lines.len(), 2);
    let page = store
        .collection_page("album", "MPREb_test", None)
        .expect("collection page should resolve");
    assert_eq!(page.header.unwrap().title, "Test Album");
    assert_eq!(page.tracks.len(), 1);

    // Verify purge_all wipes all encrypted files and index
    store.purge_all(None);
    assert!(!store.track_path(track_id).exists());
    assert!(!store.cover_path(cover_hash).exists());
    assert!(store.get_lyrics(track_id).is_none());
    assert!(store.collection_page("album", "MPREb_test", None).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn offline_stream_ua_and_content_range_helpers_enforce_parity() {
    assert!(is_browser_user_agent(USER_AGENT));
    assert!(!is_browser_user_agent(
        "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/132.0.6808.3)"
    ));
    assert!(!is_browser_user_agent("Dalvik/2.1.0 (Linux; U; Android 14)"));

    assert!(content_range_starts_at(Some("bytes 65536-131071/200000"), 65536));
    assert!(!content_range_starts_at(Some("bytes 0-131071/200000"), 65536));
    assert!(!content_range_starts_at(None, 65536));
    assert!(!content_range_starts_at(Some("items 65536-100/200"), 65536));
}
