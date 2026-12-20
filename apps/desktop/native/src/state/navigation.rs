//! Desktop view routing, Back/Forward navigation history, 7-tab Library filter state,
//! Settings modal section identifiers, and OS hostname/locale detection.

use crate::ui::i18n::UiStrings;

/// Primary destination views inside the single-process Desktop shell.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ViewRoute {
    #[default]
    Home,
    Explore,
    Library,
    LikedSongs,
    Offline,
    Podcasts,
    Collection(String),
    Artist(String),
    Search(String),
}

/// Five canonical editorial mood tabs on Desktop `Home` (`DesktopHomeView.svelte` 1:1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeMood {
    #[default]
    ForYou,
    Chill,
    Focus,
    Night,
    Podcasts,
}

impl HomeMood {
    pub const ALL: [Self; 5] = [
        Self::ForYou,
        Self::Chill,
        Self::Focus,
        Self::Night,
        Self::Podcasts,
    ];

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::ForYou => tr.home_mood_for_you,
            Self::Chill => tr.home_mood_chill,
            Self::Focus => tr.home_mood_focus,
            Self::Night => tr.home_mood_night,
            Self::Podcasts => tr.home_mood_podcasts,
        }
    }
}

/// Explore sub-sections mapped to `SeaowRuntime::browse("explore" | "new" | "charts" | "podcasts", lang)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExploreSection {
    #[default]
    Explore,
    NewReleases,
    Charts,
    Podcasts,
}

impl ExploreSection {
    pub const ALL: [Self; 4] = [
        Self::Explore,
        Self::NewReleases,
        Self::Charts,
        Self::Podcasts,
    ];

    pub const fn api_slug(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::NewReleases => "new",
            Self::Charts => "charts",
            Self::Podcasts => "podcasts",
        }
    }

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::Explore => tr.explore_tab_explore,
            Self::NewReleases => tr.explore_tab_new,
            Self::Charts => tr.explore_tab_charts,
            Self::Podcasts => tr.nav_podcasts,
        }
    }
}

/// Seven canonical filter tabs in the Desktop `Library` view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryFilterTab {
    #[default]
    All,
    Playlists,
    Albums,
    Songs,
    Artists,
    Podcasts,
    Downloaded,
}

impl LibraryFilterTab {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Playlists,
        Self::Albums,
        Self::Songs,
        Self::Artists,
        Self::Podcasts,
        Self::Downloaded,
    ];

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::All => tr.lib_tab_all,
            Self::Playlists => tr.lib_tab_playlists,
            Self::Albums => tr.lib_tab_albums,
            Self::Songs => tr.lib_tab_songs,
            Self::Artists => tr.lib_tab_artists,
            Self::Podcasts => tr.lib_tab_podcasts,
            Self::Downloaded => tr.lib_tab_downloaded,
        }
    }
}

/// Six canonical sections inside the Desktop Settings modal.
///
/// `About` is the sole surface in the entire application permitted to display `"Seaow Music"`
/// brand text, alongside the dedicated `Check for updates` action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Sound,
    Connections,
    WindowAndSystem,
    Offline,
    About,
}

impl SettingsSection {
    pub const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Sound,
        Self::Connections,
        Self::WindowAndSystem,
        Self::Offline,
        Self::About,
    ];

    pub const fn label_for(self, tr: &UiStrings) -> &'static str {
        match self {
            Self::Appearance => tr.sec_appearance,
            Self::Sound => tr.sec_sound,
            Self::Connections => tr.sec_connections,
            Self::WindowAndSystem => tr.sec_system,
            Self::Offline => tr.sec_offline,
            Self::About => tr.sec_about,
        }
    }
}

/// Bounded browser-style Back / Forward route history for the TopBar chevrons.
#[derive(Debug, Clone)]
pub struct NavigationHistory {
    entries: Vec<ViewRoute>,
    cursor: usize,
}

impl Default for NavigationHistory {
    fn default() -> Self {
        Self {
            entries: vec![ViewRoute::Home],
            cursor: 0,
        }
    }
}

impl NavigationHistory {
    pub fn current(&self) -> &ViewRoute {
        &self.entries[self.cursor]
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    pub fn push(&mut self, next: ViewRoute) {
        if self.current() == &next {
            return;
        }
        self.entries.truncate(self.cursor + 1);
        self.entries.push(next);
        if self.entries.len() > 64 {
            self.entries.remove(0);
        }
        self.cursor = self.entries.len() - 1;
    }

    pub fn go_back(&mut self) -> bool {
        if self.can_go_back() {
            self.cursor -= 1;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self) -> bool {
        if self.can_go_forward() {
            self.cursor += 1;
            true
        } else {
            false
        }
    }
}

/// Status of the `Settings -> About -> Check for updates` Minisign verification flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        version: String,
    },
    Available {
        version: String,
        url: String,
        staged_ready: bool,
    },
    OfflineVerified {
        version: String,
    },
    Error(String),
}

/// Listen Together E2E (`AES-256-GCM`) popover state in TopBar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListenTogetherState {
    pub popover_open: bool,
    pub room_code: Option<String>,
    pub peers_connected: u8,
    pub join_code_input: String,
    pub ws_connected: bool,
}

#[cfg(unix)]
extern "C" {
    fn gethostname(name: *mut std::ffi::c_char, len: usize) -> i32;
}

/// Discovers the real OS hostname without spawning any external subprocess (`hostname.exe` is never run).
pub fn discover_os_hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: `buf` is a valid 256-byte mutable buffer passed with its exact capacity.
        let rc = unsafe { gethostname(buf.as_mut_ptr().cast::<std::ffi::c_char>(), buf.len()) };
        if rc == 0 {
            let len = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
            let raw = String::from_utf8_lossy(&buf[..len]).trim().to_owned();
            if !raw.is_empty() {
                return sanitize_hostname(&raw);
            }
        }
        if let Ok(etc) = std::fs::read_to_string("/etc/hostname") {
            let trimmed = etc.trim();
            if !trimmed.is_empty() {
                return sanitize_hostname(trimmed);
            }
        }
    }

    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return sanitize_hostname(trimmed);
            }
        }
    }
    "Desktop".into()
}

fn sanitize_hostname(raw: &str) -> String {
    let short = raw.split('.').next().unwrap_or(raw).trim();
    let cleaned: String = short
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    if cleaned.is_empty() {
        "Desktop".into()
    } else {
        cleaned
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
}

/// Detects the OS UI language (`"en"` when the system locale starts with English, otherwise `"fr"`).
pub fn detect_os_language() -> String {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 85];
        // SAFETY: `buf` is a writable UTF-16 buffer of length 85 (`LOCALE_NAME_MAX_LENGTH`).
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let slice_len = (len as usize).min(buf.len()).saturating_sub(1);
            let locale = String::from_utf16_lossy(&buf[..slice_len]).to_ascii_lowercase();
            if locale.starts_with("en") {
                return "en".to_owned();
            }
            return "fr".to_owned();
        }
    }

    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let lower = val.trim().to_ascii_lowercase();
                if lower.is_empty()
                    || lower == "c"
                    || lower.starts_with("c.")
                    || lower == "posix"
                    || lower.starts_with("posix.")
                {
                    continue;
                }
                if lower.starts_with("en") {
                    return "en".to_owned();
                }
                return "fr".to_owned();
            }
        }
    }

    "fr".to_owned()
}

/// Resolves persisted user preference (`"auto"`, `"fr"`, `"en"`) against the detected OS language.
pub fn resolve_effective_language(preference: &str, os_language: &str) -> String {
    match preference.trim().to_ascii_lowercase().as_str() {
        "fr" => "fr".to_owned(),
        "en" => "en".to_owned(),
        _ => {
            if os_language.trim().to_ascii_lowercase().starts_with("en") {
                "en".to_owned()
            } else {
                "fr".to_owned()
            }
        }
    }
}

