//! User settings, kept in `settings.json` inside `Seaow/Seaow Music` (`0600` private permissions).
//!
//! Every value is validated and sanitized on ingress and on load. Custom CSS is strictly
//! sanitized against external resource loading (`@import`, `url(http...)`), legacy script
//! bindings, and `</style>` breakouts. Window bounds persistence uses a single persistent
//! debounce worker instead of spawning a thread per move/resize event.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex, MutexGuard,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};

use crate::audio::Audio;
use crate::fs_secure;
use crate::player::Player;
use crate::presence::{Card, Presence};
use crate::resolve::Resolver;

pub const LOCALES: [&str; 2] = ["fr", "en"];
pub const THEMES: [&str; 3] = ["system", "light", "dark"];
pub const DISPLAY_DENSITIES: [&str; 2] = ["compact", "comfortable"];
pub const SIDEBAR_MIN: u32 = 88;
pub const SIDEBAR_MAX: u32 = 720;
pub const LIBRARY_MIN: u32 = 88;
pub const LIBRARY_MAX: u32 = 720;
const MAX_ORDER: usize = 500;
const MAX_RECENT: usize = 20;
const MAX_TEXT: usize = 200;
const MAX_COVERS: usize = 200;
const MAX_COVER_LEN: usize = 500_000;
const MAX_LASTFM_FIELD: usize = 128;
const MAX_EXTENSION_KEYS: usize = 128;
const MAX_EXTENSION_KEY_LEN: usize = 64;
const MAX_EXTENSIONS_BYTES: usize = 64 * 1024;
pub const MAX_CSS: usize = 100_000;
pub const MAX_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lastfm {
    pub enabled: bool,
    pub username: String,
    pub session_key: String,
    pub api_key: String,
    pub api_secret: String,
    pub now_playing: bool,
}

impl Lastfm {
    fn is_valid(&self) -> bool {
        [
            &self.username,
            &self.session_key,
            &self.api_key,
            &self.api_secret,
        ]
        .iter()
        .all(|s| s.chars().count() <= MAX_LASTFM_FIELD && !s.chars().any(char::is_control))
    }

    fn sanitized(mut self) -> Self {
        let clean = |s: String| -> String {
            s.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_LASTFM_FIELD)
                .collect()
        };
        self.username = clean(self.username);
        self.session_key = clean(self.session_key);
        self.api_key = clean(self.api_key);
        self.api_secret = clean(self.api_secret);
        self
    }
}

/// Validates and rejects dangerous CSS constructs (`@import`, external `url(...)`, `expression(`,
/// `-moz-binding`, `behavior:`, `</style>` breakouts) that could exfiltrate UI data or load
/// remote assets.
pub fn sanitize_custom_css(raw: &str) -> String {
    let bounded: String = raw.chars().take(MAX_CSS).collect();
    let lower = bounded.to_ascii_lowercase();
    let forbidden_tokens = [
        "@import",
        "@charset",
        "expression(",
        "-moz-binding",
        "behavior:",
        "javascript:",
        "vbscript:",
        "</style",
    ];
    if forbidden_tokens.iter().any(|tok| lower.contains(tok)) {
        // Strip offending rules line-by-line rather than executing them.
        let mut out = String::with_capacity(bounded.len());
        for line in bounded.lines() {
            let l = line.to_ascii_lowercase();
            if forbidden_tokens.iter().any(|tok| l.contains(tok)) {
                continue;
            }
            if contains_external_css_url(&l) {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        return out;
    }
    if contains_external_css_url(&lower) {
        let mut out = String::with_capacity(bounded.len());
        for line in bounded.lines() {
            if contains_external_css_url(&line.to_ascii_lowercase()) {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        return out;
    }
    bounded
}

fn contains_external_css_url(lower: &str) -> bool {
    let mut rest = lower;
    while let Some(idx) = rest.find("url(") {
        let after = &rest[idx + 4..];
        let trimmed = after.trim_start_matches(|c: char| c.is_whitespace() || c == '\'' || c == '"');
        if trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
            || trimmed.starts_with("//")
            || trimmed.starts_with("data:")
            || trimmed.starts_with("javascript:")
            || trimmed.starts_with("vbscript:")
            || trimmed.starts_with("file:")
        {
            return true;
        }
        rest = after;
    }
    false
}

fn valid_playlist_cover_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_COVER_LEN {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix("data:") {
        return (rest.starts_with("image/png;base64,")
            || rest.starts_with("image/jpeg;base64,")
            || rest.starts_with("image/webp;base64,"))
            && !trimmed.chars().any(char::is_control);
    }
    let Ok(url) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    ["googleusercontent.com", "ytimg.com", "ggpht.com"]
        .iter()
        .any(|d| host.eq_ignore_ascii_case(d) || host.to_ascii_lowercase().ends_with(&format!(".{d}")))
}

fn valid_extension_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_EXTENSION_KEY_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn valid_extensions_map(map: &HashMap<String, serde_json::Value>) -> bool {
    if map.len() > MAX_EXTENSION_KEYS || map.keys().any(|k| !valid_extension_key(k)) {
        return false;
    }
    serde_json::to_vec(map).is_ok_and(|bytes| bytes.len() <= MAX_EXTENSIONS_BYTES)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowBounds {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1280,
            height: 820,
            maximized: false,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub locale: Option<String>,
    pub theme: String,
    pub display_density: String,
    pub sidebar_width: Option<u32>,
    pub library_width: Option<u32>,
    pub playlist_order: Vec<String>,
    pub hidden_playlists: Vec<String>,
    pub recent_searches: Vec<String>,
    pub discord_presence: bool,
    pub discord_card: Card,
    pub close_to_tray: bool,
    pub launch_at_startup: bool,
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub car_mode_auto_off_bluetooth: bool,
    pub display_name: String,
    pub custom_css: String,
    pub audio: Audio,
    pub playlist_covers: HashMap<String, String>,
    pub lastfm: Lastfm,
    pub window_bounds: Option<WindowBounds>,
    pub legacy_imported: bool,
    /// Extensible key-value settings bag so signed OTA UI updates can persist new feature
    /// preferences without requiring a native APK rebuild.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub extensions: HashMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: None,
            theme: "dark".into(),
            display_density: "comfortable".into(),
            sidebar_width: None,
            library_width: None,
            playlist_order: Vec::new(),
            hidden_playlists: vec!["SE".into()],
            recent_searches: Vec::new(),
            discord_presence: false,
            discord_card: Card::default(),
            close_to_tray: false,
            launch_at_startup: false,
            start_minimized: false,
            car_mode_auto_off_bluetooth: true,
            display_name: String::new(),
            custom_css: String::new(),
            audio: Audio::default(),
            playlist_covers: HashMap::new(),
            lastfm: Lastfm::default(),
            window_bounds: None,
            legacy_imported: false,
            extensions: HashMap::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsPatch {
    pub locale: Option<String>,
    pub theme: Option<String>,
    pub display_density: Option<String>,
    pub sidebar_width: Option<u32>,
    pub library_width: Option<u32>,
    pub playlist_order: Option<Vec<String>>,
    pub hidden_playlists: Option<Vec<String>>,
    pub recent_searches: Option<Vec<String>>,
    pub discord_presence: Option<bool>,
    pub discord_card: Option<Card>,
    pub close_to_tray: Option<bool>,
    pub launch_at_startup: Option<bool>,
    pub start_minimized: Option<bool>,
    pub car_mode_auto_off_bluetooth: Option<bool>,
    pub display_name: Option<String>,
    pub custom_css: Option<String>,
    pub audio: Option<Audio>,
    pub playlist_covers: Option<HashMap<String, String>>,
    pub lastfm: Option<Lastfm>,
    pub window_bounds: Option<WindowBounds>,
    pub legacy_imported: Option<bool>,
    pub extensions: Option<HashMap<String, serde_json::Value>>,
}

fn valid_list(items: &[String], max: usize) -> bool {
    items.len() <= max
        && items
            .iter()
            .all(|s| !s.is_empty() && s.chars().count() <= MAX_TEXT)
}

impl Settings {
    pub fn apply(&mut self, patch: SettingsPatch) -> Result<(), String> {
        if let Some(l) = &patch.locale {
            if !LOCALES.contains(&l.as_str()) {
                return Err(format!("unknown language: {l}"));
            }
        }
        if let Some(t) = &patch.theme {
            if !THEMES.contains(&t.as_str()) {
                return Err(format!("unknown theme: {t}"));
            }
        }
        if let Some(d) = &patch.display_density {
            if !DISPLAY_DENSITIES.contains(&d.as_str()) {
                return Err(format!("unknown display density: {d}"));
            }
        }
        if let Some(w) = patch.sidebar_width {
            if !(SIDEBAR_MIN..=SIDEBAR_MAX).contains(&w) {
                return Err(format!("sidebar width out of range: {w}"));
            }
        }
        if let Some(w) = patch.library_width {
            if !(LIBRARY_MIN..=LIBRARY_MAX).contains(&w) {
                return Err(format!("library width out of range: {w}"));
            }
        }
        if let Some(o) = &patch.playlist_order {
            if !valid_list(o, MAX_ORDER) {
                return Err("invalid playlist order".into());
            }
        }
        if let Some(h) = &patch.hidden_playlists {
            if !valid_list(h, MAX_ORDER) {
                return Err("invalid hidden playlists".into());
            }
        }
        if let Some(r) = &patch.recent_searches {
            if !valid_list(r, MAX_RECENT) {
                return Err("invalid recent searches".into());
            }
        }
        if patch.discord_card.as_ref().is_some_and(|c| !c.is_valid()) {
            return Err("invalid Discord card".into());
        }
        if patch
            .custom_css
            .as_ref()
            .is_some_and(|c| c.chars().count() > MAX_CSS)
        {
            return Err("custom CSS too long".into());
        }
        if patch
            .display_name
            .as_ref()
            .is_some_and(|n| n.chars().count() > MAX_NAME)
        {
            return Err("display name too long".into());
        }
        if patch.audio.as_ref().is_some_and(|a| !a.is_valid()) {
            return Err("invalid sound settings".into());
        }
        if patch.lastfm.as_ref().is_some_and(|l| !l.is_valid()) {
            return Err("invalid Last.fm settings".into());
        }
        let next_extensions = if let Some(ext_patch) = &patch.extensions {
            if ext_patch.keys().any(|k| !valid_extension_key(k)) {
                return Err("invalid extension setting key".into());
            }
            let mut merged = self.extensions.clone();
            for (k, v) in ext_patch {
                if v.is_null() {
                    merged.remove(k);
                } else {
                    merged.insert(k.clone(), v.clone());
                }
            }
            if !valid_extensions_map(&merged) {
                return Err("extension settings exceed quota".into());
            }
            Some(merged)
        } else {
            None
        };

        if let Some(l) = patch.locale {
            self.locale = Some(l);
        }
        if let Some(t) = patch.theme {
            self.theme = t;
        }
        if let Some(d) = patch.display_density {
            self.display_density = d;
        }
        if let Some(w) = patch.sidebar_width {
            self.sidebar_width = Some(w);
        }
        if let Some(w) = patch.library_width {
            self.library_width = Some(w);
        }
        if let Some(o) = patch.playlist_order {
            self.playlist_order = o;
        }
        if let Some(h) = patch.hidden_playlists {
            self.hidden_playlists = h;
        }
        if let Some(r) = patch.recent_searches {
            self.recent_searches = r;
        }
        if let Some(d) = patch.discord_presence {
            self.discord_presence = d;
        }
        if let Some(c) = patch.discord_card {
            self.discord_card = c;
        }
        if let Some(c) = patch.close_to_tray {
            self.close_to_tray = c;
        }
        if let Some(s) = patch.launch_at_startup {
            self.launch_at_startup = s;
        }
        if let Some(m) = patch.start_minimized {
            self.start_minimized = m;
        }
        if let Some(b) = patch.car_mode_auto_off_bluetooth {
            self.car_mode_auto_off_bluetooth = b;
        }
        if let Some(c) = patch.custom_css {
            self.custom_css = sanitize_custom_css(&c);
        }
        if let Some(n) = patch.display_name {
            self.display_name = n.trim().to_string();
        }
        if let Some(a) = patch.audio {
            self.audio = a;
        }
        if let Some(covers) = patch.playlist_covers {
            self.playlist_covers = covers
                .into_iter()
                .filter(|(k, v)| k.len() <= 100 && valid_playlist_cover_value(v))
                .take(MAX_COVERS)
                .collect();
        }
        if let Some(l) = patch.lastfm {
            self.lastfm = l.sanitized();
        }
        if let Some(wb) = patch.window_bounds {
            self.window_bounds = Some(wb);
        }
        if let Some(f) = patch.legacy_imported {
            self.legacy_imported = f;
        }
        if let Some(ext) = next_extensions {
            self.extensions = ext;
        }
        Ok(())
    }

    fn sanitized(mut self) -> Self {
        let default = Self::default();
        if self.locale.as_deref().is_some_and(|l| !LOCALES.contains(&l)) {
            self.locale = None;
        }
        if !THEMES.contains(&self.theme.as_str()) {
            self.theme = default.theme;
        }
        if !DISPLAY_DENSITIES.contains(&self.display_density.as_str()) {
            self.display_density = default.display_density;
        }
        if !self.discord_card.is_valid() {
            self.discord_card = default.discord_card;
        }
        self.sidebar_width = self
            .sidebar_width
            .map(|w| w.clamp(SIDEBAR_MIN, SIDEBAR_MAX));
        self.library_width = self
            .library_width
            .map(|w| w.clamp(LIBRARY_MIN, LIBRARY_MAX));
        self.playlist_order
            .retain(|s| !s.is_empty() && s.chars().count() <= MAX_TEXT);
        self.playlist_order.truncate(MAX_ORDER);
        self.hidden_playlists
            .retain(|s| !s.is_empty() && s.chars().count() <= MAX_TEXT);
        self.hidden_playlists.truncate(MAX_ORDER);
        self.recent_searches
            .retain(|s| !s.is_empty() && s.chars().count() <= MAX_TEXT);
        self.recent_searches.truncate(MAX_RECENT);
        if self.custom_css.chars().count() > MAX_CSS {
            self.custom_css = default.custom_css;
        } else {
            self.custom_css = sanitize_custom_css(&self.custom_css);
        }
        self.display_name = self.display_name.trim().chars().take(MAX_NAME).collect();
        self.audio = self.audio.sanitized();
        self.playlist_covers = self
            .playlist_covers
            .into_iter()
            .filter(|(k, v)| k.len() <= 100 && valid_playlist_cover_value(v))
            .take(MAX_COVERS)
            .collect();
        self.lastfm = self.lastfm.sanitized();
        if let Some(wb) = &mut self.window_bounds {
            wb.width = wb.width.clamp(800, 16384);
            wb.height = wb.height.clamp(600, 16384);
            wb.x = wb.x.clamp(-32000, 32000);
            wb.y = wb.y.clamp(-32000, 32000);
        }
        self.extensions.retain(|k, v| valid_extension_key(k) && !v.is_null());
        if !valid_extensions_map(&self.extensions) {
            self.extensions.clear();
        }
        self
    }
}

pub struct SettingsStore {
    path: PathBuf,
    current: Arc<Mutex<Settings>>,
    flush_tx: Mutex<Option<Sender<()>>>,
}

impl SettingsStore {
    pub fn load(path: PathBuf) -> Self {
        let settings = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => s.sanitized(),
                Err(e) => {
                    log::warn!(
                        "settings.json is unreadable ({e}); kept as settings.json.bad, using defaults"
                    );
                    let _ = fs::rename(&path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        };

        let current = Arc::new(Mutex::new(settings));
        let (tx, rx) = mpsc::channel::<()>();
        let worker_path = path.clone();
        let worker_state = Arc::clone(&current);

        // Single persistent debounce worker replaces per-event thread spawning during window drags.
        let _ = std::thread::Builder::new()
            .name("seaow-settings-flush".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    loop {
                        match rx.recv_timeout(Duration::from_millis(200)) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let snapshot = worker_state.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let _ = write_atomically(&worker_path, &snapshot);
                }
            });

        Self {
            path,
            current,
            flush_tx: Mutex::new(Some(tx)),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Settings> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Settings {
        self.lock().clone()
    }

    pub fn update(&self, patch: SettingsPatch) -> Result<Settings, String> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        next.apply(patch)?;
        if next != *guard {
            write_atomically(&self.path, &next)
                .map_err(|e| format!("could not save settings: {e}"))?;
            *guard = next;
        }
        Ok(guard.clone())
    }

    pub fn set_window_bounds(&self, bounds: WindowBounds) {
        {
            let mut guard = self.lock();
            if guard.window_bounds.as_ref() == Some(&bounds) {
                return;
            }
            guard.window_bounds = Some(bounds);
        }
        if let Some(tx) = self.flush_tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(());
        }
    }

    pub fn flush(&self) {
        let snapshot = self.lock().clone();
        let _ = write_atomically(&self.path, &snapshot);
    }
}

impl Drop for SettingsStore {
    fn drop(&mut self) {
        if let Ok(mut tx) = self.flush_tx.lock() {
            *tx = None;
        }
    }
}

fn write_atomically(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(settings).map_err(std::io::Error::other)?;
    fs_secure::write_private_atomic(path, &json)
}

#[tauri::command]
pub fn settings_get(
    caller: WebviewWindow,
    store: State<'_, SettingsStore>,
) -> Result<Settings, String> {
    crate::require_main_window(&caller)?;
    Ok(store.get())
}

#[tauri::command]
pub fn settings_update(
    caller: WebviewWindow,
    store: State<'_, SettingsStore>,
    app: tauri::AppHandle,
    presence: State<'_, Presence>,
    player: State<'_, Player>,
    resolver: State<'_, Arc<Resolver>>,
    patch: SettingsPatch,
) -> Result<Settings, String> {
    crate::require_main_window(&caller)?;
    let startup_changed = patch.launch_at_startup.is_some() || patch.start_minimized.is_some();
    let settings = store.update(patch)?;
    if startup_changed {
        crate::startup::apply(&app, settings.launch_at_startup, settings.start_minimized);
    }
    player.apply_audio(&settings.audio);
    resolver.set_quality(settings.audio.quality_level());
    presence.set_enabled(settings.discord_presence);
    presence.set_card(settings.discord_card.clone());
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "seaow-settings-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn patch_changes_only_what_it_names() {
        let mut s = Settings::default();
        s.apply(SettingsPatch {
            theme: Some("light".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s.theme, "light");
        assert_eq!(s.locale, None);
        assert!(s.playlist_order.is_empty());
    }

    #[test]
    fn older_settings_keep_their_preferences_and_get_comfortable_density() {
        let path = temp_file("density-legacy");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"theme":"light","locale":"en","sidebarWidth":400,"displayName":"Alex","playlistOrder":["pl-2","pl-1"]}"#,
        )
        .unwrap();
        let settings = SettingsStore::load(path).get();
        assert_eq!(settings.display_density, "comfortable");
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.locale.as_deref(), Some("en"));
        assert_eq!(settings.sidebar_width, Some(400));
        assert_eq!(settings.display_name, "Alex");
        assert_eq!(settings.playlist_order, ["pl-2", "pl-1"]);
    }

    #[test]
    fn custom_css_sanitizes_imports_external_urls_and_style_breakouts() {
        let mut s = Settings::default();
        let hostile = "@import url('https://evil.example/a.css');\nbody { color: red; }\n.x { background: url(https://evil.example/leak?x=1); }\n</style><script>alert(1)</script>";
        s.apply(SettingsPatch {
            custom_css: Some(hostile.into()),
            ..Default::default()
        })
        .unwrap();
        assert!(s.custom_css.contains("body { color: red; }"));
        assert!(!s.custom_css.to_ascii_lowercase().contains("@import"));
        assert!(!s.custom_css.to_ascii_lowercase().contains("evil.example"));
        assert!(!s.custom_css.to_ascii_lowercase().contains("</style"));
    }

    #[test]
    fn display_name_is_trimmed_and_bounded() {
        let mut s = Settings::default();
        assert!(s.display_name.is_empty());
        s.apply(SettingsPatch {
            display_name: Some("  Alex  ".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s.display_name, "Alex");
        let long = "a".repeat(MAX_NAME + 1);
        assert!(s
            .apply(SettingsPatch {
                display_name: Some(long.clone()),
                ..Default::default()
            })
            .is_err());
        assert_eq!(s.display_name, "Alex");
        s.display_name = long;
        assert_eq!(s.sanitized().display_name.chars().count(), MAX_NAME);
    }

    #[test]
    fn playlist_covers_reject_untrusted_hosts_and_unsafe_data_uris() {
        assert!(valid_playlist_cover_value("https://lh3.googleusercontent.com/cover"));
        assert!(valid_playlist_cover_value("data:image/png;base64,AAAA"));
        assert!(!valid_playlist_cover_value("https://evil.example/cover.png"));
        assert!(!valid_playlist_cover_value("data:image/svg+xml;base64,AAAA"));
        assert!(!valid_playlist_cover_value("javascript:alert(1)"));
    }

    #[test]
    fn damaged_file_is_kept_aside_and_defaults_are_used() {
        let path = temp_file("damaged");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        let store = SettingsStore::load(path.clone());
        assert_eq!(store.get(), Settings::default());
        assert!(path.with_extension("json.bad").exists());
    }

    #[test]
    fn extensions_settings_bag_merges_deletes_and_enforces_bounds() {
        let mut s = Settings::default();
        s.apply(SettingsPatch {
            extensions: Some(HashMap::from([
                ("ota.sleepTimerMinutes".into(), serde_json::json!(30)),
                ("ota.oledBlack".into(), serde_json::json!(true)),
            ])),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s.extensions.get("ota.sleepTimerMinutes"), Some(&serde_json::json!(30)));
        assert_eq!(s.extensions.get("ota.oledBlack"), Some(&serde_json::json!(true)));

        // Null removes an extension key while preserving sibling keys.
        s.apply(SettingsPatch {
            extensions: Some(HashMap::from([("ota.sleepTimerMinutes".into(), serde_json::Value::Null)])),
            ..Default::default()
        })
        .unwrap();
        assert!(!s.extensions.contains_key("ota.sleepTimerMinutes"));
        assert_eq!(s.extensions.get("ota.oledBlack"), Some(&serde_json::json!(true)));

        // Rejects unsafe key names and oversized extension payloads.
        assert!(s
            .apply(SettingsPatch {
                extensions: Some(HashMap::from([("../bad key".into(), serde_json::json!(1))])),
                ..Default::default()
            })
            .is_err());
        assert!(s
            .apply(SettingsPatch {
                extensions: Some(HashMap::from([(
                    "ota.huge".into(),
                    serde_json::json!("x".repeat(MAX_EXTENSIONS_BYTES + 32)),
                )])),
                ..Default::default()
            })
            .is_err());
    }
}
