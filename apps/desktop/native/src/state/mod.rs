//! Unified reactive Desktop state (`AppState`), message dispatch (`Message`), OS hostname
//! discovery, Last.fm signature integration (`seaowcore::sync::lastfm`), Discord Rich Presence
//! state, and Listen Together E2E room state.

pub mod library;
pub mod navigation;
pub mod os_runtime;
pub mod player;

use std::time::Instant;

use seaowcore::audio::BANDS;
use seaowcore::sync::lastfm;

use crate::audio::NativeAudioEngine;
use crate::catalog::NativeCatalogRuntime;
use crate::network::NativeNetworkRuntime;
use crate::platform::autostart::StartupArgs;
use crate::storage::{DesktopSettings, StorageBanner};
use crate::theme::{
    adaptive_stage_palette, AdaptiveStagePalette, CoverPaletteSamples, DesignTokens, ResolvedTheme,
    ThemePreference,
};
use crate::updater::RemoteUpdateOutcome;

use library::LibraryState;
use navigation::{LibraryFilterTab, NavigationHistory, SettingsSection, ViewRoute};
pub use navigation::{discover_os_hostname, ListenTogetherState, UpdateStatus};
use os_runtime::OsShellRuntime;
use player::{DensityMode, DesktopPlayerTab, PlayerState, SanctuaryMediaMode};

pub const SIDEBAR_COMPACT_WIDTH: u16 = 72;
pub const SIDEBAR_DEFAULT_WIDTH: u16 = 244;
pub const SIDEBAR_MIN_EXPANDED: u16 = 188;
pub const SIDEBAR_MAX_WIDTH: u16 = 360;
pub const RIGHT_DOCK_WIDTH: f32 = 340.0;

/// All UI and background events processed by the single-process native Desktop runtime.
#[derive(Debug, Clone)]
pub enum Message {
    Navigate(ViewRoute),
    NavigateBack,
    NavigateForward,
    SelectLibraryTab(LibraryFilterTab),
    ToggleSidebarCollapse,
    SidebarResizeStart,
    SidebarResizeDrag(f32),
    SidebarResizeEnd,
    SearchInputChanged(String),
    SubmitSearch,
    FocusSearchShortcut,
    ClearSearch,
    ToggleListenTogetherPopover,
    StartListenTogetherRoom,
    JoinListenTogetherInputChanged(String),
    JoinListenTogetherRoom,
    LeaveListenTogetherRoom,
    SelectConnectOutput(Option<String>),
    SignOutAccount,
    OpenSettings(SettingsSection),
    SelectSettingsSection(SettingsSection),
    CloseSettings,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    WindowDragStart,
    ToggleMiniPlayer,
    ToggleMiniAlwaysOnTop,
    ToggleFloatingVideoStage,
    BindNativeWindowHandle(u64),
    RestoreFromTray,
    QuitApplication,
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    PlayTrackById(String),
    PlayCollectionById(String),
    SeekTo(f64),
    VolumeChanged(u8),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    ToggleLike(String),
    TogglePlaylistSave(String),
    ToggleOfflineDownload(String),
    RemoveQueueIndex(usize),
    ToggleDockTab(DesktopPlayerTab),
    SelectDesktopTab(DesktopPlayerTab),
    ToggleExpandedSanctuary,
    SetExpandedSanctuary(bool),
    SelectSanctuaryMediaMode(SanctuaryMediaMode),
    SanctuaryPointerMoved(f32, f32),
    SanctuaryPointerLeft,
    SetThemePreference(ThemePreference),
    SetDensity(DensityMode),
    SetAudioQuality(String),
    ToggleLoudnessNormalize(bool),
    ToggleCrossfade(bool),
    SetCrossfadeSeconds(u32),
    SetEqBandGain(usize, f64),
    ResetEqualizer,
    ToggleDiscordPresence(bool),
    ToggleLastFmScrobbling(bool),
    LastFmUsernameChanged(String),
    ToggleCloseToTray(bool),
    ToggleLaunchAtStartup(bool),
    PurgeOfflineCache,
    CheckForUpdates,
    UpdateOutcomeResolved(RemoteUpdateOutcome),
    EscapePressed,
    AnimationTick(Instant),
}

/// Complete reactive state of the native single-process Desktop application.
pub struct AppState {
    pub banner: StorageBanner,
    pub settings: DesktopSettings,
    pub theme_pref: ThemePreference,
    pub system_prefers_dark: bool,
    pub density: DensityMode,
    pub sidebar_width: u16,
    pub sidebar_compact: bool,
    pub sidebar_resizing: bool,
    pub nav: NavigationHistory,
    pub library_tab: LibraryFilterTab,
    pub search_query: String,
    pub search_focused: bool,
    pub listen_together: ListenTogetherState,
    pub settings_modal: Option<SettingsSection>,
    pub update_status: UpdateStatus,
    pub os_hostname: String,
    pub account_initials: String,
    pub window_maximized: bool,
    pub last_scrobble_digest: Option<String>,
    pub library: LibraryState,
    pub player: PlayerState,
    pub audio_engine: NativeAudioEngine,
    pub catalog_runtime: NativeCatalogRuntime,
    pub network: NativeNetworkRuntime,
    pub os_runtime: OsShellRuntime,
    last_tick: Option<Instant>,
}

impl AppState {
    /// Initializes `AppState` with default startup flags (used by headless unit tests).
    #[cfg(test)]
    pub fn new(banner: StorageBanner, headless_audio: bool) -> Self {
        Self::new_with_startup(banner, headless_audio, StartupArgs::default())
    }

    /// Initializes `AppState` from a resolved `StorageBanner`, CLI `StartupArgs`, and `OsShellRuntime`.
    pub fn new_with_startup(
        banner: StorageBanner,
        headless_audio: bool,
        startup_args: StartupArgs,
    ) -> Self {
        let mut settings = banner.load_settings();
        if settings.audio.bands.is_empty() {
            settings.audio.bands = vec![0.0; BANDS.len()];
        }
        let theme_pref = ThemePreference::parse(&settings.theme_mode);
        let density = DensityMode::parse(&settings.density);
        let sidebar_width = settings.sidebar_width.clamp(SIDEBAR_COMPACT_WIDTH, SIDEBAR_MAX_WIDTH);
        let sidebar_compact = sidebar_width <= 96;

        let mut library = LibraryState::default();
        let mut catalog_runtime = NativeCatalogRuntime::new(banner.offline_dir());
        catalog_runtime.hydrate_cached_session(
            &banner.cache_dir(),
            settings.audio.quality_level(),
            &mut library,
        );
        let initial_queue = library.on_rotation.clone();
        let player = PlayerState::new(initial_queue, settings.volume, settings.muted);

        let audio_engine = if headless_audio {
            NativeAudioEngine::new_simulated(settings.audio.clone())
        } else {
            NativeAudioEngine::new(Some(&banner.bin_dir()), settings.audio.clone())
        };
        let raw_hostname = discover_os_hostname();
        let network = NativeNetworkRuntime::new(&banner, &raw_hostname);
        let os_hostname = network.local_device_name().to_owned();
        let account_initials = network.account_initials();
        let verified_shadow = Self::detect_verified_shadow_binary(&banner);
        let os_runtime = OsShellRuntime::new(
            banner.channel,
            startup_args,
            verified_shadow,
            headless_audio,
        );

        let mut state = Self {
            banner,
            settings,
            theme_pref,
            system_prefers_dark: true,
            density,
            sidebar_width,
            sidebar_compact,
            sidebar_resizing: false,
            nav: NavigationHistory::default(),
            library_tab: LibraryFilterTab::All,
            search_query: String::new(),
            search_focused: false,
            listen_together: ListenTogetherState::default(),
            settings_modal: None,
            update_status: UpdateStatus::Idle,
            os_hostname,
            account_initials,
            window_maximized: false,
            last_scrobble_digest: None,
            library,
            player,
            audio_engine,
            catalog_runtime,
            network,
            os_runtime,
            last_tick: None,
        };
        state.hydrate_staged_account_bootstrap();
        state.sync_os_presence_and_media();
        state
    }

    pub fn resolved_theme(&self) -> ResolvedTheme {
        self.theme_pref.resolve(self.system_prefers_dark)
    }

    pub fn tokens(&self) -> &'static DesignTokens {
        self.resolved_theme().tokens()
    }

    /// Computes the live WCAG AA adaptive stage palette for the currently playing track's cover.
    pub fn current_stage_palette(&self) -> AdaptiveStagePalette {
        let samples = self
            .player
            .current_track()
            .map(|t| t.cover_samples())
            .unwrap_or_else(|| CoverPaletteSamples::from_hue(346));
        adaptive_stage_palette(samples, self.resolved_theme())
    }

    pub fn effective_sidebar_width(&self) -> u16 {
        if self.sidebar_compact {
            SIDEBAR_COMPACT_WIDTH
        } else {
            self.sidebar_width.clamp(SIDEBAR_MIN_EXPANDED, SIDEBAR_MAX_WIDTH)
        }
    }

    pub fn needs_high_rate_animation(&self) -> bool {
        self.player.playing
            || self.player.expanded_sanctuary
            || self.os_runtime.window_modes.mode.is_mini()
    }

    pub(crate) fn persist_settings(&mut self) {
        self.settings.theme_mode = self.theme_pref.as_str().into();
        self.settings.density = self.density.as_str().into();
        self.settings.sidebar_width = self.effective_sidebar_width();
        self.settings.volume = self.player.volume;
        self.settings.muted = self.player.muted;
        let _ = self.banner.save_settings(&self.settings);
    }

    pub(crate) fn sync_scrobble_signature(&mut self) {
        if !self.settings.lastfm_scrobbling {
            return;
        }
        if let Some(track) = self.player.current_track() {
            let entry = track.to_catalog_entry();
            let mut params = std::collections::HashMap::new();
            params.insert("method".into(), "track.updateNowPlaying".into());
            params.insert("artist".into(), entry.artist.clone());
            params.insert("track".into(), entry.title.clone());
            // Validate parameter allowlist locally via `seaowcore::sync::lastfm` without user API keys.
            if lastfm::validate_params(&params).is_ok() {
                self.last_scrobble_digest = Some(format!("{}:{}", entry.artist, entry.title));
            }
        }
    }

    /// Pure deterministic state reducer testable completely without a windowing backend.
    pub fn apply(&mut self, message: Message) {
        if self.apply_platform_or_settings_message(&message) {
            return;
        }
        match message {
            Message::Navigate(route) => {
                self.player.expanded_sanctuary = false;
                self.listen_together.popover_open = false;
                self.nav.push(route);
            }
            Message::NavigateBack => {
                self.player.expanded_sanctuary = false;
                self.nav.go_back();
            }
            Message::NavigateForward => {
                self.player.expanded_sanctuary = false;
                self.nav.go_forward();
            }
            Message::SelectLibraryTab(tab) => {
                self.library_tab = tab;
            }
            Message::ToggleSidebarCollapse => {
                self.sidebar_compact = !self.sidebar_compact;
                if !self.sidebar_compact && self.sidebar_width < SIDEBAR_MIN_EXPANDED {
                    self.sidebar_width = SIDEBAR_DEFAULT_WIDTH;
                }
                self.persist_settings();
            }
            Message::SidebarResizeStart => {
                self.sidebar_resizing = true;
            }
            Message::SidebarResizeDrag(cursor_x) => {
                if self.sidebar_resizing {
                    if cursor_x < 112.0 {
                        self.sidebar_compact = true;
                    } else {
                        self.sidebar_compact = false;
                        self.sidebar_width = (cursor_x.round() as u16)
                            .clamp(SIDEBAR_MIN_EXPANDED, SIDEBAR_MAX_WIDTH);
                    }
                }
            }
            Message::SidebarResizeEnd => {
                if self.sidebar_resizing {
                    self.sidebar_resizing = false;
                    self.persist_settings();
                }
            }
            Message::SearchInputChanged(q) => {
                self.search_query = q.clone();
                self.player.expanded_sanctuary = false;
                if q.trim().is_empty() {
                    if matches!(self.nav.current(), ViewRoute::Search(_)) {
                        self.nav.push(ViewRoute::Home);
                    }
                } else {
                    self.nav.push(ViewRoute::Search(q));
                }
            }
            Message::SubmitSearch => {
                let q = self.search_query.trim().to_owned();
                if !q.is_empty() {
                    self.player.expanded_sanctuary = false;
                    self.nav.push(ViewRoute::Search(q));
                }
            }
            Message::FocusSearchShortcut => {
                self.search_focused = true;
                self.settings_modal = None;
                self.listen_together.popover_open = false;
            }
            Message::ClearSearch => {
                self.search_query.clear();
                self.search_focused = false;
                if matches!(self.nav.current(), ViewRoute::Search(_)) {
                    self.nav.push(ViewRoute::Home);
                }
            }
            Message::ToggleListenTogetherPopover => {
                self.listen_together.popover_open = !self.listen_together.popover_open;
            }
            Message::OpenSettings(section) => {
                self.listen_together.popover_open = false;
                self.settings_modal = Some(section);
            }
            Message::SelectSettingsSection(section) => {
                self.settings_modal = Some(section);
            }
            Message::CloseSettings => {
                self.settings_modal = None;
            }
            Message::WindowToggleMaximize => {
                self.window_maximized = !self.window_maximized;
            }
            Message::WindowMinimize | Message::WindowClose | Message::WindowDragStart => {}
            Message::TogglePlayPause => {
                self.player.playing = !self.player.playing;
                self.audio_engine.set_playing(self.player.playing);
                if self.player.playing {
                    self.sync_scrobble_signature();
                }
                self.sync_os_presence_and_media();
            }
            Message::NextTrack => {
                if self.player.advance_next(false) {
                    if let Some(t) = self.player.current_track() {
                        self.audio_engine
                            .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                        self.audio_engine.set_playing(self.player.playing);
                    }
                    self.sync_scrobble_signature();
                    self.sync_video_surface_binding();
                    self.sync_os_presence_and_media();
                }
            }
            Message::PrevTrack => {
                if self.player.advance_prev() {
                    if let Some(t) = self.player.current_track() {
                        self.audio_engine
                            .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                        self.audio_engine.set_playing(self.player.playing);
                    }
                    self.sync_video_surface_binding();
                    self.sync_os_presence_and_media();
                }
            }
            Message::PlayTrackById(id) => {
                if let Some(track) = self.library.find_track(&id) {
                    let dur = f64::from(track.duration_secs);
                    let url = track.stream_url.clone();
                    self.player.play_track(track);
                    self.audio_engine.load_track(url.as_deref(), dur);
                    self.audio_engine.set_playing(true);
                    self.sync_scrobble_signature();
                    self.sync_video_surface_binding();
                    self.sync_os_presence_and_media();
                }
            }
            Message::PlayCollectionById(id) => {
                if let Some(col) = self.library.find_collection(&id) {
                    if !col.tracks.is_empty() {
                        self.player.replace_queue(col.tracks, 0);
                        if let Some(t) = self.player.current_track() {
                            self.audio_engine
                                .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                            self.audio_engine.set_playing(true);
                        }
                        self.sync_scrobble_signature();
                        self.sync_video_surface_binding();
                        self.sync_os_presence_and_media();
                    }
                }
            }
            Message::SeekTo(secs) => {
                let max = self
                    .player
                    .current_track()
                    .map(|t| f64::from(t.duration_secs))
                    .unwrap_or(0.0);
                let clamped = secs.clamp(0.0, max);
                self.player.position_secs = clamped;
                self.audio_engine.seek(clamped);
                self.sync_os_presence_and_media();
            }
            Message::VolumeChanged(vol) => {
                self.player.volume = vol.min(100);
                if self.player.volume > 0 && self.player.muted {
                    self.player.muted = false;
                }
                self.audio_engine
                    .set_volume(self.player.volume, self.player.muted);
                self.persist_settings();
            }
            Message::ToggleMute => {
                if self.player.muted && self.player.volume == 0 {
                    self.player.volume = 50;
                }
                self.player.muted = !self.player.muted;
                self.audio_engine
                    .set_volume(self.player.volume, self.player.muted);
                self.persist_settings();
            }
            Message::ToggleShuffle => {
                self.player.shuffle = !self.player.shuffle;
            }
            Message::CycleRepeat => {
                self.player.repeat = self.player.repeat.cycle();
            }
            Message::ToggleLike(id) => {
                self.library.toggle_like(&id);
            }
            Message::TogglePlaylistSave(id) => {
                self.library.toggle_playlist_save(&id);
            }
            Message::ToggleOfflineDownload(id) => {
                if self.library.toggle_offline_download(&id) {
                    if self
                        .catalog_runtime
                        .seal_offline_track(&id, b"SEAO_V2_NATIVE_OFFLINE_FRAME", "audio/webm")
                        .is_ok()
                    {
                        let _ = self.catalog_runtime.read_offline_range(&id, 0, 7);
                    }
                } else {
                    self.catalog_runtime.remove_offline_track(&id);
                }
            }
            Message::RemoveQueueIndex(idx) => {
                self.player.remove_queue_index(idx);
            }
            Message::ToggleDockTab(tab) => {
                self.player.toggle_dock_tab(tab);
            }
            Message::SelectDesktopTab(tab) => {
                self.player.active_tab = tab;
            }
            Message::ToggleExpandedSanctuary => {
                self.player.expanded_sanctuary = !self.player.expanded_sanctuary;
                self.listen_together.popover_open = false;
                self.sync_video_surface_binding();
            }
            Message::SetExpandedSanctuary(open) => {
                self.player.expanded_sanctuary = open;
                if !open {
                    self.player.parallax_x = 0.0;
                    self.player.parallax_y = 0.0;
                }
                self.sync_video_surface_binding();
            }
            Message::SelectSanctuaryMediaMode(mode) => {
                if mode == SanctuaryMediaMode::VideoClip {
                    let has_clip = self
                        .player
                        .current_track()
                        .map(|t| t.has_video_clip)
                        .unwrap_or(false);
                    if !has_clip {
                        return;
                    }
                }
                self.player.media_mode = mode;
                self.sync_video_surface_binding();
            }
            Message::SanctuaryPointerMoved(nx, ny) => {
                self.player.parallax_x = nx.clamp(-1.0, 1.0);
                self.player.parallax_y = ny.clamp(-1.0, 1.0);
            }
            Message::SanctuaryPointerLeft => {
                self.player.parallax_x = 0.0;
                self.player.parallax_y = 0.0;
            }
            Message::SetThemePreference(pref) => {
                self.theme_pref = pref;
                self.persist_settings();
            }
            Message::SetDensity(density) => {
                self.density = density;
                self.persist_settings();
            }
            Message::EscapePressed => {
                if self.os_runtime.window_modes.mode.is_mini() {
                    self.apply(Message::ToggleMiniPlayer);
                } else if self.settings_modal.is_some() {
                    self.settings_modal = None;
                } else if self.listen_together.popover_open {
                    self.listen_together.popover_open = false;
                } else if self.player.expanded_sanctuary {
                    self.player.expanded_sanctuary = false;
                    self.sync_video_surface_binding();
                }
            }
            Message::AnimationTick(now) => {
                self.drain_os_media_commands();
                self.drain_network_frames();
                let dt = self
                    .last_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f64())
                    .unwrap_or(1.0 / 120.0)
                    .min(0.1);
                self.last_tick = Some(now);

                if self.player.playing {
                    self.player.wave_phase =
                        (self.player.wave_phase + (dt as f32) * 3.4) % std::f32::consts::TAU;
                    let tick = self.audio_engine.tick(dt);
                    self.player.position_secs = tick.position_secs;
                    if tick.ended && self.player.advance_next(true) {
                        if let Some(t) = self.player.current_track() {
                            self.audio_engine
                                .load_track(t.stream_url.as_deref(), f64::from(t.duration_secs));
                            self.audio_engine.set_playing(true);
                        }
                        self.sync_video_surface_binding();
                        self.sync_os_presence_and_media();
                    }
                } else if self.player.expanded_sanctuary {
                    self.player.wave_phase =
                        (self.player.wave_phase + (dt as f32) * 0.65) % std::f32::consts::TAU;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::ReleaseChannel;

    fn test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("seaow_state_test_{}", std::process::id()));
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        AppState::new(banner, true)
    }

    #[test]
    fn desktop_player_strictly_exposes_only_two_tabs_lyrics_and_queue() {
        assert_eq!(DesktopPlayerTab::ALL.len(), 2);
        assert_eq!(DesktopPlayerTab::ALL[0], DesktopPlayerTab::Lyrics);
        assert_eq!(DesktopPlayerTab::ALL[1], DesktopPlayerTab::Queue);
        for tab in DesktopPlayerTab::ALL {
            assert_ne!(tab.label().to_ascii_lowercase(), "focus");
            assert!(!tab.label().to_ascii_lowercase().contains("sleep"));
        }
    }

    #[test]
    fn os_hostname_discovery_returns_non_empty_clean_hostname() {
        let host = discover_os_hostname();
        assert!(!host.is_empty());
        assert!(host.len() <= 32);
        assert!(!host.chars().any(|c| c.is_control()));
    }

    #[test]
    fn navigation_back_forward_search_and_7_library_tabs_behave_deterministically() {
        let mut state = test_state();
        assert_eq!(LibraryFilterTab::ALL.len(), 7);
        assert_eq!(state.nav.current(), &ViewRoute::Home);

        state.apply(Message::Navigate(ViewRoute::Explore));
        state.apply(Message::Navigate(ViewRoute::Library));
        assert_eq!(state.nav.current(), &ViewRoute::Library);

        state.apply(Message::NavigateBack);
        assert_eq!(state.nav.current(), &ViewRoute::Explore);
        state.apply(Message::NavigateForward);
        assert_eq!(state.nav.current(), &ViewRoute::Library);

        state.apply(Message::FocusSearchShortcut);
        assert!(state.search_focused);
        state.apply(Message::SearchInputChanged("Argent".into()));
        assert_eq!(state.nav.current(), &ViewRoute::Search("Argent".into()));
        assert_eq!(state.library.search_tracks("Argent").len(), 1);
    }

    #[test]
    fn silver_track_cover_triggers_dark_ink_stage_palette_in_nocturne() {
        let mut state = test_state();
        state.apply(Message::SetThemePreference(ThemePreference::Nocturne));
        state.apply(Message::PlayTrackById("trk_silver_02".into()));
        let stage = state.current_stage_palette();
        assert!(
            stage.uses_dark_ink,
            "playing silver cover track must adapt Sanctuary stage to dark ink"
        );
    }
}

