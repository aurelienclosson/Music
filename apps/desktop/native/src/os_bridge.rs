//! Unified OS integration bridge wiring `engine::desktop::{media_transport, discord_ipc,
//! autostart, instance}`, optional Windows `SystemTray`, zero-CPU SMTC/MPRIS2 media-key wakeup,
//! and a zero-CPU OS-native directory watcher for `wakeup.signal`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use engine::desktop::autostart::sync_os_autostart_with_overrides;
use engine::desktop::discord_ipc::{
    disconnect_global_sync, submit_discord_disconnect, submit_discord_sync, DiscordCardPreferences,
    DiscordPresenceInput,
};
use engine::desktop::instance::take_wakeup_request;
use engine::desktop::media_transport::{
    MediaMetadataInput, MediaTransportBridge, MediaTransportCommand,
};
use engine::desktop::storage::ReleaseChannel;
use mizu::platform::WakeupHandle;

use crate::model::Track;
use crate::system_tray::{SystemTray, TrayRequest};

/// Snapshot of current playback pushed to SMTC/MPRIS2 and Discord Rich Presence.
#[derive(Debug, Clone)]
pub struct PlaybackOsSnapshot {
    pub track: Option<Track>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub playing: bool,
    pub resolving: bool,
    pub discord_enabled: bool,
    pub discord_card: DiscordCardPreferences,
}

struct WakeupWatcher {
    stop: Arc<AtomicBool>,
    signal_stop: Box<dyn Fn() + Send>,
    cleanup: Box<dyn FnOnce() + Send>,
    thread: Option<JoinHandle<()>>,
}

impl WakeupWatcher {
    fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        (self.signal_stop)();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        (self.cleanup)();
    }
}

/// Manages OS media keys (SMTC / MPRIS2), Discord Rich Presence, autostart (`--minimized`),
/// zero-CPU secondary-instance wakeup detection, and optional Windows system tray.
pub struct OsBridge {
    channel: ReleaseChannel,
    local_dir: PathBuf,
    media: MediaTransportBridge,
    tray: Option<SystemTray>,
    watcher: Option<WakeupWatcher>,
    last_discord_state: Option<(String, bool, u32)>,
    last_discord_start_ms: Option<i64>,
    headless: bool,
}

impl OsBridge {
    pub fn new(channel: ReleaseChannel, local_dir: PathBuf, headless: bool) -> Self {
        let media = MediaTransportBridge::new(channel, None, headless);
        Self {
            channel,
            local_dir,
            media,
            tray: None,
            watcher: None,
            last_discord_state: None,
            last_discord_start_ms: None,
            headless,
        }
    }

    /// Wires zero-CPU wakeup hooks for SMTC/MPRIS2 hardware media keys and `wakeup.signal`.
    pub fn set_wakeup(&mut self, wakeup: WakeupHandle) {
        if self.headless {
            return;
        }
        let media_wake = wakeup.clone();
        self.media
            .set_wakeup_callback(Arc::new(move || media_wake.wake()));
        if self.watcher.is_none() {
            self.watcher = spawn_wakeup_signal_watcher(self.local_dir.clone(), wakeup);
        }
    }

    /// Binds the native Win32 `HWND` (or Linux MPRIS2 bus) once the window is created.
    pub fn bind_native_window(&mut self, hwnd: isize) {
        if self.headless {
            return;
        }
        let _ = self.media.bind_hwnd(hwnd, Some(self.channel), Some(false));
    }

    /// Publishes track metadata and playback status to Windows SMTC / Linux MPRIS2 and Discord IPC.
    pub fn sync_playback(&mut self, snap: &PlaybackOsSnapshot) {
        if self.headless {
            return;
        }
        if let Some(ref trk) = snap.track {
            let input = MediaMetadataInput {
                title: trk.title.clone(),
                artist: trk.artist.clone(),
                album: trk.album.clone(),
                cover_url: trk.cover_url.clone(),
                position_secs: snap.position_secs,
                duration_secs: snap.duration_secs,
                playing: snap.playing,
            };
            let _ = self.media.publish(&input);

            if snap.discord_enabled {
                // Never publish a fake elapsed timer while stream resolution hasn't started yet.
                if snap.resolving && snap.position_secs < 0.5 {
                    return;
                }
                let pos_secs = snap.position_secs.round().max(0.0) as u32;
                let dur_secs = snap.duration_secs.round().max(0.0) as u32;
                let now_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64);
                let start_ms = now_ms - i64::from(pos_secs) * 1000;
                let state_key = (trk.id.clone(), snap.playing, dur_secs);
                let state_changed = self.last_discord_state.as_ref() != Some(&state_key);
                let seek_jumped = snap.playing
                    && self
                        .last_discord_start_ms
                        .is_none_or(|prev| (start_ms - prev).abs() > 2_500);
                if state_changed || seek_jumped {
                    self.last_discord_state = Some(state_key);
                    self.last_discord_start_ms = snap.playing.then_some(start_ms);
                    submit_discord_sync(
                        true,
                        Some(DiscordPresenceInput {
                            track_id: Some(trk.id.clone()),
                            title: trk.title.clone(),
                            artist: trk.artist.clone(),
                            album: (!trk.album.is_empty()).then(|| trk.album.clone()),
                            cover_url: trk.cover_url.clone(),
                            position_secs: pos_secs,
                            duration_secs: dur_secs,
                            paused: !snap.playing,
                            now_epoch_ms: now_ms,
                        }),
                        snap.discord_card.clone(),
                    );
                }
            } else if self.last_discord_state.is_some() {
                self.last_discord_state = None;
                self.last_discord_start_ms = None;
                submit_discord_disconnect();
            }
        } else {
            self.media.stop();
            if self.last_discord_state.is_some() {
                self.last_discord_state = None;
                self.last_discord_start_ms = None;
                submit_discord_disconnect();
            }
        }
    }

    /// Drains any pending hardware media key / SMTC / MPRIS2 commands.
    pub fn drain_media_commands(&self) -> Vec<MediaTransportCommand> {
        self.media.drain_commands()
    }

    /// Consumes a secondary-instance `wakeup.signal` file if another process tried to launch.
    pub fn take_wakeup_signal(&self) -> bool {
        if self.headless {
            return false;
        }
        take_wakeup_request(&self.local_dir)
    }

    /// Synchronizes OS autostart registration (`--minimized`).
    pub fn sync_autostart(&self, enabled: bool) -> Result<(), String> {
        if self.headless {
            return Ok(());
        }
        sync_os_autostart_with_overrides(self.channel, enabled, true, None, None, false).map(|_| ())
    }

    /// Creates the Windows notification-area tray icon strictly when hiding the window to tray.
    pub fn show_tray_icon(&mut self, open_label: &str, quit_label: &str) -> bool {
        if self.headless {
            return false;
        }
        if self.tray.is_none() {
            self.tray = SystemTray::create(open_label, quit_label);
        }
        self.tray.is_some()
    }

    /// Destroys the Windows tray icon immediately when restoring or quitting.
    pub fn hide_tray_icon(&mut self) {
        self.tray = None;
    }

    /// Polls any pending tray click/menu request.
    pub fn poll_tray(&self) -> Option<TrayRequest> {
        self.tray.as_ref().and_then(SystemTray::poll)
    }

    /// Shuts down SMTC/MPRIS2, Discord RPC, directory watcher, and any tray icon cleanly.
    pub fn shutdown(&mut self) {
        self.tray = None;
        if let Some(w) = self.watcher.take() {
            w.shutdown();
        }
        if !self.headless {
            self.media.stop();
            disconnect_global_sync();
        }
    }
}

#[cfg(target_os = "windows")]
fn spawn_wakeup_signal_watcher(local_dir: PathBuf, wakeup: WakeupHandle) -> Option<WakeupWatcher> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateEventW(
            attrs: *const c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn SetEvent(handle: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn FindFirstChangeNotificationW(
            path: *const u16,
            watch_subtree: i32,
            notify_filter: u32,
        ) -> *mut c_void;
        fn FindNextChangeNotification(handle: *mut c_void) -> i32;
        fn FindCloseChangeNotification(handle: *mut c_void) -> i32;
        fn WaitForMultipleObjects(
            count: u32,
            handles: *const *mut c_void,
            wait_all: i32,
            milliseconds: u32,
        ) -> u32;
    }

    const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x0000_0001;
    const WAIT_OBJECT_0: u32 = 0;
    const INFINITE: u32 = 0xFFFF_FFFF;

    let stop_event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if stop_event.is_null() {
        return None;
    }
    let stop_event_addr = stop_event as usize;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thr = Arc::clone(&stop);

    let wide_dir: Vec<u16> = local_dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let signal_path = local_dir.join("wakeup.signal");

    let handle = std::thread::Builder::new()
        .name("seaow-wakewatch".into())
        .spawn(move || {
            let invalid = (-1isize) as *mut c_void;
            let stop_h = stop_event_addr as *mut c_void;
            let change_h = unsafe {
                FindFirstChangeNotificationW(wide_dir.as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME)
            };
            if change_h.is_null() || change_h == invalid {
                return;
            }
            let handles = [stop_h, change_h];
            while !stop_thr.load(Ordering::Acquire) {
                let res = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                if res == WAIT_OBJECT_0 || stop_thr.load(Ordering::Acquire) {
                    break;
                }
                if res == WAIT_OBJECT_0 + 1 {
                    if signal_path.exists() {
                        wakeup.wake();
                    }
                    if unsafe { FindNextChangeNotification(change_h) } == 0 {
                        break;
                    }
                } else {
                    break;
                }
            }
            unsafe {
                let _ = FindCloseChangeNotification(change_h);
            }
        });
    let Ok(handle) = handle else {
        unsafe {
            let _ = CloseHandle(stop_event);
        }
        return None;
    };

    Some(WakeupWatcher {
        stop,
        signal_stop: Box::new(move || unsafe {
            let _ = SetEvent(stop_event_addr as *mut c_void);
        }),
        cleanup: Box::new(move || unsafe {
            let _ = CloseHandle(stop_event_addr as *mut c_void);
        }),
        thread: Some(handle),
    })
}

#[cfg(target_os = "linux")]
fn spawn_wakeup_signal_watcher(local_dir: PathBuf, wakeup: WakeupHandle) -> Option<WakeupWatcher> {
    use std::ffi::{c_char, c_int, c_short, c_void, CString};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }

    extern "C" {
        fn inotify_init1(flags: c_int) -> c_int;
        fn inotify_add_watch(fd: c_int, pathname: *const c_char, mask: u32) -> c_int;
        fn pipe(fds: *mut c_int) -> c_int;
        fn poll(fds: *mut PollFd, nfds: u64, timeout: c_int) -> c_int;
        fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
    }

    const IN_CLOEXEC: c_int = 0o200_0000;
    const IN_NONBLOCK: c_int = 0o000_4000;
    const IN_CREATE: u32 = 0x0000_0100;
    const IN_MOVED_TO: u32 = 0x0000_0080;
    const POLLIN: c_short = 0x0001;

    let c_dir = CString::new(local_dir.as_os_str().as_bytes()).ok()?;
    let inotify_fd = unsafe { inotify_init1(IN_CLOEXEC | IN_NONBLOCK) };
    if inotify_fd < 0 {
        return None;
    }
    let wd = unsafe { inotify_add_watch(inotify_fd, c_dir.as_ptr(), IN_CREATE | IN_MOVED_TO) };
    if wd < 0 {
        unsafe { close(inotify_fd) };
        return None;
    }
    let mut pipe_fds = [-1 as c_int; 2];
    if unsafe { pipe(pipe_fds.as_mut_ptr()) } != 0 {
        unsafe { close(inotify_fd) };
        return None;
    }
    let (pipe_r, pipe_w) = (pipe_fds[0], pipe_fds[1]);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thr = Arc::clone(&stop);
    let signal_path = local_dir.join("wakeup.signal");

    let handle = std::thread::Builder::new()
        .name("seaow-wakewatch".into())
        .spawn(move || {
            let mut fds = [
                PollFd { fd: pipe_r, events: POLLIN, revents: 0 },
                PollFd { fd: inotify_fd, events: POLLIN, revents: 0 },
            ];
            let mut buf = [0u8; 512];
            while !stop_thr.load(Ordering::Acquire) {
                let rc = unsafe { poll(fds.as_mut_ptr(), 2, -1) };
                if rc <= 0 || (fds[0].revents & POLLIN) != 0 {
                    break;
                }
                if (fds[1].revents & POLLIN) != 0 {
                    while unsafe { read(inotify_fd, buf.as_mut_ptr() as *mut c_void, buf.len()) } > 0 {}
                    if signal_path.exists() {
                        wakeup.wake();
                    }
                }
            }
            unsafe {
                close(inotify_fd);
                close(pipe_r);
            }
        });
    let Ok(handle) = handle else {
        unsafe {
            close(inotify_fd);
            close(pipe_r);
            close(pipe_w);
        }
        return None;
    };

    Some(WakeupWatcher {
        stop,
        signal_stop: Box::new(move || unsafe {
            let byte = 1u8;
            let _ = write(pipe_w, &byte as *const u8 as *const c_void, 1);
        }),
        cleanup: Box::new(move || unsafe {
            close(pipe_w);
        }),
        thread: Some(handle),
    })
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn spawn_wakeup_signal_watcher(_local_dir: PathBuf, _wakeup: WakeupHandle) -> Option<WakeupWatcher> {
    None
}
