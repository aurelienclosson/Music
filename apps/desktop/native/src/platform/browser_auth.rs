//! Ephemeral system Chromium browser launcher for 1-click Google Sign-In on Native Desktop.
//!
//! Launches an already-installed Chromium-based browser (Edge, Chrome, Chromium, Brave, or
//! Vivaldi) in an isolated `--app` popup whose `--user-data-dir` lives strictly inside
//! `Seaow/Music/cache/auth_ephemeral_<pid>_<ts>`. Never embeds a permanent WebView runtime and
//! never passes `--enable-automation` or `--headless` so Google Sign-In, Passkeys, and 2FA work
//! natively. An RAII [`EphemeralBrowserGuard`] always terminates the child process and removes
//! the temp profile directory (with brief retries for Windows file-lock release).

use std::ffi::OsString;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fmt, fs, io};

pub use seaowcore::auth::cdp_login::CdpCapturedSession;
use seaowcore::auth::cdp_login::{poll_cdp_for_ytm_session, CdpLoginError};
use seaowcore::library::fs_secure;

/// Prefix shared by all ephemeral Google Sign-In browser profile directories inside `cache_dir`.
pub const EPHEMERAL_AUTH_DIR_PREFIX: &str = "auth_ephemeral_";

/// Official Google Sign-In URL redirecting straight into YouTube Music (`music.youtube.com`).
pub const GOOGLE_YTM_SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const CHILD_WAIT_ATTEMPTS: usize = 10;
const CHILD_WAIT_STEP: Duration = Duration::from_millis(50);
const DIR_CLEANUP_ATTEMPTS: usize = 6;
const DIR_CLEANUP_RETRY_DELAY: Duration = Duration::from_millis(150);

static EPHEMERAL_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

/// Errors returned by 1-click ephemeral system browser Google Sign-In.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserAuthError {
    NoBrowserFound,
    Cancelled,
    WindowClosed,
    Timeout,
    LaunchFailed(String),
    Protocol(String),
}

impl fmt::Display for BrowserAuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBrowserFound => write!(f, "no supported Chromium browser (Edge, Chrome, Brave, or Chromium) was found"),
            Self::Cancelled => write!(f, "Google sign-in was cancelled"),
            Self::WindowClosed => write!(f, "browser sign-in window was closed before authentication completed"),
            Self::Timeout => write!(f, "Google sign-in timed out before reaching YouTube Music"),
            Self::LaunchFailed(msg) => write!(f, "failed to launch sign-in browser: {msg}"),
            Self::Protocol(msg) => write!(f, "browser sign-in protocol error: {msg}"),
        }
    }
}

impl std::error::Error for BrowserAuthError {}

/// Best-effort sweep removing stale `auth_ephemeral_*` directories inside `cache_dir`
/// while preserving all unrelated cache directories and files.
pub fn cleanup_ephemeral_auth_dirs(cache_dir: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else { continue };
        if !name_str.starts_with(EPHEMERAL_AUTH_DIR_PREFIX) { continue; }
        if entry.file_type().is_ok_and(|ft| ft.is_dir() && !ft.is_symlink()) {
            remove_dir_with_retries(&entry.path(), 3, Duration::from_millis(50));
        }
    }
}

/// Discovers an already-installed Chromium-based system browser supporting CDP remote debugging.
pub fn detect_system_chromium_browser() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        const CANDIDATES: &[(&str, &str)] = &[
            ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
            ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
            ("LocalAppData", r"Microsoft\Edge\Application\msedge.exe"),
            ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
            ("LocalAppData", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("LocalAppData", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("LocalAppData", r"Vivaldi\Application\vivaldi.exe"),
        ];
        CANDIDATES.iter().find_map(|&(env_key, rel)| {
            let candidate = PathBuf::from(std::env::var_os(env_key)?).join(rel);
            candidate.is_file().then_some(candidate)
        })
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        const BINARIES: &[&str] = &[
            "google-chrome", "google-chrome-stable", "chromium", "chromium-browser",
            "microsoft-edge", "microsoft-edge-stable", "brave-browser", "vivaldi",
        ];
        let is_exec = |p: &Path| {
            fs::metadata(p).map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0).unwrap_or(false)
        };
        if let Some(path_var) = std::env::var_os("PATH") {
            let dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();
            for &bin in BINARIES {
                if let Some(found) = dirs.iter().map(|d| d.join(bin)).find(|p| is_exec(p)) {
                    return Some(found);
                }
            }
        }
        [
            "/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium",
            "/usr/bin/chromium-browser", "/usr/bin/microsoft-edge", "/usr/bin/brave-browser",
            "/snap/bin/chromium",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| is_exec(p))
    }
    #[cfg(target_os = "macos")]
    {
        const REL_BUNDLES: &[&str] = &[
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Brave Browser.app/Contents/MacOS/Brave Browser",
            "Chromium.app/Contents/MacOS/Chromium",
            "Vivaldi.app/Contents/MacOS/Vivaldi",
        ];
        let mut roots = vec![PathBuf::from("/Applications")];
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join("Applications"));
        }
        roots.into_iter().find_map(|root| {
            REL_BUNDLES.iter().map(|rel| root.join(rel)).find(|p| p.is_file())
        })
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

fn pick_free_loopback_port() -> io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

fn create_ephemeral_profile_dir(cache_dir: &Path) -> io::Result<PathBuf> {
    let now_millis = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let pid = std::process::id();
    let mut candidate = cache_dir.join(format!("{EPHEMERAL_AUTH_DIR_PREFIX}{pid}_{now_millis}"));
    if candidate.exists() {
        let seq = EPHEMERAL_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        candidate = cache_dir.join(format!("{EPHEMERAL_AUTH_DIR_PREFIX}{pid}_{now_millis}_{seq}"));
    }
    fs_secure::ensure_private_dir(&candidate)?;
    Ok(candidate)
}

fn build_browser_launch_args(profile_dir: &Path, port: u16) -> Vec<OsString> {
    let mut user_data_arg = OsString::from("--user-data-dir=");
    user_data_arg.push(profile_dir.as_os_str());
    let static_flags = [
        "--remote-allow-origins=*", "--no-first-run", "--no-default-browser-check",
        "--disable-extensions", "--disable-default-apps", "--disable-sync",
        "--disable-features=Translate,msImplicitSignin,msEdgeAccountConsistency,OptimizationHints",
        "--window-size=520,740",
    ];
    let mut args = Vec::with_capacity(static_flags.len() + 3);
    args.push(user_data_arg);
    args.push(OsString::from(format!("--remote-debugging-port={port}")));
    args.extend(static_flags.into_iter().map(OsString::from));
    args.push(OsString::from(format!("--app={GOOGLE_YTM_SIGN_IN_URL}")));
    args
}

fn wait_for_child_exit(child: &mut Child) -> bool {
    for _ in 0..CHILD_WAIT_ATTEMPTS {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return true,
            Ok(None) => std::thread::sleep(CHILD_WAIT_STEP),
        }
    }
    matches!(child.try_wait(), Ok(Some(_)))
}

fn remove_dir_with_retries(dir: &Path, attempts: usize, delay: Duration) {
    if !dir.exists() { return; }
    for attempt in 0..attempts {
        match fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(_) if attempt + 1 < attempts => std::thread::sleep(delay),
            Err(err) => log::warn!("failed to remove ephemeral auth dir {dir:?} after {attempts} attempts: {err}"),
        }
    }
}

/// RAII guard terminating the ephemeral browser process and deleting `profile_dir` on drop.
struct EphemeralBrowserGuard {
    child: Option<Child>,
    profile_dir: PathBuf,
    graceful_wait_first: bool,
}

impl EphemeralBrowserGuard {
    fn new(profile_dir: PathBuf) -> Self {
        Self { child: None, profile_dir, graceful_wait_first: false }
    }

    fn is_child_alive(&mut self) -> bool {
        self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
}

impl Drop for EphemeralBrowserGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let exited = if self.graceful_wait_first {
                wait_for_child_exit(&mut child)
            } else {
                matches!(child.try_wait(), Ok(Some(_)))
            };
            if !exited {
                let _ = child.kill();
                let _ = wait_for_child_exit(&mut child);
            }
        }
        remove_dir_with_retries(&self.profile_dir, DIR_CLEANUP_ATTEMPTS, DIR_CLEANUP_RETRY_DELAY);
    }
}

/// Launches an isolated ephemeral Chromium popup for Google Sign-In, captures YouTube Music
/// cookies + `(authuser, page_id)` over loopback CDP (`127.0.0.1`), closes the browser, deletes
/// the temporary profile directory inside `cache_dir`, and returns [`CdpCapturedSession`].
pub async fn run_ephemeral_google_session(
    cache_dir: PathBuf,
    cancel: Arc<AtomicBool>,
) -> Result<CdpCapturedSession, BrowserAuthError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(BrowserAuthError::Cancelled);
    }
    let browser_exe = detect_system_chromium_browser().ok_or(BrowserAuthError::NoBrowserFound)?;
    let browser_name = browser_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("chromium");
    let port = pick_free_loopback_port()
        .map_err(|e| BrowserAuthError::LaunchFailed(format!("failed to allocate loopback port: {e}")))?;
    let profile_dir = create_ephemeral_profile_dir(&cache_dir)
        .map_err(|e| BrowserAuthError::LaunchFailed(format!("failed to create auth profile dir: {e}")))?;

    log::info!("browser_auth: spawning ephemeral {browser_name} sign-in popup on loopback CDP");
    let mut guard = EphemeralBrowserGuard::new(profile_dir.clone());
    let child = Command::new(&browser_exe)
        .args(build_browser_launch_args(&profile_dir, port))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| BrowserAuthError::LaunchFailed(format!("failed to spawn {browser_name}: {e}")))?;
    guard.child = Some(child);

    let poll_result = poll_cdp_for_ytm_session(port, cancel, || guard.is_child_alive(), SIGN_IN_TIMEOUT).await;
    if let Err(ref err) = poll_result {
        log::info!("browser_auth: ephemeral sign-in ended without session ({err})");
    }
    guard.graceful_wait_first = matches!(
        poll_result,
        Ok(_) | Err(CdpLoginError::Cancelled | CdpLoginError::Timeout)
    );
    let _ = tokio::task::spawn_blocking(move || drop(guard)).await;

    poll_result.map_err(|err| match err {
        CdpLoginError::Cancelled => BrowserAuthError::Cancelled,
        CdpLoginError::BrowserClosed => BrowserAuthError::WindowClosed,
        CdpLoginError::Timeout => BrowserAuthError::Timeout,
        CdpLoginError::Protocol(msg) => BrowserAuthError::Protocol(msg),
    })
}

/// Launches an isolated ephemeral Chromium popup for Google Sign-In and returns the captured
/// YouTube Music `Cookie` header string (delegating to [`run_ephemeral_google_session`]).
#[allow(dead_code)]
pub async fn run_ephemeral_google_sign_in(
    cache_dir: PathBuf,
    cancel: Arc<AtomicBool>,
) -> Result<String, BrowserAuthError> {
    run_ephemeral_google_session(cache_dir, cancel).await.map(|s| s.cookie_header)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_cache_dir(label: &str) -> PathBuf {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("seaow_browser_auth_{label}_{}_{ts}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cleanup_ephemeral_auth_dirs_removes_only_ephemeral_dirs_and_preserves_cache() {
        let root = temp_test_cache_dir("cleanup");
        let (eph1, eph2) = (root.join("auth_ephemeral_1001_1"), root.join("auth_ephemeral_1002_2"));
        let (covers, cache_file, eph_file) = (
            root.join("covers"), root.join("tracks.db"), root.join("auth_ephemeral_regular.txt"),
        );
        fs::create_dir_all(eph1.join("Default")).unwrap();
        fs::write(eph1.join("Default/Cookies"), b"temp").unwrap();
        fs::create_dir_all(&eph2).unwrap();
        fs::create_dir_all(&covers).unwrap();
        fs::write(covers.join("art.jpg"), b"jpeg").unwrap();
        fs::write(&cache_file, b"sqlite").unwrap();
        fs::write(&eph_file, b"keep_non_dir").unwrap();

        cleanup_ephemeral_auth_dirs(&root);

        assert!(!eph1.exists() && !eph2.exists(), "ephemeral dirs must be removed");
        assert!(covers.join("art.jpg").exists() && cache_file.exists() && eph_file.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn browser_auth_error_display_messages_are_clear_and_non_empty() {
        for (err, expected) in [
            (BrowserAuthError::NoBrowserFound, "Chromium"),
            (BrowserAuthError::Cancelled, "cancelled"),
            (BrowserAuthError::WindowClosed, "closed"),
            (BrowserAuthError::Timeout, "timed out"),
            (BrowserAuthError::LaunchFailed("exec denied".into()), "exec denied"),
            (BrowserAuthError::Protocol("bad ws".into()), "bad ws"),
        ] {
            assert!(err.to_string().contains(expected), "unexpected Display for {err:?}");
            let _: &dyn std::error::Error = &err;
        }
    }

    #[test]
    fn launch_args_include_required_flags_and_never_pass_automation_or_headless() {
        let args: Vec<String> = build_browser_launch_args(Path::new("/tmp/c/auth_ephemeral_42_1"), 49152)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for required in [
            "--user-data-dir=/tmp/c/auth_ephemeral_42_1", "--remote-debugging-port=49152",
            "--remote-allow-origins=*", "--window-size=520,740", "--no-first-run",
            "--no-default-browser-check", "--disable-extensions", "--disable-default-apps",
            "--disable-sync",
            "--disable-features=Translate,msImplicitSignin,msEdgeAccountConsistency,OptimizationHints",
        ] {
            assert!(args.iter().any(|a| a == required), "missing {required}: {args:?}");
        }
        let app_flag = format!("--app={GOOGLE_YTM_SIGN_IN_URL}");
        assert!(args.iter().any(|a| a.as_str() == app_flag));
        assert!(!args.iter().any(|a| a.contains("enable-automation") || a.contains("headless")));
    }

    #[test]
    fn ephemeral_guard_drop_removes_profile_dir() {
        let root = temp_test_cache_dir("guard");
        let profile = create_ephemeral_profile_dir(&root).unwrap();
        fs::write(profile.join("lockfile"), b"data").unwrap();
        { let _guard = EphemeralBrowserGuard::new(profile.clone()); }
        assert!(!profile.exists(), "RAII guard must delete profile_dir on drop");
        let _ = fs::remove_dir_all(&root);
    }
}
