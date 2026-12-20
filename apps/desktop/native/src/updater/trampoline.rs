//! Verified shadow binary boot trampoline and self-restart helper (`src/updater/trampoline.rs`).
//!
//! Mirrors `apps/desktop/shell/src/desktop/shadow.rs` for the pure-Rust native `seaowmusic` binary:
//! - Before acquiring the single-instance lock at boot, cleans up stale `.old` artifacts, syncs
//!   ONLY allowlisted `libmpv` companions (zero `deno` / zero `yt-dlp`), and cryptographically
//!   verifies any staged newer binary in `Seaow/<channel>/bin` with Minisign before delegating.
//! - Supports atomic `"Install & Restart"` from `Settings -> About`, passing `SEAOW_UPDATE_RESTART`
//!   so the new Windows process waits briefly for the previous PID to exit cleanly.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use seaowcore::library::fs_secure;

use super::staging::{
    sync_mpv_companions_only, verify_installed_shadow_binary_with_key, NATIVE_SHADOW_BIN_NAME,
};
use super::SEAOW_DESKTOP_MINISIGN_PUBKEY_B64;
use crate::storage::StorageBanner;

fn saved_package_dir(banner: &StorageBanner) -> Option<PathBuf> {
    let path = banner.bin_dir().join("package_dir.txt");
    if !banner.is_confined_path(&path) {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

#[cfg(target_os = "windows")]
fn allow_any_foreground() {
    // SAFETY: Standard Win32 user32 API permitting the spawned updated window to take focus.
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        }
        let _ = AllowSetForegroundWindow(0xFFFF_FFFF);
    }
}

/// When started by "update and restart" (`SEAOW_UPDATE_RESTART=<pid>`), waits for the previous
/// process to exit. Returns `true` in that case so the caller can wait patiently for the lock.
pub fn wait_for_previous_instance() -> bool {
    let Some(wait_val) = std::env::var_os("SEAOW_UPDATE_RESTART") else {
        return false;
    };
    std::env::remove_var("SEAOW_UPDATE_RESTART");
    #[cfg(target_os = "windows")]
    if let Some(pid) = wait_val.to_str().and_then(|s| s.parse::<u32>().ok()) {
        // SAFETY: Standard Win32 kernel32 process synchronization API.
        unsafe {
            #[link(name = "kernel32")]
            extern "system" {
                fn OpenProcess(
                    dwDesiredAccess: u32,
                    bInheritHandle: i32,
                    dwProcessId: u32,
                ) -> *mut std::ffi::c_void;
                fn WaitForSingleObject(hHandle: *mut std::ffi::c_void, dwMilliseconds: u32)
                    -> u32;
                fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
            }
            const SYNCHRONIZE: u32 = 0x0010_0000;
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                let _ = WaitForSingleObject(handle, 8000);
                let _ = CloseHandle(handle);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = wait_val;
    true
}

/// Delegates startup to a Minisign-verified newer shadow binary inside `Seaow/<channel>/bin` when
/// available, preventing unsigned or tampered binaries from executing.
pub fn maybe_delegate_to_shadow_bin(banner: &StorageBanner) {
    let bin_dir = banner.bin_dir();
    if !banner.is_confined_path(&bin_dir) {
        return;
    }
    let _ = fs::remove_file(bin_dir.join(format!("{NATIVE_SHADOW_BIN_NAME}.old")));
    let unique_prefix = format!("{NATIVE_SHADOW_BIN_NAME}.old.");
    if let Ok(entries) = fs::read_dir(&bin_dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&unique_prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let Ok(cur_exe) = std::env::current_exe() else {
        return;
    };
    let shadow_exe = bin_dir.join(NATIVE_SHADOW_BIN_NAME);
    let is_running_shadow = cur_exe
        .to_str()
        .zip(shadow_exe.to_str())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));

    if !is_running_shadow {
        if let Some(cur_dir) = cur_exe.parent() {
            if cur_dir.join("libmpv-2.dll").exists()
                || cur_dir.join("libmpv.so.2").exists()
                || cur_dir.join("libmpv.so").exists()
            {
                let _ = fs_secure::ensure_private_dir(&bin_dir);
                let pkg_file = bin_dir.join("package_dir.txt");
                if banner.is_confined_path(&pkg_file) {
                    let _ = fs_secure::write_private_atomic(
                        &pkg_file,
                        cur_dir.to_string_lossy().as_bytes(),
                    );
                }
                let _ = sync_mpv_companions_only(cur_dir, banner);
            }
        }
    }

    if is_running_shadow || std::env::var_os("SEAOW_NO_SHADOW").is_some() {
        return;
    }

    if let Some(verified_path) = verify_installed_shadow_binary_with_key(
        banner,
        env!("CARGO_PKG_VERSION"),
        SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
    ) {
        let mut cmd = Command::new(&verified_path);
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
    }
}

/// Verifies the staged shadow binary inside `Seaow/<channel>/bin`, syncs `libmpv` companions,
/// spawns the updated process, and returns `Ok(())` so the caller can exit cleanly.
pub fn spawn_verified_shadow_update(
    banner: &StorageBanner,
    current_version: &str,
) -> Result<(), String> {
    let verified_exe = verify_installed_shadow_binary_with_key(
        banner,
        current_version,
        SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
    )
    .ok_or_else(|| "no verified newer update staged".to_owned())?;

    let pkg_dir = std::env::var_os("SEAOW_PACKAGE_DIR")
        .map(PathBuf::from)
        .or_else(|| saved_package_dir(banner))
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from))
        });

    if let Some(ref pkg) = pkg_dir {
        let _ = sync_mpv_companions_only(pkg, banner);
    }

    let mut cmd = Command::new(&verified_exe);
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
    Ok(())
}
