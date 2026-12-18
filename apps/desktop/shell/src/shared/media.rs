//! OS media panel integration (Windows SMTC, Linux MPRIS2 D-Bus, Android media bridge).
//!
//! Playback actions pressed in the OS panel emit `seaow://player`. Only covers from
//! YouTube's image CDNs or the tokenized loopback StreamProxy cover endpoint are accepted.

use serde::Deserialize;
use tauri::WebviewWindow;

/// What is playing, as the UI reports it. An empty title means nothing is.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<String>,
    /// Seconds; 0 when unknown.
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
}

#[cfg(any(windows, target_os = "linux", test))]
fn safe_secs(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value.min(86_400.0 * 7.0)
    } else {
        0.0
    }
}

#[cfg(any(windows, target_os = "linux", test))]
fn safe_media_times(position: f64, duration: f64) -> (u64, f64) {
    let safe_dur = safe_secs(duration);
    let dur_secs = safe_dur.round() as u64;
    let safe_pos = safe_secs(position);
    let clamped_pos = if safe_dur > 0.0 {
        safe_pos.min(safe_dur)
    } else {
        safe_pos
    };
    (dur_secs, clamped_pos)
}

#[cfg(any(windows, target_os = "linux"))]
fn media_event_command(event: &souvlaki::MediaControlEvent) -> Option<String> {
    use souvlaki::MediaControlEvent;
    match event {
        MediaControlEvent::Play => Some("play".into()),
        MediaControlEvent::Pause | MediaControlEvent::Stop => Some("pause".into()),
        MediaControlEvent::Toggle => Some("toggle".into()),
        MediaControlEvent::Next => Some("next".into()),
        MediaControlEvent::Previous => Some("previous".into()),
        MediaControlEvent::SetPosition(pos) => {
            let secs = pos.0.as_secs_f64();
            secs.is_finite().then(|| format!("seek:{:.3}", secs.max(0.0)))
        }
        _ => None,
    }
}

/// Only HTTPS YouTube image CDN URLs or the local loopback StreamProxy cover endpoint are accepted.
fn allowed_cover(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    match url.scheme() {
        "http" => {
            host == "127.0.0.1"
                && url.port().is_some()
                && url.query().is_none()
                && url.path().starts_with("/cover/")
        }
        "https" => {
            url.port().is_none()
                && ["googleusercontent.com", "ytimg.com", "ggpht.com"]
                    .iter()
                    .any(|d| host.eq_ignore_ascii_case(d) || host.to_ascii_lowercase().ends_with(&format!(".{d}")))
        }
        _ => false,
    }
}

#[cfg(windows)]
mod imp {
    use std::{
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Command, Stdio},
        sync::Mutex,
        time::Duration,
    };

    use souvlaki::{
        MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig,
    };
    use tauri::{AppHandle, Emitter, Manager};

    use super::{allowed_cover, media_event_command, safe_media_times, MediaState};

    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
    }

    fn set_app_id(id: &str) {
        let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
    }

    const ICON: &[u8] = include_bytes!("../../icons/icon.png");

    fn register_identity(id: &str, name: &str, folder: Option<PathBuf>) {
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{id}");
        let icon = folder.and_then(|dir| {
            std::fs::create_dir_all(&dir).ok()?;
            let path = dir.join("icon.png");
            std::fs::write(&path, ICON).ok()?;
            Some(path.to_string_lossy().into_owned())
        });
        let name = name.to_owned();
        std::thread::spawn(move || {
            let add = |value: &str, data: &str| {
                let _ = Command::new("reg")
                    .args(["add", &key, "/v", value, "/t", "REG_SZ", "/d", data, "/f"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(0x0800_0000)
                    .status();
            };
            add("DisplayName", &name);
            if let Some(icon) = icon {
                add("IconUri", &icon);
            }
        });
    }

    fn ensure_shortcut(id: &str, name: &str) {
        let (Some(programs), Ok(exe)) = (
            std::env::var_os("APPDATA")
                .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs")),
            std::env::current_exe(),
        ) else {
            return;
        };
        let link = programs.join(format!("{name}.lnk"));
        if !programs.is_dir() {
            return;
        }
        let id = id.to_owned();
        std::thread::spawn(move || match write_shortcut(&link, &exe, &id) {
            Ok(()) => log::info!("start menu shortcut made for the media panel"),
            Err(e) => log::warn!("start menu shortcut could not be made: {e}"),
        });
    }

    fn write_shortcut(
        link: &std::path::Path,
        exe: &std::path::Path,
        id: &str,
    ) -> windows::core::Result<()> {
        use windows::{
            core::{Interface, GUID, HSTRING},
            Win32::{
                Foundation::PROPERTYKEY,
                System::Com::{
                    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile,
                    StructuredStorage::PROPVARIANT, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
                },
                UI::Shell::{PropertiesSystem::IPropertyStore, IShellLinkW, ShellLink},
            },
        };
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let made = (|| {
                let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                shell.SetPath(&HSTRING::from(exe.as_os_str()))?;
                if let Some(dir) = exe.parent() {
                    shell.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                }
                let key = PROPERTYKEY {
                    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
                    pid: 5,
                };
                let store: IPropertyStore = shell.cast()?;
                store.SetValue(&key, &PROPVARIANT::from(id))?;
                store.Commit()?;
                let file: IPersistFile = shell.cast()?;
                file.Save(&HSTRING::from(link.as_os_str()), true)
            })();
            if initialized {
                CoUninitialize();
            }
            made
        }
    }

    #[derive(Default)]
    struct Shown {
        meta: Option<(String, String, String, Option<String>, u64)>,
        active: bool,
    }

    pub struct Media {
        controls: Mutex<Option<MediaControls>>,
        shown: Mutex<Shown>,
    }

    impl Media {
        pub fn start(app: &AppHandle) -> Self {
            let name = crate::app_name(app);
            set_app_id(&app.config().identifier);
            register_identity(
                &app.config().identifier,
                &name,
                crate::paths::app_local_data_dir(app).ok(),
            );
            ensure_shortcut(&app.config().identifier, &name);
            let controls = app
                .get_webview_window("main")
                .and_then(|window| window.hwnd().ok())
                .and_then(|hwnd| {
                    let config = PlatformConfig {
                        dbus_name: "seaow_music",
                        display_name: &name,
                        hwnd: Some(hwnd.0),
                    };
                    let mut controls = MediaControls::new(config)
                        .map_err(|e| log::warn!("media controls unavailable: {e:?}"))
                        .ok()?;
                    let handle = app.clone();
                    controls
                        .attach(move |event| {
                            if let Some(command) = media_event_command(&event) {
                                let _ = handle.emit("seaow://player", command);
                            }
                        })
                        .map_err(|e| log::warn!("media controls could not listen: {e:?}"))
                        .ok()?;
                    log::info!("media controls ready");
                    Some(controls)
                });
            Self {
                controls: Mutex::new(controls),
                shown: Mutex::new(Shown::default()),
            }
        }

        pub fn update(&self, state: &MediaState) {
            let mut guard = self.controls.lock().unwrap_or_else(|e| e.into_inner());
            let Some(controls) = guard.as_mut() else {
                return;
            };
            let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
            if state.title.trim().is_empty() {
                if shown.active {
                    let _ = controls.set_playback(MediaPlayback::Stopped);
                    *shown = Shown::default();
                }
                return;
            }
            let cover = state.cover.as_deref().filter(|u| allowed_cover(u));
            let (duration, position) = safe_media_times(state.position, state.duration);
            let key = (
                state.title.clone(),
                state.artist.clone(),
                state.album.clone(),
                cover.map(str::to_owned),
                duration,
            );
            if shown.meta.as_ref() != Some(&key) {
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&state.title),
                    artist: Some(&state.artist),
                    album: Some(&state.album),
                    cover_url: cover,
                    duration: (duration > 0).then(|| Duration::from_secs(duration)),
                });
                shown.meta = Some(key);
            }
            let progress = Some(MediaPosition(Duration::from_secs_f64(position)));
            let _ = controls.set_playback(if state.playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
            shown.active = true;
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::{sync::Mutex, time::Duration};

    use souvlaki::{
        MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig,
    };
    use tauri::{AppHandle, Emitter};

    use super::{allowed_cover, media_event_command, safe_media_times, MediaState};

    #[derive(Default)]
    struct Shown {
        meta: Option<(String, String, String, Option<String>, u64)>,
        active: bool,
    }

    pub struct Media {
        controls: Mutex<Option<MediaControls>>,
        shown: Mutex<Shown>,
    }

    impl Media {
        pub fn start(app: &AppHandle) -> Self {
            let name = crate::app_name(app);
            let dbus_name = if name.contains("PTB") {
                "seaow_music_ptb"
            } else if name.contains("Canary") {
                "seaow_music_canary"
            } else {
                "seaow_music"
            };
            let controls = (|| {
                let config = PlatformConfig {
                    dbus_name,
                    display_name: &name,
                    hwnd: None,
                };
                let mut controls = MediaControls::new(config)
                    .map_err(|e| log::warn!("MPRIS2 media controls unavailable: {e:?}"))
                    .ok()?;
                let handle = app.clone();
                controls
                    .attach(move |event| {
                        if let Some(command) = media_event_command(&event) {
                            let _ = handle.emit("seaow://player", command);
                        }
                    })
                    .map_err(|e| log::warn!("MPRIS2 media controls could not listen: {e:?}"))
                    .ok()?;
                log::info!("MPRIS2 media controls ready ({dbus_name})");
                Some(controls)
            })();
            Self {
                controls: Mutex::new(controls),
                shown: Mutex::new(Shown::default()),
            }
        }

        pub fn update(&self, state: &MediaState) {
            let mut guard = self.controls.lock().unwrap_or_else(|e| e.into_inner());
            let Some(controls) = guard.as_mut() else {
                return;
            };
            let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
            if state.title.trim().is_empty() {
                if shown.active {
                    let _ = controls.set_playback(MediaPlayback::Stopped);
                    *shown = Shown::default();
                }
                return;
            }
            let cover = state.cover.as_deref().filter(|u| allowed_cover(u));
            let (duration, position) = safe_media_times(state.position, state.duration);
            let key = (
                state.title.clone(),
                state.artist.clone(),
                state.album.clone(),
                cover.map(str::to_owned),
                duration,
            );
            if shown.meta.as_ref() != Some(&key) {
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&state.title),
                    artist: Some(&state.artist),
                    album: Some(&state.album),
                    cover_url: cover,
                    duration: (duration > 0).then(|| Duration::from_secs(duration)),
                });
                shown.meta = Some(key);
            }
            let progress = Some(MediaPosition(Duration::from_secs_f64(position)));
            let _ = controls.set_playback(if state.playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
            shown.active = true;
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use serde_json::json;
    use tauri::{AppHandle, Emitter};

    use super::{allowed_cover, MediaState};

    pub struct Media {
        app: AppHandle,
    }

    impl Media {
        pub fn start(app: &AppHandle) -> Self {
            Self { app: app.clone() }
        }

        pub fn update(&self, state: &MediaState) {
            let cover = state.cover.as_deref().filter(|u| allowed_cover(u));
            let duration = if state.duration.is_finite() {
                state.duration.max(0.0)
            } else {
                0.0
            };
            let position = if state.position.is_finite() {
                state.position.max(0.0)
            } else {
                0.0
            };
            let _ = self.app.emit(
                "seaow://android-media",
                json!({
                    "title": state.title,
                    "artist": state.artist,
                    "album": state.album,
                    "cover": cover,
                    "duration": duration,
                    "position": position,
                    "playing": state.playing,
                }),
            );
        }
    }
}

pub use imp::Media;

#[tauri::command]
pub fn media_update(
    caller: WebviewWindow,
    media: tauri::State<'_, Media>,
    state: MediaState,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    media.update(&state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_youtube_image_servers_and_loopback_proxy_are_accepted_as_covers() {
        assert!(allowed_cover("https://lh3.googleusercontent.com/abc=w544-h544"));
        assert!(allowed_cover("https://i.ytimg.com/vi/x/hq.jpg?sqp=1"));
        assert!(allowed_cover("https://yt3.ggpht.com/a"));
        assert!(allowed_cover("http://127.0.0.1:51234/cover/tok123/deadbeef0011"));
        assert!(!allowed_cover("http://127.0.0.1:@evil.example/cover/tok/hash"));
        assert!(!allowed_cover("https://evil.example@lh3.googleusercontent.com/abc"));
        assert!(!allowed_cover("http://127.0.0.1:51234/other"));
        assert!(!allowed_cover("http://lh3.googleusercontent.com/abc"));
        assert!(!allowed_cover("https://evil.example/googleusercontent.com/a"));
        assert!(!allowed_cover("https://googleusercontent.com.evil.example/a"));
        assert!(!allowed_cover("file:///C:/a.png"));
        assert!(!allowed_cover(""));
    }

    #[test]
    fn non_finite_media_positions_never_panic() {
        assert_eq!(safe_secs(f64::INFINITY), 0.0);
        assert_eq!(safe_secs(f64::NAN), 0.0);
        assert_eq!(safe_secs(-5.0), 0.0);
        assert_eq!(safe_secs(42.5), 42.5);
        assert_eq!(safe_media_times(250.0, 200.0), (200, 200.0));
        assert_eq!(safe_media_times(15.5, 0.0), (0, 15.5));
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn media_control_events_map_seek_and_stop_cleanly() {
        use souvlaki::{MediaControlEvent, MediaPosition};
        use std::time::Duration;
        assert_eq!(media_event_command(&MediaControlEvent::Stop).as_deref(), Some("pause"));
        assert_eq!(
            media_event_command(&MediaControlEvent::SetPosition(MediaPosition(Duration::from_millis(42500)))).as_deref(),
            Some("seek:42.500")
        );
    }
}
