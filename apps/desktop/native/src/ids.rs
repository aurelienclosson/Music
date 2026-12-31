//! Deterministic [`WidgetId`] constants and per-frame [`UiAction`] registry.

use std::collections::HashMap;

use engine::audio::Quality;
use engine::desktop::storage::ReleaseChannel;
use mizu::geometry::Point;
use mizu::layout::WidgetId;

use crate::model::{
    ExploreTab, HomeMood, LibraryTab, PlayerTab, Route, SettingsSection, Track,
};

pub const MAIN_SCROLL: WidgetId = WidgetId(0x1001);
pub const SIDEBAR_PLAYLIST_SCROLL: WidgetId = WidgetId(0x1002);
pub const DOCK_SCROLL: WidgetId = WidgetId(0x1003);
pub const SANCTUARY_SCROLL: WidgetId = WidgetId(0x1004);
pub const SETTINGS_SCROLL: WidgetId = WidgetId(0x1005);
pub const PICKER_SCROLL: WidgetId = WidgetId(0x1006);

pub const SIDEBAR_EMBLEM: WidgetId = WidgetId(0x1101);
pub const SIDEBAR_COLLAPSE: WidgetId = WidgetId(0x1102);
pub const NAV_HOME: WidgetId = WidgetId(0x1103);
pub const NAV_EXPLORE: WidgetId = WidgetId(0x1104);
pub const NAV_LIBRARY: WidgetId = WidgetId(0x1105);
pub const NAV_LIKED: WidgetId = WidgetId(0x1106);
pub const NAV_DOWNLOADS: WidgetId = WidgetId(0x1107);
pub const SIDEBAR_NEW_PLAYLIST: WidgetId = WidgetId(0x1108);
pub const SIDEBAR_RESIZE: WidgetId = WidgetId(0x1109);

pub const TOPBAR_DRAG: WidgetId = WidgetId(0x1201);
pub const TOPBAR_BACK: WidgetId = WidgetId(0x1202);
pub const TOPBAR_FWD: WidgetId = WidgetId(0x1203);
pub const TOPBAR_SEARCH: WidgetId = WidgetId(0x1204);
pub const TOPBAR_SEARCH_CLEAR: WidgetId = WidgetId(0x1205);
pub const TOPBAR_TOGETHER: WidgetId = WidgetId(0x1206);
pub const TOPBAR_MINI: WidgetId = WidgetId(0x1207);
pub const TOPBAR_SETTINGS: WidgetId = WidgetId(0x1208);
pub const TOPBAR_ACCOUNT: WidgetId = WidgetId(0x1209);
pub const TOPBAR_UPDATE_PILL: WidgetId = WidgetId(0x120A);
pub const WIN_MIN: WidgetId = WidgetId(0x120B);
pub const WIN_MAX: WidgetId = WidgetId(0x120C);
pub const WIN_CLOSE: WidgetId = WidgetId(0x120D);

pub const LT_START_SESSION: WidgetId = WidgetId(0x1210);
pub const LT_JOIN_INPUT: WidgetId = WidgetId(0x1211);
pub const LT_JOIN_BTN: WidgetId = WidgetId(0x1212);
pub const LT_LEAVE_BTN: WidgetId = WidgetId(0x1213);

pub const HERO_OPEN: WidgetId = WidgetId(0x1301);
pub const HERO_PLAY: WidgetId = WidgetId(0x1302);
pub const HERO_SHUFFLE: WidgetId = WidgetId(0x1303);
pub const FOR_YOU_PLAY_ALL: WidgetId = WidgetId(0x1304);
pub const SIGN_IN_BTN: WidgetId = WidgetId(0x1305);

pub const COLLECTION_PLAY: WidgetId = WidgetId(0x1401);
pub const COLLECTION_SHUFFLE: WidgetId = WidgetId(0x1402);
pub const COLLECTION_DOWNLOAD: WidgetId = WidgetId(0x1404);
pub const COLLECTION_EDIT: WidgetId = WidgetId(0x1405);
pub const ARTIST_SUBSCRIBE: WidgetId = WidgetId(0x1407);
pub const LIB_NEW_PLAYLIST: WidgetId = WidgetId(0x1408);

pub const PLAYER_COVER_EXPAND: WidgetId = WidgetId(0x1500);
pub const PLAYER_LIKE: WidgetId = WidgetId(0x1501);
pub const PLAYER_SHUFFLE: WidgetId = WidgetId(0x1502);
pub const PLAYER_PREV: WidgetId = WidgetId(0x1503);
pub const PLAYER_PLAY_PAUSE: WidgetId = WidgetId(0x1504);
pub const PLAYER_NEXT: WidgetId = WidgetId(0x1505);
pub const PLAYER_REPEAT: WidgetId = WidgetId(0x1506);
pub const PLAYER_SCRUBBER: WidgetId = WidgetId(0x1507);
pub const PLAYER_TAB_LYRICS: WidgetId = WidgetId(0x1508);
pub const PLAYER_TAB_QUEUE: WidgetId = WidgetId(0x1509);
pub const PLAYER_MUTE: WidgetId = WidgetId(0x150A);
pub const PLAYER_VOLUME: WidgetId = WidgetId(0x150B);
pub const PLAYER_EXPAND: WidgetId = WidgetId(0x150C);
pub const PLAYER_MORE: WidgetId = WidgetId(0x150D);
pub const DOCK_CLOSE: WidgetId = WidgetId(0x150E);
pub const QUEUE_CLEAR: WidgetId = WidgetId(0x150F);
pub const PLAYER_ARTIST_LINK: WidgetId = WidgetId(0x1510);

pub const SANCTUARY_CLOSE: WidgetId = WidgetId(0x1520);
pub const SANCTUARY_ARTIST_LINK: WidgetId = WidgetId(0x1521);
pub const SANCTUARY_SCRUBBER: WidgetId = WidgetId(0x1522);
pub const SANCTUARY_VOLUME: WidgetId = WidgetId(0x1523);
pub const SANCTUARY_ADD_PLAYLIST: WidgetId = WidgetId(0x1524);

pub const MINI_DRAG: WidgetId = WidgetId(0x1530);
pub const MINI_EXPAND: WidgetId = WidgetId(0x1531);
pub const MINI_SCRUBBER: WidgetId = WidgetId(0x1532);

pub const OVERLAY_BACKDROP: WidgetId = WidgetId(0x1600);
pub const OVERLAY_CARD: WidgetId = WidgetId(0x1601);
pub const OVERLAY_CLOSE: WidgetId = WidgetId(0x1602);
pub const MENU_PLAY_NEXT: WidgetId = WidgetId(0x1610);
pub const MENU_ADD_QUEUE: WidgetId = WidgetId(0x1611);
pub const MENU_ADD_PLAYLIST: WidgetId = WidgetId(0x1612);
pub const MENU_GO_ALBUM: WidgetId = WidgetId(0x1613);
pub const MENU_GO_ARTIST: WidgetId = WidgetId(0x1614);
pub const MENU_OFFLINE: WidgetId = WidgetId(0x1615);

pub const PICKER_NEW_INPUT: WidgetId = WidgetId(0x1620);
pub const PICKER_CREATE_BTN: WidgetId = WidgetId(0x1621);
pub const MODAL_TITLE_INPUT: WidgetId = WidgetId(0x1622);
pub const MODAL_DESC_INPUT: WidgetId = WidgetId(0x1623);
pub const MODAL_PRIVACY_PRIVATE: WidgetId = WidgetId(0x1624);
pub const MODAL_PRIVACY_UNLISTED: WidgetId = WidgetId(0x1625);
pub const MODAL_PRIVACY_PUBLIC: WidgetId = WidgetId(0x1626);
pub const MODAL_SUBMIT: WidgetId = WidgetId(0x1627);
pub const MODAL_CANCEL: WidgetId = WidgetId(0x1628);
pub const MODAL_COVER_PICK: WidgetId = WidgetId(0x1629);
pub const MODAL_COVER_RESET: WidgetId = WidgetId(0x162A);
pub const MODAL_DELETE_PLAYLIST: WidgetId = WidgetId(0x162B);

pub const SET_THEME_ESPRESSO: WidgetId = WidgetId(0x1700);
pub const SET_THEME_CREMA: WidgetId = WidgetId(0x1701);
pub const SET_THEME_SYSTEM: WidgetId = WidgetId(0x1702);
pub const SET_LANG_FR: WidgetId = WidgetId(0x1703);
pub const SET_LANG_EN: WidgetId = WidgetId(0x1704);
pub const SET_QUALITY_LOW: WidgetId = WidgetId(0x1710);
pub const SET_QUALITY_NORMAL: WidgetId = WidgetId(0x1711);
pub const SET_QUALITY_HIGH: WidgetId = WidgetId(0x1712);
pub const SET_NORMALIZE: WidgetId = WidgetId(0x1713);
pub const SET_CROSSFADE: WidgetId = WidgetId(0x1714);
pub const SET_EQ_RESET: WidgetId = WidgetId(0x1715);
pub const SET_SIGN_OUT: WidgetId = WidgetId(0x1720);
pub const SET_RESET_RECO: WidgetId = WidgetId(0x1721);
pub const SET_DISCORD: WidgetId = WidgetId(0x1722);
pub const SET_LASTFM_TOGGLE: WidgetId = WidgetId(0x1723);
pub const SET_LASTFM_USER: WidgetId = WidgetId(0x1724);
pub const SET_LASTFM_PASS: WidgetId = WidgetId(0x1725);
pub const SET_LASTFM_SUBMIT: WidgetId = WidgetId(0x1726);
pub const SET_LASTFM_SIGNOUT: WidgetId = WidgetId(0x1727);
pub const SET_AUTOSTART: WidgetId = WidgetId(0x1730);
pub const SET_CLOSE_TRAY: WidgetId = WidgetId(0x1731);
pub const SET_MINI_PLAYER: WidgetId = WidgetId(0x1732);
pub const SET_QUIT_APP: WidgetId = WidgetId(0x1733);
pub const SET_PURGE_OFFLINE: WidgetId = WidgetId(0x1740);
pub const SET_PURGE_CONFIRM: WidgetId = WidgetId(0x1741);
pub const SET_PURGE_CANCEL: WidgetId = WidgetId(0x1742);
pub const SET_CHANNEL_RELEASE: WidgetId = WidgetId(0x1750);
pub const SET_CHANNEL_BETA: WidgetId = WidgetId(0x1751);
pub const SET_CHANNEL_NIGHTLY: WidgetId = WidgetId(0x1752);
pub const SET_UPDATE_CHECK: WidgetId = WidgetId(0x1753);
pub const SET_UPDATE_INSTALL: WidgetId = WidgetId(0x1754);

pub const HERO_DOT_PREFIX: &str = "hero_dot";
pub const HOME_MOOD_PREFIX: &str = "home_mood";
pub const EXPLORE_TAB_PREFIX: &str = "exp_tab";
pub const LIB_TAB_PREFIX: &str = "lib_tab";
pub const DOCK_TAB_PREFIX: &str = "dock_tab";
pub const SANCTUARY_TAB_PREFIX: &str = "sanc_tab";

#[inline]
pub fn sidebar_playlist(idx: usize) -> WidgetId {
    WidgetId::indexed("sb_pl", idx)
}
#[inline]
pub fn shelf_scroll(shelf_idx: usize) -> WidgetId {
    WidgetId::indexed("shelf_sc", shelf_idx)
}
#[inline]
pub fn shelf_view_all(shelf_idx: usize) -> WidgetId {
    WidgetId::indexed("shelf_va", shelf_idx)
}
#[inline]
pub fn shelf_card(shelf_idx: usize, item_idx: usize) -> WidgetId {
    WidgetId::indexed("shelf_c", shelf_idx * 1024 + item_idx)
}
#[inline]
pub fn shelf_card_play(shelf_idx: usize, item_idx: usize) -> WidgetId {
    WidgetId::indexed("shelf_p", shelf_idx * 1024 + item_idx)
}
#[inline]
pub fn track_row_id(scope: &str, idx: usize) -> WidgetId {
    WidgetId::indexed(scope, idx * 5)
}
#[inline]
pub fn track_like_id(scope: &str, idx: usize) -> WidgetId {
    WidgetId::indexed(scope, idx * 5 + 1)
}
#[inline]
pub fn track_more_id(scope: &str, idx: usize) -> WidgetId {
    WidgetId::indexed(scope, idx * 5 + 2)
}
#[inline]
pub fn track_artist_id(scope: &str, idx: usize) -> WidgetId {
    WidgetId::indexed(scope, idx * 5 + 3)
}
#[inline]
pub fn track_album_id(scope: &str, idx: usize) -> WidgetId {
    WidgetId::indexed(scope, idx * 5 + 4)
}
#[inline]
pub fn eq_band_slider(band: usize) -> WidgetId {
    WidgetId::indexed("eq_band", band)
}
#[inline]
pub fn settings_section_id(idx: usize) -> WidgetId {
    WidgetId::indexed("set_sec", idx)
}
#[inline]
pub fn picker_row_id(idx: usize) -> WidgetId {
    WidgetId::indexed("pick_pl", idx)
}
#[inline]
pub fn lyric_line_id(idx: usize) -> WidgetId {
    WidgetId::indexed("lyr_ln", idx)
}

/// High-level UI click action registered during layout/render for zero-drift event dispatch.
#[derive(Debug, Clone)]
pub enum UiAction {
    Navigate(Route),
    OpenArtist { id: Option<String>, name: String },
    SelectSidebarPlaylist { index: usize, id: String, kind: String },
    GoBack,
    GoForward,
    ToggleSidebar,
    FocusSearch,
    ClearSearch,
    ToggleTogether,
    StartTogetherSession,
    JoinTogetherSession,
    LeaveTogetherSession,
    FocusTextInput(WidgetId),
    ToggleMiniPlayer,
    OpenSettings(SettingsSection),
    SelectSettingsSection(SettingsSection),
    CloseOverlay,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    QuitApp,

    SelectMood(HomeMood),
    SelectExploreTab(ExploreTab),
    SelectLibraryTab(LibraryTab),
    SelectHeroSlide(usize),
    ScrollShelfPage(WidgetId),

    PlayCollection { id: String, kind: String, shuffle: bool },
    PlayTrackList { tracks: Vec<Track>, index: usize, shuffle: bool },
    PlayNext(Track),
    AddToQueue(Track),
    ToggleLike(Track),
    DownloadCollection { id: String, kind: String },
    ToggleSubscribeArtist { id: String, subscribe: bool },

    TogglePlayPause,
    PrevTrack,
    NextTrack,
    ToggleShuffle,
    CycleRepeat,
    ToggleMute,
    ToggleDock(PlayerTab),
    SelectDockTab(PlayerTab),
    CloseDock,
    ToggleExpandedPlayer,
    CloseExpandedPlayer,
    SelectQueueIndex(usize),
    ClearQueue,
    SeekToSecs(f64),

    OpenTrackMenu { track: Track, anchor: Point },
    ToggleOfflineTrack(Track),
    OpenPlaylistPicker(Track),
    ToggleTrackInPlaylist { playlist_id: String, add: bool },
    CreatePlaylistAndAdd,
    OpenCreatePlaylist,
    OpenEditPlaylist {
        id: String,
        title: String,
        description: String,
        cover_url: Option<String>,
        hue: u16,
    },
    PickPlaylistCover,
    ResetPlaylistCover,
    OpenDeletePlaylist { id: String, title: String },
    SetPlaylistPrivacy(&'static str),
    SubmitPlaylistModal,
    ConfirmDeletePlaylist,

    SetThemeMode(&'static str),
    SetLanguage(&'static str),
    SetQuality(Quality),
    ToggleNormalize,
    ResetEq,
    StartGoogleSignIn,
    SignOut,
    ResetRecommendations,
    ToggleDiscord,
    ToggleLastfm,
    SubmitLastfmLogin,
    DisconnectLastfm,
    ToggleAutostart,
    ToggleCloseToTray,
    RequestPurgeOffline,
    ConfirmPurgeOffline,
    CancelPurgeOffline,
    SetUpdateChannel(ReleaseChannel),
    CheckUpdates,
    InstallUpdateRestart,
}

/// Per-frame map from [`WidgetId`] to [`UiAction`].
#[derive(Debug, Default)]
pub struct ActionMap {
    entries: HashMap<WidgetId, UiAction>,
}

impl ActionMap {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn bind(&mut self, id: WidgetId, action: UiAction) {
        self.entries.insert(id, action);
    }

    pub fn get(&self, id: WidgetId) -> Option<&UiAction> {
        self.entries.get(&id)
    }
}
