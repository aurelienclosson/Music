//! Atomic single-banner `Seaow/<channel>/bin` shadow binary staging and companion `libmpv` sync.
//!
//! Stages ONLY the Minisign-verified native `SeaowMusic` executable and `libmpv` shared libraries
//! inside `Seaow/<channel>/bin`, actively rejecting and evicting legacy `deno`, `yt-dlp`, and
//! `WebView2` helper binaries.

use std::fs;
use std::path::{Path, PathBuf};

use engine::library::fs_secure;

use super::{
    is_newer_version, sha256_hex, verify_native_binary_signature,
    verify_native_binary_signature_with_key, verify_sha256_digest, UpdaterError,
    SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
};
use crate::storage::StorageBanner;

/// Canonical shadow executable filename inside `Seaow/<channel>/bin`.
#[cfg(target_os = "windows")]
pub const NATIVE_SHADOW_BIN_NAME: &str = "SeaowMusic.exe";
#[cfg(not(target_os = "windows"))]
pub const NATIVE_SHADOW_BIN_NAME: &str = "seaowmusic";

/// Strictly allowlisted companion shared libraries permitted inside `Seaow/<channel>/bin`.
pub const ALLOWED_COMPANION_LIBRARIES: [&str; 4] = [
    "libmpv-2.dll",
    "mpv-2.dll",
    "libmpv.so.2",
    "libmpv.so",
];

/// Legacy external runtime binaries forbidden inside the Tier B single-process shadow directory.
pub const FORBIDDEN_LEGACY_BINARIES: [&str; 6] = [
    "deno",
    "deno.exe",
    "yt-dlp",
    "yt-dlp.exe",
    "WebView2Loader.dll",
    "msedgewebview2.exe",
];

/// Receipt emitted after verified atomic shadow staging inside `Seaow/<channel>/bin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedShadowUpdate {
    pub version: String,
    pub binary_path: PathBuf,
    pub signature_path: PathBuf,
    pub sha256: String,
    pub synced_companions: Vec<PathBuf>,
}

/// Validates that `filename` is an allowlisted `libmpv` library and never a legacy helper binary.
pub fn validate_companion_library(filename: &str) -> Result<(), UpdaterError> {
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err(UpdaterError::UnconfinedStagingPath(filename.to_owned()));
    }
    if FORBIDDEN_LEGACY_BINARIES
        .iter()
        .any(|bad| filename.eq_ignore_ascii_case(bad))
    {
        return Err(UpdaterError::ForbiddenLegacyArtifact(filename.to_owned()));
    }
    if !ALLOWED_COMPANION_LIBRARIES.contains(&filename) {
        return Err(UpdaterError::ForbiddenLegacyArtifact(filename.to_owned()));
    }
    Ok(())
}

/// Returns `true` strictly for allowlisted `libmpv` companion libraries (`deno`/`yt-dlp` rejected).
#[cfg(test)]
pub fn is_allowed_companion_library(filename: &str) -> bool {
    validate_companion_library(filename).is_ok()
}

/// Synchronizes ONLY `libmpv` companion shared libraries from `package_dir` into `Seaow/<channel>/bin`
/// by exact SHA-256 digest, actively purging any legacy `deno` or `yt-dlp` binaries.
pub fn sync_mpv_companions_only(
    package_dir: &Path,
    banner: &StorageBanner,
) -> Result<Vec<PathBuf>, UpdaterError> {
    let bin_dir = banner.bin_dir();
    if !banner.is_confined_path(&bin_dir) {
        return Err(UpdaterError::UnconfinedStagingPath(
            bin_dir.display().to_string(),
        ));
    }
    fs_secure::ensure_private_dir(&bin_dir).map_err(|e| UpdaterError::Io(e.to_string()))?;

    for legacy in FORBIDDEN_LEGACY_BINARIES {
        let candidate = bin_dir.join(legacy);
        if candidate.exists() {
            let _ = fs::remove_file(&candidate);
        }
    }

    let mut synced = Vec::new();
    for lib_name in ALLOWED_COMPANION_LIBRARIES {
        validate_companion_library(lib_name)?;
        let src = package_dir.join(lib_name);
        if !src.is_file() {
            continue;
        }
        let src_bytes = fs::read(&src).map_err(|e| UpdaterError::Io(e.to_string()))?;
        let src_hash = sha256_hex(&src_bytes);
        let dst = bin_dir.join(lib_name);
        if !banner.is_confined_path(&dst) {
            return Err(UpdaterError::UnconfinedStagingPath(
                dst.display().to_string(),
            ));
        }
        let dst_matches = fs::read(&dst)
            .ok()
            .is_some_and(|existing| sha256_hex(&existing) == src_hash);
        if !dst_matches {
            fs_secure::write_private_atomic(&dst, &src_bytes)
                .map_err(|e| UpdaterError::Io(e.to_string()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o700));
            }
        }
        synced.push(dst);
    }
    Ok(synced)
}

/// Verifies SemVer upgrade monotonicity (or allows cross-channel switch when `allow_cross_channel`),
/// optional SHA-256 digest, and official Seaow Minisign signature before atomically staging the
/// native binary into `Seaow/<channel>/bin`.
#[allow(clippy::too_many_arguments)]
pub fn stage_verified_shadow_update_for_channel(
    banner: &StorageBanner,
    current_version: &str,
    candidate_version: &str,
    binary_bytes: &[u8],
    signature_text: &str,
    expected_sha256: Option<&str>,
    package_dir: Option<&Path>,
    allow_cross_channel: bool,
) -> Result<StagedShadowUpdate, UpdaterError> {
    verify_native_binary_signature(binary_bytes, signature_text)?;
    stage_verified_shadow_update_with_key_inner(
        banner,
        current_version,
        candidate_version,
        binary_bytes,
        signature_text,
        expected_sha256,
        package_dir,
        SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
        allow_cross_channel,
    )
}

/// Verifies SemVer upgrade monotonicity, optional SHA-256 digest, and official Seaow Minisign
/// signature before atomically staging the native binary into `Seaow/<channel>/bin`.
#[allow(dead_code)]
pub fn stage_verified_shadow_update(
    banner: &StorageBanner,
    current_version: &str,
    candidate_version: &str,
    binary_bytes: &[u8],
    signature_text: &str,
    expected_sha256: Option<&str>,
    package_dir: Option<&Path>,
) -> Result<StagedShadowUpdate, UpdaterError> {
    stage_verified_shadow_update_for_channel(
        banner,
        current_version,
        candidate_version,
        binary_bytes,
        signature_text,
        expected_sha256,
        package_dir,
        false,
    )
}

/// Key-parameterized atomic shadow stager (shared by signed test vectors).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn stage_verified_shadow_update_with_key(
    banner: &StorageBanner,
    current_version: &str,
    candidate_version: &str,
    binary_bytes: &[u8],
    signature_text: &str,
    expected_sha256: Option<&str>,
    package_dir: Option<&Path>,
    pubkey_text: &str,
) -> Result<StagedShadowUpdate, UpdaterError> {
    stage_verified_shadow_update_with_key_inner(
        banner,
        current_version,
        candidate_version,
        binary_bytes,
        signature_text,
        expected_sha256,
        package_dir,
        pubkey_text,
        false,
    )
}

/// Key-parameterized cross-channel shadow stager for unit tests.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn stage_verified_shadow_update_with_key_for_channel(
    banner: &StorageBanner,
    current_version: &str,
    candidate_version: &str,
    binary_bytes: &[u8],
    signature_text: &str,
    expected_sha256: Option<&str>,
    package_dir: Option<&Path>,
    pubkey_text: &str,
    allow_cross_channel: bool,
) -> Result<StagedShadowUpdate, UpdaterError> {
    stage_verified_shadow_update_with_key_inner(
        banner,
        current_version,
        candidate_version,
        binary_bytes,
        signature_text,
        expected_sha256,
        package_dir,
        pubkey_text,
        allow_cross_channel,
    )
}

#[allow(clippy::too_many_arguments)]
fn stage_verified_shadow_update_with_key_inner(
    banner: &StorageBanner,
    current_version: &str,
    candidate_version: &str,
    binary_bytes: &[u8],
    signature_text: &str,
    expected_sha256: Option<&str>,
    package_dir: Option<&Path>,
    pubkey_text: &str,
    allow_cross_channel: bool,
) -> Result<StagedShadowUpdate, UpdaterError> {
    if !allow_cross_channel && !is_newer_version(current_version, candidate_version)? {
        return Err(UpdaterError::DowngradeOrSameVersion {
            current: current_version.to_owned(),
            candidate: candidate_version.to_owned(),
        });
    }

    let computed_sha = match expected_sha256 {
        Some(expected) => verify_sha256_digest(binary_bytes, expected)?,
        None => sha256_hex(binary_bytes),
    };

    verify_native_binary_signature_with_key(binary_bytes, signature_text, pubkey_text)?;

    let bin_dir = banner.bin_dir();
    if !banner.is_confined_path(&bin_dir) {
        return Err(UpdaterError::UnconfinedStagingPath(
            bin_dir.display().to_string(),
        ));
    }
    fs_secure::ensure_private_dir(&bin_dir).map_err(|e| UpdaterError::Io(e.to_string()))?;

    let shadow_exe = bin_dir.join(NATIVE_SHADOW_BIN_NAME);
    let staging_new = bin_dir.join(format!("{NATIVE_SHADOW_BIN_NAME}.new"));
    let backup_old = bin_dir.join(format!("{NATIVE_SHADOW_BIN_NAME}.old"));
    let shadow_sig = bin_dir.join(format!("{NATIVE_SHADOW_BIN_NAME}.sig"));
    let version_file = bin_dir.join("version.txt");

    for path in [&shadow_exe, &staging_new, &backup_old, &shadow_sig, &version_file] {
        if !banner.is_confined_path(path) {
            return Err(UpdaterError::UnconfinedStagingPath(
                path.display().to_string(),
            ));
        }
    }

    fs_secure::write_private_atomic(&staging_new, binary_bytes)
        .map_err(|e| UpdaterError::Io(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&staging_new, fs::Permissions::from_mode(0o700));
    }

    if shadow_exe.exists() {
        let _ = fs::remove_file(&backup_old);
        if fs::rename(&shadow_exe, &backup_old).is_err() {
            // A locked previous backup must never block the update: use a unique name instead.
            let unique = bin_dir.join(format!(
                "{NATIVE_SHADOW_BIN_NAME}.old.{}",
                std::process::id()
            ));
            let _ = fs::rename(&shadow_exe, unique);
        }
    }
    fs::rename(&staging_new, &shadow_exe).map_err(|e| UpdaterError::Io(e.to_string()))?;
    fs_secure::write_private_atomic(&shadow_sig, signature_text.trim().as_bytes())
        .map_err(|e| UpdaterError::Io(e.to_string()))?;
    fs_secure::write_private_atomic(&version_file, candidate_version.trim().as_bytes())
        .map_err(|e| UpdaterError::Io(e.to_string()))?;
    let switch_flag = bin_dir.join("channel_switch.flag");
    if allow_cross_channel {
        fs_secure::write_private_atomic(&switch_flag, b"1")
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
    } else {
        let _ = fs::remove_file(&switch_flag);
    }

    let synced_companions = match package_dir {
        Some(pkg) => sync_mpv_companions_only(pkg, banner)?,
        None => sync_mpv_companions_only(&bin_dir, banner)?,
    };

    Ok(StagedShadowUpdate {
        version: candidate_version.trim().to_owned(),
        binary_path: shadow_exe,
        signature_path: shadow_sig,
        sha256: computed_sha,
        synced_companions,
    })
}

/// Validates an already-staged shadow binary on disk, purging it immediately if tampered or unsigned.
pub fn verify_installed_shadow_binary_with_key(
    banner: &StorageBanner,
    current_version: &str,
    pubkey_text: &str,
) -> Option<PathBuf> {
    let bin_dir = banner.bin_dir();
    if !banner.is_confined_path(&bin_dir) {
        return None;
    }
    let shadow_exe = bin_dir.join(NATIVE_SHADOW_BIN_NAME);
    let shadow_sig = bin_dir.join(format!("{NATIVE_SHADOW_BIN_NAME}.sig"));
    let ver_file = bin_dir.join("version.txt");
    let switch_flag = bin_dir.join("channel_switch.flag");

    let ver_raw = fs::read_to_string(&ver_file).ok()?;
    let is_cross_channel = switch_flag.is_file();
    if !is_cross_channel && !is_newer_version(current_version, ver_raw.trim()).unwrap_or(false) {
        return None;
    }

    let valid = (|| -> Result<(), UpdaterError> {
        let bytes = fs::read(&shadow_exe).map_err(|e| UpdaterError::Io(e.to_string()))?;
        let sig = fs::read_to_string(&shadow_sig).map_err(|e| UpdaterError::Io(e.to_string()))?;
        verify_native_binary_signature_with_key(&bytes, &sig, pubkey_text)
    })();

    if valid.is_ok() {
        Some(shadow_exe)
    } else {
        let _ = fs::remove_file(&shadow_exe);
        let _ = fs::remove_file(&shadow_sig);
        let _ = fs::remove_file(&ver_file);
        let _ = fs::remove_file(&switch_flag);
        None
    }
}
