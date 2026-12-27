//! Strict single-banner storage manager (`Seaow/Music`) for the native Desktop runtime.
//!
//! Enforces zero external directory leaks (`com.seaow.music`, `mpv`, `deno`, `yt-dlp`, `EBWebView`,
//! `Crashpad` are never created), channel isolation (`Music`, `Music PTB`, `Music Canary`), owner-only
//! permissions (`0700` dirs / `0600` files via `engine::library::fs_secure`), crash-safe atomic
//! JSON settings persistence, and kernel-backed single-instance locking inside `Seaow/<channel>`.

#[cfg(test)]
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use engine::audio::Audio;
use engine::library::{fs_secure, paths};
use serde::{Deserialize, Serialize};

/// Forbidden legacy or third-party directory names that must never be created by Tier B Desktop.
pub const FORBIDDEN_EXTERNAL_DIRS: [&str; 6] = [
    "com.seaow.music",
    "mpv",
    "deno",
    "yt-dlp",
    "EBWebView",
    "Crashpad",
];

/// Desktop release channel determining the isolated folder under `Seaow/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    #[default]
    Release,
    Beta,
    Nightly,
    Ptb,
    Canary,
}

impl ReleaseChannel {
    /// Parses a channel from an executable stem, identifier, or channel name.
    pub fn from_identifier(identifier: &str) -> Self {
        match paths::channel_folder_name(identifier) {
            paths::APP_DIR_NIGHTLY => Self::Nightly,
            paths::APP_DIR_BETA => Self::Beta,
            paths::APP_DIR_CANARY => Self::Canary,
            paths::APP_DIR_PTB => Self::Ptb,
            _ => Self::Release,
        }
    }

    /// Infers the active release channel from `SEAOW_CHANNEL` (runtime or compile-time) or current executable stem.
    pub fn detect() -> Self {
        if let Ok(raw) = std::env::var("SEAOW_CHANNEL") {
            if !raw.trim().is_empty() {
                return Self::from_identifier(&raw);
            }
        }
        if let Some(compiled) = option_env!("SEAOW_CHANNEL") {
            if !compiled.trim().is_empty() {
                return Self::from_identifier(compiled);
            }
        }
        match paths::channel_from_current_exe() {
            paths::APP_DIR_NIGHTLY => Self::Nightly,
            paths::APP_DIR_BETA => Self::Beta,
            paths::APP_DIR_CANARY => Self::Canary,
            paths::APP_DIR_PTB => Self::Ptb,
            _ => Self::Release,
        }
    }

    /// Folder name under the parent `Seaow` directory.
    pub const fn folder_name(self) -> &'static str {
        match self {
            Self::Release => paths::APP_DIR_RELEASE,
            Self::Beta => paths::APP_DIR_BETA,
            Self::Nightly => paths::APP_DIR_NIGHTLY,
            Self::Ptb => paths::APP_DIR_PTB,
            Self::Canary => paths::APP_DIR_CANARY,
        }
    }

    /// Short human-readable channel label for `Settings -> About`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Release => "Production",
            Self::Beta => "Beta",
            Self::Nightly => "Nightly",
            Self::Ptb => "Beta",
            Self::Canary => "Nightly",
        }
    }

    /// Canonical 3-channel update slug (`release`, `beta`, `nightly`).
    pub const fn canonical_slug(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Beta | Self::Ptb => "beta",
            Self::Nightly | Self::Canary => "nightly",
        }
    }

    /// Parses a persisted user update channel (`release`, `beta`, `nightly`).
    pub fn from_user_channel(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "beta" | "ptb" => Self::Beta,
            "nightly" | "canary" => Self::Nightly,
            _ => Self::Release,
        }
    }
}

/// Resolved single-banner storage roots (`Seaow/<channel>`) for config and local data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageBanner {
    pub channel: ReleaseChannel,
    pub config_dir: PathBuf,
    pub local_dir: PathBuf,
}

impl StorageBanner {
    /// Resolves OS-appropriate `Seaow/<channel>` directories for the given channel.
    pub fn resolve(channel: ReleaseChannel) -> io::Result<Self> {
        let folder = channel.folder_name();
        let config_dir = paths::desktop_config_dir_for_channel(folder).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "unable to resolve Seaow config directory from environment",
            )
        })?;
        let local_dir = paths::desktop_local_dir_for_channel(folder).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "unable to resolve Seaow local data directory from environment",
            )
        })?;
        Ok(Self {
            channel,
            config_dir,
            local_dir,
        })
    }

    /// Resolves explicit Windows roaming and local roots under `Seaow/<channel>`.
    #[cfg(test)]
    pub fn from_windows_env(
        appdata: Option<&OsStr>,
        localappdata: Option<&OsStr>,
        channel: ReleaseChannel,
    ) -> Option<Self> {
        let folder = channel.folder_name();
        Some(Self {
            channel,
            config_dir: paths::resolve_windows_roaming_dir(appdata, folder)?,
            local_dir: paths::resolve_windows_local_dir(localappdata, folder)?,
        })
    }

    /// Resolves explicit Linux XDG/HOME roots under `Seaow/<channel>`.
    #[cfg(test)]
    pub fn from_linux_env(
        xdg_config: Option<&OsStr>,
        xdg_data: Option<&OsStr>,
        home: Option<&OsStr>,
        channel: ReleaseChannel,
    ) -> Option<Self> {
        let folder = channel.folder_name();
        Some(Self {
            channel,
            config_dir: paths::resolve_linux_config_dir(xdg_config, home, folder)?,
            local_dir: paths::resolve_linux_data_dir(xdg_data, home, folder)?,
        })
    }

    /// Creates a sandboxed banner rooted inside `sandbox_root` (used by unit tests and ephemeral runs).
    pub fn sandboxed(sandbox_root: &Path, channel: ReleaseChannel) -> Self {
        let folder = channel.folder_name();
        Self {
            channel,
            config_dir: paths::seaow_app_path(&sandbox_root.join("config"), folder),
            local_dir: paths::seaow_app_path(&sandbox_root.join("local"), folder),
        }
    }

    /// Ensures all confined directories exist with owner-only `0700` permissions.
    pub fn ensure_directories(&self) -> io::Result<()> {
        for dir in [
            &self.config_dir,
            &self.local_dir,
            &self.logs_dir(),
            &self.offline_dir(),
            &self.cache_dir(),
        ] {
            fs_secure::ensure_private_dir(dir)?;
        }
        Ok(())
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.local_dir.join("logs")
    }

    pub fn diagnostics_log_file(&self) -> PathBuf {
        self.logs_dir().join("desktop_native.log")
    }

    pub fn offline_dir(&self) -> PathBuf {
        self.local_dir.join("offline")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.local_dir.join("cache")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.local_dir.join("bin")
    }

    pub fn instance_lock_file(&self) -> PathBuf {
        self.local_dir.join("instance.lock")
    }

    /// Readable PID of the running primary instance (the lock file itself is not shareable on Windows).
    pub fn instance_pid_file(&self) -> PathBuf {
        self.local_dir.join("instance.pid")
    }

    /// Token dropped by a second launch so the running instance brings its window back to front.
    pub fn wakeup_signal_file(&self) -> PathBuf {
        self.local_dir.join("wakeup.signal")
    }

    /// Verifies that `candidate` resides strictly inside `config_dir` or `local_dir`, contains no
    /// parent traversal (`..`), and introduces zero forbidden external folder names.
    pub fn is_confined_path(&self, candidate: &Path) -> bool {
        if candidate
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return false;
        }
        let under_banner =
            candidate.starts_with(&self.config_dir) || candidate.starts_with(&self.local_dir);
        if !under_banner {
            return false;
        }
        let rel = candidate
            .strip_prefix(&self.config_dir)
            .or_else(|_| candidate.strip_prefix(&self.local_dir))
            .ok();
        let Some(rel_path) = rel else {
            return false;
        };
        for comp in rel_path.components() {
            if let Component::Normal(os) = comp {
                let seg = os.to_string_lossy();
                if FORBIDDEN_EXTERNAL_DIRS
                    .iter()
                    .any(|bad| seg.eq_ignore_ascii_case(bad))
                {
                    return false;
                }
            }
        }
        true
    }

    /// Loads and sanitizes `DesktopSettings` from `Seaow/<channel>/settings.json`.
    pub fn load_settings(&self) -> DesktopSettings {
        let path = self.settings_file();
        let Ok(bytes) = fs::read(&path) else {
            return DesktopSettings::default();
        };
        serde_json::from_slice::<DesktopSettings>(&bytes)
            .unwrap_or_default()
            .sanitized()
    }

    /// Atomically persists sanitized `DesktopSettings` with `0600` private file permissions.
    pub fn save_settings(&self, settings: &DesktopSettings) -> io::Result<()> {
        let clean = settings.clone().sanitized();
        let payload = serde_json::to_vec_pretty(&clean)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        fs_secure::write_private_atomic(&self.settings_file(), &payload)
    }

    /// Appends a scrubbed diagnostic/panic line into `Seaow/<channel>/logs/desktop_native.log`.
    pub fn append_diagnostic_log(&self, level: &str, message: &str) -> io::Result<()> {
        let log_path = self.diagnostics_log_file();
        let mut file = fs_secure::open_private_rw(&log_path)?;
        use std::io::Seek;
        let _ = file.seek(io::SeekFrom::End(0));
        let clean = message.replace(['\r', '\n'], " ");
        writeln!(file, "[{level}] {clean}")?;
        file.flush()
    }
}

/// Persistent user preferences stored atomically in `Seaow/<channel>/settings.json`.
///
/// Intentionally contains zero user-facing API key fields (`Last.fm`, `Discord`, or AI keys are
/// never accepted or stored here).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    pub theme_mode: String,
    pub density: String,
    pub language: String,
    pub sidebar_width: u16,
    pub volume: u8,
    pub muted: bool,
    pub audio: Audio,
    pub discord_presence: bool,
    pub discord_card: crate::platform::discord_ipc::DiscordCardPreferences,
    pub lastfm_scrobbling: bool,
    pub lastfm_username: String,
    /// Keeps playing from a real system tray icon when the window is closed (Windows only).
    /// Stored under a new key so the legacy `closeToTray: true` default is never honored again.
    #[serde(rename = "keepInTray")]
    pub close_to_tray: bool,
    pub launch_at_startup: bool,
    pub offline_storage_limit_mib: u32,
    pub update_channel: String,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            theme_mode: "nocturne".into(),
            density: "comfortable".into(),
            language: "auto".into(),
            sidebar_width: 244,
            volume: 78,
            muted: false,
            audio: Audio::default(),
            discord_presence: true,
            discord_card: crate::platform::discord_ipc::DiscordCardPreferences::default(),
            lastfm_scrobbling: false,
            lastfm_username: String::new(),
            close_to_tray: false,
            launch_at_startup: false,
            offline_storage_limit_mib: 4096,
            update_channel: ReleaseChannel::detect().canonical_slug().into(),
        }
    }
}

impl DesktopSettings {
    /// Clamps out-of-range fields and normalizes enum strings and `engine::audio::Audio`.
    pub fn sanitized(mut self) -> Self {
        if !matches!(
            self.theme_mode.as_str(),
            "nocturne" | "daylight" | "system"
        ) {
            self.theme_mode = "nocturne".into();
        }
        if !matches!(self.density.as_str(), "comfortable" | "compact") {
            self.density = "comfortable".into();
        }
        if !matches!(self.language.as_str(), "auto" | "fr" | "en") {
            self.language = "auto".into();
        }
        self.sidebar_width = self.sidebar_width.clamp(72, 360);
        self.volume = self.volume.min(100);
        self.audio = self.audio.sanitized();
        self.lastfm_username = self.lastfm_username.trim().chars().take(64).collect();
        self.offline_storage_limit_mib = self.offline_storage_limit_mib.clamp(256, 65_536);
        self.update_channel = ReleaseChannel::from_user_channel(&self.update_channel)
            .canonical_slug()
            .into();
        self
    }
}

/// Kernel-backed single-instance lock strictly confined inside `Seaow/<channel>/instance.lock`.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _file: File,
    lock_path: PathBuf,
}

#[cfg(unix)]
extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

impl SingleInstanceGuard {
    /// Acquires an exclusive non-blocking lock on `banner.instance_lock_file()`.
    pub fn acquire(banner: &StorageBanner) -> io::Result<Self> {
        let lock_path = banner.instance_lock_file();
        if let Some(parent) = lock_path.parent() {
            fs_secure::ensure_private_dir(parent)?;
        }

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
            std::fs::OpenOptions::new()
                .create(true)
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

        #[cfg(not(any(unix, windows)))]
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&lock_path)?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn windows_and_linux_banners_enforce_single_seaow_parent_across_channels() {
        let roaming = OsString::from(r"C:\Users\Aurel\AppData\Roaming");
        let local = OsString::from(r"C:\Users\Aurel\AppData\Local");

        let win_rel =
            StorageBanner::from_windows_env(Some(&roaming), Some(&local), ReleaseChannel::Release)
                .unwrap();
        assert_eq!(
            win_rel.config_dir,
            PathBuf::from(r"C:\Users\Aurel\AppData\Roaming")
                .join("Seaow")
                .join("Music")
        );
        assert_eq!(
            win_rel.local_dir,
            PathBuf::from(r"C:\Users\Aurel\AppData\Local")
                .join("Seaow")
                .join("Music")
        );

        let win_ptb =
            StorageBanner::from_windows_env(Some(&roaming), Some(&local), ReleaseChannel::Ptb)
                .unwrap();
        assert!(win_ptb.local_dir.ends_with(Path::new("Seaow").join("Music PTB")));

        let home = OsString::from("/home/aurel");
        let lin_canary =
            StorageBanner::from_linux_env(None, None, Some(&home), ReleaseChannel::Canary).unwrap();
        assert_eq!(
            lin_canary.config_dir,
            PathBuf::from("/home/aurel/.config/Seaow/Music Canary")
        );
        assert_eq!(
            lin_canary.local_dir,
            PathBuf::from("/home/aurel/.local/share/Seaow/Music Canary")
        );
    }

    #[test]
    fn path_confinement_rejects_external_folders_and_forbidden_subdirectories() {
        let root = std::env::temp_dir().join(format!("seaow_native_confine_{}", std::process::id()));
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Release);

        assert!(banner.is_confined_path(&banner.settings_file()));
        assert!(banner.is_confined_path(&banner.diagnostics_log_file()));
        assert!(banner.is_confined_path(&banner.offline_dir().join("track_01.seao")));
        assert!(banner.is_confined_path(&banner.instance_lock_file()));

        // Reject legacy/external leak paths outside `Seaow/Music`.
        assert!(!banner.is_confined_path(&root.join("local").join("com.seaow.music")));
        assert!(!banner.is_confined_path(&root.join("config").join("mpv")));
        assert!(!banner.is_confined_path(&root.join("local").join("deno")));
        assert!(!banner.is_confined_path(&root.join("local").join("yt-dlp")));

        // Reject forbidden WebView/Chromium/mpv/deno directories even inside `Seaow/Music`.
        for forbidden in FORBIDDEN_EXTERNAL_DIRS {
            assert!(
                !banner.is_confined_path(&banner.local_dir.join(forbidden)),
                "forbidden folder {forbidden} must be rejected"
            );
        }

        // Reject parent traversal escape attempts.
        assert!(!banner.is_confined_path(&banner.local_dir.join("..").join("mpv")));
    }

    #[test]
    fn atomic_settings_roundtrip_sanitizes_values_and_omits_api_keys() {
        let root =
            std::env::temp_dir().join(format!("seaow_native_settings_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        banner.ensure_directories().unwrap();

        let dirty = DesktopSettings {
            theme_mode: "neon_cyberpunk".into(),
            density: "ultra_tiny".into(),
            language: "klingon".into(),
            sidebar_width: 999,
            volume: 250,
            audio: Audio {
                bands: vec![42.0; 10],
                crossfade: true,
                crossfade_seconds: 99,
                quality: "invalid".into(),
                normalize: true,
            },
            ..DesktopSettings::default()
        };
        banner.save_settings(&dirty).unwrap();

        let raw_json = fs::read_to_string(banner.settings_file()).unwrap();
        assert!(!raw_json.to_ascii_lowercase().contains("apikey"));
        assert!(!raw_json.to_ascii_lowercase().contains("api_key"));
        assert!(!raw_json.to_ascii_lowercase().contains("secret"));

        let loaded = banner.load_settings();
        assert_eq!(loaded.theme_mode, "nocturne");
        assert_eq!(loaded.density, "comfortable");
        assert_eq!(loaded.language, "auto");
        assert_eq!(loaded.sidebar_width, 360);
        assert_eq!(loaded.volume, 100);
        assert_eq!(loaded.audio.bands, vec![12.0; 10]);
        assert_eq!(loaded.audio.crossfade_seconds, 12);
        assert_eq!(loaded.audio.quality, "high");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(banner.settings_file())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn single_instance_lock_lives_inside_banner_and_blocks_second_instance() {
        let root = std::env::temp_dir().join(format!("seaow_native_lock_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Release);

        let guard = SingleInstanceGuard::acquire(&banner).expect("first lock should succeed");
        assert!(banner.is_confined_path(guard.path()));
        assert!(SingleInstanceGuard::acquire(&banner).is_err());

        drop(guard);
        let reacquired =
            SingleInstanceGuard::acquire(&banner).expect("lock should release upon drop");
        assert!(banner.is_confined_path(reacquired.path()));
        drop(reacquired);

        let _ = fs::remove_dir_all(&root);
    }
}
