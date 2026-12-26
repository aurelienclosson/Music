//! OS media transport bridge for Windows SMTC and Linux MPRIS2 (`org.mpris.MediaPlayer2.SeaowMusic`).
//!
//! Enforces canonical identity (`DesktopEntry = "seaow-music"`), strict cover URL and timestamp
//! sanitization, full transport command mapping (`Play`, `Pause`, `Toggle`, `Next`, `Previous`,
//! `Seek`, `Stop`), and a deterministic in-memory backend whenever no GUI display, D-Bus session,
//! or Win32 `HWND` is attached during headless execution and CI tests.

use std::ffi::c_void;
use std::sync::{mpsc, Mutex};
#[cfg(any(windows, target_os = "linux"))]
use std::time::Duration;

use crate::storage::ReleaseChannel;

pub const MPRIS_BUS_NAME_RELEASE: &str = "org.mpris.MediaPlayer2.SeaowMusic";
pub const MPRIS_DESKTOP_ENTRY_RELEASE: &str = "seaow-music";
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
                desktop_entry: "seaow-music-beta",
                app_user_model_id: "com.seaow.music.beta",
                display_name: "Seaow Music Beta",
            },
            ReleaseChannel::Nightly => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicNightly",
                dbus_short_name: "SeaowMusicNightly",
                desktop_entry: "seaow-music-nightly",
                app_user_model_id: "com.seaow.music.nightly",
                display_name: "Seaow Music Nightly",
            },
            ReleaseChannel::Ptb => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicPtb",
                dbus_short_name: "SeaowMusicPtb",
                desktop_entry: "seaow-music-ptb",
                app_user_model_id: "com.seaow.music.ptb",
                display_name: "Seaow Music PTB",
            },
            ReleaseChannel::Canary => Self {
                mpris_bus_name: "org.mpris.MediaPlayer2.SeaowMusicCanary",
                dbus_short_name: "SeaowMusicCanary",
                desktop_entry: "seaow-music-canary",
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

/// Active OS media session playback status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsPlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// Runtime backend driving the OS media transport session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaBackendKind {
    NativeOs,
    InMemory,
}

/// Raw track state submitted by `AppState` for publication to the OS media panel.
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
    let trimmed = raw?.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains('#')
    {
        return None;
    }
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.fragment().is_some() {
        return None;
    }
    let host = parsed.host_str()?;
    match parsed.scheme() {
        "https" => {
            if parsed.port().is_some() {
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

/// Maps `souvlaki::MediaControlEvent` into deterministic `MediaTransportCommand` variants.
#[cfg(any(windows, target_os = "linux"))]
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
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS")
        .is_some_and(|v| !v.is_empty());
    let has_display = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    has_dbus && has_display
}

/// Thread-safe OS media transport bridge backed by `souvlaki` (SMTC/MPRIS2) or deterministic in-memory state.
pub struct MediaTransportBridge {
    #[cfg_attr(not(test), allow(dead_code))]
    backend_kind: MediaBackendKind,
    #[cfg(any(windows, target_os = "linux"))]
    os_controls: Option<souvlaki::MediaControls>,
    #[cfg(test)]
    tx: mpsc::Sender<MediaTransportCommand>,
    rx: Mutex<mpsc::Receiver<MediaTransportCommand>>,
    last_metadata: Option<SanitizedMediaMetadata>,
    status: OsPlaybackStatus,
}

impl MediaTransportBridge {
    /// Creates an OS media transport bridge, falling back automatically to deterministic `InMemory`
    /// mode when `force_headless` is true or when no GUI display / D-Bus / `HWND` is attached.
    pub fn new(
        channel: ReleaseChannel,
        hwnd: Option<*mut c_void>,
        force_headless: bool,
    ) -> Self {
        let identity = OsMediaIdentity::for_channel(channel);
        let (tx, rx) = mpsc::channel();

        #[cfg(windows)]
        if !force_headless {
            apply_windows_app_user_model_id(identity.app_user_model_id);
        }

        #[cfg(any(windows, target_os = "linux"))]
        let os_controls = if force_headless {
            None
        } else {
            Self::try_init_os_controls(identity, hwnd, tx.clone())
        };

        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = (hwnd, force_headless, &tx);

        #[cfg(any(windows, target_os = "linux"))]
        let backend_kind = if os_controls.is_some() {
            MediaBackendKind::NativeOs
        } else {
            MediaBackendKind::InMemory
        };

        #[cfg(not(any(windows, target_os = "linux")))]
        let backend_kind = MediaBackendKind::InMemory;

        #[cfg(not(test))]
        drop(tx);

        Self {
            backend_kind,
            #[cfg(any(windows, target_os = "linux"))]
            os_controls,
            #[cfg(test)]
            tx,
            rx: Mutex::new(rx),
            last_metadata: None,
            status: OsPlaybackStatus::Stopped,
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn try_init_os_controls(
        identity: OsMediaIdentity,
        hwnd: Option<*mut c_void>,
        event_tx: mpsc::Sender<MediaTransportCommand>,
    ) -> Option<souvlaki::MediaControls> {
        #[cfg(windows)]
        if hwnd.is_none() {
            return None;
        }
        #[cfg(target_os = "linux")]
        if !has_live_linux_gui_bus() {
            let _ = hwnd;
            return None;
        }

        let config = souvlaki::PlatformConfig {
            dbus_name: identity.dbus_short_name,
            display_name: identity.display_name,
            #[cfg(windows)]
            hwnd,
            #[cfg(not(windows))]
            hwnd: None,
        };
        let mut controls = souvlaki::MediaControls::new(config).ok()?;
        controls
            .attach(move |ev| {
                if let Some(cmd) = map_souvlaki_event(&ev) {
                    let _ = event_tx.send(cmd);
                }
            })
            .ok()?;
        Some(controls)
    }

    #[cfg(test)]
    pub const fn backend_kind(&self) -> MediaBackendKind {
        self.backend_kind
    }

    #[cfg(test)]
    pub const fn playback_status(&self) -> OsPlaybackStatus {
        self.status
    }

    #[cfg(test)]
    pub fn last_metadata(&self) -> Option<&SanitizedMediaMetadata> {
        self.last_metadata.as_ref()
    }

    /// Publishes track metadata and playback progress to SMTC/MPRIS2 and updates the in-memory snapshot.
    pub fn publish(&mut self, input: &MediaMetadataInput) {
        let Some(clean) = input.sanitize() else {
            self.stop();
            return;
        };

        let meta_changed = self.last_metadata.as_ref().is_none_or(|prev| {
            prev.title != clean.title
                || prev.artist != clean.artist
                || prev.album != clean.album
                || prev.cover_url != clean.cover_url
                || prev.duration_secs != clean.duration_secs
        });

        #[cfg(any(windows, target_os = "linux"))]
        if let Some(controls) = self.os_controls.as_mut() {
            if meta_changed {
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

        let _ = meta_changed;
        self.status = clean.status;
        self.last_metadata = Some(clean);
    }

    /// Clears active OS media session state to `Stopped`.
    pub fn stop(&mut self) {
        if self.status == OsPlaybackStatus::Stopped && self.last_metadata.is_none() {
            return;
        }
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(controls) = self.os_controls.as_mut() {
            let _ = controls.set_playback(souvlaki::MediaPlayback::Stopped);
        }
        self.status = OsPlaybackStatus::Stopped;
        self.last_metadata = None;
    }

    /// Enqueues a synthetic OS transport command (used by headless unit tests).
    #[cfg(test)]
    pub fn inject_command(&self, command: MediaTransportCommand) {
        let _ = self.tx.send(command);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpris_and_smtc_identities_preserve_canonical_names_and_channel_isolation() {
        let rel = OsMediaIdentity::for_channel(ReleaseChannel::Release);
        assert_eq!(rel.mpris_bus_name, "org.mpris.MediaPlayer2.SeaowMusic");
        assert_eq!(rel.desktop_entry, "seaow-music");
        assert_eq!(rel.app_user_model_id, "com.seaow.music");

        let ptb = OsMediaIdentity::for_channel(ReleaseChannel::Ptb);
        assert_eq!(ptb.mpris_bus_name, "org.mpris.MediaPlayer2.SeaowMusicPtb");
        assert_eq!(ptb.desktop_entry, "seaow-music-ptb");

        let can = OsMediaIdentity::for_channel(ReleaseChannel::Canary);
        assert_eq!(
            can.mpris_bus_name,
            "org.mpris.MediaPlayer2.SeaowMusicCanary"
        );
        assert_eq!(can.desktop_entry, "seaow-music-canary");
    }

    #[test]
    fn cover_url_and_metadata_sanitization_blocks_untrusted_origins_and_nan_times() {
        assert!(sanitize_cover_url(Some("https://lh3.googleusercontent.com/cover=w544")).is_some());
        assert!(sanitize_cover_url(Some("https://i.ytimg.com/vi/abc/maxresdefault.jpg")).is_some());
        assert!(sanitize_cover_url(Some("http://127.0.0.1:41920/cover/tok/hash")).is_some());

        assert!(sanitize_cover_url(Some("http://lh3.googleusercontent.com/cover")).is_none());
        assert!(sanitize_cover_url(Some("https://evil.example/cover.jpg")).is_none());
        assert!(sanitize_cover_url(Some("file:///etc/passwd")).is_none());

        let raw = MediaMetadataInput {
            title: "  Nuit\n\u{0007}d'Argent  ".into(),
            artist: "Nova".into(),
            album: "Sanctuaire".into(),
            cover_url: Some("http://evil.example/x.png".into()),
            position_secs: f64::INFINITY,
            duration_secs: f64::NAN,
            playing: true,
        };
        let clean = raw.sanitize().expect("valid title should produce metadata");
        assert_eq!(clean.title, "Nuit d'Argent");
        assert_eq!(clean.cover_url, None);
        assert_eq!(clean.position_secs, 0.0);
        assert_eq!(clean.duration_secs, 0);
        assert_eq!(clean.status, OsPlaybackStatus::Playing);
    }

    #[test]
    fn headless_in_memory_bridge_tracks_metadata_and_maps_all_transport_commands() {
        let mut bridge = MediaTransportBridge::new(ReleaseChannel::Release, None, true);
        assert_eq!(bridge.backend_kind(), MediaBackendKind::InMemory);
        assert_eq!(bridge.playback_status(), OsPlaybackStatus::Stopped);

        bridge.publish(&MediaMetadataInput {
            title: "Signal Nocturne".into(),
            artist: "Aurel".into(),
            album: "Horizon".into(),
            cover_url: Some("https://yt3.ggpht.com/art123".into()),
            position_secs: 45.0,
            duration_secs: 180.0,
            playing: true,
        });
        assert_eq!(bridge.playback_status(), OsPlaybackStatus::Playing);
        assert_eq!(bridge.last_metadata().unwrap().duration_secs, 180);

        for cmd in [
            MediaTransportCommand::Play,
            MediaTransportCommand::Pause,
            MediaTransportCommand::Toggle,
            MediaTransportCommand::Next,
            MediaTransportCommand::Previous,
            MediaTransportCommand::Seek(92.5),
            MediaTransportCommand::Stop,
        ] {
            bridge.inject_command(cmd);
        }
        let drained = bridge.drain_commands();
        assert_eq!(drained.len(), 7);
        assert_eq!(drained[5], MediaTransportCommand::Seek(92.5));

        #[cfg(any(windows, target_os = "linux"))]
        {
            use souvlaki::{MediaControlEvent, MediaPosition};
            assert_eq!(
                map_souvlaki_event(&MediaControlEvent::Toggle),
                Some(MediaTransportCommand::Toggle)
            );
            assert_eq!(
                map_souvlaki_event(&MediaControlEvent::Stop),
                Some(MediaTransportCommand::Stop)
            );
            assert_eq!(
                map_souvlaki_event(&MediaControlEvent::SetPosition(MediaPosition(
                    Duration::from_millis(12_250)
                ))),
                Some(MediaTransportCommand::Seek(12.25))
            );
        }
    }
}
