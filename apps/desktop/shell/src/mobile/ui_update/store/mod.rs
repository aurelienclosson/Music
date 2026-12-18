//! Private, complete Android OTA UI generations and append-only activation journal.
//!
//! The owner must keep one [`UiStore`] behind its native operation mutex. Published
//! generations are immutable. No method accepts a URL or an arbitrary filename:
//! - [`fs_ops`]: Symlink/junction-safe directory checks, bounded reads, atomic file publication,
//!   and journal revision/pruning utilities.

mod fs_ops;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use super::manifest::{
    sha256_hex, valid_asset_path, valid_digest, NativePolicy, UiResult, VerifiedManifest,
    MAX_TOTAL_BYTES,
};

use fs_ops::{
    bounded_read, check_directory, ensure_directory, is_link, journal_revision, load_files, nonce,
    prune_journal, publish_file, read_envelope, remove_tree_checked, sync_directory,
    valid_boot_token,
};

const JOURNAL_LIMIT: u64 = 64 * 1024;
const MAX_JOURNAL_FILES: usize = 512;
const MAX_QUARANTINED: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trial {
    pub digest: String,
    pub boot_token: String,
    pub started_at: u64,
    pub deadline_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Journal {
    pub schema: u32,
    pub revision: u64,
    pub current: Option<String>,
    pub last_good: Option<String>,
    pub pending: Option<Trial>,
    pub highest_accepted_sequence: u64,
    pub quarantined: BTreeSet<String>,
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            schema: 1,
            revision: 0,
            current: None,
            last_good: None,
            pending: None,
            highest_accepted_sequence: 0,
            quarantined: BTreeSet::new(),
        }
    }
}

impl Journal {
    fn valid(&self) -> bool {
        self.schema == 1
            && self.quarantined.len() <= MAX_QUARANTINED
            && self.current.as_deref().is_none_or(valid_digest)
            && self.last_good.as_deref().is_none_or(valid_digest)
            && self.quarantined.iter().all(|digest| valid_digest(digest))
            && self
                .current
                .as_ref()
                .is_none_or(|digest| !self.quarantined.contains(digest))
            && self
                .last_good
                .as_ref()
                .is_none_or(|digest| !self.quarantined.contains(digest))
            && match &self.pending {
                Some(trial) => {
                    valid_digest(&trial.digest)
                        && valid_boot_token(&trial.boot_token)
                        && self.current.as_ref() == Some(&trial.digest)
                        && self.last_good != self.current
                        && trial.deadline_at > trial.started_at
                        && self.highest_accepted_sequence > 0
                }
                None => self.current == self.last_good,
            }
    }
}

/// Owned immutable bytes are safe to retain after a later generation is selected.
#[derive(Clone, Debug)]
pub struct VerifiedBundle {
    pub manifest: VerifiedManifest,
    pub files: BTreeMap<String, Arc<[u8]>>,
}

pub struct UiStore {
    root: PathBuf,
}

impl UiStore {
    /// The caller supplies an OS-derived internal app directory, not a UI path.
    pub fn open(private_root: &Path) -> UiResult<Self> {
        if let Ok(metadata) = fs::symlink_metadata(private_root) {
            if is_link(&metadata) || !metadata.is_dir() {
                return Err("ui_storage_path".into());
            }
        } else {
            fs::create_dir_all(private_root).map_err(|_| "ui_storage_write")?;
        }
        let root = private_root.canonicalize().map_err(|_| "ui_storage_path")?;
        let store = Self { root };
        store.check_root()?;
        for child in ["bundles", "staging", "journal"] {
            ensure_directory(&store.root.join(child))?;
        }
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn check_root(&self) -> UiResult<()> {
        check_directory(&self.root)
    }

    pub fn state(&self) -> UiResult<Journal> {
        self.check_root()?;
        let dir = self.root.join("journal");
        check_directory(&dir)?;
        let mut snapshots = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|_| "ui_storage_read")? {
            let entry = entry.map_err(|_| "ui_storage_read")?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "ui_journal_corrupt")?;
            let metadata = fs::symlink_metadata(entry.path()).map_err(|_| "ui_storage_read")?;
            if is_link(&metadata) || !metadata.is_file() {
                return Err("ui_journal_corrupt".into());
            }
            if name.ends_with(".tmp") {
                continue;
            }
            let revision = journal_revision(&name).ok_or("ui_journal_corrupt")?;
            if metadata.len() > JOURNAL_LIMIT {
                return Err("ui_journal_corrupt".into());
            }
            snapshots.push((revision, entry.path()));
            if snapshots.len() > MAX_JOURNAL_FILES {
                return Err("ui_journal_full".into());
            }
        }
        snapshots.sort_by_key(|(revision, _)| *revision);
        if snapshots.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("ui_journal_corrupt".into());
        }
        let Some((revision, path)) = snapshots.last() else {
            return Ok(Journal::default());
        };
        let bytes = bounded_read(path, JOURNAL_LIMIT)?;
        let state: Journal = serde_json::from_slice(&bytes).map_err(|_| "ui_journal_corrupt")?;
        if state.revision != *revision || !state.valid() {
            return Err("ui_journal_corrupt".into());
        }
        Ok(state)
    }

    fn append_state(&mut self, mut state: Journal) -> UiResult<Journal> {
        let previous = self.state()?;
        if state.revision != previous.revision
            || state.highest_accepted_sequence < previous.highest_accepted_sequence
        {
            return Err("ui_journal_stale".into());
        }
        state.revision = previous.revision.checked_add(1).ok_or("ui_journal_full")?;
        if !state.valid() {
            return Err("ui_journal_corrupt".into());
        }
        let dir = self.root.join("journal");
        let filename = format!("{:020}-{}.json", state.revision, nonce());
        let bytes = serde_json::to_vec(&state).map_err(|_| "ui_journal_corrupt")?;
        if bytes.len() as u64 > JOURNAL_LIMIT {
            return Err("ui_journal_full".into());
        }
        // Unique destination: unlike replacement rename, this is atomic on Windows too.
        publish_file(&dir, &filename, &bytes)?;
        // Committed snapshots stay authoritative even if nonessential cleanup fails.
        let _ = prune_journal(&dir);
        Ok(state)
    }

    pub fn check_candidate(&self, manifest: &VerifiedManifest) -> UiResult<()> {
        let state = self.state()?;
        if state.pending.is_some() {
            return Err("ui_trial_busy".into());
        }
        if state.quarantined.contains(manifest.digest()) {
            return Err("ui_release_quarantined".into());
        }
        if manifest.manifest().sequence <= state.highest_accepted_sequence {
            return Err("ui_release_replay".into());
        }
        Ok(())
    }

    pub fn begin_stage(&self, manifest: VerifiedManifest) -> UiResult<Stage> {
        self.check_candidate(&manifest)?;
        let parent = self.root.join("staging");
        check_directory(&parent)?;
        // Old interrupted transfers must be removed explicitly during native startup.
        if fs::read_dir(&parent)
            .map_err(|_| "ui_storage_read")?
            .count()
            >= 2
        {
            return Err("ui_stage_busy".into());
        }
        let dir = parent.join(nonce());
        fs::create_dir(&dir).map_err(|_| "ui_storage_write")?;
        ensure_directory(&dir.join("assets"))?;
        Ok(Stage {
            root: self.root.clone(),
            dir: Some(dir),
            manifest,
            written: BTreeSet::new(),
            bytes_written: 0,
        })
    }

    pub fn load_bundle(
        &self,
        digest: &str,
        trusted_key: &str,
        policy: &NativePolicy<'_>,
    ) -> UiResult<VerifiedBundle> {
        self.check_root()?;
        if !valid_digest(digest) {
            return Err("ui_bundle_identity".into());
        }
        let dir = self.root.join("bundles").join(digest);
        let envelope = read_envelope(&dir)?;
        let manifest = VerifiedManifest::from_envelope(&envelope, trusted_key, policy)?;
        if manifest.digest() != digest {
            return Err("ui_bundle_identity".into());
        }
        load_files(&dir, manifest)
    }

    /// Revalidates the installed files before making their first trial executable.
    /// `boot_token` must be generated by the native owner with a secure RNG.
    pub fn begin_trial(
        &mut self,
        manifest: &VerifiedManifest,
        boot_token: &str,
        now: u64,
        timeout_secs: u64,
    ) -> UiResult<Journal> {
        self.check_candidate(manifest)?;
        if !valid_boot_token(boot_token) || !(5..=300).contains(&timeout_secs) {
            return Err("ui_trial_token".into());
        }
        let dir = self.root.join("bundles").join(manifest.digest());
        if read_envelope(&dir)? != manifest.envelope_bytes() {
            return Err("ui_bundle_identity".into());
        }
        load_files(&dir, manifest.clone())?;
        let mut state = self.state()?;
        state.current = Some(manifest.digest().to_owned());
        state.highest_accepted_sequence = manifest.manifest().sequence;
        state.pending = Some(Trial {
            digest: manifest.digest().to_owned(),
            boot_token: boot_token.to_owned(),
            started_at: now,
            deadline_at: now.checked_add(timeout_secs).ok_or("ui_trial_token")?,
        });
        self.append_state(state)
    }

    pub fn confirm_trial(&mut self, boot_token: &str, now: u64) -> UiResult<Journal> {
        let mut state = self.state()?;
        let trial = state.pending.as_ref().ok_or("ui_trial_stale")?;
        if !valid_boot_token(boot_token) || trial.boot_token != boot_token {
            return Err("ui_trial_stale".into());
        }
        if now >= trial.deadline_at || now < trial.started_at {
            return Err("ui_trial_expired".into());
        }
        state.last_good = state.current.clone();
        state.pending = None;
        self.append_state(state)
    }

    pub fn fail_trial(&mut self, boot_token: &str) -> UiResult<Journal> {
        let state = self.state()?;
        if state
            .pending
            .as_ref()
            .is_none_or(|trial| trial.boot_token != boot_token)
        {
            return Err("ui_trial_stale".into());
        }
        self.rollback(state)
    }

    pub fn expire_trial(&mut self, now: u64) -> UiResult<Journal> {
        let state = self.state()?;
        if state
            .pending
            .as_ref()
            .is_some_and(|trial| now >= trial.deadline_at || now < trial.started_at)
        {
            self.rollback(state)
        } else {
            Ok(state)
        }
    }

    /// A trial interrupted by process death was never confirmed as healthy.
    pub fn recover_after_restart(&mut self) -> UiResult<Journal> {
        let state = self.state()?;
        if state.pending.is_some() {
            self.rollback(state)
        } else {
            Ok(state)
        }
    }

    /// Use only after native signature/file validation rejects the selected digest.
    /// A corrupt last-good generation falls back to the embedded APK interface.
    pub fn reject_current(&mut self, digest: &str) -> UiResult<Journal> {
        let mut state = self.state()?;
        if !valid_digest(digest) || state.current.as_deref() != Some(digest) {
            return Err("ui_trial_stale".into());
        }
        if state.quarantined.len() >= MAX_QUARANTINED {
            return Err("ui_journal_full".into());
        }
        state.quarantined.insert(digest.to_owned());
        if state.last_good.as_deref() == Some(digest) {
            state.last_good = None;
        }
        state.pending = None;
        state.current = state.last_good.clone();
        self.append_state(state)
    }

    /// Keep journal-owned generations and explicitly retained verified candidates.
    /// Providers own immutable memory snapshots, so deleting an unused disk version
    /// never changes the bytes of a request already associated with that version.
    pub fn garbage_collect(&mut self, retain: &[&str]) -> UiResult<()> {
        if retain.len() > 4 || retain.iter().any(|digest| !valid_digest(digest)) {
            return Err("ui_bundle_identity".into());
        }
        let state = self.state()?;
        let mut keep: BTreeSet<&str> = retain.iter().copied().collect();
        if let Some(current) = state.current.as_deref() {
            keep.insert(current);
        }
        if let Some(previous) = state.last_good.as_deref() {
            keep.insert(previous);
        }
        if let Some(pending) = &state.pending {
            keep.insert(&pending.digest);
        }
        let dir = self.root.join("bundles");
        check_directory(&dir)?;
        for entry in fs::read_dir(&dir).map_err(|_| "ui_storage_read")? {
            let entry = entry.map_err(|_| "ui_storage_read")?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "ui_storage_path")?;
            if !valid_digest(&name) {
                return Err("ui_storage_path".into());
            }
            if !keep.contains(name.as_str()) {
                remove_tree_checked(&entry.path())?;
            }
        }
        prune_journal(&self.root.join("journal"))
    }

    fn rollback(&mut self, mut state: Journal) -> UiResult<Journal> {
        if let Some(trial) = state.pending.take() {
            if state.quarantined.len() >= MAX_QUARANTINED {
                return Err("ui_journal_full".into());
            }
            state.quarantined.insert(trial.digest);
        }
        state.current = state.last_good.clone();
        self.append_state(state)
    }

    /// Call once at startup before any download operation is allowed to start.
    pub fn remove_abandoned_staging(&mut self) -> UiResult<()> {
        let dir = self.root.join("staging");
        check_directory(&dir)?;
        for entry in fs::read_dir(&dir).map_err(|_| "ui_storage_read")? {
            let entry = entry.map_err(|_| "ui_storage_read")?;
            remove_tree_checked(&entry.path())?;
        }
        let journal = self.root.join("journal");
        check_directory(&journal)?;
        for entry in fs::read_dir(&journal).map_err(|_| "ui_storage_read")? {
            let entry = entry.map_err(|_| "ui_storage_read")?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "ui_storage_path")?;
            if name.ends_with(".tmp") {
                let metadata = fs::symlink_metadata(entry.path()).map_err(|_| "ui_storage_read")?;
                if is_link(&metadata) || !metadata.is_file() {
                    return Err("ui_storage_path".into());
                }
                fs::remove_file(entry.path()).map_err(|_| "ui_storage_write")?;
            }
        }
        Ok(())
    }
}

pub struct Stage {
    root: PathBuf,
    dir: Option<PathBuf>,
    manifest: VerifiedManifest,
    written: BTreeSet<String>,
    bytes_written: u64,
}

impl Stage {
    pub fn write_file(&mut self, path: &str, bytes: &[u8]) -> UiResult<()> {
        let expected = self
            .manifest
            .manifest()
            .files
            .iter()
            .find(|file| file.path == path)
            .ok_or("ui_asset_unlisted")?;
        if !valid_asset_path(path) || self.written.contains(path) {
            return Err("ui_asset_duplicate".into());
        }
        if bytes.len() as u64 != expected.size || sha256_hex(bytes) != expected.sha256 {
            return Err("ui_asset_integrity".into());
        }
        let total = self
            .bytes_written
            .checked_add(bytes.len() as u64)
            .ok_or("ui_asset_integrity")?;
        if total > MAX_TOTAL_BYTES || total > self.manifest.manifest().total_size {
            return Err("ui_asset_integrity".into());
        }
        let dir = self.dir.as_ref().ok_or("ui_stage_closed")?;
        check_directory(dir)?;
        let assets = dir.join("assets");
        check_directory(&assets)?;
        let mut parts = path.split('/').peekable();
        let mut parent = assets;
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                parent.push(part);
                ensure_directory(&parent)?;
            } else {
                publish_file(&parent, part, bytes)?;
            }
        }
        self.bytes_written = total;
        self.written.insert(path.to_owned());
        Ok(())
    }

    /// A complete immutable generation becomes visible in bundles only by rename.
    pub fn finish(mut self) -> UiResult<VerifiedBundle> {
        if self.written.len() != self.manifest.manifest().files.len()
            || self.bytes_written != self.manifest.manifest().total_size
        {
            return Err("ui_bundle_incomplete".into());
        }
        let dir = self.dir.as_ref().ok_or("ui_stage_closed")?;
        publish_file(dir, "manifest.json", self.manifest.envelope_bytes())?;
        let snapshot = load_files(dir, self.manifest.clone())?;
        let parent = self.root.join("bundles");
        check_directory(&parent)?;
        let destination = parent.join(self.manifest.digest());
        if destination.exists() {
            check_directory(&destination)?;
            if read_envelope(&destination)? != self.manifest.envelope_bytes() {
                return Err("ui_bundle_identity".into());
            }
            load_files(&destination, self.manifest.clone())?;
        } else {
            fs::rename(dir, &destination).map_err(|_| "ui_storage_write")?;
            sync_directory(&parent)?;
            self.dir = None;
        }
        Ok(snapshot)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(dir) = self.dir.take() {
            // Refuse reparse points during cleanup instead of following a changed path.
            let _ = remove_tree_checked(&dir);
        }
    }
}
