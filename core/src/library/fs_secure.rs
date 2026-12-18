//! Private filesystem helpers enforcing strict owner-only permissions (`0700` dirs / `0600` files)
//! and crash-safe atomic replacements for sensitive data (settings, session identity, keys, logs,
//! and encrypted `.seao` offline containers).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Creates `dir` (and parents) and enforces `0700` permissions on `dir` on Unix systems.
///
/// If `dir` already existed prior to `create_dir_all` and is a shared sticky directory (such as `/tmp`),
/// `PermissionDenied` from `set_permissions` is tolerated rather than failing, while newly created
/// and app-owned private directories continue to fail closed if `0700` cannot be enforced.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let existed_before = fs::metadata(dir).is_ok();
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if let Err(err) = fs::set_permissions(dir, fs::Permissions::from_mode(0o700)) {
            let is_shared_sticky = existed_before
                && err.kind() == io::ErrorKind::PermissionDenied
                && fs::metadata(dir)
                    .map(|m| m.is_dir() && (m.mode() & 0o1000) != 0)
                    .unwrap_or(false);
            if !is_shared_sticky {
                return Err(err);
            }
        }
    }
    Ok(())
}

/// Applies `0600` owner-only permissions to an existing file on Unix systems.
pub fn set_private_file_permissions(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// Opens a new exclusive private file (`0600` on Unix) for writing.
pub fn create_private_new(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Opens or creates a private file (`0600` on Unix) in write mode without truncation.
pub fn open_private_rw(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path)?;
    let _ = set_private_file_permissions(path);
    Ok(file)
}

/// Atomically writes `bytes` to `path` with `0600` permissions and `sync_all()`.
pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut suffix = [0u8; 8];
    let _ = getrandom::fill(&mut suffix);
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!(".{file_name}.{hex}.tmp"));

    let res = (|| -> io::Result<()> {
        let mut f = create_private_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        let _ = set_private_file_permissions(path);
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_dir_and_atomic_file_enforce_owner_only_permissions() {
        let root = std::env::temp_dir().join(format!("seaow-fs-secure-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("Seaow").join("Music");
        ensure_private_dir(&dir).unwrap();
        let file = dir.join("secret.bin");
        write_private_atomic(&file, b"classified-payload").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"classified-payload");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_user_owned_dir_is_tightened_to_0700_and_shared_sticky_tmp_is_tolerated() {
        let root = std::env::temp_dir().join(format!("seaow-fs-secure-existing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
            ensure_private_dir(&root).unwrap();
            let mode = fs::metadata(&root).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);

            let my_uid = fs::metadata(&root).unwrap().uid();
            let temp_root = std::env::temp_dir();
            if let Ok(meta) = fs::metadata(&temp_root) {
                if (meta.mode() & 0o1000) != 0 && meta.uid() != my_uid {
                    ensure_private_dir(&temp_root).unwrap();
                }
            }
        }
        let _ = fs::remove_dir_all(&root);
    }
}
