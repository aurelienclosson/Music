//! Unit tests for immutable OTA UI staging, journal recovery, rollback, quarantine,
//! garbage collection, and symlink/junction traversal protection.

use std::{fs, path::PathBuf};

use super::super::manifest::tests::{policy, verified, FIXTURE_KEY};
use super::fs_ops::{nonce, remove_tree_checked};
use super::{Journal, UiStore, VerifiedBundle};

struct Fixture {
    dir: PathBuf,
    store: UiStore,
}

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("seaow-ui-store-{}", nonce()));
        Self {
            store: UiStore::open(&dir).unwrap(),
            dir,
        }
    }

    fn install(&self, sequence: u64) -> VerifiedBundle {
        let mut stage = self.store.begin_stage(verified(sequence)).unwrap();
        stage.write_file("index.html", b"test").unwrap();
        stage.write_file("_app/app.js", b"void 0;").unwrap();
        stage.finish().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = remove_tree_checked(&self.dir);
    }
}

const TOKEN_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TOKEN_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn incomplete_or_cancelled_staging_never_becomes_an_installed_generation() {
    let fixture = Fixture::new();
    let mut stage = fixture.store.begin_stage(verified(1)).unwrap();
    stage.write_file("index.html", b"test").unwrap();
    assert_eq!(stage.finish().unwrap_err(), "ui_bundle_incomplete");
    assert_eq!(
        fs::read_dir(fixture.dir.join("bundles")).unwrap().count(),
        0
    );
    assert_eq!(
        fs::read_dir(fixture.dir.join("staging")).unwrap().count(),
        0
    );
    assert_eq!(fixture.store.state().unwrap(), Journal::default());
}

#[test]
fn only_listed_exact_hashes_and_sizes_can_enter_a_complete_bundle() {
    let fixture = Fixture::new();
    let mut stage = fixture.store.begin_stage(verified(1)).unwrap();
    assert_eq!(
        stage.write_file("../index.html", b"test").unwrap_err(),
        "ui_asset_unlisted"
    );
    assert_eq!(
        stage.write_file("index.html", b"evil").unwrap_err(),
        "ui_asset_integrity"
    );
    assert_eq!(
        stage.write_file("index.html", b"test!").unwrap_err(),
        "ui_asset_integrity"
    );
    stage.write_file("index.html", b"test").unwrap();
    assert_eq!(
        stage.write_file("index.html", b"test").unwrap_err(),
        "ui_asset_duplicate"
    );
    stage.write_file("_app/app.js", b"void 0;").unwrap();
    let bundle = stage.finish().unwrap();
    assert_eq!(bundle.files["/index.html"].as_ref(), b"test");
    assert_eq!(fixture.store.state().unwrap().current, None);
    assert!(fixture
        .store
        .load_bundle(bundle.manifest.digest(), FIXTURE_KEY, &policy())
        .is_ok());
}

#[test]
fn startup_rechecks_resources_and_rejects_corruption_or_unlisted_files() {
    let fixture = Fixture::new();
    let bundle = fixture.install(1);
    let assets = fixture
        .dir
        .join("bundles")
        .join(bundle.manifest.digest())
        .join("assets");
    fs::write(assets.join("index.html"), b"evil").unwrap();
    assert_eq!(
        fixture
            .store
            .load_bundle(bundle.manifest.digest(), FIXTURE_KEY, &policy())
            .unwrap_err(),
        "ui_asset_integrity"
    );
    fs::write(assets.join("index.html"), b"test").unwrap();
    fs::write(assets.join("extra.js"), b"extra").unwrap();
    assert_eq!(
        fixture
            .store
            .load_bundle(bundle.manifest.digest(), FIXTURE_KEY, &policy())
            .unwrap_err(),
        "ui_asset_unlisted"
    );
    assert_eq!(
        bundle.files["/index.html"].as_ref(),
        b"test",
        "served snapshots do not change with their files"
    );
}

#[test]
fn boot_confirmation_is_token_bound_and_persists_as_last_good() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    let trial = fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    assert_eq!(trial.current.as_deref(), Some(bundle.manifest.digest()));
    assert_eq!(trial.last_good, None);
    assert_eq!(
        fixture.store.confirm_trial(TOKEN_B, 101).unwrap_err(),
        "ui_trial_stale"
    );
    let healthy = fixture.store.confirm_trial(TOKEN_A, 101).unwrap();
    assert!(healthy.pending.is_none());
    assert_eq!(healthy.current, healthy.last_good);
    let mut reopened = UiStore::open(&fixture.dir).unwrap();
    assert_eq!(reopened.recover_after_restart().unwrap(), healthy);
}

#[test]
fn interrupted_trial_rolls_back_to_embedded_without_lowering_high_water() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    let mut reopened = UiStore::open(&fixture.dir).unwrap();
    let restored = reopened.recover_after_restart().unwrap();
    assert_eq!(restored.current, None);
    assert_eq!(restored.highest_accepted_sequence, 1);
    assert!(restored.quarantined.contains(bundle.manifest.digest()));
    assert_eq!(
        reopened.check_candidate(&bundle.manifest).unwrap_err(),
        "ui_release_quarantined"
    );
}

#[test]
fn failed_new_generation_falls_back_to_verified_older_last_good() {
    let mut fixture = Fixture::new();
    let first = fixture.install(1);
    fixture
        .store
        .begin_trial(&first.manifest, TOKEN_A, 100, 30)
        .unwrap();
    fixture.store.confirm_trial(TOKEN_A, 101).unwrap();
    let second = fixture.install(2);
    fixture
        .store
        .begin_trial(&second.manifest, TOKEN_B, 200, 30)
        .unwrap();
    let restored = fixture.store.expire_trial(230).unwrap();
    assert_eq!(restored.current.as_deref(), Some(first.manifest.digest()));
    assert_eq!(restored.highest_accepted_sequence, 2);
    assert_eq!(
        fixture.store.check_candidate(&first.manifest).unwrap_err(),
        "ui_release_replay"
    );
    assert!(fixture.store.check_candidate(&verified(3)).is_ok());
}

#[test]
fn expired_or_pretrial_clock_cannot_confirm_a_failed_boot() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    assert_eq!(
        fixture.store.confirm_trial(TOKEN_A, 130).unwrap_err(),
        "ui_trial_expired"
    );
    assert_eq!(
        fixture.store.confirm_trial(TOKEN_A, 99).unwrap_err(),
        "ui_trial_expired"
    );
    assert!(fixture.store.expire_trial(129).unwrap().pending.is_some());
    assert!(fixture.store.expire_trial(99).unwrap().pending.is_none());
}

#[test]
fn incomplete_journal_temp_is_ignored_but_committed_corruption_is_not_downgraded() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    fs::write(fixture.dir.join("journal/interrupted.tmp"), b"{").unwrap();
    assert!(fixture.store.state().unwrap().pending.is_some());
    fs::write(
        fixture.dir.join("journal/00000000000000000002-abc.json"),
        b"{",
    )
    .unwrap();
    assert_eq!(fixture.store.state().unwrap_err(), "ui_journal_corrupt");
}

#[test]
fn staging_cleanup_never_removes_installed_files_or_journal() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    let abandoned = fixture.dir.join("staging/abandoned");
    fs::create_dir(&abandoned).unwrap();
    fs::write(abandoned.join("partial.js"), b"partial").unwrap();
    fixture.store.remove_abandoned_staging().unwrap();
    assert_eq!(
        fs::read_dir(fixture.dir.join("staging")).unwrap().count(),
        0
    );
    assert!(fixture
        .store
        .load_bundle(bundle.manifest.digest(), FIXTURE_KEY, &policy())
        .is_ok());
    assert!(fixture.store.state().unwrap().pending.is_some());
}

#[test]
fn corrupted_last_good_recovers_to_embedded_without_accepting_remote_replay() {
    let mut fixture = Fixture::new();
    let bundle = fixture.install(1);
    fixture
        .store
        .begin_trial(&bundle.manifest, TOKEN_A, 100, 30)
        .unwrap();
    fixture.store.confirm_trial(TOKEN_A, 101).unwrap();
    let restored = fixture
        .store
        .reject_current(bundle.manifest.digest())
        .unwrap();
    assert_eq!(restored.current, None);
    assert_eq!(restored.last_good, None);
    assert_eq!(restored.highest_accepted_sequence, 1);
    assert!(restored.quarantined.contains(bundle.manifest.digest()));
}

#[test]
fn garbage_collection_preserves_current_and_retained_candidate() {
    let mut fixture = Fixture::new();
    let first = fixture.install(1);
    fixture
        .store
        .begin_trial(&first.manifest, TOKEN_A, 100, 30)
        .unwrap();
    fixture.store.confirm_trial(TOKEN_A, 101).unwrap();
    let second = fixture.install(2);
    let third = fixture.install(3);
    fixture
        .store
        .garbage_collect(&[third.manifest.digest()])
        .unwrap();
    assert!(fixture
        .store
        .load_bundle(first.manifest.digest(), FIXTURE_KEY, &policy())
        .is_ok());
    assert!(fixture
        .store
        .load_bundle(second.manifest.digest(), FIXTURE_KEY, &policy())
        .is_err());
    assert!(fixture
        .store
        .load_bundle(third.manifest.digest(), FIXTURE_KEY, &policy())
        .is_ok());
    assert_eq!(fixture.store.state().unwrap().highest_accepted_sequence, 1);
}

#[test]
fn append_only_journal_compacts_old_snapshots_without_losing_high_water() {
    let mut fixture = Fixture::new();
    for _ in 0..24 {
        let mut state = fixture.store.state().unwrap();
        state.highest_accepted_sequence += 1;
        fixture.store.append_state(state).unwrap();
    }
    assert_eq!(fixture.store.state().unwrap().highest_accepted_sequence, 24);
    assert_eq!(
        fs::read_dir(fixture.dir.join("journal")).unwrap().count(),
        8
    );
}

#[cfg(windows)]
#[test]
fn windows_junction_in_staging_is_rejected_without_touching_its_target() {
    use std::os::windows::process::CommandExt;
    let fixture = Fixture::new();
    let outside = std::env::temp_dir().join(format!("seaow-ui-outside-{}", nonce()));
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("sentinel.txt"), b"preserve").unwrap();
    let mut stage = fixture.store.begin_stage(verified(1)).unwrap();
    let junction = stage.dir.as_ref().unwrap().join("assets/_app");
    // cmd's mklink /J creates an unprivileged junction on Windows; no shell deletion.
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(&outside)
        .creation_flags(0x08000000)
        .output()
        .unwrap();
    assert!(status.status.success());
    assert_eq!(
        stage.write_file("_app/app.js", b"void 0;").unwrap_err(),
        "ui_storage_path"
    );
    assert_eq!(fs::read(outside.join("sentinel.txt")).unwrap(), b"preserve");
    fs::remove_dir(&junction).unwrap();
    drop(stage);
    remove_tree_checked(&outside).unwrap();
}

#[cfg(unix)]
#[test]
fn symlink_in_staging_is_rejected_without_touching_its_target() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let outside = std::env::temp_dir().join(format!("seaow-ui-outside-{}", nonce()));
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("sentinel.txt"), b"preserve").unwrap();
    let mut stage = fixture.store.begin_stage(verified(1)).unwrap();
    let link = stage.dir.as_ref().unwrap().join("assets/_app");
    symlink(&outside, &link).unwrap();
    assert_eq!(
        stage.write_file("_app/app.js", b"void 0;").unwrap_err(),
        "ui_storage_path"
    );
    assert_eq!(fs::read(outside.join("sentinel.txt")).unwrap(), b"preserve");
    fs::remove_file(&link).unwrap();
    drop(stage);
    remove_tree_checked(&outside).unwrap();
}
