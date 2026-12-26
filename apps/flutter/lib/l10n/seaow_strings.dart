import 'package:flutter/foundation.dart';

import 'strings_en.dart';
import 'strings_fr.dart';

export 'seaow_strings_map.dart';

/// Supported user-facing application locales.
enum SeaowLocale {
  fr('fr'),
  en('en');

  const SeaowLocale(this.code);

  final String code;

  /// Parses an arbitrary locale tag, defaulting unsupported values to [fr].
  static SeaowLocale parse(String? raw) {
    final normalized = raw?.trim().toLowerCase() ?? '';
    if (normalized == 'en' ||
        normalized.startsWith('en-') ||
        normalized.startsWith('en_')) {
      return SeaowLocale.en;
    }
    return SeaowLocale.fr;
  }
}

/// Immutable zero-jargon localization catalog shared by Mobile and Desktop.
@immutable
class SeaowStrings {
  const SeaowStrings({
    required this.locale,
    // Navigation & Sidebar
    required this.navHome,
    required this.navSearch,
    required this.navExplore,
    required this.navLibrary,
    required this.navLiked,
    required this.navDownloads,
    required this.navPodcasts,
    required this.navDevices,
    required this.sidebarPlaylists,
    required this.fallbackPlaylistTitle,
    required this.fallbackAlbumTitle,
    required this.fallbackArtistTitle,
    required this.fallbackPodcastTitle,
    required this.trackCountSingular,
    required this.trackCountPlural,
    // TopBar, Search & Listen Together
    required this.searchPlaceholder,
    required this.searchResultsFor,
    required this.searchResultsHeading,
    required this.searchLoading,
    required this.searchCollectionsHeading,
    required this.searchEmpty,
    required this.searchFilterAll,
    required this.searchFilterSongs,
    required this.searchFilterAlbums,
    required this.searchFilterArtists,
    required this.searchFilterPlaylists,
    required this.listenTogether,
    required this.ltActiveRoom,
    required this.ltSectionUpper,
    required this.ltRoomPrefix,
    required this.ltRelayConnected,
    required this.ltRelayConnecting,
    required this.ltCodePrefix,
    required this.ltListenersSuffix,
    required this.ltParticipantsSuffix,
    required this.ltLeaveSession,
    required this.ltLeaveShort,
    required this.ltDesc,
    required this.ltStartSession,
    required this.ltHostBtn,
    required this.ltJoinPlaceholder,
    required this.ltRoomCodePlaceholder,
    required this.ltJoinBtn,
    // Player, Sanctuary, Now Playing & Lyrics
    required this.tabLyrics,
    required this.tabFocus,
    required this.tabQueue,
    required this.clipModeTrack,
    required this.clipModeVideo,
    required this.clipUnavailable,
    required this.playerNoTrack,
    required this.playerNowPlayingPrefix,
    required this.lyricsNone,
    required this.lyricsLoading,
    required this.lyricsEmptyPrompt,
    required this.lyricsInstrumentalDots,
    required this.queueEmpty,
    required this.queueHeadingUpper,
    required this.queueUpNext,
    required this.queueUpNextUpper,
    required this.queueClearCta,
    required this.queueClearShort,
    // Sleep Timer (Mobile overflow)
    required this.sleepTimerTitle,
    required this.sleepTimerEndOfTrack,
    required this.sleepTimerEndOfTrackShort,
    required this.sleepTimerStoppingAtEnd,
    required this.sleepTimerStoppingIn,
    required this.sleepTimerMinutesUnit,
    required this.sleepTimerDisable,
    // Home, Explore & Library
    required this.greetingMorning,
    required this.greetingAfternoon,
    required this.greetingEvening,
    required this.homeMoodForYou,
    required this.homeMoodChill,
    required this.homeMoodFocus,
    required this.homeMoodNight,
    required this.homeMoodPodcasts,
    required this.heroKickerTonight,
    required this.heroKickerNow,
    required this.heroListenCta,
    required this.homeOnRotation,
    required this.homeRecentlyPlayed,
    required this.homeForYouNow,
    required this.homeLoading,
    required this.homeEmpty,
    required this.commonViewAll,
    required this.commonNothingHere,
    required this.exploreTabFeatured,
    required this.exploreTabNew,
    required this.exploreTabCharts,
    required this.exploreTabMoods,
    required this.exploreCardNewSub,
    required this.exploreCardChartsSub,
    required this.exploreCardPodcastsSub,
    required this.exploreBannerNewKicker,
    required this.exploreBannerChartsKicker,
    required this.exploreBannerPodcastsKicker,
    required this.exploreNotableReleases,
    required this.exploreTrendingPodcasts,
    required this.exploreTrendingCharts,
    required this.exploreLoading,
    required this.libTabPlaylists,
    required this.libTabSongs,
    required this.libTabAlbums,
    required this.libTabArtists,
    required this.libTabDownloaded,
    required this.libNewPlaylist,
    required this.libSortRecent,
    required this.libSortAlpha,
    required this.libSortPlayed,
    required this.overlineAlbum,
    required this.overlinePodcast,
    required this.overlinePlaylist,
    required this.overlineArtist,
    required this.overlineDownloads,
    required this.downloadsTracksSuffix,
    required this.playAll,
    required this.podcastsLoading,
    required this.tableColTitle,
    required this.tableColAlbum,
    required this.tableColDuration,
    // Detail Views
    required this.collectionLoading,
    required this.collectionNotLoaded,
    required this.actionEdit,
    required this.actionDelete,
    required this.actionRename,
    required this.actionSaveToLibrary,
    required this.actionRemoveFromLibrary,
    required this.actionLoadMore,
    required this.actionLoadingMore,
    required this.artistLoading,
    required this.artistNotLoaded,
    required this.artistSubscribed,
    required this.artistSubscribe,
    required this.artistAllSongs,
    required this.artistTopSongs,
    // Track Overflow & Playlist Dialogs
    required this.menuPlayNext,
    required this.menuAddQueue,
    required this.menuAddPlaylist,
    required this.menuManagePlaylists,
    required this.menuAddLiked,
    required this.menuRemoveLiked,
    required this.menuGoAlbum,
    required this.menuGoArtist,
    required this.menuShare,
    required this.menuDownloading,
    required this.menuRemoveDownload,
    required this.menuDownload,
    required this.pickerLoading,
    required this.pickerEmpty,
    required this.pickerNewPlaceholder,
    required this.pickerCreateAdd,
    required this.playlistNewTitle,
    required this.playlistCreateCta,
    required this.playlistEditTitle,
    required this.playlistSaveCta,
    required this.playlistTitlePlaceholder,
    required this.playlistDescPlaceholder,
    required this.privacyPrivate,
    required this.privacyUnlisted,
    required this.privacyPublic,
    required this.commonSaving,
    required this.commonCancel,
    required this.commonDeleting,
    required this.deletePlaylistTitle,
    required this.deletePlaylistCta,
    required this.deletePlaylistConfirmPrefix,
    required this.deletePlaylistConfirmSuffix,
    // Onboarding & Auth
    required this.onboardingTitle,
    required this.onboardingSubtitle,
    required this.onboardingGoogleCta,
    required this.onboardingGoogleBusy,
    required this.authVerifying,
    // Devices & Pairing
    required this.devicesAddDevice,
    required this.devicesAudioOutputUpper,
    required this.devicesOtherDevicesUpper,
    required this.devicesLinkedEyebrow,
    required this.devicesThisPhone,
    required this.devicesSpeaker,
    required this.devicesWired,
    required this.devicesBluetooth,
    required this.devicesPlayingOnPrefix,
    required this.devicesRemoteListening,
    required this.devicesTapToPlayHere,
    required this.devicesOnlineHint,
    required this.devicesOfflineLabel,
    required this.devicesNoneOnline,
    required this.devicesPairEmptyHint,
    required this.pairHeading,
    required this.pairDesc,
    required this.pairGenerating,
    required this.pairGenerateBtn,
    required this.pairActiveCodePrefix,
    required this.pairInputPlaceholder,
    required this.pairSubmit,
    required this.pairScanHint,
    required this.pairExpires,
    required this.pairLinkedLive,
    required this.pairLinked,
    // Settings
    required this.settingsTitle,
    required this.secAccount,
    required this.secAccountUpper,
    required this.secAppearance,
    required this.secAppearanceUpper,
    required this.secSound,
    required this.secSoundUpper,
    required this.secApp,
    required this.secDownloads,
    required this.secDownloadsUpper,
    required this.secAbout,
    required this.secAboutUpper,
    required this.appearanceSub,
    required this.appearanceTheme,
    required this.themeEspresso,
    required this.themeCrema,
    required this.themeSystem,
    required this.appearanceDensity,
    required this.densityComfortable,
    required this.densityCompact,
    required this.appearanceLanguage,
    required this.langFr,
    required this.langEn,
    required this.soundSub,
    required this.soundQuality,
    required this.qualityLow,
    required this.qualityNormal,
    required this.qualityHigh,
    required this.soundNormalize,
    required this.soundNormalizeSub,
    required this.soundCrossfade,
    required this.soundCrossfadeSub,
    required this.soundEq,
    required this.soundEqHide,
    required this.soundEqReset,
    required this.eqPresetFlat,
    required this.eqPresetBass,
    required this.eqPresetTreble,
    required this.eqPresetVocal,
    required this.eqBass,
    required this.eqMid,
    required this.eqTreble,
    required this.accountSub,
    required this.accountFallbackName,
    required this.accountPlanPremium,
    required this.accountPlanFree,
    required this.accountPlanSignedIn,
    required this.accountSignedOut,
    required this.accountSwitch,
    required this.accountSignOut,
    required this.accountDiscord,
    required this.accountLastFm,
    required this.accountResetReco,
    required this.accountResetDone,
    required this.lastFmTitle,
    required this.lastFmUsername,
    required this.lastFmPassword,
    required this.lastFmSignIn,
    required this.lastFmSigningIn,
    required this.lastFmConnectedAs,
    required this.lastFmSignOut,
    required this.sysSub,
    required this.sysCloseTray,
    required this.sysAutostart,
    required this.sysMiniPlayer,
    required this.sysQuit,
    required this.sysShortcutsHint,
    required this.trayOpen,
    required this.trayQuit,
    required this.downloadsSub,
    required this.downloadsPurge,
    required this.downloadsPurgeConfirm,
    required this.downloadsPurgeConfirmCta,
    required this.sizeUnitMb,
    // About & Updates
    required this.aboutAppName,
    required this.aboutVersionPrefix,
    required this.aboutCopyright,
    required this.aboutLegalDisclaimer,
    required this.aboutUpdateChecking,
    required this.aboutUpToDate,
    required this.aboutUpdateAvailable,
    required this.aboutUpdateError,
    required this.aboutCheckUpdates,
    required this.aboutInstallRestart,
    required this.aboutInstallUpdate,
    required this.aboutInstallShort,
    required this.aboutUpdateCta,
    required this.aboutDownloadingPrefix,
    required this.aboutInstallingPrefix,
    required this.aboutRetry,
    required this.aboutUpdateChannel,
    required this.channelProduction,
    required this.channelBeta,
    required this.channelNightly,
    required this.aboutChannelDowngradeAndroid,
    // Consumer Errors
    required this.errorAuthNoBrowser,
    required this.errorAuthWindowClosed,
    required this.errorAuthTimeout,
    required this.errorAuthLaunchFailed,
    required this.errorAuthFailed,
    required this.errorSignInRequired,
    required this.errorSessionExpired,
    required this.errorPremiumRequired,
    required this.errorLastFmInvalid,
    required this.errorNetwork,
    required this.errorPlayback,
    required this.errorStorage,
    required this.errorInvalidInviteCode,
    required this.errorInvalidPairCode,
    required this.errorGeneric,
  });

  final SeaowLocale locale;

  final String navHome, navSearch, navExplore, navLibrary, navLiked;
  final String navDownloads, navPodcasts, navDevices, sidebarPlaylists;
  final String fallbackPlaylistTitle, fallbackAlbumTitle;
  final String fallbackArtistTitle, fallbackPodcastTitle;
  final String trackCountSingular, trackCountPlural;

  final String searchPlaceholder, searchResultsFor, searchResultsHeading;
  final String searchLoading, searchCollectionsHeading, searchEmpty;
  final String searchFilterAll, searchFilterSongs, searchFilterAlbums;
  final String searchFilterArtists, searchFilterPlaylists;
  final String listenTogether, ltActiveRoom, ltSectionUpper, ltRoomPrefix;
  final String ltRelayConnected, ltRelayConnecting, ltCodePrefix;
  final String ltListenersSuffix, ltParticipantsSuffix, ltLeaveSession;
  final String ltLeaveShort, ltDesc, ltStartSession, ltHostBtn;
  final String ltJoinPlaceholder, ltRoomCodePlaceholder, ltJoinBtn;

  final String tabLyrics, tabFocus, tabQueue, clipModeTrack, clipModeVideo;
  final String clipUnavailable, playerNoTrack, playerNowPlayingPrefix;
  final String lyricsNone, lyricsLoading, lyricsEmptyPrompt;
  final String lyricsInstrumentalDots, queueEmpty, queueHeadingUpper;
  final String queueUpNext, queueUpNextUpper, queueClearCta, queueClearShort;

  final String sleepTimerTitle, sleepTimerEndOfTrack, sleepTimerEndOfTrackShort;
  final String sleepTimerStoppingAtEnd, sleepTimerStoppingIn;
  final String sleepTimerMinutesUnit, sleepTimerDisable;

  final String greetingMorning, greetingAfternoon, greetingEvening;
  final String homeMoodForYou, homeMoodChill, homeMoodFocus;
  final String homeMoodNight, homeMoodPodcasts;
  final String heroKickerTonight, heroKickerNow, heroListenCta;
  final String homeOnRotation, homeRecentlyPlayed, homeForYouNow;
  final String homeLoading, homeEmpty, commonViewAll, commonNothingHere;
  final String exploreTabFeatured, exploreTabNew, exploreTabCharts;
  final String exploreTabMoods, exploreCardNewSub, exploreCardChartsSub;
  final String exploreCardPodcastsSub, exploreBannerNewKicker;
  final String exploreBannerChartsKicker, exploreBannerPodcastsKicker;
  final String exploreNotableReleases, exploreTrendingPodcasts;
  final String exploreTrendingCharts, exploreLoading;
  final String libTabPlaylists, libTabSongs, libTabAlbums, libTabArtists;
  final String libTabDownloaded, libNewPlaylist, libSortRecent, libSortAlpha;
  final String libSortPlayed, overlineAlbum, overlinePodcast, overlinePlaylist;
  final String overlineArtist, overlineDownloads, downloadsTracksSuffix;
  final String playAll, podcastsLoading;
  final String tableColTitle, tableColAlbum, tableColDuration;

  final String collectionLoading, collectionNotLoaded;
  final String actionEdit, actionDelete, actionRename;
  final String actionSaveToLibrary, actionRemoveFromLibrary;
  final String actionLoadMore, actionLoadingMore;
  final String artistLoading, artistNotLoaded, artistSubscribed;
  final String artistSubscribe, artistAllSongs, artistTopSongs;

  final String menuPlayNext, menuAddQueue, menuAddPlaylist, menuManagePlaylists;
  final String menuAddLiked, menuRemoveLiked, menuGoAlbum, menuGoArtist;
  final String menuShare, menuDownloading, menuRemoveDownload, menuDownload;
  final String pickerLoading, pickerEmpty, pickerNewPlaceholder;
  final String pickerCreateAdd, playlistNewTitle, playlistCreateCta;
  final String playlistEditTitle, playlistSaveCta, playlistTitlePlaceholder;
  final String playlistDescPlaceholder, privacyPrivate, privacyUnlisted;
  final String privacyPublic, commonSaving, commonCancel, commonDeleting;
  final String deletePlaylistTitle, deletePlaylistCta;
  final String deletePlaylistConfirmPrefix, deletePlaylistConfirmSuffix;

  final String onboardingTitle, onboardingSubtitle;
  final String onboardingGoogleCta, onboardingGoogleBusy, authVerifying;

  final String devicesAddDevice, devicesAudioOutputUpper;
  final String devicesOtherDevicesUpper, devicesLinkedEyebrow;
  final String devicesThisPhone, devicesSpeaker, devicesWired, devicesBluetooth;
  final String devicesPlayingOnPrefix, devicesRemoteListening;
  final String devicesTapToPlayHere, devicesOnlineHint, devicesOfflineLabel;
  final String devicesNoneOnline, devicesPairEmptyHint;
  final String pairHeading, pairDesc, pairGenerating, pairGenerateBtn;
  final String pairActiveCodePrefix, pairInputPlaceholder, pairSubmit;
  final String pairScanHint, pairExpires, pairLinkedLive, pairLinked;

  final String settingsTitle, secAccount, secAccountUpper;
  final String secAppearance, secAppearanceUpper, secSound, secSoundUpper;
  final String secApp, secDownloads, secDownloadsUpper, secAbout, secAboutUpper;
  final String appearanceSub, appearanceTheme;
  final String themeEspresso, themeCrema, themeSystem;
  final String appearanceDensity, densityComfortable, densityCompact;
  final String appearanceLanguage, langFr, langEn;
  final String soundSub, soundQuality, qualityLow, qualityNormal, qualityHigh;
  final String soundNormalize, soundNormalizeSub;
  final String soundCrossfade, soundCrossfadeSub;
  final String soundEq, soundEqHide, soundEqReset;
  final String eqPresetFlat, eqPresetBass, eqPresetTreble, eqPresetVocal;
  final String eqBass, eqMid, eqTreble;
  final String accountSub, accountFallbackName, accountPlanPremium;
  final String accountPlanFree, accountPlanSignedIn, accountSignedOut;
  final String accountSwitch, accountSignOut, accountDiscord, accountLastFm;
  final String accountResetReco, accountResetDone;
  final String lastFmTitle, lastFmUsername, lastFmPassword, lastFmSignIn;
  final String lastFmSigningIn, lastFmConnectedAs, lastFmSignOut;
  final String sysSub, sysCloseTray, sysAutostart, sysMiniPlayer, sysQuit;
  final String sysShortcutsHint, trayOpen, trayQuit;
  final String downloadsSub, downloadsPurge, downloadsPurgeConfirm;
  final String downloadsPurgeConfirmCta, sizeUnitMb;

  final String aboutAppName, aboutVersionPrefix, aboutCopyright;
  final String aboutLegalDisclaimer, aboutUpdateChecking, aboutUpToDate;
  final String aboutUpdateAvailable, aboutUpdateError, aboutCheckUpdates;
  final String aboutInstallRestart, aboutInstallUpdate, aboutInstallShort;
  final String aboutUpdateCta, aboutDownloadingPrefix, aboutInstallingPrefix;
  final String aboutRetry, aboutUpdateChannel;
  final String channelProduction, channelBeta, channelNightly;
  final String aboutChannelDowngradeAndroid;

  final String errorAuthNoBrowser, errorAuthWindowClosed, errorAuthTimeout;
  final String errorAuthLaunchFailed, errorAuthFailed, errorSignInRequired;
  final String errorSessionExpired, errorPremiumRequired, errorLastFmInvalid;
  final String errorNetwork, errorPlayback, errorStorage;
  final String errorInvalidInviteCode, errorInvalidPairCode, errorGeneric;

  static SeaowStrings of(SeaowLocale locale) {
    return locale == SeaowLocale.en ? seaowStringsEn : seaowStringsFr;
  }

  static SeaowStrings forCode(String? code) {
    return of(SeaowLocale.parse(code));
  }

  /// Localized greeting (`Bonjour, <Prénom>` / `Good morning, <Name>`).
  String greetingForHour(int hour, {String? firstName}) {
    final base = hour >= 18
        ? greetingEvening
        : (hour >= 12 ? greetingAfternoon : greetingMorning);
    final trimmed = firstName?.trim() ?? '';
    return trimmed.isEmpty ? base : '$base, $trimmed';
  }

  String trackCountLabel(int count) {
    final unit = count == 1 ? trackCountSingular : trackCountPlural;
    return '$count $unit';
  }

  String fallbackTitleForKind(String kind) {
    switch (kind.trim().toLowerCase()) {
      case 'album':
        return fallbackAlbumTitle;
      case 'artist':
      case 'profile':
        return fallbackArtistTitle;
      case 'podcast':
        return fallbackPodcastTitle;
      default:
        return fallbackPlaylistTitle;
    }
  }

  String formatVersion(String version) => '$aboutVersionPrefix $version';

  String formatPlayingOn(String deviceName) =>
      '$devicesPlayingOnPrefix $deviceName';
}
