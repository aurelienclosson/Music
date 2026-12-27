//! Complete event & message catalog (`Message`) dispatched by the native Desktop UI, OS media
//! hooks, WebSocket subscriptions, and async `SeaowRuntime` futures.

use std::time::Instant;

use engine::auth::{AuthSnapshot, CdpCapturedSession};
use engine::catalog::model::{Entry, Lyrics, Page, PlaylistChoice, SearchResults};
use engine::connect::{
    ConnectDevicesResponse, ConnectWsEvent, PairClaimResult, PairCreateResult, TogetherWsEvent,
};
use engine::runtime::ResolvedPlaybackSource;

use super::navigation::{ExploreSection, HomeMood, LibraryFilterTab, SettingsSection, ViewRoute};
use super::player::{DensityMode, DesktopPlayerTab, TrackItem};
use crate::theme::ThemePreference;
use crate::ui::artwork::DecodedCover;
use crate::updater::RemoteUpdateOutcome;

/// All UI, OS, WebSocket, and async `SeaowRuntime` events processed by the native Desktop app.
#[derive(Debug, Clone)]
pub enum Message {
    // Navigation & layout
    Navigate(ViewRoute),
    NavigateBack,
    NavigateForward,
    SelectHomeMood(HomeMood),
    SelectHeroSlide(usize),
    SelectExploreSection(ExploreSection),
    SelectLibraryTab(LibraryFilterTab),
    CardEnter(String),
    CardExit(String),
    RowEnter(String),
    RowExit(String),
    ToggleSidebarCollapse,
    SidebarResizeStart,
    SidebarResizeDrag(f32),
    SidebarResizeEnd,
    SearchInputChanged(String),
    SearchDebounceFired(u64, String),
    SubmitSearch,
    ApplySearchSuggestion(String),
    FocusSearchShortcut,
    ClearSearch,
    // Auth & Onboarding (Zero-WebView2)
    StartGoogleSignIn,
    CancelGoogleSignIn,
    GoogleSignInFinished(Result<CdpCapturedSession, String>),
    AuthCommitCompleted(Result<AuthSnapshot, String>),
    AuthSessionRefreshed(Result<AuthSnapshot, String>),
    SignOutAccount,
    // Seaow Connect & Listen Together
    ConnectCreatePairCode,
    ConnectPairCreated(Result<PairCreateResult, String>),
    ConnectPairCodeInputChanged(String),
    ConnectClaimPairCode,
    ConnectPairClaimed(Result<PairClaimResult, String>),
    ConnectUnlinkDevice(String),
    ConnectDevicesSynced(Result<ConnectDevicesResponse, String>),
    ConnectWsEventReceived(ConnectWsEvent),
    TogetherWsEventReceived(TogetherWsEvent),
    ToggleListenTogetherPopover,
    StartListenTogetherRoom,
    JoinListenTogetherInputChanged(String),
    JoinListenTogetherRoom,
    LeaveListenTogetherRoom,
    SelectConnectOutput(Option<String>),
    // Settings & Windowing
    OpenSettings(SettingsSection),
    SelectSettingsSection(SettingsSection),
    CloseSettings,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    WindowDragStart,
    ToggleMiniPlayer,
    ToggleMiniAlwaysOnTop,
    BindNativeWindowHandle(u64),
    RestoreFromTray,
    /// 250 ms housekeeping: relaunch wake-ups, tray clicks, media keys and remote control.
    BackgroundPoll,
    QuitApplication,
    // Playback & Queue
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    PlayTrackById(String),
    PlayTrackList(Vec<TrackItem>, usize),
    PlayTrackFromSearch(String),
    PlayCollectionById(String),
    PlayCollectionShuffled(String),
    PlayNextInQueue(String),
    AddTrackToQueue(String),
    SeekTo(f64),
    VolumeChanged(u8),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    RemoveQueueIndex(usize),
    ClearUpcomingQueue,
    ToggleDockTab(DesktopPlayerTab),
    SelectDesktopTab(DesktopPlayerTab),
    ToggleExpandedSanctuary,
    SetExpandedSanctuary(bool),
    SanctuaryPointerMoved(f32, f32),
    SanctuaryPointerLeft,
    // Async Playback, Lyrics & Artwork
    AudioResolved {
        epoch: u64,
        track_id: String,
        result: Result<ResolvedPlaybackSource, String>,
        is_retry: bool,
    },
    LyricsResolved {
        track_id: String,
        result: Result<Lyrics, String>,
    },
    CoverDecoded {
        url: String,
        result: Result<DecodedCover, String>,
    },
    NoopResult,
    // Live Catalog & Pagination
    HomeLoaded(Result<Page, String>),
    ExploreLoaded(ExploreSection, Result<Page, String>),
    PodcastsLoaded(Result<Page, String>),
    LibraryLoaded(Result<Vec<Entry>, String>),
    LikedSongsLoaded(Result<Vec<Entry>, String>),
    CollectionLoaded {
        id: String,
        kind: String,
        result: Result<Page, String>,
    },
    CollectionPlayFetched {
        id: String,
        kind: String,
        shuffled: bool,
        result: Result<Page, String>,
    },
    LoadCollectionContinuation(String),
    CollectionContinuationLoaded {
        id: String,
        result: Result<Page, String>,
    },
    ArtistLoaded {
        id: String,
        result: Result<Page, String>,
    },
    SearchLoaded {
        query: String,
        result: Result<SearchResults, String>,
    },
    SuggestionsLoaded {
        query: String,
        result: Result<Vec<String>, String>,
    },
    OfflineDownloadFinished {
        track_id: String,
        result: Result<(), String>,
    },
    DownloadCollection(String, String),
    CollectionDownloadFinished(Result<(), String>),
    // Mutations & Contextual Overlays
    ToggleLike(String),
    TogglePlaylistSave(String),
    OpenTrackOverflow(String),
    CloseOverlay,
    PlaylistChoicesLoaded {
        track_id: String,
        result: Result<Vec<PlaylistChoice>, String>,
    },
    ToggleTrackInPlaylist {
        playlist_id: String,
        track_id: String,
        currently_contains: bool,
    },
    PlaylistPickerNewTitleChanged(String),
    CreatePlaylistWithTrack(String),
    OpenCreatePlaylistModal,
    OpenRenamePlaylistModal(String),
    OpenDeletePlaylistModal(String),
    PlaylistModalTitleChanged(String),
    PlaylistModalDescriptionChanged(String),
    PlaylistModalPrivacyChanged(String),
    SubmitPlaylistModal,
    ConfirmDeletePlaylist,
    PlaylistMutationCompleted(Result<String, String>),
    ToggleArtistSubscribe(String),
    ArtistSubscribeCompleted {
        artist_id: String,
        subscribed: bool,
        ok: bool,
    },
    ToggleSaveCollectionToLibrary(String),
    ToggleOfflineDownload(String),
    // Preferences & Shadow Updater
    SetThemePreference(ThemePreference),
    SetDensity(DensityMode),
    SetLanguage(String),
    SetAudioQuality(String),
    ToggleLoudnessNormalize(bool),
    ToggleCrossfade(bool),
    SetCrossfadeSeconds(u32),
    SetEqBandGain(usize, f64),
    ResetEqualizer,
    ToggleDiscordPresence(bool),
    ToggleLastFmScrobbling(bool),
    LastFmUsernameChanged(String),
    LastFmPasswordChanged(String),
    LastFmSignIn,
    /// `Ok(username)` or `Err(())` (wrong credentials or no connection).
    LastFmSignInFinished(Result<String, ()>),
    LastFmSignOut,
    ResetRecommendations,
    RequestPurgeDownloads,
    CancelPurgeDownloads,
    ToggleCloseToTray(bool),
    ToggleLaunchAtStartup(bool),
    PurgeOfflineCache,
    CheckForUpdates,
    SelectUpdateChannel(crate::storage::ReleaseChannel),
    UpdateOutcomeResolved(RemoteUpdateOutcome),
    InstallAndRestartUpdate,
    EscapePressed,
    AnimationTick(Instant),
}
