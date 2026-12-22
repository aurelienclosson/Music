import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../models/update_state.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../widgets/seaow_motion.dart';
import 'mobile_bottom_chrome.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_overlay_wiring.dart';
import 'mobile_shell_helpers.dart';
import 'mobile_sign_in_screen.dart';
import 'mobile_tabs_pager.dart';

export 'mobile_browse_widgets.dart'
    show
        MobileNowPlayingBuilder,
        MobileOverlaySheetBuilder,
        MobileTrackOverflowBuilder;

/// Entry builder for the Mobile shell referenced by `lib/main.dart`.
Widget buildMobileShell(AppController controller) {
  return MobileShell(controller: controller);
}

/// Root Mobile shell coordinating Sign-In, 3 swipeable keep-alive primary tabs
/// (Home / Explore / Library), nested detail stack with swipe-back, real
/// PlaylistPicker modal, floating bottom chrome, and PopScope Back unwinding.
class MobileShell extends StatefulWidget {
  const MobileShell({
    super.key,
    required this.controller,
    this.currentHourOverride,
    this.nowPlayingBuilder,
    this.devicesSheetBuilder,
    this.settingsSheetBuilder,
    this.overflowSheetBuilder,
    this.sleepTimerSheetBuilder,
    this.onNowPlayingRequested,
    this.onDevicesRequested,
    this.onSettingsRequested,
    this.onTrackOverflowRequested,
    this.onSleepTimerRequested,
  });

  final AppController controller;
  final int? currentHourOverride;
  final MobileNowPlayingBuilder? nowPlayingBuilder;
  final MobileOverlaySheetBuilder? devicesSheetBuilder;
  final MobileOverlaySheetBuilder? settingsSheetBuilder;
  final MobileTrackOverflowBuilder? overflowSheetBuilder;
  final MobileOverlaySheetBuilder? sleepTimerSheetBuilder;
  final VoidCallback? onNowPlayingRequested;
  final VoidCallback? onDevicesRequested;
  final VoidCallback? onSettingsRequested;
  final ValueChanged<TrackItem>? onTrackOverflowRequested;
  final VoidCallback? onSleepTimerRequested;

  @override
  State<MobileShell> createState() => _MobileShellState();
}

class _MobileShellState extends State<MobileShell> {
  MobileNavTab _activeTab = MobileNavTab.home;
  final SeaowTabPagerController _tabPagerController = SeaowTabPagerController();
  double? _tabPageProgress;
  final List<MobileDetailStackEntry> _detailStack = <MobileDetailStackEntry>[];
  String? _dismissedCollectionId;
  String? _dismissedArtistId;
  String? _lastSeenCollectionId;
  String? _lastSeenArtistId;
  int _lastSeenCollectionOpenToken = 0;
  int _lastSeenArtistOpenToken = 0;
  CollectionDetailState? _lastSeenCollectionState;
  ArtistDetailState? _lastSeenArtistState;
  bool _homeLoadBatchSync = false;
  bool _lastExternalDetailIsArtist = false;
  final Set<String> _knownInPlaylistIds = <String>{};

  bool _wasSignedIn = false;
  String? _lastAccountId;
  int _lastSessionEpoch = 0;

  bool _nowPlayingOpen = false;
  bool _devicesOpen = false;
  bool _settingsOpen = false;
  bool _sleepTimerOpen = false;
  TrackItem? _overflowTrack;
  int _navTransitionDir = 0;

  @override
  void initState() {
    super.initState();
    _attachControllerListeners(widget.controller);
  }

  @override
  void didUpdateWidget(covariant MobileShell oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      _detachControllerListeners(oldWidget.controller);
      _attachControllerListeners(widget.controller);
    }
  }

  @override
  void dispose() {
    _detachControllerListeners(widget.controller);
    super.dispose();
  }

  void _attachControllerListeners(AppController controller) {
    final auth = controller.auth;
    _wasSignedIn = auth.signedIn;
    final initialAccountId = auth.snapshot.accountId?.trim() ?? '';
    _lastAccountId = auth.signedIn && initialAccountId.isNotEmpty
        ? initialAccountId
        : null;
    _lastSessionEpoch = auth.signedIn ? auth.snapshot.sessionEpoch : 0;
    auth.addListener(_handleAuthChanged);

    final catalog = controller.catalog;
    _lastSeenCollectionState = catalog.activeCollection;
    _lastSeenArtistState = catalog.activeArtist;
    _lastSeenCollectionOpenToken = catalog.activeCollection?.openToken ?? 0;
    _lastSeenArtistOpenToken = catalog.activeArtist?.openToken ?? 0;
    _lastSeenCollectionId = catalog.activeCollection != null
        ? normalizeCollectionId(catalog.activeCollection!.id)
        : null;
    _lastSeenArtistId = catalog.activeArtist?.id.trim();
    _lastExternalDetailIsArtist =
        _lastSeenCollectionId == null &&
        (_lastSeenArtistId?.isNotEmpty ?? false);
    catalog.addListener(_handleCatalogChanged);
  }

  void _detachControllerListeners(AppController controller) {
    controller.auth.removeListener(_handleAuthChanged);
    controller.catalog.removeListener(_handleCatalogChanged);
  }

  void _handleAuthChanged() {
    final auth = widget.controller.auth;
    final signedIn = auth.signedIn;
    final prevAccountId = _lastAccountId?.trim() ?? '';
    final currAccountId = auth.snapshot.accountId?.trim() ?? '';
    final sessionEpoch = auth.snapshot.sessionEpoch;
    final signedOut =
        (auth.initialized && !signedIn) || (_wasSignedIn && !signedIn);
    final accountSwitched =
        _wasSignedIn &&
        signedIn &&
        ((prevAccountId.isNotEmpty &&
                currAccountId.isNotEmpty &&
                currAccountId != prevAccountId) ||
            (sessionEpoch > 0 &&
                _lastSessionEpoch > 0 &&
                sessionEpoch != _lastSessionEpoch));
    _wasSignedIn = signedIn;
    if (!signedIn) {
      _lastAccountId = null;
      _lastSessionEpoch = 0;
    } else if (accountSwitched) {
      _lastAccountId = currAccountId.isNotEmpty ? currAccountId : null;
      _lastSessionEpoch = sessionEpoch;
    } else {
      _lastAccountId = currAccountId.isNotEmpty
          ? currAccountId
          : _lastAccountId;
      _lastSessionEpoch = sessionEpoch > 0 ? sessionEpoch : _lastSessionEpoch;
    }
    if (signedOut || accountSwitched) {
      _resetSessionUiState();
    }
  }

  void _resetSessionUiState() {
    final catalog = widget.controller.catalog;
    final nextDismissedCol = catalog.activeCollection != null
        ? normalizeCollectionId(catalog.activeCollection!.id)
        : null;
    final nextDismissedArt = catalog.activeArtist?.id.trim();
    final nav = mounted ? Navigator.maybeOf(context) : null;
    final hasModalRoute = nav?.canPop() ?? false;
    final hasState =
        _activeTab != MobileNavTab.home ||
        _detailStack.isNotEmpty ||
        _dismissedCollectionId != nextDismissedCol ||
        _dismissedArtistId != nextDismissedArt ||
        _knownInPlaylistIds.isNotEmpty ||
        _lastExternalDetailIsArtist ||
        _nowPlayingOpen ||
        _devicesOpen ||
        _settingsOpen ||
        _sleepTimerOpen ||
        _overflowTrack != null ||
        hasModalRoute;
    if (!hasState) {
      return;
    }
    void clear() {
      _activeTab = MobileNavTab.home;
      _tabPageProgress = null;
      _detailStack.clear();
      _dismissedCollectionId = nextDismissedCol;
      _dismissedArtistId = nextDismissedArt;
      _lastSeenCollectionId = nextDismissedCol;
      _lastSeenArtistId = nextDismissedArt;
      _lastSeenCollectionOpenToken = catalog.activeCollection?.openToken ?? 0;
      _lastSeenArtistOpenToken = catalog.activeArtist?.openToken ?? 0;
      _lastSeenCollectionState = catalog.activeCollection;
      _lastSeenArtistState = catalog.activeArtist;
      _knownInPlaylistIds.clear();
      _lastExternalDetailIsArtist = false;
      _nowPlayingOpen = false;
      _devicesOpen = false;
      _settingsOpen = false;
      _sleepTimerOpen = false;
      _overflowTrack = null;
    }

    if (mounted) {
      setState(clear);
      _tabPagerController.jumpTo(0);
      if (hasModalRoute) nav!.popUntil((Route<dynamic> route) => route.isFirst);
    } else {
      clear();
    }
  }

  void _handleCatalogChanged() {
    final catalog = widget.controller.catalog;
    final col = catalog.activeCollection;
    final art = catalog.activeArtist;
    final colRefChanged = !identical(col, _lastSeenCollectionState);
    final artRefChanged = !identical(art, _lastSeenArtistState);
    final colOpened =
        col != null &&
        ((col.openToken > 0 && col.openToken != _lastSeenCollectionOpenToken) ||
            (colRefChanged && col.loading));
    final artOpened =
        art != null &&
        ((art.openToken > 0 && art.openToken != _lastSeenArtistOpenToken) ||
            (artRefChanged && art.loading));
    final currColId = col != null ? normalizeCollectionId(col.id) : null;
    final currArtId = art?.id.trim();
    final colChanged = currColId != _lastSeenCollectionId;
    final artChanged = currArtId != _lastSeenArtistId;

    _lastSeenCollectionState = col;
    _lastSeenArtistState = art;
    _lastSeenCollectionOpenToken = col?.openToken ?? _lastSeenCollectionOpenToken;
    _lastSeenArtistOpenToken = art?.openToken ?? _lastSeenArtistOpenToken;
    _lastSeenCollectionId = currColId;
    _lastSeenArtistId = currArtId;

    if (catalog.homeLoading && !colRefChanged && !artRefChanged) {
      if (!_homeLoadBatchSync) {
        _homeLoadBatchSync = true;
        scheduleMicrotask(() => _homeLoadBatchSync = false);
      }
      return;
    }
    if (currColId == null && currArtId == null) {
      _lastExternalDetailIsArtist = false;
      return;
    }
    if (!_homeLoadBatchSync) {
      if (artOpened && !colOpened) {
        _lastExternalDetailIsArtist = true;
        _dismissedArtistId = null;
        return;
      }
      if (colOpened && !artOpened) {
        _lastExternalDetailIsArtist = false;
        _dismissedCollectionId = null;
        return;
      }
    }
    if (artChanged && currArtId != null && currArtId.isNotEmpty) {
      _lastExternalDetailIsArtist = true;
      if (_dismissedArtistId != null && _dismissedArtistId != currArtId) {
        _dismissedArtistId = null;
      }
    } else if (colChanged && currColId != null && currColId.isNotEmpty) {
      _lastExternalDetailIsArtist = false;
      if (_dismissedCollectionId != null &&
          _dismissedCollectionId != currColId) {
        _dismissedCollectionId = null;
      }
    }
  }

  String? _activeCollectionId(CatalogController catalog) =>
      catalog.activeCollection != null
      ? normalizeCollectionId(catalog.activeCollection!.id)
      : null;

  void _dismissActiveExternalDetails(CatalogController catalog) {
    _dismissedCollectionId = _activeCollectionId(catalog);
    _dismissedArtistId = catalog.activeArtist?.id.trim();
  }

  bool get _hasExternalCollection {
    final id = _activeCollectionId(widget.controller.catalog);
    return id != null && id != _dismissedCollectionId;
  }

  bool get _hasExternalArtist {
    final id = widget.controller.catalog.activeArtist?.id.trim();
    return id != null && id != _dismissedArtistId;
  }

  bool get _isDetailVisible =>
      _detailStack.isNotEmpty || _hasExternalCollection || _hasExternalArtist;

  bool get _hasBackTarget =>
      _sleepTimerOpen || _overflowTrack != null || _devicesOpen ||
      _settingsOpen || _nowPlayingOpen || _isDetailVisible ||
      _activeTab != MobileNavTab.home;

  void _syncTabSideEffects(MobileNavTab tab) {
    final catalog = widget.controller.catalog;
    if (tab == MobileNavTab.home &&
        widget.controller.auth.signedIn &&
        catalog.homeMood == HomeMood.podcasts &&
        catalog.exploreSection != ExploreSection.podcasts &&
        !catalog.exploreLoading) {
      unawaited(catalog.loadExplore(ExploreSection.podcasts));
    } else if (tab == MobileNavTab.search &&
        widget.controller.auth.signedIn &&
        catalog.activeExplorePage.isEmpty &&
        !catalog.exploreLoading) {
      unawaited(catalog.loadExplore(catalog.exploreSection));
    }
  }

  void _handleTabChanged(MobileNavTab tab) {
    if (_activeTab != tab) {
      setState(() => _activeTab = tab);
      _syncTabSideEffects(tab);
    }
  }

  void _selectTab(MobileNavTab tab) {
    final catalog = widget.controller.catalog;
    final hadDetail = _isDetailVisible;
    setState(() {
      _navTransitionDir = 0;
      _activeTab = tab;
      _tabPageProgress = null;
      _detailStack.clear();
      _dismissActiveExternalDetails(catalog);
    });
    if (hadDetail) {
      _tabPagerController.jumpTo(tab.index);
    } else {
      _tabPagerController.animateTo(tab.index);
    }
    _syncTabSideEffects(tab);
  }

  void _openCollection(
    String kind,
    String id,
    String title,
    String subtitle,
    String? cover,
  ) {
    final cleanId = normalizeCollectionId(id);
    final safeTitle = isRawCollectionId(title, targetId: cleanId)
        ? ''
        : sanitizeDisplayText(title).trim();
    setState(() {
      _navTransitionDir = 1;
      _nowPlayingOpen = false;
      _overflowTrack = null;
      _dismissedCollectionId = null;
      _lastExternalDetailIsArtist = false;
      _detailStack.add(MobileDetailStackEntry(
        isArtist: false, id: cleanId, kind: kind,
        title: safeTitle, subtitle: subtitle, cover: cover,
      ));
    });
    unawaited(widget.controller.catalog.openCollection(
      id: cleanId, kind: kind,
      seedTitle: safeTitle.isEmpty ? null : safeTitle,
      seedSubtitle: subtitle.isEmpty ? null : subtitle,
      seedCover: cover,
    ));
  }

  void _openArtist(String id, String name, String? cover) {
    final cleanId = id.trim();
    final cleanName = sanitizeDisplayText(name).trim();
    setState(() {
      _navTransitionDir = 1;
      _nowPlayingOpen = false;
      _overflowTrack = null;
      _dismissedArtistId = null;
      _lastExternalDetailIsArtist = true;
      _detailStack.add(MobileDetailStackEntry(
        isArtist: true, id: cleanId, kind: 'artist', title: cleanName, cover: cover,
      ));
    });
    unawaited(widget.controller.catalog.openArtist(
      id: cleanId, seedName: cleanName.isEmpty ? null : cleanName, seedCover: cover,
    ));
  }

  void _popDetail() {
    final catalog = widget.controller.catalog;
    if (_detailStack.isNotEmpty) {
      MobileDetailStackEntry? revealed;
      setState(() {
        _navTransitionDir = -1;
        _detailStack.removeLast();
        if (_detailStack.isNotEmpty) {
          revealed = _detailStack.last;
        } else {
          _dismissActiveExternalDetails(catalog);
        }
      });
      if (revealed != null) {
        unawaited(openMobileDetailEntry(catalog, revealed!));
      }
      return;
    }
    setState(() {
      _navTransitionDir = -1;
      _dismissActiveExternalDetails(catalog);
    });
  }

  void _unwindBack() {
    if (_sleepTimerOpen) {
      setState(() => _sleepTimerOpen = false);
    } else if (_overflowTrack != null) {
      setState(() => _overflowTrack = null);
    } else if (_devicesOpen) {
      setState(() => _devicesOpen = false);
    } else if (_settingsOpen) {
      setState(() => _settingsOpen = false);
    } else if (_nowPlayingOpen) {
      setState(() => _nowPlayingOpen = false);
    } else if (_isDetailVisible) {
      _popDetail();
    } else if (_activeTab != MobileNavTab.home) {
      _selectTab(MobileNavTab.home);
    }
  }

  void _triggerOverlay(VoidCallback? onReq, Object? builder, VoidCallback open) {
    onReq?.call();
    if (builder != null || onReq == null) setState(open);
  }

  void _triggerNowPlaying() => _triggerOverlay(widget.onNowPlayingRequested, widget.nowPlayingBuilder, () => _nowPlayingOpen = true);
  void _triggerDevices() => _triggerOverlay(widget.onDevicesRequested, widget.devicesSheetBuilder, () => _devicesOpen = true);
  void _triggerSettings() => _triggerOverlay(widget.onSettingsRequested, widget.settingsSheetBuilder, () => _settingsOpen = true);
  void _triggerSleepTimer() => _triggerOverlay(widget.onSleepTimerRequested, widget.sleepTimerSheetBuilder, () => _sleepTimerOpen = true);

  void _triggerTrackOverflow(TrackItem track) {
    widget.onTrackOverflowRequested?.call(track);
    if (widget.overflowSheetBuilder != null || widget.onTrackOverflowRequested == null) {
      setState(() => _overflowTrack = track);
    }
  }

  void _openPlaylistPicker(TrackItem track) {
    unawaited(
      showMobileTrackPlaylistPicker(
        context: context,
        controller: widget.controller,
        track: track,
        onMembershipChanged: (bool inAny) {
          if (!mounted) return;
          final changed = inAny ? _knownInPlaylistIds.add(track.id) : _knownInPlaylistIds.remove(track.id);
          if (changed) setState(() {});
        },
      ),
    );
  }

  void _handleUpdateAction() {
    final updates = widget.controller.updates;
    unawaited(
      updates.state.stage == UpdateStage.confirmation
          ? updates.retryConfirmation()
          : updates.startOrInstallUpdate(),
    );
  }

  void _syncRenamedPlaylistInStack(String id, String title, String subtitle) {
    if (mounted) {
      setState(() => syncRenamedPlaylistEntries(_detailStack, id, title, subtitle));
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    return ScrollConfiguration(
      behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
      child: ListenableBuilder(
        listenable: Listenable.merge(<Listenable>[
          controller, controller.settings, controller.auth, controller.catalog,
          controller.library, controller.player, controller.social, controller.updates,
        ]),
        builder: (BuildContext context, Widget? _) {
          final scheme = Theme.of(context).colorScheme;
          final isDark = Theme.of(context).brightness == Brightness.dark;
          final auth = controller.auth;

          if (auth.initialized && !auth.signedIn) {
            return Scaffold(
              key: const ValueKey<String>('mobile_shell_root'),
              backgroundColor: scheme.surface,
              body: MobileSignInScreen(
                strings: controller.strings,
                busy: auth.busy,
                errorMessage: auth.errorMessage,
                onStartSignIn: () => unawaited(auth.signInWithGoogle(darkTheme: isDark)),
              ),
            );
          }

          final playerState = controller.player.state;
          final currentTrack = playerState.currentTrack;
          final hasTrack = currentTrack != null;
          final showOta = controller.updates.isBannerVisible && !controller.updates.state.isStoreManaged && !_nowPlayingOpen;
          final bottomPadding = (hasTrack ? 176.0 : 96.0) + (showOta ? 76.0 : 0.0);
          final downloadedCollectionIds = controller.library.offlineSnapshot.collections
              .map((OfflineCollection c) => normalizeCollectionId(c.id))
              .toSet();
          final showIdleNoTrackHint = !auth.initialized && !auth.signedIn && !hasTrack && controller.catalog.homePage.isEmpty;

          final actions = MobileBrowseActions(
            knownInPlaylistIds: _knownInPlaylistIds,
            downloadedCollectionIds: downloadedCollectionIds,
            onOpenSettings: _triggerSettings,
            onPlayTracks: (List<TrackItem> t, int i, {bool shuffle = false}) =>
                unawaited(playMobileTracks(controller, t, i, shuffle: shuffle)),
            onPlayCollection: (String k, String id, {bool shuffle = false}) =>
                unawaited(playMobileCollectionById(controller, k, id, shuffle: shuffle)),
            onOpenCollection: _openCollection,
            onOpenArtist: _openArtist,
            onAddToPlaylist: _openPlaylistPicker,
            onOpenTrackOverflow: _triggerTrackOverflow,
          );

          final String activeRouteKey = _detailStack.isNotEmpty
              ? 'detail_${_detailStack.last.isArtist ? 'artist' : _detailStack.last.kind}_${_detailStack.last.id}_${_detailStack.length}'
              : ((_lastExternalDetailIsArtist && _hasExternalArtist) || (!_hasExternalCollection && _hasExternalArtist))
              ? 'ext_artist_${controller.catalog.activeArtist!.id}'
              : _hasExternalCollection
              ? 'ext_col_${_activeCollectionId(controller.catalog)}'
              : 'tab_${_activeTab.name}';

          return PopScope<void>(
            canPop: !_hasBackTarget,
            onPopInvokedWithResult: (bool didPop, void _) {
              if (!didPop) _unwindBack();
            },
            child: Scaffold(
              key: const ValueKey<String>('mobile_shell_root'),
              backgroundColor: scheme.surface,
              body: Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  TickerMode(
                    enabled: !_isDetailVisible && !_nowPlayingOpen,
                    child: Offstage(
                      offstage: _isDetailVisible,
                      child: MobilePrimaryTabsPager(
                        pagerController: _tabPagerController,
                        activeTab: _activeTab,
                        controller: controller,
                        bottomPadding: bottomPadding,
                        actions: actions,
                        showIdleNoTrackHint: showIdleNoTrackHint,
                        currentHourOverride: widget.currentHourOverride,
                        onTabChanged: _handleTabChanged,
                        onPageProgressChanged: (double? p) {
                          if (mounted && _tabPageProgress != p) {
                            setState(() => _tabPageProgress = p);
                          }
                        },
                      ),
                    ),
                  ),
                  if (_isDetailVisible)
                    MobileRouteTransition(
                      key: ValueKey<String>('mobile_route_anim_$activeRouteKey'),
                      direction: _navTransitionDir,
                      child: SeaowSwipeBackWrapper(
                        onBack: _popDetail,
                        child: buildMobileActiveShellView(
                          controller: controller,
                          activeTab: _activeTab,
                          detailStack: _detailStack,
                          hasExternalCollection: _hasExternalCollection,
                          hasExternalArtist: _hasExternalArtist,
                          lastExternalDetailIsArtist: _lastExternalDetailIsArtist,
                          bottomPadding: bottomPadding,
                          actions: actions,
                          showIdleNoTrackHint: showIdleNoTrackHint,
                          currentHourOverride: widget.currentHourOverride,
                          onPopDetail: _popDetail,
                          onPlaylistRenamed: _syncRenamedPlaylistInStack,
                        ),
                      ),
                    ),
                  if (!_nowPlayingOpen)
                    Positioned(
                      left: 0.0,
                      right: 0.0,
                      bottom: 0.0,
                      child: MobileBottomChromeStack(
                        activeTab: _activeTab,
                        tabPageProgress: _isDetailVisible ? null : _tabPageProgress,
                        onSelectTab: _selectTab,
                        playerState: playerState,
                        updateState: controller.updates.state,
                        showUpdateBanner: showOta,
                        strings: controller.strings,
                        bridge: controller.bridge,
                        isCurrentTrackOffline: currentTrack != null && controller.library.isDownloaded(currentTrack.id),
                        activeRemoteDeviceLabel: resolveMobileRemoteDeviceLabel(controller),
                        onExpandPlayer: _triggerNowPlaying,
                        onTogglePlayPause: () => unawaited(controller.player.togglePlayPause()),
                        onSkipNext: () => unawaited(controller.player.skipNext()),
                        onSkipPrevious: () => unawaited(controller.player.skipPrevious()),
                        onOpenDevices: _triggerDevices,
                        onUpdateAction: _handleUpdateAction,
                        onDismissUpdate: () => unawaited(controller.updates.dismissBanner()),
                      ),
                    ),
                  ...buildMobileOverlaySeams(
                    context: context,
                    controller: controller,
                    nowPlayingOpen: _nowPlayingOpen,
                    settingsOpen: _settingsOpen,
                    devicesOpen: _devicesOpen,
                    sleepTimerOpen: _sleepTimerOpen,
                    overflowTrack: _overflowTrack,
                    knownInPlaylistIds: _knownInPlaylistIds,
                    nowPlayingBuilder: widget.nowPlayingBuilder,
                    settingsSheetBuilder: widget.settingsSheetBuilder,
                    devicesSheetBuilder: widget.devicesSheetBuilder,
                    overflowSheetBuilder: widget.overflowSheetBuilder,
                    sleepTimerSheetBuilder: widget.sleepTimerSheetBuilder,
                    onCollapseNowPlaying: () => setState(() => _nowPlayingOpen = false),
                    onCloseSettings: () => setState(() => _settingsOpen = false),
                    onCloseDevices: () => setState(() => _devicesOpen = false),
                    onCloseOverflow: () => setState(() => _overflowTrack = null),
                    onCloseSleepTimer: () => setState(() => _sleepTimerOpen = false),
                    onOpenDevices: _triggerDevices,
                    onOpenOverflow: _triggerTrackOverflow,
                    onOpenSleepTimer: _triggerSleepTimer,
                    onOpenPlaylistPicker: _openPlaylistPicker,
                    onOpenCollection: _openCollection,
                    onOpenArtist: _openArtist,
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}
