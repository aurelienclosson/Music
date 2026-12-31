//! Kernel-backed single-instance lock (`instance.lock`), primary PID tracking (`instance.pid`),
//! wake-up signaling (`wakeup.signal`), Win32 foreground handoff (`AllowSetForegroundWindow`),
//! and `SEAOW_UPDATE_RESTART` previous-process synchronization.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::library::fs_secure;

/// Kernel-backed exclusive single-instance lock strictly inside `<local_dir>/instance.lock`.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _file: File,
    lock_path: PathBuf,
}

#[cfg(unix)]
extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

static ACTIVE_GUARDS: OnceLock<Mutex<HashMap<PathBuf, SingleInstanceGuard>>> = OnceLock::new();

fn active_guards() -> &'static Mutex<HashMap<PathBuf, SingleInstanceGuard>> {
    ACTIVE_GUARDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn canonical_lock_key(local_dir: &Path) -> PathBuf {
    fs::canonicalize(local_dir).unwrap_or_else(|_| local_dir.to_path_buf())
}

impl SingleInstanceGuard {
    /// Acquires an exclusive non-blocking OS lock on `<local_dir>/instance.lock`.
    pub fn acquire(local_dir: &Path) -> io::Result<Self> {
        fs_secure::ensure_private_dir(local_dir)?;
        let lock_path = local_dir.join("instance.lock");

        #[cfg(unix)]
        let mut file = {
            use std::os::unix::io::AsRawFd;
            let f = fs_secure::open_private_rw(&lock_path)?;
            const LOCK_EX: i32 = 2;
            const LOCK_NB: i32 = 4;
            // SAFETY: `f.as_raw_fd()` is a valid open file descriptor owned by `f`.
            let rc = unsafe { flock(f.as_raw_fd(), LOCK_EX | LOCK_NB) };
            if rc != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "another Seaow Music instance is already running in this storage banner",
                ));
            }
            f
        };

        #[cfg(windows)]
        let mut file = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&lock_path)
                .map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "another Seaow Music instance is already running in this storage banner",
                    )
                })?
        };

        let _ = file.set_len(0);
        let _ = writeln!(file, "{}", std::process::id());
        let _ = file.flush();

        Ok(Self {
            _file: file,
            lock_path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.lock_path
    }
}

/// Records the PID of the running primary instance next to the lock file and clears stale wakeups.
pub fn record_primary_pid(local_dir: &Path) {
    let pid_path = local_dir.join("instance.pid");
    let _ = fs_secure::write_private_atomic(&pid_path, std::process::id().to_string().as_bytes());
    let _ = take_wakeup_request(local_dir);
}

/// Reads the PID written by the active primary instance if present.
pub fn primary_pid(local_dir: &Path) -> Option<u32> {
    fs::read_to_string(local_dir.join("instance.pid"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Grants foreground rights (Windows) and writes `<local_dir>/wakeup.signal` for the primary process.
pub fn request_existing_instance_wakeup(local_dir: &Path) {
    allow_foreground_for(primary_pid(local_dir));
    let signal_path = local_dir.join("wakeup.signal");
    let _ =
        fs_secure::write_private_atomic(&signal_path, std::process::id().to_string().as_bytes());
}

/// Atomically consumes `<local_dir>/wakeup.signal`, returning `true` iff a wakeup was pending.
pub fn take_wakeup_request(local_dir: &Path) -> bool {
    let signal_path = local_dir.join("wakeup.signal");
    match fs::remove_file(&signal_path) {
        Ok(()) => true,
        Err(_) => false,
    }
}

/// Checks and consumes `SEAOW_UPDATE_RESTART=<pid>`, waiting briefly on Windows for that PID to exit.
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
                fn WaitForSingleObject(
                    hHandle: *mut std::ffi::c_void,
                    dwMilliseconds: u32,
                ) -> u32;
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

/// Acquires [`SingleInstanceGuard`] immediately (when `patience == 0`) or retries every 100 ms until `patience`.
pub fn acquire_with_patience(
    local_dir: &Path,
    patience: Duration,
) -> io::Result<SingleInstanceGuard> {
    if patience.is_zero() {
        return SingleInstanceGuard::acquire(local_dir);
    }
    let deadline = Instant::now() + patience;
    loop {
        match SingleInstanceGuard::acquire(local_dir) {
            Ok(guard) => return Ok(guard),
            Err(err) if Instant::now() >= deadline => return Err(err),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Acquires and registers a primary single-instance lock for `local_dir` in the process guard map.
///
/// If another lock (or an already-held lock in this process) owns `instance.lock`, signals wakeup
/// and returns `(false, lock_path)` without dropping any existing guard.
pub fn acquire_and_register(local_dir: &Path, patience: Duration) -> (bool, PathBuf) {
    let lock_path = local_dir.join("instance.lock");
    match acquire_with_patience(local_dir, patience) {
        Ok(guard) => {
            let key = canonical_lock_key(local_dir);
            record_primary_pid(local_dir);
            let mut map = active_guards().lock().unwrap_or_else(|e| e.into_inner());
            map.insert(key, guard);
            (true, lock_path)
        }
        Err(_) => {
            request_existing_instance_wakeup(local_dir);
            (false, lock_path)
        }
    }
}

/// Releases ALL held single-instance guards in this process (strictly called BEFORE updater spawn).
pub fn release_all_instance_guards() -> bool {
    let removed: Vec<SingleInstanceGuard> = {
        let mut map = active_guards().lock().unwrap_or_else(|e| e.into_inner());
        map.drain().map(|(_, g)| g).collect()
    };
    let had_any = !removed.is_empty();
    drop(removed);
    had_any
}

/// Releases the held single-instance guard for `local_dir` (or all guards when `None`).
pub fn release_instance_guard_for(local_dir: Option<&Path>) -> bool {
    let Some(dir) = local_dir else {
        return release_all_instance_guards();
    };
    let key = canonical_lock_key(dir);
    let removed = {
        let mut map = active_guards().lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&key).or_else(|| map.remove(dir))
    };
    let had = removed.is_some();
    drop(removed);
    had
}

#[cfg(target_os = "windows")]
pub(crate) fn allow_foreground_for(pid: Option<u32>) {
    // SAFETY: Standard user32 call granting foreground activation rights to the target PID.
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        }
        let _ = AllowSetForegroundWindow(pid.unwrap_or(0xFFFF_FFFF));
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn allow_foreground_for(_pid: Option<u32>) {}
