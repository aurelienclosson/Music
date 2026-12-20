//! Unified reactive Desktop state (`AppState`), `SeaowRuntime` ownership, `TasteEngine` Smart
//! Flow orchestration, and core deterministic state reducer.

pub mod actions;
pub mod catalog_reducers;
pub mod library;
pub mod message;
pub mod navigation;
pub mod os_runtime;
pub mod player;
pub mod settings_reducers;

use std::sync::Arc;
use std::time::Instant;

use seaowcore::audio::BANDS;
use seaowcore::auth::AuthSnapshot;
use seaowcore::runtime::SeaowRuntime;
use seaowcore::sync::lastfm;
use seaowcore::taste::TasteSignalKind;

use crate::audio::NativeAudioEngine;
use crate::catalog::{now_unix_secs, open_seaow_runtime};
use crate::network::{compute_initials, NativeNetworkRuntime};
use crate::platform::autostart::StartupArgs;
use crate::storage::{DesktopSettings, StorageBanner};
use crate::theme::{
    adaptive_stage_palette, AdaptiveStagePalette, CoverPaletteSamples, DesignTokens, ResolvedTheme,
    ThemePreference,
};
use crate::ui::artwork::ArtworkCache;
use crate::ui::i18n::{UiLang, UiStrings};

use library::{LibraryState, OnboardingState, OverlayModal};
pub use message::Message;
use navigation::{
    detect_os_language, resolve_effective_language, LibraryFilterTab, NavigationHistory,
    SettingsSection, ViewRoute,
};
pub use navigation::{discover_os_hostname, ListenTogetherState, UpdateStatus};
use os_runtime::OsShellRuntime;
use player::{DensityMode, PlayerState};

pub const SIDEBAR_COMPACT_WIDTH: u16 = 72;
pub const SIDEBAR_DEFAULT_WIDTH: u16 = 244;
pub const SIDEBAR_MIN_EXPANDED: u16 = 188;
pub const SIDEBAR_MAX_WIDTH: u16 = 360;
pub const RIGHT_DOCK_WIDTH: f32 = 340.0;

/// Complete reactive state of the native single-process Desktop application.
pub struct AppState {
    pub banner: StorageBanner,
    pub runtime: Arc<SeaowRuntime>,
    pub auth: AuthSnapshot,
    pub settings: DesktopSettings,
    pub theme_pref: ThemePreference,
    pub system_prefers_dark: bool,
    pub density: DensityMode,
    pub os_language: String,
    pub language: String,
    pub sidebar_width: u16,
    pub sidebar_compact: bool,
    pub sidebar_resizing: bool,
    pub nav: NavigationHistory,
    pub library_tab: LibraryFilterTab,
    pub hovered_card: Option<String>,
    pub hovered_row: Option<String>,
    pub search_query: String,
    pub search_focused: bool,
    pub search_debounce_seq: u64,
    pub listen_together: ListenTogetherState,
    pub settings_modal: Option<SettingsSection>,
    pub overlay: Option<OverlayModal>,
    pub onboarding: OnboardingState,
    pub update_status: UpdateStatus,
    pub settings_ui: settings_reducers::SettingsUiState,
    pub account_initials: String,
    pub window_maximized: bool,
    pub last_scrobble_digest: Option<String>,
    pub library: LibraryState,
    pub artwork: ArtworkCache,
    pub player: PlayerState,
    pub audio_engine: NativeAudioEngine,
    pub network: NativeNetworkRuntime,
    pub os_runtime: OsShellRuntime,
    pub(crate) last_tick: Option<Instant>,
}

impl AppState {
    /// Initializes `AppState` with default startup flags (used by headless unit tests).
    #[cfg(test)]
    pub fn new(banner: StorageBanner, headless_audio: bool) -> Self {
        Self::new_with_startup(banner, headless_audio, StartupArgs::default())
    }

    /// Initializes `AppState` backed by real `Arc<SeaowRuntime>` opened at `banner.local_dir`
    /// and `banner.config_dir` (migrating v1.0.x `identity.json` / `master.key` / `.seao` vaults).
    pub fn new_with_startup(
        banner: StorageBanner,
        headless_audio: bool,
        startup_args: StartupArgs,
    ) -> Self {
        let _ = banner.ensure_directories();
        let mut settings = banner.load_settings();
        if settings.audio.bands.is_empty() {
            settings.audio.bands = vec![0.0; BANDS.len()];
        }
        let theme_pref = ThemePreference::parse(&settings.theme_mode);
        let density = DensityMode::parse(&settings.density);
        let os_language = detect_os_language();
        let language = resolve_effective_language(&settings.language, &os_language);
        let sidebar_width = settings
            .sidebar_width
            .clamp(SIDEBAR_COMPACT_WIDTH, SIDEBAR_MAX_WIDTH);
        let sidebar_compact = sidebar_width <= 96;

        let runtime = open_seaow_runtime(&banner).unwrap_or_else(|err| {
            log::error!("Failed to open primary SeaowRuntime ({err}); using fallback dir");
            let fb = std::env::temp_dir().join("seaow_runtime_fallback");
            SeaowRuntime::open(fb.join("local"), fb.join("config"))
                .expect("fallback SeaowRuntime open")
        });
        let auth = runtime.auth_snapshot();
        let account_initials = compute_initials(&auth.full_name);

        let audio_engine = if headless_audio {
            NativeAudioEngine::new_simulated(settings.audio.clone())
        } else {
            NativeAudioEngine::new(
                Some(&banner.bin_dir()),
                settings.audio.clone(),
                Some(Arc::clone(&runtime)),
            )
        };

        let raw_hostname = discover_os_hostname();
        let network = NativeNetworkRuntime::new(&banner, &raw_hostname);
        let verified_shadow = Self::detect_verified_shadow_binary(&banner);
        let os_runtime = OsShellRuntime::new(
            banner.channel,
            startup_args,
            verified_shadow,
            headless_audio,
        );

        let mut state = Self {
            banner,
            runtime,
            auth,
            settings: settings.clone(),
            theme_pref,
            system_prefers_dark: true,
            density,
            os_language,
            language,
            sidebar_width,
            sidebar_compact,
            sidebar_resizing: false,
            nav: NavigationHistory::default(),
            library_tab: LibraryFilterTab::Playlists,
            hovered_card: None,
            hovered_row: None,
            search_query: String::new(),
            search_focused: false,
            search_debounce_seq: 0,
            listen_together: ListenTogetherState::default(),
            settings_modal: None,
            overlay: None,
            onboarding: OnboardingState {
                ..OnboardingState::default()
            },
            update_status: UpdateStatus::Idle,
            settings_ui: settings_reducers::SettingsUiState::default(),
            account_initials,
            window_maximized: false,
            last_scrobble_digest: None,
            library: LibraryState::default(),
            artwork: ArtworkCache::default(),
            player: PlayerState::new(Vec::new(), settings.volume, settings.muted),
            audio_engine,
            network,
            os_runtime,
            last_tick: None,
        };
        state.refresh_offline_state();
        state.refresh_for_you_now();
        state.sync_os_presence_and_media();
        state
    }

    pub fn is_signed_in(&self) -> bool {
        self.auth.signed_in
    }

    pub fn ui_lang(&self) -> UiLang {
        UiLang::parse(&self.language)
    }

    pub fn tr(&self) -> &'static UiStrings {
        self.ui_lang().strings()
    }

    pub fn resolved_theme(&self) -> ResolvedTheme {
        self.theme_pref.resolve(self.system_prefers_dark)
    }

    pub fn tokens(&self) -> &'static DesignTokens {
        self.resolved_theme().tokens()
    }

    /// Computes the live WCAG AA adaptive stage palette for the currently playing track's real
    /// decoded 4-zone artwork (falling back cleanly to its deterministic hue palette while loading).
    pub fn current_stage_palette(&self) -> AdaptiveStagePalette {
        let samples = self
            .player
            .current_track()
            .map(|t| self.artwork.palette_for(t.cover_url.as_deref(), t.cover_samples()))
            .unwrap_or_else(|| CoverPaletteSamples::from_hue(28));
        adaptive_stage_palette(samples, self.resolved_theme())
    }

    pub fn effective_sidebar_width(&self) -> u16 {
        if self.sidebar_compact {
            SIDEBAR_COMPACT_WIDTH
        } else {
            self.sidebar_width
                .clamp(SIDEBAR_MIN_EXPANDED, SIDEBAR_MAX_WIDTH)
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
            if lastfm::validate_params(&params).is_ok() {
                self.last_scrobble_digest = Some(format!("{}:{}", entry.artist, entry.title));
            }
        }
    }

    /// Pure deterministic state reducer testable completely without a windowing backend.
    pub fn apply(&mut self, message: Message) {
        if self.apply_settings_ui_message(&message) || self.apply_platform_or_settings_message(&message)
        {
            return;
        }
        match message {
            Message::Navigate(route) => {
                self.player.expanded_sanctuary = false;
                self.listen_together.popover_open = false;
                self.overlay = None;
                self.hovered_card = None;
                self.hovered_row = None;
                self.nav.push(route);
            }
            Message::NavigateBack => {
                self.player.expanded_sanctuary = false;
                self.overlay = None;
                self.hovered_card = None;
                self.hovered_row = None;
                self.nav.go_back();
            }
            Message::NavigateForward => {
                self.player.expanded_sanctuary = false;
                self.overlay = None;
                self.hovered_card = None;
                self.hovered_row = None;
                self.nav.go_forward();
            }
            Message::SelectHomeMood(mood) => self.library.home_mood = mood,
            Message::SelectHeroSlide(idx) => self.library.hero_slide = idx,
            Message::SelectExploreSection(section) => self.library.explore_section = section,
            Message::SelectLibraryTab(tab) => {
                self.library_tab = tab;
                self.hovered_card = None;
                self.hovered_row = None;
            }
            Message::CardEnter(id) => self.hovered_card = Some(id),
            Message::CardExit(id) => {
                if self.hovered_card.as_deref() == Some(id.as_str()) {
                    self.hovered_card = None;
                }
            }
            Message::RowEnter(id) => self.hovered_row = Some(id),
            Message::RowExit(id) => {
                if self.hovered_row.as_deref() == Some(id.as_str()) {
                    self.hovered_row = None;
                }
            }
            Message::ToggleSidebarCollapse => {
                self.sidebar_compact = !self.sidebar_compact;
                if !self.sidebar_compact && self.sidebar_width < SIDEBAR_MIN_EXPANDED {
                    self.sidebar_width = SIDEBAR_DEFAULT_WIDTH;
                }
                self.persist_settings();
            }
            Message::SidebarResizeStart => self.sidebar_resizing = true,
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
                self.search_debounce_seq = self.search_debounce_seq.saturating_add(1);
                self.player.expanded_sanctuary = false;
                if q.trim().is_empty() {
                    self.library.search_suggestions.clear();
                    if matches!(self.nav.current(), ViewRoute::Search(_)) {
                        self.nav.push(ViewRoute::Home);
                    }
                } else {
                    self.nav.push(ViewRoute::Search(q));
                }
            }
            Message::ApplySearchSuggestion(s) => {
                self.search_query = s.clone();
                self.search_debounce_seq = self.search_debounce_seq.saturating_add(1);
                self.library.search_suggestions.clear();
                self.nav.push(ViewRoute::Search(s));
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
                self.overlay = None;
            }
            Message::ClearSearch => {
                self.search_query.clear();
                self.search_focused = false;
                self.library.search_suggestions.clear();
                if matches!(self.nav.current(), ViewRoute::Search(_)) {
                    self.nav.push(ViewRoute::Home);
                }
            }
            Message::ToggleListenTogetherPopover => {
                self.listen_together.popover_open = !self.listen_together.popover_open;
            }
            Message::OpenSettings(section) => {
                self.listen_together.popover_open = false;
                self.overlay = None;
                self.settings_modal = Some(section);
            }
            Message::SelectSettingsSection(section) => self.settings_modal = Some(section),
            Message::CloseSettings => self.settings_modal = None,
            Message::WindowToggleMaximize => self.window_maximized = !self.window_maximized,
            Message::WindowMinimize | Message::WindowClose | Message::WindowDragStart => {}
            Message::TogglePlayPause => {
                if self.player.current_track().is_none() {
                    return;
                }
                self.player.playing = !self.player.playing;
                self.audio_engine.set_playing(self.player.playing);
                if self.player.playing {
                    self.sync_scrobble_signature();
                }
                self.sync_os_presence_and_media();
            }
            Message::NextTrack => {
                self.record_track_transition_signal(false);
                if self.player.shuffle || self.player.consecutive_fast_skips >= 2 {
                    self.smart_rerank_upcoming_queue();
                }
                if self.player.advance_next(false) {
                    self.prepare_active_track_playback();
                }
            }
            Message::PrevTrack => {
                if self.player.position_secs > 3.5 {
                    if let Some(cur) = self.player.current_track().cloned() {
                        let listened = self.player.accumulated_listen_secs.round() as u32;
                        self.record_taste_signal(TasteSignalKind::Replayed, &cur, Some(listened));
                    }
                    self.player.position_secs = 0.0;
                    self.audio_engine.seek(0.0);
                    self.sync_os_presence_and_media();
                } else if self.player.advance_prev() {
                    self.prepare_active_track_playback();
                }
            }
            Message::PlayTrackById(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.record_track_transition_signal(false);
                    self.player.play_track(track);
                    self.prepare_active_track_playback();
                }
            }
            Message::PlayTrackList(tracks, idx) => {
                if !tracks.is_empty() {
                    self.record_track_transition_signal(false);
                    for t in &tracks {
                        self.library.index_track(t.clone());
                    }
                    self.player.replace_queue(tracks, idx);
                    self.prepare_active_track_playback();
                }
            }
            Message::PlayTrackFromSearch(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.record_taste_signal(TasteSignalKind::ManualSearchPick, &track, None);
                    self.player.consecutive_fast_skips = 0;
                    self.player.play_track(track);
                    self.prepare_active_track_playback();
                }
            }
            Message::PlayCollectionById(id) => {
                if let Some(col) = self.library.find_collection(&id) {
                    if !col.tracks.is_empty() {
                        self.player.replace_queue(col.tracks, 0);
                        if self.player.shuffle {
                            self.smart_rerank_upcoming_queue();
                        }
                        self.prepare_active_track_playback();
                    }
                }
            }
            Message::PlayCollectionShuffled(id) => {
                if let Some(col) = self.library.find_collection(&id) {
                    if !col.tracks.is_empty() {
                        self.player.shuffle = true;
                        self.player.replace_queue(col.tracks, 0);
                        self.smart_rerank_upcoming_queue();
                        self.prepare_active_track_playback();
                    }
                }
            }
            Message::PlayNextInQueue(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.player.insert_play_next(track);
                }
                self.overlay = None;
            }
            Message::AddTrackToQueue(id) => {
                if let Some(track) = self.find_playable_track(&id) {
                    self.player.append_to_queue(track);
                }
                self.overlay = None;
            }
            Message::SeekTo(secs) => {
                let max = self
                    .player
                    .current_track()
                    .map(|t| f64::from(t.duration_secs.max(1)))
                    .unwrap_or(0.0);
                let clamped = secs.clamp(0.0, max.max(secs.max(0.0)));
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
                if self.player.shuffle {
                    self.smart_rerank_upcoming_queue();
                }
            }
            Message::CycleRepeat => self.player.repeat = self.player.repeat.cycle(),
            Message::RemoveQueueIndex(idx) => self.player.remove_queue_index(idx),
            Message::ClearUpcomingQueue => self.player.clear_upcoming(),
            Message::ToggleDockTab(tab) => self.player.toggle_dock_tab(tab),
            Message::SelectDesktopTab(tab) => self.player.active_tab = tab,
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
            Message::SetLanguage(pref) => {
                let norm = match pref.trim().to_ascii_lowercase().as_str() {
                    "fr" => "fr",
                    "en" => "en",
                    _ => "auto",
                };
                self.settings.language = norm.to_owned();
                self.language = resolve_effective_language(norm, &self.os_language);
                self.persist_settings();
            }
            Message::EscapePressed => {
                if self.overlay.is_some() {
                    self.overlay = None;
                } else if self.os_runtime.window_modes.mode.is_mini() {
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
            other => self.apply_domain_message(other),
        }
    }

    pub(crate) fn prepare_active_track_playback(&mut self) {
        self.player.bump_playback_epoch(now_unix_secs());
        if let Some(t) = self.player.current_track() {
            if let Some(ref url) = t.stream_url {
                self.audio_engine
                    .load_track(Some(url), f64::from(t.duration_secs));
                self.audio_engine.set_playing(self.player.playing);
            } else {
                self.audio_engine
                    .load_track(None, f64::from(t.duration_secs));
                self.audio_engine.set_playing(self.player.playing);
            }
        }
        self.sync_scrobble_signature();
        self.sync_video_surface_binding();
        self.sync_os_presence_and_media();
    }

    pub(crate) fn find_playable_track(&self, id: &str) -> Option<player::TrackItem> {
        self.library
            .find_track(id)
            .or_else(|| self.player.queue.iter().find(|t| t.id == id).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::entry_to_track;
    use crate::state::player::DesktopPlayerTab;
    use crate::storage::ReleaseChannel;
    use seaowcore::catalog::model::{Entry, Kind};

    fn test_state(tag: &str) -> AppState {
        let root = std::env::temp_dir().join(format!("seaow_state_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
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
    fn fresh_library_contains_zero_hardcoded_mock_tracks_or_collections() {
        let state = test_state("zero_mock");
        assert!(state.library.home_shelves.is_empty());
        assert!(state.library.playlists.is_empty());
        assert!(state.library.albums.is_empty());
        assert!(state.library.track_index.is_empty());
        assert!(state.player.queue.is_empty());
        assert_eq!(state.account_initials, "");
    }

    #[test]
    fn silver_track_cover_triggers_dark_ink_stage_palette_in_nocturne() {
        let mut state = test_state("silver_wcag");
        let mut track = entry_to_track(&Entry {
            kind: Kind::Track,
            id: "vid_silver_wcag".into(),
            title: "Bright Cover Check".into(),
            artist: "Test Artist".into(),
            album: "Test Album".into(),
            duration: 180,
            ..Default::default()
        });
        track.cover_override = Some(CoverPaletteSamples::uniform([205, 208, 212]));
        state.library.index_track(track);
        state.apply(Message::SetThemePreference(ThemePreference::Nocturne));
        state.apply(Message::PlayTrackById("vid_silver_wcag".into()));
        let stage = state.current_stage_palette();
        assert!(
            stage.uses_dark_ink,
            "playing bright silver cover track must adapt Sanctuary stage to dark ink"
        );
    }

    #[test]
    fn smart_flow_taste_engine_pivots_queue_away_from_fast_skipped_artist() {
        let mut state = test_state("taste_pivot");
        let make = |id: &str, artist: &str| {
            entry_to_track(&Entry {
                kind: Kind::Track,
                id: id.into(),
                title: format!("Song {id}"),
                artist: artist.into(),
                duration: 210,
                ..Default::default()
            })
        };
        let t_a1 = make("vid_a1", "Skipped Band");
        let t_a2 = make("vid_a2", "Skipped Band");
        let t_a3 = make("vid_a3", "Skipped Band");
        let t_b1 = make("vid_b1", "Favorite Artist");
        state.record_taste_signal(TasteSignalKind::Completed, &t_b1, Some(210));
        state.record_taste_signal(TasteSignalKind::Liked, &t_b1, Some(210));

        state.player.replace_queue(vec![t_a1, t_a2, t_a3, t_b1], 0);
        state.player.accumulated_listen_secs = 3.0;
        state.apply(Message::NextTrack);
        state.player.accumulated_listen_secs = 4.0;
        state.apply(Message::NextTrack);

        assert!(state.player.consecutive_fast_skips >= 2);
        let cur = state.player.current_track().expect("queue should still have tracks");
        assert_eq!(
            cur.artist, "Favorite Artist",
            "2 consecutive fast skips must immediately pivot upcoming queue away from skipped artist"
        );
    }
}
