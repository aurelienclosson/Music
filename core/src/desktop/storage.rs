//! Strict single-banner Desktop storage manager (`Seaow/<channel>`) and sanitized JSON settings
//! persistence (`settings.json` with `0700`/`0600` owner-only permissions).

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::audio::Audio;
use crate::library::{fs_secure, paths};

use super::discord_ipc::DiscordCardPreferences;

/// Forbidden legacy or third-party directory names that must never be created inside `Seaow/`.
pub const FORBIDDEN_EXTERNAL_DIRS: [&str; 6] = [
    "com.seaow.music",
    "mpv",
    "deno",
    "yt-dlp",
    "EBWebView",
    "Crashpad",
];

const KNOWN_SETTING_KEYS: &[&str] = &[
    "themeMode",
    "density",
    "language",
    "sidebarWidth",
    "playlistOrder",
    "volume",
    "muted",
    "audio",
    "discordPresence",
    "discordCard",
    "lastfmScrobbling",
    "lastfmUsername",
    "keepInTray",
    "launchAtStartup",
    "offlineStorageLimitMib",
    "updateChannel",
];

const STRIPPED_EXTRA_EXACT: &[&str] = &["closetotray", "close_to_tray"];

const STRIPPED_EXTRA_SUBSTRINGS: &[&str] = &[
    "apikey",
    "api_key",
    "apisecret",
    "api_secret",
    "sessionkey",
    "session_key",
    "secret",
    "password",
    "cookie",
    "sapisid",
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
    /// Parses a channel from an executable stem, identifier, or channel slug.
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

    /// Canonical lowercase channel slug (`"release"`, `"beta"`, `"nightly"`, or legacy `"ptb"`/`"canary"`).
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Beta => "beta",
            Self::Nightly => "nightly",
            Self::Ptb => "ptb",
            Self::Canary => "canary",
        }
    }

    /// Human-readable channel label (`"Stable"`, `"Beta"`, `"Nightly"`, `"PTB"`, `"Canary"`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Release => "Stable",
            Self::Beta => "Beta",
            Self::Nightly => "Nightly",
            Self::Ptb => "PTB",
            Self::Canary => "Canary",
        }
    }
}

/// Validates an optional user/caller-supplied override directory path (rejects NUL and `..`).
pub fn validate_override_dir(raw: &str) -> io::Result<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid storage directory path.",
        ));
    }
    let path = PathBuf::from(trimmed);
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Storage directory path cannot contain parent traversal.",
        ));
    }
    Ok(path)
}

/// Resolved single-banner storage roots (`Seaow/<channel>`) for config and local data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageBanner {
    pub channel: ReleaseChannel,
    pub config_dir: PathBuf,
    pub local_dir: PathBuf,
}

impl StorageBanner {
    /// Resolves OS-appropriate `Seaow/<channel>` directories for `channel`.
    pub fn resolve(channel: ReleaseChannel) -> io::Result<Self> {
        let folder = channel.folder_name();
        let config_dir = paths::desktop_config_dir_for_channel(folder).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Unable to resolve Seaow config directory.",
            )
        })?;
        let local_dir = paths::desktop_local_dir_for_channel(folder).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Unable to resolve Seaow local data directory.",
            )
        })?;
        Ok(Self {
            channel,
            config_dir,
            local_dir,
        })
    }

    /// Resolves a storage banner with optional explicit channel, configDir, and localDir overrides.
    pub fn resolve_with_overrides(
        channel_raw: Option<&str>,
        config_override: Option<&str>,
        local_override: Option<&str>,
    ) -> io::Result<Self> {
        let channel = channel_raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ReleaseChannel::from_identifier)
            .unwrap_or_else(ReleaseChannel::detect);
        let config_dir = match config_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => validate_override_dir(raw)?,
            None => Self::resolve(channel)?.config_dir,
        };
        let local_dir = match local_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => validate_override_dir(raw)?,
            None => Self::resolve(channel)?.local_dir,
        };
        Ok(Self {
            channel,
            config_dir,
            local_dir,
        })
    }

    /// Creates a sandboxed banner rooted inside `sandbox_root` (used by unit tests).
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
            &self.updates_dir(),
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

    pub fn offline_dir(&self) -> PathBuf {
        self.local_dir.join("offline")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.local_dir.join("cache")
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.local_dir.join("bin")
    }

    pub fn updates_dir(&self) -> PathBuf {
        self.local_dir.join("updates")
    }

    pub fn instance_lock_file(&self) -> PathBuf {
        self.local_dir.join("instance.lock")
    }

    pub fn instance_pid_file(&self) -> PathBuf {
        self.local_dir.join("instance.pid")
    }

    pub fn wakeup_signal_file(&self) -> PathBuf {
        self.local_dir.join("wakeup.signal")
    }

    /// Verifies `candidate` stays strictly inside `config_dir` or `local_dir` with zero `..`
    /// traversal and zero forbidden external directory names.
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
        let Ok(rel_path) = candidate
            .strip_prefix(&self.config_dir)
            .or_else(|_| candidate.strip_prefix(&self.local_dir))
        else {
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

    /// Loads and sanitizes `DesktopSettings` from `config_dir/settings.json`.
    pub fn load_settings(&self) -> DesktopSettings {
        load_settings_from_dir(&self.config_dir)
    }

    /// Atomically persists sanitized `DesktopSettings` to `config_dir/settings.json` (`0600`).
    pub fn save_settings(&self, settings: &DesktopSettings) -> io::Result<DesktopSettings> {
        save_settings_to_dir(&self.config_dir, settings)
    }

    /// Serializes the full `desktop_storage_paths` superset payload.
    pub fn to_paths_json(&self) -> Value {
        serde_json::json!({
            "channel": self.channel.slug(),
            "channelSlug": self.channel.slug(),
            "channelFolder": self.channel.folder_name(),
            "channelLabel": self.channel.label(),
            "localDir": self.local_dir.to_string_lossy(),
            "configDir": self.config_dir.to_string_lossy(),
            "cacheDir": self.cache_dir().to_string_lossy(),
            "offlineDir": self.offline_dir().to_string_lossy(),
            "logsDir": self.logs_dir().to_string_lossy(),
            "binDir": self.bin_dir().to_string_lossy(),
            "updatesDir": self.updates_dir().to_string_lossy(),
            "settingsFile": self.settings_file().to_string_lossy(),
        })
    }
}

fn is_forbidden_extra_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    STRIPPED_EXTRA_EXACT.contains(&lower.as_str())
        || STRIPPED_EXTRA_SUBSTRINGS
            .iter()
            .any(|bad| lower.contains(bad))
}

fn normalize_raw_settings_value(val: &mut Value) {
    let Some(obj) = val.as_object_mut() else {
        return;
    };
    obj.retain(|k, _| !is_forbidden_extra_key(k));
    if let Some(Value::Object(audio_obj)) = obj.get_mut("audio") {
        if !audio_obj.contains_key("bands") {
            if let Some(v) = audio_obj
                .get("bandsDb")
                .or_else(|| audio_obj.get("eqBands"))
                .cloned()
            {
                audio_obj.insert("bands".into(), v);
            }
        }
    }
}

/// Normalizes canonical and legacy theme mode identifiers into `"espresso" | "crema" | "system"`.
pub fn normalize_theme_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "espresso" | "nocturne" | "dark" => "espresso".into(),
        "crema" | "daylight" | "light" => "crema".into(),
        "system" | "auto" => "system".into(),
        _ => "espresso".into(),
    }
}

/// Normalizes persisted update channel identifiers into `"release" | "beta" | "nightly"`.
pub fn normalize_update_channel(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "beta" | "ptb" => "beta".into(),
        "nightly" | "canary" => "nightly".into(),
        _ => "release".into(),
    }
}

/// Persistent user preferences stored atomically in `Seaow/<channel>/settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    pub theme_mode: String,
    pub density: String,
    pub language: String,
    pub sidebar_width: u16,
    pub playlist_order: Vec<String>,
    pub volume: u8,
    pub muted: bool,
    pub audio: Audio,
    pub discord_presence: bool,
    pub discord_card: DiscordCardPreferences,
    pub lastfm_scrobbling: bool,
    pub lastfm_username: String,
    /// Keeps playing in the system tray on window close (default `false`; ignores legacy `closeToTray`).
    #[serde(rename = "keepInTray")]
    pub close_to_tray: bool,
    pub launch_at_startup: bool,
    pub offline_storage_limit_mib: u32,
    pub update_channel: String,
    /// Preserves benign unknown fields across versions while scrubbing secrets and legacy keys.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            theme_mode: "espresso".into(),
            density: "comfortable".into(),
            language: "auto".into(),
            sidebar_width: 244,
            playlist_order: Vec::new(),
            volume: 78,
            muted: false,
            audio: Audio::default(),
            discord_presence: true,
            discord_card: DiscordCardPreferences::default(),
            lastfm_scrobbling: false,
            lastfm_username: String::new(),
            close_to_tray: false,
            launch_at_startup: false,
            offline_storage_limit_mib: 4096,
            update_channel: "release".into(),
            extra: Map::new(),
        }
    }
}

impl DesktopSettings {
    /// Parses a raw JSON value into a sanitized [`DesktopSettings`], normalizing audio band aliases
    /// and stripping legacy/secret keys.
    pub fn from_json_value(mut val: Value) -> Result<Self, serde_json::Error> {
        normalize_raw_settings_value(&mut val);
        serde_json::from_value::<Self>(val).map(Self::sanitized)
    }

    /// Clamps out-of-range fields, normalizes theme/density/language, and scrubs `extra`.
    pub fn sanitized(mut self) -> Self {
        self.theme_mode = normalize_theme_mode(&self.theme_mode);
        let density_lower = self.density.trim().to_ascii_lowercase();
        self.density = match density_lower.as_str() {
            "comfortable" | "compact" => density_lower,
            _ => "comfortable".into(),
        };
        let lang_lower = self.language.trim().to_ascii_lowercase();
        self.language = match lang_lower.as_str() {
            "auto" | "fr" | "en" => lang_lower,
            _ => "auto".into(),
        };
        self.sidebar_width = self.sidebar_width.clamp(72, 360);
        let mut seen_pl = std::collections::HashSet::new();
        self.playlist_order = self
            .playlist_order
            .into_iter()
            .filter_map(|id| {
                let clean: String = id.chars().filter(|c| !c.is_control()).collect();
                let trimmed = clean.trim();
                (!trimmed.is_empty() && trimmed.len() <= 128 && seen_pl.insert(trimmed.to_owned()))
                    .then(|| trimmed.to_owned())
            })
            .take(512)
            .collect();
        self.volume = self.volume.min(100);
        self.audio = self.audio.sanitized();
        self.lastfm_username = self
            .lastfm_username
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .chars()
            .take(64)
            .collect();
        self.offline_storage_limit_mib = self.offline_storage_limit_mib.clamp(256, 65_536);
        self.update_channel = normalize_update_channel(&self.update_channel);
        self.extra
            .retain(|k, _| !KNOWN_SETTING_KEYS.contains(&k.as_str()) && !is_forbidden_extra_key(k));
        self
    }
}

/// Loads and sanitizes `DesktopSettings` from `<config_dir>/settings.json`.
pub fn load_settings_from_dir(config_dir: &Path) -> DesktopSettings {
    let path = config_dir.join("settings.json");
    let Ok(bytes) = fs::read(&path) else {
        return DesktopSettings::default();
    };
    let Ok(val) = serde_json::from_slice::<Value>(&bytes) else {
        return DesktopSettings::default();
    };
    DesktopSettings::from_json_value(val).unwrap_or_default()
}

/// Atomically persists sanitized `DesktopSettings` to `<config_dir>/settings.json` (`0600`),
/// preserving benign unknown fields already on disk while stripping secrets and legacy keys.
pub fn save_settings_to_dir(
    config_dir: &Path,
    settings: &DesktopSettings,
) -> io::Result<DesktopSettings> {
    let path = config_dir.join("settings.json");
    let mut clean = settings.clone().sanitized();

    if let Ok(existing_bytes) = fs::read(&path) {
        if let Ok(Value::Object(existing_map)) = serde_json::from_slice::<Value>(&existing_bytes) {
            let mut merged_extra = Map::new();
            for (k, v) in existing_map {
                if !KNOWN_SETTING_KEYS.contains(&k.as_str()) && !is_forbidden_extra_key(&k) {
                    merged_extra.insert(k, v);
                }
            }
            for (k, v) in clean.extra {
                merged_extra.insert(k, v);
            }
            clean.extra = merged_extra;
        }
    }

    let payload = serde_json::to_vec_pretty(&clean)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    fs_secure::write_private_atomic(&path, &payload)?;
    Ok(clean)
}
