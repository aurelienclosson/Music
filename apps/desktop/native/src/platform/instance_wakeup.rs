//! Single-instance wake-up handoff.
//!
//! The primary process owns `instance.lock`. Any later launch (Start menu, desktop shortcut,
//! taskbar) cannot take the lock, so instead of exiting silently it drops a confined
//! `wakeup.signal` token and grants the primary process the right to come to the foreground.
//! The primary instance polls that token every 250 ms and restores + focuses its window.

use std::fs;
use std::time::{Duration, Instant};

use seaowcore::library::fs_secure;

use crate::storage::{SingleInstanceGuard, StorageBanner};

/// Records the PID of the running primary instance next to the lock file.
pub fn record_primary_pid(banner: &StorageBanner) {
    let path = banner.instance_pid_file();
    if banner.is_confined_path(&path) {
        let _ = fs_secure::write_private_atomic(&path, std::process::id().to_string().as_bytes());
    }
    // Drop any stale token left by a launch that happened while no instance was running.
    let _ = take_wakeup_request(banner);
}

fn primary_pid(banner: &StorageBanner) -> Option<u32> {
    fs::read_to_string(banner.instance_pid_file())
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Asks the already running instance to show and focus its window.
pub fn request_existing_instance_wakeup(banner: &StorageBanner) {
    allow_foreground_for(primary_pid(banner));
    let path = banner.wakeup_signal_file();
    if banner.is_confined_path(&path) {
        let _ = fs_secure::write_private_atomic(&path, std::process::id().to_string().as_bytes());
    }
}

/// Returns `true` (and consumes the token) when another launch asked this instance to show itself.
pub fn take_wakeup_request(banner: &StorageBanner) -> bool {
    let path = banner.wakeup_signal_file();
    if !path.exists() {
        return false;
    }
    let _ = fs::remove_file(&path);
    true
}

/// Acquires the single-instance lock, retrying for up to `patience` while a previous process
/// (for example the version that just installed an update) finishes exiting.
pub fn acquire_with_patience(
    banner: &StorageBanner,
    patience: Duration,
) -> std::io::Result<SingleInstanceGuard> {
    let deadline = Instant::now() + patience;
    loop {
        match SingleInstanceGuard::acquire(banner) {
            Ok(guard) => return Ok(guard),
            Err(err) if Instant::now() >= deadline => return Err(err),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[cfg(target_os = "windows")]
fn allow_foreground_for(pid: Option<u32>) {
    // SAFETY: Plain user32 call; it only grants foreground rights to another process.
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        }
        let _ = AllowSetForegroundWindow(pid.unwrap_or(0xFFFF_FFFF));
    }
}

#[cfg(not(target_os = "windows"))]
fn allow_foreground_for(_pid: Option<u32>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::ReleaseChannel;

    fn sandbox(tag: &str) -> StorageBanner {
        let root = std::env::temp_dir().join(format!(
            "seaow_wakeup_{tag}_{}",
            std::process::id()
        ));
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Release);
        banner.ensure_directories().unwrap();
        banner
    }

    #[test]
    fn second_launch_wakes_the_primary_instance_exactly_once() {
        let banner = sandbox("once");
        record_primary_pid(&banner);
        assert!(!take_wakeup_request(&banner));
        request_existing_instance_wakeup(&banner);
        assert!(take_wakeup_request(&banner));
        assert!(!take_wakeup_request(&banner));
        assert_eq!(primary_pid(&banner), Some(std::process::id()));
    }

    #[test]
    fn stale_wakeup_token_is_cleared_when_a_new_primary_starts() {
        let banner = sandbox("stale");
        request_existing_instance_wakeup(&banner);
        record_primary_pid(&banner);
        assert!(!take_wakeup_request(&banner));
    }

    #[test]
    fn patient_lock_acquisition_succeeds_once_the_previous_owner_exits() {
        let banner = sandbox("patience");
        let first = SingleInstanceGuard::acquire(&banner).unwrap();
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        let second = acquire_with_patience(&banner, Duration::from_secs(5));
        releaser.join().unwrap();
        assert!(second.is_ok());
    }
}
