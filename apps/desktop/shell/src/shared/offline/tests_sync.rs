//! Unit tests for offline playlist synchronization, tombstone suppression, cancellation guards,
//! legacy index completion inheritance, and unplayable error cooldown classification.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use seaowcore::offline::seao::write_encrypted_blob;

use crate::auth::Auth;
use crate::ytm::model::{Entry, Header, Kind, Page};

use super::model::{EnqueueMode, OfflineCollectionRecord, OfflineTrackRecord};
use super::queue::{
    is_unplayable_sync_error, locked, PendingCollectionRequest, SYNC_COLLECTION_BATCH, SYNC_MAX_IDS,
};
use super::store::OfflineStore;

pub(super) struct DownloadFixture {
    pub(super) dir: PathBuf,
    pub(super) store: Arc<OfflineStore>,
    pub(super) key: [u8; 32],
}

impl DownloadFixture {
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("seao-ownership-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("auth")).unwrap();
        fs::write(
            dir.join("auth/identity.json"),
            r#"{"authuser":"0","cookie_header":"SAPISID=test","sapisid":"test"}"#,
        )
        .unwrap();
        let auth = Auth::new(dir.join("auth"));
        let key = auth.offline_key().unwrap();
        let store = OfflineStore::new(dir.join("offline"), auth);
        Self { dir, store, key }
    }

    pub(super) fn entry(id: &str) -> Entry {
        Entry {
            kind: Kind::Track,
            id: id.into(),
            title: id.into(),
            ..Entry::default()
        }
    }

    pub(super) fn collection(id: &str) -> OfflineCollectionRecord {
        OfflineCollectionRecord {
            id: id.into(),
            kind: "playlist".into(),
            title: id.into(),
            subtitle: String::new(),
            artist: String::new(),
            artist_id: None,
            description: String::new(),
            cover: None,
            cover_hash: None,
            track_ids: Vec::new(),
            downloaded_at: 1,
            source_complete: true,
            last_synced_at: None,
        }
    }

    pub(super) fn enqueue(&self, id: &str, tracks: &[&str]) {
        let generation = self.store.state_view(None).generation;
        let request = self
            .store
            .begin_collection_request(id, generation, &self.key)
            .unwrap();
        self.store
            .prepare_enqueue(
                tracks.iter().map(|id| Self::entry(id)).collect(),
                "en",
                generation,
                &self.key,
                Some((Self::collection(id), request)),
            )
            .unwrap();
    }

    pub(super) fn solo(&self, id: &str) {
        let generation = self.store.state_view(None).generation;
        self.store
            .prepare_enqueue(vec![Self::entry(id)], "en", generation, &self.key, None)
            .unwrap();
    }

    pub(super) fn sync(&self, id: &str, tracks: &[&str]) -> Result<(), String> {
        let generation = self.store.state_view(None).generation;
        let (record, request, _) = self
            .store
            .begin_sync_request(id, generation, &self.key)?;
        let _pending = PendingCollectionRequest {
            queue: &self.store.queue,
            id: id.into(),
            request,
        };
        let page = Page {
            header: Some(Header {
                title: format!("Updated {id}"),
                ..Header::default()
            }),
            tracks: tracks.iter().map(|id| Self::entry(id)).collect(),
            ..Page::default()
        };
        let record = self.store.synced_record(record, &page);
        self.store
            .prepare_enqueue_mode(
                page.tracks,
                "en",
                generation,
                &self.key,
                Some((record, request)),
                EnqueueMode::Sync,
            )
            .map(|_| ())
    }

    pub(super) fn cache(&self, id: &str) {
        write_encrypted_blob(
            &self.store.track_path(id),
            &self.key,
            b"audio payload",
            "audio/webm",
        )
        .unwrap();
        let mut index = locked(&self.store.index);
        index.tracks.retain(|track| track.entry.id != id);
        index.tracks.push(OfflineTrackRecord {
            entry: Self::entry(id),
            size_bytes: 77,
            downloaded_at: 1,
            mime_type: "audio/webm".into(),
            cover_hash: None,
            has_lyrics: false,
        });
        self.store.save_index(&index);
    }

    pub(super) fn start(&self, id: &str) -> u64 {
        let mut queue = locked(&self.store.queue);
        let at = queue
            .queued
            .iter()
            .position(|item| item.entry.id == id)
            .unwrap();
        queue.queued.remove(at);
        queue.start_job(id)
    }
}

impl Drop for DownloadFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn automatic_sync_adds_only_missing_tracks_and_extends_an_active_batch() {
    let fixture = DownloadFixture::new("sync-missing");
    fixture.cache("saved");
    fixture.enqueue("A", &["saved", "active"]);
    let active = fixture.start("active");
    locked(&fixture.store.queue).set_progress("active", 0, active, 55);
    fixture.sync("A", &["saved", "active", "new", "new"]).unwrap();
    let state = fixture.store.state_view(None);
    let collection = &state.collections[0];
    assert_eq!(collection.track_ids, vec!["saved", "active", "new"]);
    assert_eq!(collection.transfer_track_ids, Some(vec!["active".into(), "new".into()]));
    assert_eq!(collection.downloaded_at, 1, "the pin date must not change on every poll");
    assert_eq!(collection.title, "Updated A");
    assert!(collection.source_complete && collection.last_synced_at.is_some());
    assert_eq!((collection.downloaded_count, collection.total_count), (1, 3));
    assert_eq!(state.progress.get("active"), Some(&55));
    assert_eq!(state.queue.iter().collect::<HashSet<_>>().len(), 2);
    fixture.sync("A", &["saved", "active", "new"]).unwrap();
    assert_eq!(
        fixture.store.state_view(None).collections[0].transfer_track_ids,
        collection.transfer_track_ids
    );
}

#[test]
fn a_confirmed_empty_playlist_keeps_its_pin_and_collects_only_true_orphans() {
    let fixture = DownloadFixture::new("sync-empty");
    fixture.cache("shared");
    fixture.cache("orphan");
    fixture.enqueue("A", &["shared", "orphan"]);
    fixture.enqueue("B", &["shared"]);
    fixture.sync("A", &[]).unwrap();
    let state = fixture.store.state_view(None);
    let collection = state
        .collections
        .iter()
        .find(|collection| collection.id == "A")
        .unwrap();
    assert!(collection.source_complete && collection.track_ids.is_empty());
    assert_eq!((collection.downloaded_count, collection.total_count, collection.downloaded_at), (0, 0, 1));
    assert!(fixture.store.track_path("shared").is_file());
    assert!(!fixture.store.track_path("orphan").exists());
    assert_eq!(
        fixture
            .store
            .sync_candidates(Some(vec!["A".into()]), false)
            .unwrap(),
        vec!["A"]
    );
}

#[test]
fn incomplete_sync_cannot_replace_existing_membership_or_reclaim_files() {
    let fixture = DownloadFixture::new("sync-incomplete");
    fixture.cache("saved");
    fixture.enqueue("A", &["saved"]);
    let before = serde_json::to_value(fixture.store.state_view(None)).unwrap();
    let (mut record, request, _) = fixture
        .store
        .begin_sync_request("A", 0, &fixture.key)
        .unwrap();
    let _pending = PendingCollectionRequest {
        queue: &fixture.store.queue,
        id: "A".into(),
        request,
    };
    record.source_complete = false;
    assert_eq!(
        fixture.store.prepare_enqueue_mode(
            Vec::new(),
            "en",
            0,
            &fixture.key,
            Some((record, request)),
            EnqueueMode::Sync
        ),
        Err("collection_incomplete".into())
    );
    assert_eq!(serde_json::to_value(fixture.store.state_view(None)).unwrap(), before);
    assert!(fixture.store.get_encrypted_source("saved").is_some());
    let mut other_account = fixture.key;
    other_account[0] ^= 0xFF;
    let record = locked(&fixture.store.index).collections[0].clone();
    assert_eq!(
        fixture.store.prepare_enqueue_mode(
            vec![DownloadFixture::entry("new")],
            "en",
            0,
            &other_account,
            Some((record, request)),
            EnqueueMode::Sync
        ),
        Err("aborted".into())
    );
    assert_eq!(serde_json::to_value(fixture.store.state_view(None)).unwrap(), before);
}

#[test]
fn explicit_track_removals_survive_polling_and_restart_until_explicitly_reenabled() {
    let mut fixture = DownloadFixture::new("sync-tombstone");
    fixture.cache("track");
    fixture.enqueue("A", &["track"]);
    fixture.enqueue("B", &["track"]);
    fixture.store.remove_track_data("track");
    fixture.sync("A", &["track", "new"]).unwrap();
    fixture.sync("B", &["track"]).unwrap();
    assert!(!fixture.store.state_view(None).queue.contains(&"track".into()));
    assert!(!fixture.store.track_path("track").exists());
    let reopened = OfflineStore::new(fixture.store.base_dir.clone(), fixture.store.auth.clone());
    fixture.store = reopened;
    fixture.sync("A", &["track", "new"]).unwrap();
    assert!(!fixture.store.state_view(None).queue.contains(&"track".into()));
    fixture.solo("track");
    assert!(fixture.store.state_view(None).queue.contains(&"track".into()));
    assert!(!locked(&fixture.store.index).suppressed_track_ids.contains("track"));
    fixture.store.remove_track_data("track");
    fixture.enqueue("B", &["track"]);
    assert!(fixture.store.state_view(None).queue.contains(&"track".into()));
    fixture.store.remove_track_data("track");
    fixture.store.purge_all(None);
    assert!(locked(&fixture.store.index).suppressed_track_ids.is_empty());
}

#[test]
fn a_manual_collection_read_started_before_a_removal_cannot_undo_it() {
    let fixture = DownloadFixture::new("sync-removal-order");
    fixture.enqueue("A", &["track"]);
    let request = fixture
        .store
        .begin_collection_request("A", 0, &fixture.key)
        .unwrap();
    fixture.store.remove_track_data("track");
    fixture
        .store
        .prepare_enqueue(
            vec![DownloadFixture::entry("track")],
            "en",
            0,
            &fixture.key,
            Some((DownloadFixture::collection("A"), request)),
        )
        .unwrap();
    assert!(fixture.store.state_view(None).queue.is_empty());
    assert!(locked(&fixture.store.index).suppressed_track_ids.contains("track"));
    fixture.enqueue("A", &["track"]);
    assert_eq!(fixture.store.state_view(None).queue, vec!["track"]);
}

#[test]
fn sync_cancellation_guards_removal_repinning_and_purge_without_new_registrations() {
    let fixture = DownloadFixture::new("sync-cancel");
    fixture.enqueue("A", &["track"]);
    {
        let request = fixture
            .store
            .begin_collection_request("A", 0, &fixture.key)
            .unwrap();
        let _manual = PendingCollectionRequest {
            queue: &fixture.store.queue,
            id: "A".into(),
            request,
        };
        assert!(
            fixture.store.begin_sync_request("A", 0, &fixture.key).is_err(),
            "a sync must not replace an active manual request"
        );
    }
    let (record, request, cancel) = fixture
        .store
        .begin_sync_request("A", 0, &fixture.key)
        .unwrap();
    fixture.store.remove_collection_data("A");
    assert!(cancel.is_cancelled());
    assert!(fixture.store.begin_sync_request("A", 0, &fixture.key).is_err());
    fixture.enqueue("A", &["new"]);
    assert_eq!(
        fixture.store.prepare_enqueue_mode(
            vec![DownloadFixture::entry("track")],
            "en",
            0,
            &fixture.key,
            Some((record, request)),
            EnqueueMode::Sync
        ),
        Err("aborted".into())
    );
    let (_, _, cancel) = fixture
        .store
        .begin_sync_request("A", 0, &fixture.key)
        .unwrap();
    fixture.store.purge_all(None);
    assert!(cancel.is_cancelled());
    assert!(fixture.store.sync_candidates(None, true).unwrap().is_empty());
    assert!(fixture.store.begin_sync_request("A", 0, &fixture.key).is_err());
}

#[test]
fn sync_selection_preserves_mutation_priority_and_rotates_bounded_global_batches() {
    let fixture = DownloadFixture::new("sync-round-robin");
    for index in 0..12 {
        fixture.enqueue(&format!("P{index:02}"), &[]);
    }
    {
        let mut index = locked(&fixture.store.index);
        index.collections[0].kind = "podcast".into();
        index.collections[1].kind = "album".into();
    }
    assert_eq!(
        fixture
            .store
            .sync_candidates(
                Some(vec!["VLP10".into(), "P03".into(), "P10".into(), "unknown".into()]),
                true
            )
            .unwrap(),
        vec!["P10", "P03"]
    );
    assert!(fixture
        .store
        .sync_candidates(Some(Vec::new()), true)
        .unwrap()
        .is_empty());
    assert!(fixture
        .store
        .sync_candidates(Some(vec!["P10".into(); SYNC_MAX_IDS + 1]), true)
        .is_err());
    let first = fixture.store.sync_candidates(None, true).unwrap();
    let second = fixture.store.sync_candidates(None, true).unwrap();
    let covered: HashSet<_> = first
        .iter()
        .take(SYNC_COLLECTION_BATCH)
        .chain(second.iter().take(SYNC_COLLECTION_BATCH))
        .collect();
    assert_eq!(covered.len(), 10);
    assert!(!first.contains(&"P00".into()) && !first.contains(&"P01".into()));
}

#[test]
fn legacy_collection_completion_is_inherited_without_inventing_a_sync_timestamp() {
    let fixture = DownloadFixture::new("sync-legacy");
    fixture.enqueue("A", &["track"]);
    let path = fixture.store.base_dir.join("index.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let collection = value["collections"][0].as_object_mut().unwrap();
    collection.remove("sourceComplete");
    collection.remove("lastSyncedAt");
    value.as_object_mut().unwrap().remove("suppressedTrackIds");
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let reopened = OfflineStore::new(fixture.store.base_dir.clone(), fixture.store.auth.clone());
    let state = reopened.state_view(None);
    assert!(state.collections[0].source_complete);
    assert_eq!(state.collections[0].last_synced_at, None);
    assert_eq!(reopened.sync_candidates(None, false).unwrap(), vec!["A"]);
    assert!(locked(&reopened.index).suppressed_track_ids.is_empty());
}

#[test]
fn unplayable_sync_error_classification_separates_permanent_from_transient() {
    // Permanent unplayability across clients -> cool down background sync
    assert!(is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: track not playable (UNPLAYABLE: Video unavailable); ANDROID_VR: track not playable (ERROR: This video is unavailable))"
    ));
    assert!(is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: track not playable (UNPLAYABLE: Video unavailable); ANDROID_VR: track not playable (LOGIN_REQUIRED: Sign in to confirm you're not a bot)) and yt-dlp is unavailable"
    ));
    assert!(is_unplayable_sync_error(
        "yt-dlp found no stream (exit code: 1): ERROR: [youtube] id: Video unavailable"
    ));

    // Recoverable / transport / auth / solver failures -> never cool down
    assert!(!is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: track not playable (UNPLAYABLE: The page needs to be reloaded.); ANDROID_VR: track not playable (LOGIN_REQUIRED))"
    ));
    assert!(!is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: track not playable (UNPLAYABLE: Video unavailable); ANDROID_VR: mobile player status 400)"
    ));
    assert!(!is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: web solver timed out; ANDROID_VR: track not playable (LOGIN_REQUIRED))"
    ));
    assert!(!is_unplayable_sync_error(
        "direct lookup failed (WEB_REMIX: track not playable (LOGIN_REQUIRED: Sign in to confirm you're not a bot); ANDROID_VR: track not playable (LOGIN_REQUIRED))"
    ));
    assert!(!is_unplayable_sync_error("stream HTTP 403"));
    assert!(!is_unplayable_sync_error("aborted"));
}

#[test]
fn automatic_sync_skips_recently_unplayable_tracks_until_manual_retry_or_reset() {
    let fixture = DownloadFixture::new("sync-unplayable-cooldown");
    fixture.cache("saved");
    fixture.enqueue("A", &["saved", "dead"]);
    let job = fixture.start("dead");
    {
        let mut q = locked(&fixture.store.queue);
        q.note_unplayable_for_sync("dead", 0, job);
        q.finish_job("dead", 0, job);
    }

    // Background sync skips the unplayable track while still downloading newly added tracks
    fixture.sync("A", &["saved", "dead", "fresh"]).unwrap();
    let state = fixture.store.state_view(None);
    assert_eq!(state.queue, vec!["fresh"]);
    assert_eq!(state.collections[0].track_ids, vec!["saved", "dead", "fresh"]);

    // Manual download explicitly clears the cooldown so the user can retry immediately
    fixture.solo("dead");
    let state = fixture.store.state_view(None);
    assert!(state.queue.contains(&"dead".to_owned()));

    // Reset (e.g. sign-out / account switch) clears the cooldown map
    let job2 = fixture.start("dead");
    locked(&fixture.store.queue).note_unplayable_for_sync("dead", 0, job2);
    locked(&fixture.store.queue).reset();
    assert!(!locked(&fixture.store.queue).is_unplayable_cooled_down("dead"));
}
