//! Ephemeral system browser launcher for 1-click Google Sign-In across Windows and ALL Linux
//! distributions (Debian/Ubuntu, Bazzite/Fedora Atomic, SteamOS, Arch, NixOS, openSUSE, Mint).
//!
//! Launches discovered native, Flatpak, or Snap Chromium/Firefox browsers via loopback CDP or
//! WebDriver BiDi (`127.0.0.1`), never embeds WebView2/WebKitGTK, never passes
//! `--enable-automation` or `--headless`, commits verified cookies directly inside Rust, and
//! returns only [`FfiAuthSnapshot`] across the C-ABI boundary.

use std::ffi::OsString;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fmt, fs, io};

use crate::auth::bidi_login::poll_bidi_for_ytm_session;
pub use crate::auth::cdp_login::CdpCapturedSession;
use crate::auth::cdp_login::{poll_cdp_for_ytm_session, CdpLoginError};
use crate::ffi::runtime::FfiSeaowRuntime;
use crate::ffi::runtime_types::{map_auth_err, FfiAuthSnapshot, FfiCoreError};
use crate::library::fs_secure;

#[cfg(test)]
pub(crate) use super::browser_detect::detect_snap_name_for_path;
pub use super::browser_detect::{
    build_target_command_args, detect_sign_in_browser, detect_system_chromium_browser,
    BrowserLaunchTarget, BrowserProtocol, BrowserSandbox,
};

/// Prefix shared by all ephemeral Google Sign-In browser profile directories.
pub const EPHEMERAL_AUTH_DIR_PREFIX: &str = "auth_ephemeral_";

/// Official Google Sign-In URL redirecting straight into YouTube Music (`music.youtube.com`).
pub const GOOGLE_YTM_SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const CHILD_WAIT_ATTEMPTS: usize = 10;
const CHILD_WAIT_STEP: Duration = Duration::from_millis(50);
const DIR_CLEANUP_ATTEMPTS: usize = 6;
const DIR_CLEANUP_RETRY_DELAY: Duration = Duration::from_millis(150);

const FIREFOX_EPHEMERAL_USER_JS: &str = "\
user_pref(\"dom.webdriver.enabled\", false);\n\
user_pref(\"browser.shell.checkDefaultBrowser\", false);\n\
user_pref(\"browser.startup.homepage_override.mstone\", \"ignore\");\n\
user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n\
user_pref(\"toolkit.telemetry.reportingpolicy.firstRun\", false);\n\
user_pref(\"browser.aboutwelcome.enabled\", false);\n\
user_pref(\"trailhead.firstrun.didSeeAboutWelcome\", true);\n\
user_pref(\"browser.tabs.warnOnClose\", false);\n";

static EPHEMERAL_DIR_SEQ: AtomicU64 = AtomicU64::new(0);
static ACTIVE_AUTH_CANCEL: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

fn active_cancel_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    ACTIVE_AUTH_CANCEL.get_or_init(|| Mutex::new(None))
}

struct CancelSlotGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for CancelSlotGuard {
    fn drop(&mut self) {
        let mut slot = active_cancel_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot
            .as_ref()
            .is_some_and(|cur| Arc::ptr_eq(cur, &self.flag))
        {
            *slot = None;
        }
    }
}

fn install_cancel_slot() -> (Arc<AtomicBool>, CancelSlotGuard) {
    let flag = Arc::new(AtomicBool::new(false));
    let mut slot = active_cancel_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = slot.replace(Arc::clone(&flag)) {
        prev.store(true, Ordering::SeqCst);
    }
    (flag.clone(), CancelSlotGuard { flag })
}

/// Signals any in-flight ephemeral Google Sign-In browser session to abort cleanly.
pub fn cancel_active_google_auth() -> bool {
    let slot = active_cancel_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(flag) = slot.as_ref() {
        flag.store(true, Ordering::SeqCst);
        true
    } else {
        false
    }
}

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
            Self::NoBrowserFound => write!(
                f,
                "no supported browser (Chrome, Brave, Edge, Chromium, or Firefox) was found"
            ),
            Self::Cancelled => write!(f, "Google sign-in was cancelled"),
            Self::WindowClosed => {
                write!(f, "browser sign-in window was closed before authentication completed")
            }
            Self::Timeout => write!(f, "Google sign-in timed out before reaching YouTube Music"),
            Self::LaunchFailed(msg) => write!(f, "failed to launch sign-in browser: {msg}"),
            Self::Protocol(msg) => write!(f, "browser sign-in protocol error: {msg}"),
        }
    }
}

impl std::error::Error for BrowserAuthError {}

/// Maps internal [`BrowserAuthError`] variants into zero-jargon [`FfiCoreError`] values.
///
/// `Cancelled` and `WindowClosed` deliberately map to `InvalidArgument` (never `Runtime`) so the
/// C-ABI error boundary emits sign-in cancellation copy instead of offline-download copy.
pub fn map_browser_auth_err(err: BrowserAuthError) -> FfiCoreError {
    match err {
        BrowserAuthError::NoBrowserFound => FfiCoreError::Runtime {
            reason: "No compatible web browser was found on this computer.".into(),
        },
        BrowserAuthError::Cancelled => FfiCoreError::InvalidArgument {
            reason: "Sign-in was cancelled.".into(),
        },
        BrowserAuthError::WindowClosed => FfiCoreError::InvalidArgument {
            reason: "Sign-in window was closed before completing sign-in.".into(),
        },
        BrowserAuthError::Timeout => FfiCoreError::Network {
            reason: "Sign-in timed out. Please try again.".into(),
        },
        BrowserAuthError::LaunchFailed(raw) | BrowserAuthError::Protocol(raw) => {
            log::warn!("browser_auth failed: {raw}");
            FfiCoreError::Runtime {
                reason: "Unable to complete sign-in with your browser. Please try again.".into(),
            }
        }
    }
}

/// Best-effort sweep removing stale `auth_ephemeral_*` directories inside `cache_dir`
/// while preserving all unrelated cache directories and files.
pub fn cleanup_ephemeral_auth_dirs(cache_dir: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(EPHEMERAL_AUTH_DIR_PREFIX) {
            continue;
        }
        if entry
            .file_type()
            .is_ok_and(|ft| ft.is_dir() && !ft.is_symlink())
        {
            remove_dir_with_retries(&entry.path(), 3, Duration::from_millis(50));
        }
    }
}

fn pick_free_loopback_port() -> io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

pub(crate) fn create_ephemeral_profile_dir(cache_dir: &Path) -> io::Result<PathBuf> {
    let now_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let pid = std::process::id();
    let mut candidate = cache_dir.join(format!("{EPHEMERAL_AUTH_DIR_PREFIX}{pid}_{now_millis}"));
    if candidate.exists() {
        let seq = EPHEMERAL_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        candidate = cache_dir.join(format!(
            "{EPHEMERAL_AUTH_DIR_PREFIX}{pid}_{now_millis}_{seq}"
        ));
    }
    fs_secure::ensure_private_dir(&candidate)?;
    Ok(candidate)
}

fn resolve_profile_parent_dir(cache_dir: &Path, sandbox: &BrowserSandbox) -> PathBuf {
    if let BrowserSandbox::Snap { snap_name } = sandbox {
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            let snap_common = PathBuf::from(home)
                .join("snap")
                .join(snap_name)
                .join("common");
            if snap_common.is_dir() || fs::create_dir_all(&snap_common).is_ok() {
                cleanup_ephemeral_auth_dirs(&snap_common);
                return snap_common;
            }
        }
    }
    cache_dir.to_path_buf()
}

/// Builds Chromium launch flags without `--enable-automation` or `--headless`.
pub fn build_browser_launch_args(profile_dir: &Path, port: u16) -> Vec<OsString> {
    let mut user_data_arg = OsString::from("--user-data-dir=");
    user_data_arg.push(profile_dir.as_os_str());
    let static_flags = [
        "--remote-debugging-address=127.0.0.1",
        "--remote-allow-origins=*",
        "--no-first-run",
        "--no-default-browser-check",
        "--no-service-autorun",
        "--disable-background-mode",
        "--disable-extensions",
        "--disable-default-apps",
        "--disable-sync",
        "--disable-features=Translate,msImplicitSignin,msEdgeAccountConsistency,OptimizationHints",
        "--window-size=520,740",
    ];
    let mut args = Vec::with_capacity(static_flags.len() + 4);
    args.push(user_data_arg);
    args.push(OsString::from(format!("--remote-debugging-port={port}")));
    #[cfg(target_os = "linux")]
    args.push(OsString::from("--ozone-platform-hint=auto"));
    args.extend(static_flags.into_iter().map(OsString::from));
    args.push(OsString::from(format!("--app={GOOGLE_YTM_SIGN_IN_URL}")));
    args
}

/// Builds Firefox WebDriver BiDi launch flags (`--no-remote`, isolated `--profile`, loopback port).
pub fn build_firefox_launch_args(profile_dir: &Path, port: u16) -> Vec<OsString> {
    vec![
        OsString::from("--no-remote"),
        OsString::from("--profile"),
        profile_dir.as_os_str().to_owned(),
        OsString::from("--remote-debugging-port"),
        OsString::from(port.to_string()),
        OsString::from("--new-window"),
        OsString::from(GOOGLE_YTM_SIGN_IN_URL),
    ]
}

fn prepare_firefox_profile(profile_dir: &Path) -> io::Result<()> {
    fs_secure::write_private_atomic(
        &profile_dir.join("user.js"),
        FIREFOX_EPHEMERAL_USER_JS.as_bytes(),
    )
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
    if !dir.exists() {
        return;
    }
    for attempt in 0..attempts {
        match fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(_) if attempt + 1 < attempts => std::thread::sleep(delay),
            Err(err) => log::warn!(
                "failed to remove ephemeral auth dir after {attempts} attempts: {err}"
            ),
        }
    }
}

/// RAII guard terminating the ephemeral browser process and deleting `profile_dir` on drop.
pub(crate) struct EphemeralBrowserGuard {
    child: Option<Child>,
    profile_dir: PathBuf,
    graceful_wait_first: bool,
}

impl EphemeralBrowserGuard {
    pub(crate) fn new(profile_dir: PathBuf) -> Self {
        Self {
            child: None,
            profile_dir,
            graceful_wait_first: false,
        }
    }

    fn is_child_alive(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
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
        remove_dir_with_retries(
            &self.profile_dir,
            DIR_CLEANUP_ATTEMPTS,
            DIR_CLEANUP_RETRY_DELAY,
        );
    }
}

/// Launches an isolated ephemeral browser popup for Google Sign-In, captures YouTube Music
/// cookies + `(authuser, page_id)` over loopback CDP or WebDriver BiDi (`127.0.0.1`), closes
/// the browser, deletes the temporary profile directory, and returns [`CdpCapturedSession`].
pub async fn run_ephemeral_google_session(
    cache_dir: PathBuf,
    cancel: Arc<AtomicBool>,
) -> Result<CdpCapturedSession, BrowserAuthError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(BrowserAuthError::Cancelled);
    }
    let target = detect_sign_in_browser().ok_or(BrowserAuthError::NoBrowserFound)?;
    let port = pick_free_loopback_port().map_err(|e| {
        BrowserAuthError::LaunchFailed(format!("failed to allocate loopback port: {e}"))
    })?;
    let profile_parent = resolve_profile_parent_dir(&cache_dir, &target.sandbox);
    let profile_dir = create_ephemeral_profile_dir(&profile_parent).map_err(|e| {
        BrowserAuthError::LaunchFailed(format!("failed to create auth profile dir: {e}"))
    })?;
    if target.protocol == BrowserProtocol::FirefoxBidi {
        prepare_firefox_profile(&profile_dir).map_err(|e| {
            BrowserAuthError::LaunchFailed(format!("failed to write firefox profile prefs: {e}"))
        })?;
    }

    let (program, args) = build_target_command_args(&target, &profile_dir, port);
    log::info!(
        "browser_auth: spawning ephemeral {} ({:?}) sign-in popup on loopback port",
        target.display_name,
        target.protocol
    );
    let mut guard = EphemeralBrowserGuard::new(profile_dir);
    let child = Command::new(&program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            BrowserAuthError::LaunchFailed(format!("failed to spawn {}: {e}", target.display_name))
        })?;
    guard.child = Some(child);

    let poll_result = match target.protocol {
        BrowserProtocol::ChromiumCdp => {
            poll_cdp_for_ytm_session(port, cancel, || guard.is_child_alive(), SIGN_IN_TIMEOUT).await
        }
        BrowserProtocol::FirefoxBidi => {
            poll_bidi_for_ytm_session(port, cancel, || guard.is_child_alive(), SIGN_IN_TIMEOUT)
                .await
        }
    };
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

/// Runs the ephemeral Google Sign-In flow, commits the verified session directly into `rt`, and
/// returns [`FfiAuthSnapshot`] without ever exposing raw cookies across the C-ABI boundary.
pub fn start_google_auth(
    rt: &Arc<FfiSeaowRuntime>,
    cache_dir_override: Option<PathBuf>,
) -> Result<FfiAuthSnapshot, FfiCoreError> {
    let cache_dir = cache_dir_override.unwrap_or_else(|| rt.inner_runtime().local_dir.join("cache"));
    fs_secure::ensure_private_dir(&cache_dir).map_err(|_| FfiCoreError::Runtime {
        reason: "Unable to access saved files on this device.".into(),
    })?;
    cleanup_ephemeral_auth_dirs(&cache_dir);

    let (cancel, _slot_guard) = install_cancel_slot();
    let mut captured = rt
        .tokio_rt()
        .block_on(run_ephemeral_google_session(cache_dir, cancel))
        .map_err(map_browser_auth_err)?;

    let committed = rt
        .tokio_rt()
        .block_on(rt.inner_runtime().verify_and_commit_cookies(
            std::mem::take(&mut captured.cookie_header),
            Some(captured.authuser),
            captured.page_id,
            2,
        ))
        .map_err(map_auth_err)?;
    Ok(FfiAuthSnapshot::from(committed.snapshot))
}

#[cfg(test)]
pub(crate) fn install_test_cancel_slot_for_test() -> (Arc<AtomicBool>, impl Drop) {
    install_cancel_slot()
}
