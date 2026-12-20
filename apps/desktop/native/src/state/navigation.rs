//! Desktop view routing, Back/Forward navigation history, 7-tab Library filter state, and
//! Settings modal section identifiers.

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

/// Explore sub-sections mapped to `SeaowRuntime::browse("explore" | "new" | "charts", lang)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExploreSection {
    #[default]
    Explore,
    NewReleases,
    Charts,
}

impl ExploreSection {
    pub const ALL: [Self; 3] = [Self::Explore, Self::NewReleases, Self::Charts];

    pub const fn api_slug(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::NewReleases => "new",
            Self::Charts => "charts",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Explore => "Explore",
            Self::NewReleases => "New Releases",
            Self::Charts => "Charts",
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Playlists => "Playlists",
            Self::Albums => "Albums",
            Self::Songs => "Songs",
            Self::Artists => "Artists",
            Self::Podcasts => "Podcasts",
            Self::Downloaded => "Downloaded",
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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Sound => "Sound",
            Self::Connections => "Connections",
            Self::WindowAndSystem => "Window & System",
            Self::Offline => "Offline",
            Self::About => "About",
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
