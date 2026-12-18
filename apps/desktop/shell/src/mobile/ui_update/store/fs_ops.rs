//! Symlink/junction-checked filesystem helpers, bounded reads, atomic file publication,
//! and append-only journal revision/compaction utilities for [`super::UiStore`].

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use super::super::manifest::{
    sha256_hex, UiResult, VerifiedManifest, MAX_ENVELOPE_BYTES, MAX_FILES,
};
use super::VerifiedBundle;

static NEXT_NONCE: AtomicU64 = AtomicU64::new(0);

pub(super) fn load_files(dir: &Path, manifest: VerifiedManifest) -> UiResult<VerifiedBundle> {
    check_directory(dir)?;
    let assets = dir.join("assets");
    check_directory(&assets)?;
    let expected: BTreeSet<&str> = manifest
        .manifest()
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let mut actual = BTreeSet::new();
    walk_files(&assets, "", &expected, &mut actual, &mut 0)?;
    if actual.len() != expected.len() {
        return Err("ui_bundle_incomplete".into());
    }
    let mut files = BTreeMap::new();
    for entry in &manifest.manifest().files {
        let bytes = bounded_read(&assets.join(&entry.path), entry.size)?;
        if bytes.len() as u64 != entry.size || sha256_hex(&bytes) != entry.sha256 {
            return Err("ui_asset_integrity".into());
        }
        files.insert(format!("/{}", entry.path), Arc::<[u8]>::from(bytes));
    }
    Ok(VerifiedBundle { manifest, files })
}

fn walk_files(
    root: &Path,
    prefix: &str,
    expected: &BTreeSet<&str>,
    actual: &mut BTreeSet<String>,
    visited: &mut usize,
) -> UiResult<()> {
    check_directory(root)?;
    for entry in fs::read_dir(root).map_err(|_| "ui_storage_read")? {
        *visited += 1;
        if *visited > MAX_FILES * 8 {
            return Err("ui_bundle_incomplete".into());
        }
        let entry = entry.map_err(|_| "ui_storage_read")?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "ui_storage_path")?;
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if path.len() > 240 {
            return Err("ui_storage_path".into());
        }
        let metadata = fs::symlink_metadata(entry.path()).map_err(|_| "ui_storage_read")?;
        if is_link(&metadata) {
            return Err("ui_storage_path".into());
        }
        if metadata.is_dir() {
            walk_files(&entry.path(), &path, expected, actual, visited)?;
        } else if metadata.is_file() && expected.contains(path.as_str()) {
            actual.insert(path);
        } else {
            return Err("ui_asset_unlisted".into());
        }
    }
    Ok(())
}

pub(super) fn read_envelope(dir: &Path) -> UiResult<Vec<u8>> {
    check_directory(dir)?;
    bounded_read(&dir.join("manifest.json"), MAX_ENVELOPE_BYTES as u64)
}

pub(super) fn bounded_read(path: &Path, limit: u64) -> UiResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "ui_storage_read")?;
    if is_link(&metadata) || !metadata.is_file() {
        return Err("ui_storage_path".into());
    }
    if metadata.len() > limit {
        return Err("ui_asset_integrity".into());
    }
    let file = File::open(path).map_err(|_| "ui_storage_read")?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| "ui_storage_read")?;
    if bytes.len() as u64 > limit {
        return Err("ui_asset_integrity".into());
    }
    Ok(bytes)
}

pub(super) fn ensure_directory(path: &Path) -> UiResult<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => check_directory(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(path).map_err(|_| "ui_storage_write")?;
            check_directory(path)
        }
        Err(_) => Err("ui_storage_path".into()),
    }
}

pub(super) fn check_directory(path: &Path) -> UiResult<()> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "ui_storage_path")?;
    if is_link(&metadata) || !metadata.is_dir() {
        return Err("ui_storage_path".into());
    }
    Ok(())
}

pub(super) fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

pub(super) fn publish_file(dir: &Path, name: &str, bytes: &[u8]) -> UiResult<()> {
    check_directory(dir)?;
    let target = dir.join(name);
    if fs::symlink_metadata(&target).is_ok() {
        return Err("ui_storage_exists".into());
    }
    let temporary = dir.join(format!("{}.tmp", nonce()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|_| "ui_storage_write")?;
        file.write_all(bytes).map_err(|_| "ui_storage_write")?;
        file.sync_all().map_err(|_| "ui_storage_write")?;
        drop(file);
        if fs::symlink_metadata(&target).is_ok() {
            return Err("ui_storage_exists".into());
        }
        fs::rename(&temporary, &target).map_err(|_| "ui_storage_write")?;
        sync_directory(dir)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub(super) fn sync_directory(dir: &Path) -> UiResult<()> {
    #[cfg(unix)]
    {
        File::open(dir)
            .and_then(|file| file.sync_all())
            .map_err(|_| "ui_storage_write")?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

pub(super) fn remove_tree_checked(path: &Path) -> UiResult<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("ui_storage_path".into()),
    };
    if is_link(&metadata) {
        return Err("ui_storage_path".into());
    }
    if metadata.is_file() {
        return fs::remove_file(path).map_err(|_| "ui_storage_write".into());
    }
    if !metadata.is_dir() {
        return Err("ui_storage_path".into());
    }
    for entry in fs::read_dir(path).map_err(|_| "ui_storage_read")? {
        remove_tree_checked(&entry.map_err(|_| "ui_storage_read")?.path())?;
    }
    fs::remove_dir(path).map_err(|_| "ui_storage_write".into())
}

pub(super) fn nonce() -> String {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_nanos())
        .unwrap_or_default();
    format!(
        "{time:x}-{:x}-{:x}",
        std::process::id(),
        NEXT_NONCE.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn journal_revision(name: &str) -> Option<u64> {
    if name.len() < 27 || !name.ends_with(".json") || name.as_bytes().get(20) != Some(&b'-') {
        return None;
    }
    let digits = name.get(..20)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let nonce = name.get(21..name.len() - 5)?;
    if nonce.is_empty()
        || !nonce
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    {
        return None;
    }
    let revision = digits.parse().ok()?;
    (revision > 0).then_some(revision)
}

pub(super) fn valid_boot_token(token: &str) -> bool {
    (32..=128).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(super) fn prune_journal(dir: &Path) -> UiResult<()> {
    check_directory(dir)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|_| "ui_storage_read")? {
        let entry = entry.map_err(|_| "ui_storage_read")?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "ui_journal_corrupt")?;
        if name.ends_with(".tmp") {
            continue;
        }
        let revision = journal_revision(&name).ok_or("ui_journal_corrupt")?;
        let metadata = fs::symlink_metadata(entry.path()).map_err(|_| "ui_storage_read")?;
        if is_link(&metadata) || !metadata.is_file() {
            return Err("ui_storage_path".into());
        }
        files.push((revision, entry.path()));
    }
    files.sort_by_key(|(revision, _)| *revision);
    let remove_count = files.len().saturating_sub(8);
    for (_, path) in files.into_iter().take(remove_count) {
        fs::remove_file(path).map_err(|_| "ui_storage_write")?;
    }
    Ok(())
}
