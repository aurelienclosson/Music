//! Central application state (`MusicApp`), persistent `DesktopSettings`, async event ingestion,
//! cover/aura resolution, navigation, and OS integration synchronization.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use engine::auth::AuthSnapshot;
use engine::desktop::storage::{DesktopSettings, ReleaseChannel};
use engine::desktop::updater::DesktopUpdateStatus;
use engine::sync::lastfm_session::LastFmStatus;
use mizu::geometry::{Point, Rect};
use mizu::layout::WidgetId;
use mizu::platform::{detect_system_dark_mode, WakeupHandle};
use mizu::scene::animation::SmoothFloat;
use mizu::scene::{ImageCache, ImageId};
use mizu::theme::{ThemePreset, ThemeTokens};
use mizu::widgets::text_input::TextInputState;

use crate::artwork_blur::CoverPalette;
use crate::audio::AudioController;
use crate::backend_io::{BackendEvent, BackendIo};
use crate::covers::{CoverLoadedEvent, CoverLoader};
use crate::model::{
    ArtistPage, Collection, ExploreTab, HomeMood, LibraryTab, OverlayState, PlayerTab, Route,
    SettingsSection, ShelfItem, Track, UiShelf, WindowMode,
};
use crate::os_bridge::{OsBridge, PlaybackOsSnapshot};
use crate::state_anim::{ModalCoverEdit, PlaylistDragState, UiTransitions};
use crate::strings::{strings_for, UiStrings};

/// Active pointer-dragging control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveDrag {
    Scrubber,
    Volume,
    Crossfade,
    EqBand(usize),
    SidebarResize,
}

/// Complete Seaow Music desktop application driven by `mizu`.
pub struct MusicApp {
    pub settings: DesktopSettings,
    pub system_dark: bool,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub expanded_sidebar_width: f32,
    pub window_mode: WindowMode,
    pub hidden_in_tray: bool,
    pub expanded_player: bool,
    pub overlay: OverlayState,
    pub settings_section: SettingsSection,
    pub purge_confirm_armed: bool,

    pub route: Route,
    pub history_back: Vec<Route>,
    pub history_forward: Vec<Route>,
    pub home_mood: HomeMood,
    pub explore_tab: ExploreTab,
    pub library_tab: LibraryTab,
    pub hero_slide: usize,
    pub hovered: Option<WidgetId>,
    pub pressed: Option<WidgetId>,
    pub active_drag: Option<ActiveDrag>,
    pub last_pointer: Point,

    // Text input states across TopBar, Listen Together, Settings, and Playlist modals.
    pub search_input: TextInputState,
    pub together_join_input: TextInputState,
    pub picker_new_input: TextInputState,
    pub modal_title_input: TextInputState,
    pub modal_desc_input: TextInputState,
    pub modal_privacy: &'static str,
    pub lastfm_user_input: TextInputState,
    pub lastfm_pass_input: TextInputState,
    pub lastfm_busy: bool,
    pub lastfm_error: Option<String>,

    // Right dock & Listen Together state.
    pub right_dock_open: bool,
    pub right_dock_tab: PlayerTab,
    pub together_popover_open: bool,
    pub together_code: Option<String>,

    // Signed-in account, Last.fm, updater & live catalog data.
    pub auth: AuthSnapshot,
    pub lastfm: LastFmStatus,
    pub updater: DesktopUpdateStatus,
    pub sign_in_busy: bool,
    pub loading_home: bool,
    pub loading_collection: bool,
    pub loading_artist: bool,
    pub loading_search: bool,
    pub home_shelves: Vec<UiShelf>,
    pub mood_shelves: HashMap<usize, Vec<UiShelf>>,
    pub explore_shelves: HashMap<usize, Vec<UiShelf>>,
    pub playlists: Vec<Collection>,
    pub liked_tracks: Vec<Track>,
    pub liked_ids: HashSet<String>,
    pub offline_tracks: Vec<Track>,
    pub offline_ids: HashSet<String>,
    pub downloading_ids: HashSet<String>,
    pub for_you_tracks: Vec<Track>,
    pub active_collection: Option<Collection>,
    pub active_artist: Option<ArtistPage>,
    pub artist_id_cache: HashMap<String, String>,
    pub prewarmed_playlists: bool,
    pub search_tracks: Vec<Track>,
    pub search_others: Vec<ShelfItem>,
    pub last_toast: Option<(String, Instant)>,

    // Smooth animation, Sanctuary cover immersion, dirty-rect fast-path, drag, cover edit & compaction.
    pub lyrics_scroll_smooth: SmoothFloat,
    pub last_active_lyric_idx: Option<usize>,
    pub dock_synced_lyric_idx: Option<usize>,
    pub transitions: UiTransitions,
    pub playlist_drag: Option<PlaylistDragState>,
    pub last_sidebar_list_rect: Option<Rect>,
    pub stage_playing_bars: Vec<Rect>,
    pub modal_cover_edit: ModalCoverEdit,
    pub cover_palettes: HashMap<String, CoverPalette>,
    pub immersion_phase: f32,
    pub last_player_rect: Option<Rect>,
    pub last_full_layout_valid: bool,
    pub dirty_player_bar_only: bool,
    pub pending_search_query: Option<(String, Instant)>,
    pub pending_heap_compact: bool,
    pub pending_compact_frames: u8,
    pub pending_channel_switch_install: bool,
    pub last_os_poll: Instant,
    pub exit_requested: bool,

    // Subsystems.
    pub audio: AudioController,
    pub io: BackendIo,
    pub covers: CoverLoader,
    pub os: OsBridge,
    backend_rx: mpsc::Receiver<BackendEvent>,
    cover_rx: mpsc::Receiver<CoverLoadedEvent>,
}

impl MusicApp {
    /// Opens a live Seaow Music desktop session anchored on `Seaow/Music`.
    pub fn new_live(start_mini: bool) -> Self {
        let (backend_tx, backend_rx) = mpsc::channel();
        let (cover_tx, cover_rx) = mpsc::channel();
        let io = BackendIo::open_live(backend_tx, WakeupHandle::noop());
        let settings = io.load_settings();
        let installed_channel = io.installed_channel();
        let auth = io.auth_snapshot();
        let lastfm = io.lastfm_status();
        let runtime = io.runtime();
        let tokio_handle = io.tokio_handle();
        let cache_dir = io.cache_dir();
        let local_dir = io.local_dir();
        let audio = AudioController::open(
            runtime.clone(),
            settings.volume,
            settings.muted,
            settings.audio.clone(),
        );
        let covers = CoverLoader::new(
            runtime,
            tokio_handle,
            cache_dir,
            cover_tx,
            WakeupHandle::noop(),
        );
        let os = OsBridge::new(installed_channel, local_dir, false);
        let mut app = Self::from_parts(
            settings,
            auth,
            lastfm,
            audio,
            io,
            covers,
            os,
            backend_rx,
            cover_rx,
        );
        if start_mini {
            app.window_mode = WindowMode::MiniPlayer;
        }
        app
    }

    /// Creates a deterministic offline instance for headless unit tests.
    #[cfg(test)]
    pub fn new_for_test(auth: AuthSnapshot) -> Self {
        let (app, _tx) = Self::new_for_test_with_sender(auth);
        app
    }

    /// Creates a deterministic test instance alongside a sender to inject async backend events.
    #[cfg(test)]
    pub fn new_for_test_with_sender(auth: AuthSnapshot) -> (Self, mpsc::Sender<BackendEvent>) {
        let (backend_tx, backend_rx) = mpsc::channel();
        let (cover_tx, cover_rx) = mpsc::channel();
        let io = BackendIo::disconnected(backend_tx.clone());
        let settings = DesktopSettings::default();
        let cache_dir = io.cache_dir();
        let local_dir = io.local_dir();
        let audio = AudioController::open(None, settings.volume, settings.muted, settings.audio.clone());
        let covers = CoverLoader::new(None, None, cache_dir, cover_tx, WakeupHandle::noop());
        let os = OsBridge::new(ReleaseChannel::Nightly, local_dir, true);
        (
            Self::from_parts(
                settings,
                auth,
                LastFmStatus::default(),
                audio,
                io,
                covers,
                os,
                backend_rx,
                cover_rx,
            ),
            backend_tx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        settings: DesktopSettings,
        auth: AuthSnapshot,
        lastfm: LastFmStatus,
        audio: AudioController,
        io: BackendIo,
        covers: CoverLoader,
        os: OsBridge,
        backend_rx: mpsc::Receiver<BackendEvent>,
        cover_rx: mpsc::Receiver<CoverLoadedEvent>,
    ) -> Self {
        let loading_home = auth.signed_in;
        let system_dark = detect_system_dark_mode();
        let saved_sw = f32::from(settings.sidebar_width);
        let (sidebar_collapsed, sidebar_width, expanded_sidebar_width) = if saved_sw <= 100.0 {
            (true, 72.0, 244.0)
        } else {
            let w = saved_sw.clamp(188.0, 360.0);
            (false, w, w)
        };
        Self {
            settings,
            system_dark,
            sidebar_collapsed,
            sidebar_width,
            expanded_sidebar_width,
            window_mode: WindowMode::Standard,
            hidden_in_tray: false,
            expanded_player: false,
            overlay: OverlayState::None,
            settings_section: SettingsSection::Appearance,
            purge_confirm_armed: false,
            route: Route::Home,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            home_mood: HomeMood::ForYou,
            explore_tab: ExploreTab::Featured,
            library_tab: LibraryTab::Playlists,
            hero_slide: 0,
            hovered: None,
            pressed: None,
            active_drag: None,
            last_pointer: Point::ZERO,
            search_input: TextInputState::new(120),
            together_join_input: TextInputState::new(32),
            picker_new_input: TextInputState::new(100),
            modal_title_input: TextInputState::new(100),
            modal_desc_input: TextInputState::new(280),
            modal_privacy: "PRIVATE",
            lastfm_user_input: TextInputState::new(64),
            lastfm_pass_input: TextInputState::new(128),
            lastfm_busy: false,
            lastfm_error: None,
            right_dock_open: false,
            right_dock_tab: PlayerTab::Lyrics,
            together_popover_open: false,
            together_code: None,
            auth,
            lastfm,
            updater: DesktopUpdateStatus::default(),
            sign_in_busy: false,
            loading_home,
            loading_collection: false,
            loading_artist: false,
            loading_search: false,
            home_shelves: Vec::new(),
            mood_shelves: HashMap::new(),
            explore_shelves: HashMap::new(),
            playlists: Vec::new(),
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            offline_tracks: Vec::new(),
            offline_ids: HashSet::new(),
            downloading_ids: HashSet::new(),
            for_you_tracks: Vec::new(),
            active_collection: None,
            active_artist: None,
            artist_id_cache: HashMap::new(),
            prewarmed_playlists: false,
            search_tracks: Vec::new(),
            search_others: Vec::new(),
            last_toast: None,
            lyrics_scroll_smooth: SmoothFloat::new(0.0, 7.5),
            last_active_lyric_idx: None,
            dock_synced_lyric_idx: None,
            transitions: UiTransitions::new(),
            playlist_drag: None,
            last_sidebar_list_rect: None,
            stage_playing_bars: Vec::new(),
            modal_cover_edit: ModalCoverEdit::Unchanged,
            cover_palettes: HashMap::new(),
            immersion_phase: 0.0,
            last_player_rect: None,
            last_full_layout_valid: false,
            dirty_player_bar_only: false,
            pending_search_query: None,
            pending_heap_compact: false,
            pending_compact_frames: 0,
            pending_channel_switch_install: false,
            last_os_poll: Instant::now(),
            exit_requested: false,
            audio,
            io,
            covers,
            os,
            backend_rx,
            cover_rx,
        }
    }

    #[inline]
    pub fn strings(&self) -> &'static UiStrings {
        strings_for(&self.settings.language)
    }

    #[inline]
    pub fn resolved_theme(&self) -> ThemePreset {
        match self.settings.theme_mode.as_str() {
            "crema" => ThemePreset::CremaLight,
            "system" => {
                if self.system_dark {
                    ThemePreset::EspressoDark
                } else {
                    ThemePreset::CremaLight
                }
            }
            _ => ThemePreset::EspressoDark,
        }
    }

    #[inline]
    pub fn tokens(&self) -> ThemeTokens {
        self.resolved_theme().tokens()
    }

    pub fn persist_settings(&mut self) {
        self.settings.sidebar_width = self.sidebar_width.round().clamp(72.0, 360.0) as u16;
        self.settings.volume = self.audio.volume;
        self.settings.muted = self.audio.muted;
        self.settings.audio = self.audio.audio_settings.clone();
        self.io.save_settings(&self.settings);
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.last_toast = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
        self.mark_full_redraw();
    }

    pub fn set_user_error(&mut self, context: &str, raw_err: &str, user_msg: &'static str) {
        log::warn!("{context}: {raw_err}");
        self.show_toast(user_msg);
    }

    /// Marks that the next paint must be a full scene redraw (not a `PixelWave`-only dirty rect).
    #[inline]
    pub fn mark_full_redraw(&mut self) {
        self.dirty_player_bar_only = false;
    }

    /// Returns the strictly interior dirty rectangle around the floating `PlayerBar` (`>= 2 DIP`
    /// clearance inside `last_player_rect` so pixel-exact DXGI `Present1` / Cairo partial redraws
    /// never bleed into the sidebar border or main stage).
    pub fn player_bar_dirty_rect(&self) -> Option<Rect> {
        let outer = self.last_player_rect?;
        let bar = Rect::new(
            outer.x + 12.0,
            outer.y + 4.0,
            (outer.width - 24.0).max(200.0),
            (outer.height - 14.0).max(64.0),
        );
        let padded = Rect::new(bar.x - 2.0, bar.y - 2.0, bar.width + 4.0, bar.height + 4.0);
        let clamped = padded.intersect(outer);
        (!clamped.is_empty()).then_some(clamped)
    }

    /// Returns `true` when it is strictly safe to redraw ONLY the floating `PlayerBar` (+ optional
    /// single stage playing-bars spectrum via 2-rect DXGI `Present1`) without full re-layout.
    pub fn can_partial_render_player_bar(&self, dirty: Rect) -> bool {
        self.window_mode == WindowMode::Standard
            && !self.expanded_player
            && !self.transitions.sanctuary_visible()
            && !self.transitions.is_moving()
            && self.playlist_drag.is_none()
            && matches!(self.overlay, OverlayState::None)
            && !self.together_popover_open
            && self.last_toast.is_none()
            && self.last_full_layout_valid
            && self.player_bar_dirty_rect().is_some_and(|pr| {
                (pr.x - dirty.x).abs() < 2.0
                    && (pr.y - dirty.y).abs() < 2.0
                    && (pr.width - dirty.width).abs() < 2.0
                    && (pr.height - dirty.height).abs() < 2.0
            })
    }

    pub fn bind_wakeup_and_bootstrap(&mut self, wakeup: WakeupHandle) {
        self.io.set_wakeup(wakeup.clone());
        self.covers.set_wakeup(wakeup.clone());
        self.os.set_wakeup(wakeup);
        self.io.bootstrap();
        let update_ch = ReleaseChannel::from_identifier(&self.settings.update_channel);
        self.io.check_updates(update_ch);
    }

    pub fn shutdown(&mut self) {
        self.persist_settings();
        self.audio.shutdown();
        self.os.shutdown();
        self.covers.shutdown();
        self.io.shutdown();
    }

    pub fn cover_for(
        &mut self,
        images: &mut ImageCache,
        url: Option<&str>,
        bucket_px: u32,
    ) -> Option<ImageId> {
        self.covers.resolve_or_request(images, url, bucket_px)
    }

    pub fn aura_for(&mut self, images: &mut ImageCache, url: Option<&str>) -> Option<ImageId> {
        self.covers.resolve_aura_or_request(images, url)
    }

    pub fn sanctuary_palette(&self, url: Option<&str>, hue: u16) -> CoverPalette {
        url.and_then(CoverLoader::palette_key)
            .and_then(|key| self.cover_palettes.get(&key).copied())
            .unwrap_or_else(|| CoverPalette::from_hue(f32::from(hue)))
    }

    /// Publishes current playback metadata/status to Windows SMTC / Linux MPRIS2 & Discord RPC.
    pub fn sync_os_playback(&mut self) {
        let snap = PlaybackOsSnapshot {
            track: self.audio.current_track().cloned(),
            position_secs: self.audio.position_secs,
            duration_secs: self.audio.duration_secs,
            playing: self.audio.playing,
            resolving: self.audio.resolving,
            discord_enabled: self.settings.discord_presence,
            discord_card: self.settings.discord_card.clone(),
        };
        self.os.sync_playback(&snap);
    }

    /// Drains all ready backend and decoded cover events without blocking the UI thread.
    pub fn drain_async_events(&mut self, images: &mut ImageCache) -> bool {
        let mut changed = false;

        while let Ok(ev) = self.cover_rx.try_recv() {
            let ok = ev.data.is_some();
            self.covers.note_finished(&ev.cache_key, ok);
            if let Some(pal) = ev.palette {
                if self.cover_palettes.len() >= 48 && !self.cover_palettes.contains_key(&ev.palette_key) {
                    if let Some(first) = self.cover_palettes.keys().next().cloned() {
                        self.cover_palettes.remove(&first);
                    }
                }
                self.cover_palettes.insert(ev.palette_key, pal);
            }
            if let Some(data) = ev.data {
                images.insert(ev.image_id, data);
                changed = true;
            }
        }

        while let Ok(ev) = self.backend_rx.try_recv() {
            changed = true;
            self.handle_backend_event(ev, images);
        }

        if let Some((_, expires)) = self.last_toast {
            if Instant::now() >= expires {
                self.last_toast = None;
                changed = true;
            }
        }
        if changed {
            self.mark_full_redraw();
        }
        changed
    }

    pub fn navigate(&mut self, next: Route, push_history: bool) {
        if self.route == next {
            return;
        }
        if push_history {
            let old = std::mem::replace(&mut self.route, next.clone());
            self.history_back.push(old);
            self.history_forward.clear();
        } else {
            self.route = next.clone();
        }
        self.expanded_player = false;
        self.transitions.snap_sanctuary_closed();
        self.transitions.trigger_route();
        self.overlay = OverlayState::None;
        self.together_popover_open = false;
        self.transitions.set_together_open(false);
        self.mark_full_redraw();

        match next {
            Route::Explore => {
                if !self.explore_shelves.contains_key(&self.explore_tab.index()) {
                    self.io.load_explore(self.explore_tab);
                }
            }
            Route::Collection { id, kind } => {
                let already = self.active_collection.as_ref().is_some_and(|c| c.id == id);
                if !already {
                    self.active_collection = None;
                    self.loading_collection = true;
                    self.io.load_collection(kind, id, false, false);
                }
            }
            Route::Artist { id } => {
                let already = self.active_artist.as_ref().is_some_and(|a| a.id == id);
                if !already {
                    self.active_artist = None;
                    self.loading_artist = true;
                    if let Some(query) = id.strip_prefix("resolve:") {
                        self.io.resolve_and_open_artist(query.to_owned());
                    } else {
                        self.io.load_artist(id);
                    }
                }
            }
            Route::Search(q) => {
                self.loading_search = true;
                self.io.search(q);
            }
            _ => {}
        }
    }

    pub fn go_back(&mut self) -> bool {
        let Some(prev) = self.history_back.pop() else {
            return false;
        };
        let cur = self.route.clone();
        self.history_forward.push(cur);
        self.navigate(prev, false);
        true
    }

    pub fn go_forward(&mut self) -> bool {
        let Some(next) = self.history_forward.pop() else {
            return false;
        };
        let cur = self.route.clone();
        self.history_back.push(cur);
        self.navigate(next, false);
        true
    }

    pub fn play_tracks(&mut self, tracks: Vec<Track>, index: usize, shuffle: bool) {
        if let Some((epoch, track)) = self.audio.play_queue(tracks, index, shuffle) {
            self.io.resolve_playback(epoch, track, false, false);
            self.sync_os_playback();
        }
    }

    pub fn play_collection(&mut self, kind: String, id: String, shuffle: bool) {
        if let Some(ref col) = self.active_collection {
            if col.id == id && !col.tracks.is_empty() {
                self.play_tracks(col.tracks.clone(), 0, shuffle);
                return;
            }
        }
        self.io.load_collection(kind, id, true, shuffle);
    }

    pub fn toggle_like(&mut self, track: &Track) {
        let liked = if self.liked_ids.contains(&track.id) {
            self.liked_ids.remove(&track.id);
            self.liked_tracks.retain(|t| t.id != track.id);
            false
        } else {
            self.liked_ids.insert(track.id.clone());
            self.liked_tracks.insert(0, track.clone());
            true
        };
        self.io.set_like(track.id.clone(), liked);
    }

    /// Opens an Artist channel page directly, transparently resolving the `UC...` channel ID
    /// when a track or recommendation entry only supplied the artist's display name.
    pub fn open_artist(&mut self, id: Option<String>, name: String) {
        let trimmed = name.trim();
        let primary = crate::backend_io::extract_primary_artist_name(trimmed);
        if let Some(aid) = id.filter(|s| !s.trim().is_empty()) {
            if !trimmed.is_empty() {
                self.artist_id_cache
                    .insert(trimmed.to_ascii_lowercase(), aid.clone());
            }
            if !primary.is_empty() {
                self.artist_id_cache
                    .insert(primary.to_ascii_lowercase(), aid.clone());
            }
            self.navigate(Route::Artist { id: aid }, true);
            return;
        }
        if let Some(cached) = self
            .artist_id_cache
            .get(&trimmed.to_ascii_lowercase())
            .or_else(|| self.artist_id_cache.get(&primary.to_ascii_lowercase()))
            .cloned()
        {
            self.navigate(Route::Artist { id: cached }, true);
            return;
        }
        if !trimmed.is_empty() {
            self.navigate(
                Route::Artist {
                    id: format!("resolve:{trimmed}"),
                },
                true,
            );
        }
    }

    /// Returns `(cover_url, fallback_hue)` when the active view uses iOS 26.4-style full-page
    /// cover-colored immersion (Playlist, Album, Artist, Liked Songs, or Downloads).
    pub fn active_immersion_source(&self) -> Option<(Option<String>, u16)> {
        if !self.auth.signed_in && self.home_shelves.is_empty() && self.playlists.is_empty() {
            return None;
        }
        match &self.route {
            Route::Collection { id, .. } => {
                if let Some(col) = self.active_collection.as_ref().filter(|c| c.id == *id) {
                    Some((col.cover_url.clone(), col.hue))
                } else if let Some(pl) = self.playlists.iter().find(|p| p.id == *id) {
                    Some((pl.cover_url.clone(), pl.hue))
                } else {
                    Some((None, crate::model::hue_from_id(id)))
                }
            }
            Route::Artist { id } => {
                if let Some(art) = self.active_artist.as_ref().filter(|a| a.id == *id) {
                    Some((art.cover_url.clone(), art.hue))
                } else {
                    Some((None, crate::model::hue_from_id(id)))
                }
            }
            Route::LikedSongs => {
                let cov = self.liked_tracks.first().and_then(|t| t.cover_url.clone());
                Some((cov, 28))
            }
            Route::Downloads => {
                let cov = self.offline_tracks.first().and_then(|t| t.cover_url.clone());
                Some((cov, 152))
            }
            _ => None,
        }
    }

    pub fn active_home_shelves(&self) -> &[UiShelf] {
        if self.home_mood == HomeMood::ForYou {
            &self.home_shelves
        } else {
            self.mood_shelves
                .get(&self.home_mood.index())
                .map(Vec::as_slice)
                .unwrap_or(&[])
        }
    }

    pub fn active_explore_shelves(&self) -> &[UiShelf] {
        self.explore_shelves
            .get(&self.explore_tab.index())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}
