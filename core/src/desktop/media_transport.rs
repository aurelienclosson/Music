//! OS media transport bridge for Windows SMTC and Linux MPRIS2 (`org.mpris.MediaPlayer2.SeaowMusic`).
//!
//! Supports genuine deferred Win32 `HWND` binding via [`MediaTransportBridge::bind_hwnd`] (fixing
//! the unbound SMTC defect by applying `SetCurrentProcessExplicitAppUserModelID`, constructing
//! `souvlaki::MediaControls` with `hwnd: Some(...)`, attaching the permanent event channel, and
//! immediately replaying cached metadata/playback), plus graceful `InMemory` fallback on headless
//! Linux environments without D-Bus.

use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use super::storage::ReleaseChannel;

pub const MPRIS_BUS_NAME_RELEASE: &str = "org.mpris.MediaPlayer2.SeaowMusic";
pub const MPRIS_DESKTOP_ENTRY_RELEASE: &str = "com.seaow.music";
const MAX_METADATA_CHARS: usize = 256;
const MAX_SAFE_DURATION_SECS: f64 = 86_400.0 * 7.0;
const ALLOWED_COVER_DOMAINS: [&str; 3] = ["googleusercontent.com", "ytimg.com", "ggpht.com"];

/// Channel-isolated OS media session identity across Linux MPRIS2 and Windows SMTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsMediaIdentity {
    pub mpris_bus_name: &'static str,
    pub dbus_short_name: &'static str,
    pub desktop_entry: &'static str,
    pub app_user_model_id: &'static str,
    pub display_name: &'static str,
}

impl OsMediaIdentity {
    pub const fn for_channel(channel: ReleaseChannel) -> Self {
        match channel {
            ReleaseChannel::Release => Self {
                mpris_bus_name: MPRIS_BUS_NAME_RELEASE,
                dbus_short_name: "SeaowMusic",
                desktop_entry: MPRIS_DESKTOP_ENTRY_RELEASE,
                app_user_model_id: "com.seaow.music",
                display_name: "Seaow Music",
            },
            ReleaseChannel::Beta => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicBeta",
                dbus_short_name: "SeaowMusicBeta",
                desktop_entry: MPRIS_DESKTOP_ENTRY_RELEASE,
                app_user_model_id: "com.seaow.music.beta",
                display_name: "Seaow Music Beta",
            },
            ReleaseChannel::Nightly => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicNightly",
                dbus_short_name: "SeaowMusicNightly",
                desktop_entry: MPRIS_DESKTOP_ENTRY_RELEASE,
                app_user_model_id: "com.seaow.music.nightly",
                display_name: "Seaow Music Nightly",
            },
            ReleaseChannel::Ptb => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicPtb",
                dbus_short_name: "SeaowMusicPtb",
                desktop_entry: MPRIS_DESKTOP_ENTRY_RELEASE,
                app_user_model_id: "com.seaow.music.ptb",
                display_name: "Seaow Music PTB",
            },
            ReleaseChannel::Canary => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicCanary",
                dbus_short_name: "SeaowMusicCanary",
                desktop_entry: MPRIS_DESKTOP_ENTRY_RELEASE,
                app_user_model_id: "com.seaow.music.canary",
                display_name: "Seaow Music Canary",
            },
        }
    }
}

/// Canonical transport actions emitted by hardware media keys, Windows SMTC, or Linux MPRIS2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaTransportCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek(f64),
    Stop,
}

impl MediaTransportCommand {
    /// Serializes a command into the exact Flutter/C-ABI wire shape.
    pub fn to_json(self) -> Value {
        match self {
            Self::Play => json!({ "command": "play" }),
            Self::Pause => json!({ "command": "pause" }),
            Self::Toggle => json!({ "command": "toggle" }),
            Self::Next => json!({ "command": "next" }),
            Self::Previous => json!({ "command": "previous" }),
            Self::Stop => json!({ "command": "stop" }),
            Self::Seek(secs) => json!({ "command": "seek", "positionSecs": secs }),
        }
    }
}

/// Active OS media session playback status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsPlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

impl OsPlaybackStatus {
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Playing => "playing",
            Self::Paused => "paused",
        }
    }
}

/// Runtime backend driving the OS media transport session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaBackendKind {
    NativeOs,
    InMemory,
}

impl MediaBackendKind {
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::NativeOs => "nativeOs",
            Self::InMemory => "inMemory",
        }
    }
}

/// Raw track state submitted for publication to the OS media panel.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaMetadataInput {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub playing: bool,
}

/// Validated, bounded metadata snapshot safe for D-Bus MPRIS2 and WinRT SMTC publication.
#[derive(Debug, Clone, PartialEq)]
pub struct SanitizedMediaMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub position_secs: f64,
    pub duration_secs: u64,
    pub status: OsPlaybackStatus,
}

/// Strips control characters, normalizes line breaks, trims whitespace, and bounds length.
pub fn sanitize_metadata_text(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(MAX_METADATA_CHARS));
    for ch in raw.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            cleaned.push(' ');
        } else if !ch.is_control() {
            cleaned.push(ch);
        }
    }
    cleaned.trim().chars().take(MAX_METADATA_CHARS).collect()
}

/// Clamps non-finite (`NaN`, `INFINITY`, negative) durations and playhead positions safely.
pub fn sanitize_media_times(position_secs: f64, duration_secs: f64) -> (f64, u64) {
    let safe_dur = if duration_secs.is_finite() && duration_secs > 0.0 {
        duration_secs.min(MAX_SAFE_DURATION_SECS)
    } else {
        0.0
    };
    let dur_whole = safe_dur.round() as u64;
    let safe_pos = if position_secs.is_finite() && position_secs > 0.0 {
        position_secs.min(MAX_SAFE_DURATION_SECS)
    } else {
        0.0
    };
    let clamped_pos = if safe_dur > 0.0 {
        safe_pos.min(safe_dur)
    } else {
        safe_pos
    };
    (clamped_pos, dur_whole)
}

/// Accepts strictly HTTPS YouTube image CDN covers (`googleusercontent.com`, `ytimg.com`, `ggpht.com`)
/// or the tokenized local loopback cover proxy (`http://127.0.0.1:<port>/cover/...`).
pub fn sanitize_cover_url(raw: Option<&str>) -> Option<String> {
    let raw_str = raw?;
    if raw_str.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw_str.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains('#')
    {
        return None;
    }
    let (_, after_scheme) = trimmed.split_once("://")?;
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.fragment().is_some() {
        return None;
    }
    let host = parsed.host_str()?;
    match parsed.scheme() {
        "https" => {
            if parsed.port().is_some() || authority.contains(':') {
                return None;
            }
            let lower = host.to_ascii_lowercase();
            let allowed = ALLOWED_COVER_DOMAINS
                .iter()
                .any(|d| lower == *d || lower.ends_with(&format!(".{d}")));
            allowed.then(|| trimmed.to_owned())
        }
        "http" => {
            let valid_loopback = host == "127.0.0.1"
                && parsed.port().is_some()
                && parsed.query().is_none()
                && parsed.path().starts_with("/cover/");
            valid_loopback.then(|| trimmed.to_owned())
        }
        _ => None,
    }
}

impl MediaMetadataInput {
    /// Converts raw playback state into a sanitized OS media snapshot (`None` when stopped/empty).
    pub fn sanitize(&self) -> Option<SanitizedMediaMetadata> {
        let title = sanitize_metadata_text(&self.title);
        if title.is_empty() {
            return None;
        }
        let artist = sanitize_metadata_text(&self.artist);
        let album = sanitize_metadata_text(&self.album);
        let cover_url = sanitize_cover_url(self.cover_url.as_deref());
        let (position_secs, duration_secs) =
            sanitize_media_times(self.position_secs, self.duration_secs);
        let status = if self.playing {
            OsPlaybackStatus::Playing
        } else {
            OsPlaybackStatus::Paused
        };
        Some(SanitizedMediaMetadata {
            title,
            artist,
            album,
            cover_url,
            position_secs,
            duration_secs,
            status,
        })
    }
}

/// Maps `souvlaki::MediaControlEvent` into deterministic [`MediaTransportCommand`] variants.
pub fn map_souvlaki_event(event: &souvlaki::MediaControlEvent) -> Option<MediaTransportCommand> {
    use souvlaki::{MediaControlEvent, SeekDirection};
    match event {
        MediaControlEvent::Play => Some(MediaTransportCommand::Play),
        MediaControlEvent::Pause => Some(MediaTransportCommand::Pause),
        MediaControlEvent::Toggle => Some(MediaTransportCommand::Toggle),
        MediaControlEvent::Next => Some(MediaTransportCommand::Next),
        MediaControlEvent::Previous => Some(MediaTransportCommand::Previous),
        MediaControlEvent::Stop => Some(MediaTransportCommand::Stop),
        MediaControlEvent::SetPosition(pos) => {
            let secs = pos.0.as_secs_f64();
            secs.is_finite()
                .then(|| MediaTransportCommand::Seek(secs.max(0.0)))
        }
        MediaControlEvent::Seek(SeekDirection::Forward) => Some(MediaTransportCommand::Next),
        MediaControlEvent::Seek(SeekDirection::Backward) => Some(MediaTransportCommand::Previous),
        _ => None,
    }
}

#[cfg(windows)]
fn apply_windows_app_user_model_id(app_id: &str) {
    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
    }
    let wide: Vec<u16> = app_id.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 buffer for the duration of the Win32 call.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(target_os = "linux")]
fn has_live_linux_gui_bus() -> bool {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
    let has_display = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    has_dbus && has_display
}

fn is_headless_env() -> bool {
    std::env::var_os("SEAOW_HEADLESS").is_some_and(|v| !v.is_empty())
}

type WakeupHook = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

/// Thread-safe OS media transport bridge backed by `souvlaki` (SMTC/MPRIS2) or `InMemory` state.
pub struct MediaTransportBridge {
    identity: OsMediaIdentity,
    force_headless: bool,
    bound_hwnd: Option<isize>,
    backend_kind: MediaBackendKind,
    os_controls: Option<souvlaki::MediaControls>,
    tx: mpsc::Sender<MediaTransportCommand>,
    rx: Mutex<mpsc::Receiver<MediaTransportCommand>>,
    on_command: WakeupHook,
    last_metadata: Option<SanitizedMediaMetadata>,
    status: OsPlaybackStatus,
}

impl MediaTransportBridge {
    /// Creates an OS media transport bridge, falling back automatically to deterministic `InMemory`
    /// mode when `force_headless` is true or when no GUI display / D-Bus / `HWND` is attached.
    pub fn new(
        channel: ReleaseChannel,
        hwnd: Option<isize>,
        force_headless: bool,
    ) -> Self {
        let identity = OsMediaIdentity::for_channel(channel);
        let (tx, rx) = mpsc::channel();
        let on_command: WakeupHook = Arc::new(Mutex::new(None));
        let clean_hwnd = hwnd.filter(|&h| h != 0);

        #[cfg(windows)]
        if !force_headless {
            apply_windows_app_user_model_id(identity.app_user_model_id);
        }

        let os_controls = if force_headless {
            None
        } else {
            Self::try_init_os_controls(identity, clean_hwnd, tx.clone(), Arc::clone(&on_command))
        };

        let backend_kind = if os_controls.is_some() {
            MediaBackendKind::NativeOs
        } else {
            MediaBackendKind::InMemory
        };

        Self {
            identity,
            force_headless,
            bound_hwnd: clean_hwnd,
            backend_kind,
            os_controls,
            tx,
            rx: Mutex::new(rx),
            on_command,
            last_metadata: None,
            status: OsPlaybackStatus::Stopped,
        }
    }

    /// Registers a zero-CPU wakeup callback invoked immediately whenever Windows SMTC or Linux
    /// MPRIS2 delivers a hardware media key command, waking an idle UI loop instantly.
    pub fn set_wakeup_callback(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.on_command.lock() {
            *guard = Some(cb);
        }
    }

    fn try_init_os_controls(
        identity: OsMediaIdentity,
        hwnd: Option<isize>,
        event_tx: mpsc::Sender<MediaTransportCommand>,
        on_command: WakeupHook,
    ) -> Option<souvlaki::MediaControls> {
        #[cfg(windows)]
        let raw_hwnd: Option<*mut c_void> = {
            let valid = hwnd.filter(|&h| h != 0)?;
            Some(valid as *mut c_void)
        };
        #[cfg(target_os = "linux")]
        let raw_hwnd: Option<*mut c_void> = {
            let _ = hwnd;
            if !has_live_linux_gui_bus() {
                return None;
            }
            None
        };

        panic::catch_unwind(AssertUnwindSafe(move || {
            let config = souvlaki::PlatformConfig {
                dbus_name: identity.dbus_short_name,
                display_name: identity.display_name,
                hwnd: raw_hwnd,
            };
            let mut controls = souvlaki::MediaControls::new(config).ok()?;
            controls
                .attach(move |ev| {
                    if let Some(cmd) = map_souvlaki_event(&ev) {
                        let _ = event_tx.send(cmd);
                        if let Some(cb) = on_command.lock().ok().and_then(|g| g.clone()) {
                            cb();
                        }
                    }
                })
                .ok()?;
            Some(controls)
        }))
        .ok()
        .flatten()
    }

    /// Rebinds the native window handle (`HWND` on Windows; ensures MPRIS2 on Linux) and
    /// immediately replays any previously published track metadata and playback status.
    pub fn bind_hwnd(
        &mut self,
        hwnd: isize,
        channel_override: Option<ReleaseChannel>,
        force_headless_override: Option<bool>,
    ) -> MediaBackendKind {
        let mut identity_changed = false;
        if let Some(ch) = channel_override {
            let next_id = OsMediaIdentity::for_channel(ch);
            if next_id != self.identity {
                self.identity = next_id;
                identity_changed = true;
            }
        }
        if let Some(headless) = force_headless_override {
            self.force_headless = headless;
        }

        let prev_hwnd = self.bound_hwnd;
        self.bound_hwnd = (hwnd != 0).then_some(hwnd);

        if self.force_headless {
            self.os_controls = None;
            self.backend_kind = MediaBackendKind::InMemory;
            return self.backend_kind;
        }

        #[cfg(windows)]
        {
            if hwnd == 0 {
                self.os_controls = None;
                self.backend_kind = MediaBackendKind::InMemory;
                return self.backend_kind;
            }
            if self.os_controls.is_some() && prev_hwnd == Some(hwnd) && !identity_changed {
                return MediaBackendKind::NativeOs;
            }
            self.os_controls = None;
            apply_windows_app_user_model_id(self.identity.app_user_model_id);
            self.os_controls = Self::try_init_os_controls(
                self.identity,
                Some(hwnd),
                self.tx.clone(),
                Arc::clone(&self.on_command),
            );
            self.backend_kind = if self.os_controls.is_some() {
                MediaBackendKind::NativeOs
            } else {
                MediaBackendKind::InMemory
            };
            if self.os_controls.is_some() {
                self.replay_state_to_controls();
            }
        }

        #[cfg(target_os = "linux")]
        {
            let _ = prev_hwnd;
            if identity_changed {
                self.os_controls = None;
            }
            if self.os_controls.is_none() && has_live_linux_gui_bus() {
                self.os_controls = Self::try_init_os_controls(
                    self.identity,
                    None,
                    self.tx.clone(),
                    Arc::clone(&self.on_command),
                );
                if self.os_controls.is_some() {
                    self.replay_state_to_controls();
                }
            }
            self.backend_kind = if self.os_controls.is_some() {
                MediaBackendKind::NativeOs
            } else {
                MediaBackendKind::InMemory
            };
        }

        self.backend_kind
    }

    fn push_metadata_and_playback(
        controls: &mut souvlaki::MediaControls,
        clean: &SanitizedMediaMetadata,
        send_meta: bool,
    ) {
        if send_meta {
            let _ = controls.set_metadata(souvlaki::MediaMetadata {
                title: Some(&clean.title),
                artist: (!clean.artist.is_empty()).then_some(clean.artist.as_str()),
                album: (!clean.album.is_empty()).then_some(clean.album.as_str()),
                cover_url: clean.cover_url.as_deref(),
                duration: (clean.duration_secs > 0)
                    .then(|| Duration::from_secs(clean.duration_secs)),
            });
        }
        let progress = Some(souvlaki::MediaPosition(Duration::from_secs_f64(
            clean.position_secs,
        )));
        let playback = match clean.status {
            OsPlaybackStatus::Playing => souvlaki::MediaPlayback::Playing { progress },
            OsPlaybackStatus::Paused => souvlaki::MediaPlayback::Paused { progress },
            OsPlaybackStatus::Stopped => souvlaki::MediaPlayback::Stopped,
        };
        let _ = controls.set_playback(playback);
    }

    fn replay_state_to_controls(&mut self) {
        let Some(controls) = self.os_controls.as_mut() else {
            return;
        };
        if let Some(ref clean) = self.last_metadata {
            Self::push_metadata_and_playback(controls, clean, true);
        } else {
            let _ = controls.set_playback(souvlaki::MediaPlayback::Stopped);
        }
    }

    pub const fn backend_kind(&self) -> MediaBackendKind {
        self.backend_kind
    }

    pub const fn playback_status(&self) -> OsPlaybackStatus {
        self.status
    }

    pub const fn bound_hwnd(&self) -> Option<isize> {
        self.bound_hwnd
    }

    /// Publishes track metadata and playback progress to SMTC/MPRIS2 and updates cached state.
    pub fn publish(&mut self, input: &MediaMetadataInput) -> (OsPlaybackStatus, MediaBackendKind) {
        let Some(clean) = input.sanitize() else {
            self.stop();
            return (self.status, self.backend_kind);
        };

        let meta_changed = self.last_metadata.as_ref().is_none_or(|prev| {
            prev.title != clean.title
                || prev.artist != clean.artist
                || prev.album != clean.album
                || prev.cover_url != clean.cover_url
                || prev.duration_secs != clean.duration_secs
        });

        if let Some(controls) = self.os_controls.as_mut() {
            Self::push_metadata_and_playback(controls, &clean, meta_changed);
        }

        self.status = clean.status;
        self.last_metadata = Some(clean);
        (self.status, self.backend_kind)
    }

    /// Clears active OS media session state to `Stopped`.
    pub fn stop(&mut self) {
        if self.status == OsPlaybackStatus::Stopped && self.last_metadata.is_none() {
            return;
        }
        if let Some(controls) = self.os_controls.as_mut() {
            let _ = controls.set_playback(souvlaki::MediaPlayback::Stopped);
        }
        self.status = OsPlaybackStatus::Stopped;
        self.last_metadata = None;
    }

    /// Drains all pending OS media transport commands in FIFO order.
    pub fn drain_commands(&self) -> Vec<MediaTransportCommand> {
        let Ok(rx) = self.rx.lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            out.push(cmd);
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn inject_command(&self, command: MediaTransportCommand) {
        let _ = self.tx.send(command);
    }

    #[cfg(test)]
    pub(crate) fn last_metadata(&self) -> Option<&SanitizedMediaMetadata> {
        self.last_metadata.as_ref()
    }
}

static MEDIA_BRIDGE: OnceLock<Mutex<MediaTransportBridge>> = OnceLock::new();

pub(crate) fn global_media_bridge() -> &'static Mutex<MediaTransportBridge> {
    MEDIA_BRIDGE.get_or_init(|| {
        Mutex::new(MediaTransportBridge::new(
            ReleaseChannel::detect(),
            None,
            is_headless_env(),
        ))
    })
}

/// Stops the global media transport session cleanly (no-op if never initialized).
pub fn stop_global() {
    if let Some(mutex) = MEDIA_BRIDGE.get() {
        let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
        guard.stop();
    }
}
