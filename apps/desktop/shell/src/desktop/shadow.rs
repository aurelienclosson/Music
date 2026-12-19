//! Cryptographically verified Desktop shadow binary updater and runtime dependency synchronizer.
//!
//! Enforces Minisign signature verification (`DESKTOP_UPDATER_PUBKEY_B64`) before installing or
//! delegating execution to a shadow binary in `Seaow/<channel>/bin`, and synchronizes companion
//! native libraries (`libmpv`, `deno`, `yt-dlp`) by exact SHA-256 digest.

use std::fs;
use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use crate::{fs_secure, paths};

/// Desktop updater Minisign public key (matches `plugins.updater.pubkey` in `tauri.conf.json`).
const DESKTOP_UPDATER_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ4MURGQkU5NkFERURBM0YKUldRLzJ0NXE2ZnNkU1BOYWFEVU8raGRMdDlHcXpBSjBvK0lCcURPUEozck95ZkVJbWtLY1p5NGQK";

#[cfg(target_os = "windows")]
const BIN_NAME: &str = "seaow-music.exe";
#[cfg(not(target_os = "windows"))]
const BIN_NAME: &str = "seaow-music";

pub fn saved_package_dir() -> Option<PathBuf> {
    let txt = fs::read_to_string(paths::local_app_dir()?.join("bin").join("package_dir.txt")).ok()?;
    let trimmed = txt.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches('v');
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.split(['-', '+']).next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn file_sha256(path: &Path) -> Option<[u8; 32]> {
    let bytes = fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).into())
}

fn decode_desktop_pubkey(pubkey_b64: &str) -> Result<PublicKey, String> {
    let decoded = STANDARD
        .decode(pubkey_b64.trim())
        .map_err(|_| "invalid_updater_pubkey".to_owned())?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| "invalid_updater_pubkey".to_owned())?;
    PublicKey::decode(ascii.trim()).map_err(|_| "invalid_updater_pubkey".to_owned())
}

/// Cryptographically verifies a shadow binary against a Minisign `.sig` signature before execution.
pub fn verify_shadow_binary_signature(bytes: &[u8], signature_text: &str) -> Result<(), String> {
    let key = decode_desktop_pubkey(DESKTOP_UPDATER_PUBKEY_B64)?;
    let trimmed = signature_text.trim();
    let sig = if trimmed.starts_with("untrusted comment:") {
        Signature::decode(trimmed).map_err(|_| "invalid_shadow_signature".to_owned())?
    } else {
        let decoded = STANDARD
            .decode(trimmed)
            .map_err(|_| "invalid_shadow_signature".to_owned())?;
        let ascii =
            std::str::from_utf8(&decoded).map_err(|_| "invalid_shadow_signature".to_owned())?;
        Signature::decode(ascii.trim()).map_err(|_| "invalid_shadow_signature".to_owned())?
    };
    key.verify(bytes, &sig, true)
        .map_err(|_| "shadow_signature_mismatch".to_owned())
}

/// Copies runtime playback dependencies (`libmpv-2.dll`, `deno.exe`, `yt-dlp.exe`) into `bin_dir`
/// verifying exact SHA-256 integrity instead of file length alone.
fn sync_runtime_deps_to_bin(src_dir: &Path, bin_dir: &Path) {
    let _ = fs_secure::ensure_private_dir(bin_dir);
    for name in [
        "libmpv-2.dll",
        "libmpv.so.2",
        "deno.exe",
        "deno",
        "yt-dlp.exe",
        "yt-dlp",
    ] {
        let src = src_dir.join(name);
        if !src.is_file() {
            continue;
        }
        let dst = bin_dir.join(name);
        let need_copy = match (file_sha256(&src), file_sha256(&dst)) {
            (Some(src_hash), Some(dst_hash)) => src_hash != dst_hash,
            (Some(_), None) => true,
            _ => false,
        };
        if need_copy {
            let _ = fs::copy(&src, &dst);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o700));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn allow_any_foreground() {
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        }
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
}

/// If a newer cryptographically verified `seaow-music` binary was installed via the in-app updater
/// into `Seaow/<channel>/bin`, verify its Minisign signature before delegating execution to it.
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn maybe_delegate_to_shadow_bin() {
    use std::process::Command;

    let Some(local_dir) = paths::local_app_dir() else {
        return;
    };
    let bin_dir = local_dir.join("bin");
    let _ = fs::remove_file(bin_dir.join(format!("{BIN_NAME}.old")));

    let Ok(cur_exe) = std::env::current_exe() else {
        return;
    };
    let shadow_exe = bin_dir.join(BIN_NAME);
    let shadow_sig = bin_dir.join(format!("{BIN_NAME}.sig"));
    let ver_file = bin_dir.join("version.txt");

    let is_running_shadow = cur_exe
        .to_str()
        .zip(shadow_exe.to_str())
        .map(|(a, b)| a.eq_ignore_ascii_case(b))
        .unwrap_or(false);

    if !is_running_shadow {
        if let Some(cur_dir) = cur_exe.parent() {
            if cur_dir.join("libmpv-2.dll").exists() || cur_dir.join("libmpv.so.2").exists() {
                let _ = fs_secure::ensure_private_dir(&bin_dir);
                let _ = fs_secure::write_private_atomic(
                    &bin_dir.join("package_dir.txt"),
                    cur_dir.to_string_lossy().as_bytes(),
                );
                sync_runtime_deps_to_bin(cur_dir, &bin_dir);
            }
        }
    }

    if is_running_shadow || std::env::var_os("SEAOW_NO_SHADOW").is_some() {
        return;
    }

    let Some(cur_ver) = parse_semver(env!("CARGO_PKG_VERSION")) else {
        return;
    };
    let shadow_ver = fs::read_to_string(&ver_file)
        .ok()
        .and_then(|s| parse_semver(&s));

    if let Some(sv) = shadow_ver {
        if sv > cur_ver && shadow_exe.is_file() && shadow_sig.is_file() {
            let verified = (|| -> Result<(), String> {
                let bytes = fs::read(&shadow_exe).map_err(|e| e.to_string())?;
                let sig = fs::read_to_string(&shadow_sig).map_err(|e| e.to_string())?;
                verify_shadow_binary_signature(&bytes, &sig)
            })();
            if verified.is_ok() {
                let mut cmd = Command::new(&shadow_exe);
                cmd.args(std::env::args_os().skip(1));
                cmd.env("SEAOW_NO_SHADOW", "1");
                if let Some(cur_dir) = cur_exe.parent() {
                    cmd.env("SEAOW_PACKAGE_DIR", cur_dir);
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    allow_any_foreground();
                    cmd.creation_flags(0x0800_0000);
                }
                if cmd.spawn().is_ok() {
                    std::process::exit(0);
                }
            } else {
                // Reject and purge any unsigned or tampered shadow binary.
                let _ = fs::remove_file(&shadow_exe);
                let _ = fs::remove_file(&shadow_sig);
                let _ = fs::remove_file(&ver_file);
            }
        }
    }
}

/// Installs a verified `seaow-music` update into `Seaow/<channel>/bin` together with its Minisign
/// detached signature and restarts into it only if spawning succeeds.
pub fn install_shadow_update(
    version: &str,
    bytes: &[u8],
    signature_text: &str,
) -> Result<(), String> {
    verify_shadow_binary_signature(bytes, signature_text)?;

    let local_dir =
        paths::local_app_dir().ok_or_else(|| "local data directory unavailable".to_owned())?;
    let bin_dir = local_dir.join("bin");
    fs_secure::ensure_private_dir(&bin_dir).map_err(|e| e.to_string())?;

    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(cur_dir) = cur_exe.parent() {
            if cur_dir.join("libmpv-2.dll").exists() || cur_dir.join("libmpv.so.2").exists() {
                let _ = fs_secure::write_private_atomic(
                    &bin_dir.join("package_dir.txt"),
                    cur_dir.to_string_lossy().as_bytes(),
                );
                sync_runtime_deps_to_bin(cur_dir, &bin_dir);
            }
        }
    }

    let shadow_exe = bin_dir.join(BIN_NAME);
    let shadow_sig = bin_dir.join(format!("{BIN_NAME}.sig"));
    let new_exe = bin_dir.join(format!("{BIN_NAME}.new"));
    let old_exe = bin_dir.join(format!("{BIN_NAME}.old"));
    let ver_file = bin_dir.join("version.txt");

    fs::write(&new_exe, bytes).map_err(|e| format!("failed to write update: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&new_exe, fs::Permissions::from_mode(0o700));
    }
    if shadow_exe.exists() {
        let _ = fs::remove_file(&old_exe);
        let _ = fs::rename(&shadow_exe, &old_exe);
    }
    fs::rename(&new_exe, &shadow_exe).map_err(|e| format!("failed to activate update: {e}"))?;
    fs_secure::write_private_atomic(&shadow_sig, signature_text.trim().as_bytes())
        .map_err(|e| format!("failed to write signature: {e}"))?;
    fs_secure::write_private_atomic(&ver_file, version.trim().as_bytes())
        .map_err(|e| format!("failed to write version: {e}"))?;

    let pkg_dir = std::env::var_os("SEAOW_PACKAGE_DIR")
        .map(PathBuf::from)
        .or_else(saved_package_dir)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from))
        });

    if let Some(ref pkg) = pkg_dir {
        sync_runtime_deps_to_bin(pkg, &bin_dir);
    }

    {
        use std::process::Command;

        let mut cmd = Command::new(&shadow_exe);
        cmd.env("SEAOW_NO_SHADOW", "1");
        cmd.env("SEAOW_UPDATE_RESTART", std::process::id().to_string());
        if let Some(pkg) = pkg_dir {
            cmd.env("SEAOW_PACKAGE_DIR", pkg);
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            allow_any_foreground();
            cmd.creation_flags(0x0800_0000);
        }
        cmd.spawn()
            .map_err(|e| format!("failed to start updated binary: {e}"))?;
    }

    std::process::exit(0);
}

#[cfg(target_os = "windows")]
pub(crate) fn wait_for_previous_instance() {
    let Some(wait_val) = std::env::var_os("SEAOW_UPDATE_RESTART") else {
        return;
    };
    std::env::remove_var("SEAOW_UPDATE_RESTART");
    if let Some(pid) = wait_val.to_str().and_then(|s| s.parse::<u32>().ok()) {
        unsafe {
            #[link(name = "kernel32")]
            extern "system" {
                fn OpenProcess(
                    dwDesiredAccess: u32,
                    bInheritHandle: i32,
                    dwProcessId: u32,
                ) -> *mut std::ffi::c_void;
                fn WaitForSingleObject(
                    hHandle: *mut std::ffi::c_void,
                    dwMilliseconds: u32,
                ) -> u32;
                fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
            }
            const SYNCHRONIZE: u32 = 0x0010_0000;
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                let _ = WaitForSingleObject(handle, 5000);
                let _ = CloseHandle(handle);
            }
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_deps_sync_checks_exact_sha256_not_only_file_size() {
        let base =
            std::env::temp_dir().join(format!("seaow-music-sync-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let pkg_dir = base.join("pkg");
        let bin_dir = base.join("Seaow").join("Music").join("bin");
        fs::create_dir_all(&pkg_dir).unwrap();
        fs::write(pkg_dir.join("libmpv-2.dll"), b"mpv-v1-a").unwrap();
        fs::write(pkg_dir.join("deno.exe"), b"deno-bin").unwrap();
        fs::write(pkg_dir.join("yt-dlp.exe"), b"ytdlp-bin").unwrap();
        sync_runtime_deps_to_bin(&pkg_dir, &bin_dir);
        assert_eq!(fs::read(bin_dir.join("libmpv-2.dll")).unwrap(), b"mpv-v1-a");

        // Same byte length, different content: SHA-256 comparison must refresh the copy.
        fs::write(pkg_dir.join("libmpv-2.dll"), b"mpv-v1-b").unwrap();
        sync_runtime_deps_to_bin(&pkg_dir, &bin_dir);
        assert_eq!(fs::read(bin_dir.join("libmpv-2.dll")).unwrap(), b"mpv-v1-b");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn shadow_binary_verification_rejects_unsigned_or_forged_signatures() {
        assert!(verify_shadow_binary_signature(b"fake-binary", "not-a-signature").is_err());
        assert!(verify_shadow_binary_signature(b"fake-binary", "").is_err());
    }
}
