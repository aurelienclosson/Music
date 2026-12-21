import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/player_state.dart';
import '../models/social.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../state/library_controller.dart';
import '../widgets/playlist_picker_sheet.dart';
import 'mobile_bottom_chrome.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_detail_screen.dart';
import 'mobile_explore_screen.dart';
import 'mobile_home_screen.dart';
import 'mobile_library_screen.dart';
import 'mobile_overlay_wiring.dart';

/// Immutable detail navigation entry stored inside `MobileShell`'s back stack.
@immutable
class MobileDetailStackEntry {
  const MobileDetailStackEntry({
    required this.isArtist,
    required this.id,
    required this.kind,
    required this.title,
    this.subtitle = '',
    this.cover,
  });

  final bool isArtist;
  final String id;
  final String kind;
  final String title;
  final String subtitle;
  final String? cover;

  MobileDetailStackEntry copyWith({
    String? title,
    String? subtitle,
    String? cover,
  }) {
    return MobileDetailStackEntry(
      isArtist: isArtist,
      id: id,
      kind: kind,
      title: title ?? this.title,
      subtitle: subtitle ?? this.subtitle,
      cover: cover ?? this.cover,
    );
  }
}

/// Opens [entry] in [catalog] preserving human-readable seed metadata.
Future<void> openMobileDetailEntry(
  CatalogController catalog,
  MobileDetailStackEntry entry,
) {
  return entry.isArtist
      ? catalog.openArtist(
          id: entry.id,
          seedName: entry.title.isEmpty ? null : entry.title,
          seedCover: entry.cover,
        )
      : catalog.openCollection(
          id: entry.id,
          kind: entry.kind,
          seedTitle: entry.title.isEmpty ? null : entry.title,
          seedSubtitle: entry.subtitle.isEmpty ? null : entry.subtitle,
          seedCover: entry.cover,
        );
}

/// Synchronizes renamed playlist metadata across every matching entry in [stack].
void syncRenamedPlaylistEntries(
  List<MobileDetailStackEntry> stack,
  String normId,
  String cleanTitle,
  String preservedSubtitle,
) {
  for (var i = 0; i < stack.length; i++) {
    final entry = stack[i];
    if (!entry.isArtist && entry.id == normId) {
      stack[i] = entry.copyWith(
        title: cleanTitle,
        subtitle: preservedSubtitle.isNotEmpty
            ? preservedSubtitle
            : entry.subtitle,
      );
    }
  }
}

/// Resolves a safe human-readable title for collection share and detail flows.
String resolveMobileCollectionDisplayTitle(
  AppController controller,
  CollectionDetailState state,
) {
  final strings = controller.strings;
  return resolveSafeCollectionTitle(
    headerTitle: state.title,
    kind: state.kind,
    targetId: state.id,
    fallbackPlaylist: strings.fallbackPlaylistTitle,
    fallbackAlbum: strings.fallbackAlbumTitle,
    fallbackPodcast: strings.fallbackPodcastTitle,
  );
}

/// Plays a track queue with optional shuffle ordering.
Future<void> playMobileTracks(
  AppController controller,
  List<TrackItem> tracks,
  int startIndex, {
  bool shuffle = false,
}) async {
  if (tracks.isEmpty) {
    return;
  }
  final queue = shuffle ? (List<TrackItem>.from(tracks)..shuffle()) : tracks;
  final targetMode = shuffle ? ShuffleMode.shuffle : ShuffleMode.off;
  if (controller.player.state.shuffleMode != targetMode) {
    await controller.player.setShuffleMode(targetMode);
  }
  await controller.player.loadQueue(
    queue,
    startIndex: shuffle ? 0 : startIndex.clamp(0, tracks.length - 1),
    autoPlay: true,
  );
}

/// Fetches and immediately plays an album, playlist, or podcast by ID.
Future<void> playMobileCollectionById(
  AppController controller,
  String kind,
  String id, {
  bool shuffle = false,
}) async {
  final cleanId = normalizeCollectionId(id);
  if (cleanId.isEmpty) {
    return;
  }
  try {
    final page = await controller.bridge.page(kind: kind, id: cleanId);
    var tracks = page.tracks;
    if (tracks.isEmpty && kind == 'playlist') {
      tracks = await controller.bridge.playlistTracks(cleanId);
    }
    if (tracks.isNotEmpty) {
      await playMobileTracks(controller, tracks, 0, shuffle: shuffle);
    }
  } catch (_) {
    // Non-fatal quick-play failure.
  }
}

/// Resolves the active remote Connect device label when playback is remote.
/// Returns `null` for local playback (including when `activeRemoteDeviceId`
/// matches `social.localDeviceId`).
String? resolveMobileRemoteDeviceLabel(AppController controller) {
  final playerState = controller.player.state;
  final social = controller.social;
  final playerRemote = playerState.activeRemoteDeviceId?.trim() ?? '';
  final socialRemote = social.activeConnectDeviceId?.trim() ?? '';
  final activeId = playerRemote.isNotEmpty ? playerRemote : socialRemote;
  if (activeId.isEmpty || activeId == social.localDeviceId) {
    return null;
  }
  for (final ConnectDevice device in social.remoteDevices) {
    if (device.deviceId == activeId && device.deviceName.trim().isNotEmpty) {
      return sanitizeDisplayText(device.deviceName).trim();
    }
  }
  final fallback = sanitizeDisplayText(
    playerState.activeOutputLabel ?? '',
  ).trim();
  return fallback.isNotEmpty
      ? fallback
      : controller.strings.devicesRemoteListening;
}

/// Builds the active mobile shell content view (detail stack, external detail,
/// or primary tab) with entity-scoped detail keys and safe rename/share flows.
Widget buildMobileActiveShellView({
  required AppController controller,
  required MobileNavTab activeTab,
  required List<MobileDetailStackEntry> detailStack,
  required bool hasExternalCollection,
  required bool hasExternalArtist,
  required bool lastExternalDetailIsArtist,
  required double bottomPadding,
  required MobileBrowseActions actions,
  required bool showIdleNoTrackHint,
  required int? currentHourOverride,
  required VoidCallback onPopDetail,
  required void Function(String normId, String cleanTitle, String subtitle)
  onPlaylistRenamed,
}) {
  final catalog = controller.catalog;

  Widget buildArtist(ArtistDetailState state) {
    return MobileArtistDetailScreen(
      key: ValueKey<String>('mobile_artist_screen_${state.id}'),
      controller: controller,
      state: state,
      bottomContentPadding: bottomPadding,
      actions: actions,
      onBack: onPopDetail,
      onToggleSubscribe: () => unawaited(catalog.toggleArtistSubscribe()),
    );
  }

  Widget buildCollection(CollectionDetailState state) {
    final normId = normalizeCollectionId(state.id);
    final isDownloaded = actions.downloadedCollectionIds.contains(normId);
    final isDownloading =
        controller.library.isDownloading(state.id) ||
        controller.library.isDownloading(normId);

    return MobileCollectionDetailScreen(
      key: ValueKey<String>('mobile_collection_screen_${state.kind}_$normId'),
      controller: controller,
      state: state,
      bottomContentPadding: bottomPadding,
      actions: actions,
      isDownloaded: isDownloaded,
      isDownloading: isDownloading,
      onBack: onPopDetail,
      onToggleSaveLibrary: () =>
          unawaited(catalog.toggleSaveActiveCollection()),
      onToggleDownload: () => unawaited(
        isDownloaded
            ? controller.library.removeOfflineCollection(normId)
            : controller.library.downloadCollection(
                kind: state.kind,
                id: normId,
              ),
      ),
      onLoadMore: () => unawaited(catalog.continueCollection()),
      onShareCollection: () {
        final platform = controller.mobilePlatform;
        if (platform != null) {
          final safeTitle = resolveMobileCollectionDisplayTitle(
            controller,
            state,
          );
          unawaited(
            platform.shareTrack(
              videoId: normId,
              title: safeTitle,
              artist: state.artist,
            ),
          );
        }
      },
      onRenamePlaylist: (String title, String desc) async {
        final cleanTitle = sanitizeDisplayText(title).trim();
        final ok = await controller.library.updatePlaylist(
          playlistId: normId,
          title: cleanTitle,
          description: desc,
        );
        if (ok) {
          final rawSub = sanitizeDisplayText(state.subtitle).trim();
          final rawDesc = sanitizeDisplayText(state.description).trim();
          final validSubtitle =
              rawSub.isNotEmpty && (rawDesc.isEmpty || rawSub != rawDesc)
              ? rawSub
              : '';
          final preservedSubtitle = validSubtitle.isNotEmpty
              ? validSubtitle
              : (state.stats.trim().isNotEmpty
                    ? state.stats.trim()
                    : (state.tracks.isNotEmpty
                          ? controller.strings.trackCountLabel(
                              state.tracks.length,
                            )
                          : ''));
          catalog.indexEntries(<TrackItem>[
            TrackItem(
              kind: CatalogItemKind.playlist,
              id: normId,
              title: cleanTitle,
              subtitle: preservedSubtitle,
              cover: state.cover,
            ),
          ]);
          onPlaylistRenamed(normId, cleanTitle, preservedSubtitle);
          unawaited(
            catalog.openCollection(
              id: normId,
              kind: state.kind,
              seedTitle: cleanTitle,
              seedSubtitle: preservedSubtitle.isNotEmpty
                  ? preservedSubtitle
                  : '',
              seedCover: state.cover,
            ),
          );
        }
        return ok;
      },
      onDeletePlaylist: () => controller.library.deletePlaylist(normId),
    );
  }

  if (detailStack.isNotEmpty) {
    final top = detailStack.last;
    if (top.isArtist) {
      final active = catalog.activeArtist;
      final state = (active != null && active.id == top.id)
          ? active
          : ArtistDetailState(
              id: top.id,
              name: top.title.isNotEmpty
                  ? top.title
                  : controller.strings.fallbackArtistTitle,
              cover: top.cover,
              loading: true,
            );
      return buildArtist(state);
    }
    final active = catalog.activeCollection;
    final state =
        (active != null && normalizeCollectionId(active.id) == top.id)
        ? active
        : CollectionDetailState(
            id: top.id,
            kind: top.kind,
            title: top.title,
            subtitle: top.subtitle,
            cover: top.cover,
            loading: true,
          );
    return buildCollection(state);
  }

  if (lastExternalDetailIsArtist) {
    if (hasExternalArtist) {
      return buildArtist(catalog.activeArtist!);
    }
    if (hasExternalCollection) {
      return buildCollection(catalog.activeCollection!);
    }
  } else {
    if (hasExternalCollection) {
      return buildCollection(catalog.activeCollection!);
    }
    if (hasExternalArtist) {
      return buildArtist(catalog.activeArtist!);
    }
  }

  return switch (activeTab) {
    MobileNavTab.home => MobileHomeScreen(
      controller: controller,
      bottomContentPadding: bottomPadding,
      actions: actions,
      showIdleNoTrackHint: showIdleNoTrackHint,
      currentHourOverride: currentHourOverride,
    ),
    MobileNavTab.search => MobileExploreScreen(
      controller: controller,
      bottomContentPadding: bottomPadding,
      actions: actions,
    ),
    MobileNavTab.library => MobileLibraryScreen(
      controller: controller,
      bottomContentPadding: bottomPadding,
      actions: actions,
    ),
  };
}

/// Builds active overlay seams (Now Playing, Settings, Devices, Track Overflow,
/// Sleep Timer) layered above the primary shell body.
List<Widget> buildMobileOverlaySeams({
  required BuildContext context,
  required AppController controller,
  required bool nowPlayingOpen,
  required bool settingsOpen,
  required bool devicesOpen,
  required bool sleepTimerOpen,
  required TrackItem? overflowTrack,
  Set<String> knownInPlaylistIds = const <String>{},
  required MobileNowPlayingBuilder? nowPlayingBuilder,
  required MobileOverlaySheetBuilder? settingsSheetBuilder,
  required MobileOverlaySheetBuilder? devicesSheetBuilder,
  required MobileTrackOverflowBuilder? overflowSheetBuilder,
  required MobileOverlaySheetBuilder? sleepTimerSheetBuilder,
  required VoidCallback onCollapseNowPlaying,
  required VoidCallback onCloseSettings,
  required VoidCallback onCloseDevices,
  required VoidCallback onCloseOverflow,
  required VoidCallback onCloseSleepTimer,
  required VoidCallback onOpenDevices,
  required ValueChanged<TrackItem> onOpenOverflow,
  required VoidCallback onOpenSleepTimer,
  required ValueChanged<TrackItem> onOpenPlaylistPicker,
  required void Function(
    String kind,
    String id,
    String title,
    String subtitle,
    String? cover,
  )
  onOpenCollection,
  required void Function(String id, String name, String? cover) onOpenArtist,
}) {
  return buildMobileOverlaySeamsWithDefaults(
    context: context,
    controller: controller,
    nowPlayingOpen: nowPlayingOpen,
    settingsOpen: settingsOpen,
    devicesOpen: devicesOpen,
    sleepTimerOpen: sleepTimerOpen,
    overflowTrack: overflowTrack,
    knownInPlaylistIds: knownInPlaylistIds,
    nowPlayingBuilder: nowPlayingBuilder,
    settingsSheetBuilder: settingsSheetBuilder,
    devicesSheetBuilder: devicesSheetBuilder,
    overflowSheetBuilder: overflowSheetBuilder,
    sleepTimerSheetBuilder: sleepTimerSheetBuilder,
    onCollapseNowPlaying: onCollapseNowPlaying,
    onCloseSettings: onCloseSettings,
    onCloseDevices: onCloseDevices,
    onCloseOverflow: onCloseOverflow,
    onCloseSleepTimer: onCloseSleepTimer,
    onOpenDevices: onOpenDevices,
    onOpenOverflow: onOpenOverflow,
    onOpenSleepTimer: onOpenSleepTimer,
    onOpenPlaylistPicker: onOpenPlaylistPicker,
    onOpenCollection: onOpenCollection,
    onOpenArtist: onOpenArtist,
  );
}

/// Opens the live M2 [PlaylistPickerSheet] modal for [track] and notifies
/// [onMembershipChanged] whenever membership updates safely outside `build()`.
Future<void> showMobileTrackPlaylistPicker({
  required BuildContext context,
  required AppController controller,
  required TrackItem track,
  required ValueChanged<bool> onMembershipChanged,
}) async {
  final library = controller.library;
  final staleChoicesRef = library.pickerChoices;
  unawaited(library.loadPlaylistsForTrack(track.id));
  await showPlaylistPickerModal(
    context: context,
    builder: (BuildContext modalCtx) {
      return _LiveMobilePlaylistPicker(
        controller: controller,
        track: track,
        staleChoicesRef: staleChoicesRef,
        onMembershipChanged: onMembershipChanged,
      );
    },
  );
}

class _LiveMobilePlaylistPicker extends StatefulWidget {
  const _LiveMobilePlaylistPicker({
    required this.controller,
    required this.track,
    required this.staleChoicesRef,
    required this.onMembershipChanged,
  });

  final AppController controller;
  final TrackItem track;
  final List<PlaylistChoice> staleChoicesRef;
  final ValueChanged<bool> onMembershipChanged;

  @override
  State<_LiveMobilePlaylistPicker> createState() =>
      _LiveMobilePlaylistPickerState();
}

class _LiveMobilePlaylistPickerState extends State<_LiveMobilePlaylistPicker> {
  String? _mutatingPlaylistId;
  bool _creating = false;
  bool _hasLoadedTrack = false;
  bool _hadMutationError = false;
  bool _loadFailed = false;
  String? _latchedError;

  @override
  void initState() {
    super.initState();
    final library = widget.controller.library;
    library.addListener(_syncMembership);
    _updateLoadFailed(library);
    if (_isLoadedForTrack(library)) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _syncMembership());
    }
  }

  @override
  void didUpdateWidget(covariant _LiveMobilePlaylistPicker oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller.library != widget.controller.library) {
      oldWidget.controller.library.removeListener(_syncMembership);
      widget.controller.library.addListener(_syncMembership);
    }
    if (oldWidget.controller.library != widget.controller.library ||
        oldWidget.track.id != widget.track.id) {
      _hasLoadedTrack = false;
      _hadMutationError = false;
      _loadFailed = false;
      _latchedError = null;
      _updateLoadFailed(widget.controller.library);
      if (_isLoadedForTrack(widget.controller.library)) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _syncMembership());
      }
    }
  }

  @override
  void dispose() {
    widget.controller.library.removeListener(_syncMembership);
    super.dispose();
  }

  void _updateLoadFailed(LibraryController library) {
    if (library.pickerTrackId != widget.track.id || library.pickerLoading) {
      _loadFailed = false;
      _latchedError = null;
      return;
    }
    if (identical(library.pickerChoices, widget.staleChoicesRef) &&
        library.errorMessage != null) {
      _loadFailed = true;
      _latchedError = library.errorMessage;
    }
  }

  bool _isLoadedForTrack(LibraryController library) {
    if (_loadFailed ||
        library.pickerTrackId != widget.track.id ||
        library.pickerLoading) {
      return false;
    }
    return !identical(library.pickerChoices, widget.staleChoicesRef) ||
        (library.errorMessage == null && widget.staleChoicesRef.isEmpty);
  }

  void _syncMembership() {
    if (!mounted) {
      return;
    }
    final library = widget.controller.library;
    _updateLoadFailed(library);
    if (_isLoadedForTrack(library)) {
      if (!_hasLoadedTrack) {
        setState(() => _hasLoadedTrack = true);
      }
      final inAny = library.pickerChoices.any(
        (PlaylistChoice c) => c.contains,
      );
      widget.onMembershipChanged(inAny);
    }
  }

  Future<void> _toggleChoice(PlaylistChoice choice) async {
    setState(() {
      _mutatingPlaylistId = choice.id;
      _hadMutationError = false;
    });
    final ok = await widget.controller.library.toggleTrackInPlaylist(
      playlistId: choice.id,
      videoId: widget.track.id,
      add: !choice.contains,
      setVideoId: widget.track.setVideoId,
    );
    if (!mounted) {
      return;
    }
    setState(() {
      _mutatingPlaylistId = null;
      _hadMutationError = !ok;
    });
    if (ok) {
      final inAny = widget.controller.library.pickerChoices.any(
        (PlaylistChoice c) => c.contains,
      );
      widget.onMembershipChanged(inAny);
    }
  }

  Future<void> _createAndAdd(String title) async {
    setState(() {
      _creating = true;
      _hadMutationError = false;
    });
    final id = await widget.controller.library.createPlaylist(
      title: title,
      initialVideoId: widget.track.id,
    );
    if (!mounted) {
      return;
    }
    final created = id != null && id.isNotEmpty;
    setState(() {
      _creating = false;
      _hadMutationError = !created;
    });
    if (created) {
      widget.onMembershipChanged(true);
      Navigator.of(context).pop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final library = widget.controller.library;
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        library,
        widget.controller.settings,
      ]),
      builder: (BuildContext ctx, Widget? _) {
        final effectiveError = _hasLoadedTrack
            ? (_hadMutationError ? library.errorMessage : null)
            : (library.pickerLoading
                  ? null
                  : (_latchedError ?? library.errorMessage));
        return PlaylistPickerSheet(
          strings: widget.controller.strings,
          trackTitle: widget.track.title,
          trackArtist: widget.track.artist,
          choices: _hasLoadedTrack
              ? library.pickerChoices
              : const <PlaylistChoice>[],
          loading: library.pickerLoading,
          mutatingPlaylistId: _mutatingPlaylistId,
          creating: _creating,
          errorMessage: effectiveError,
          onClose: () => Navigator.of(ctx).pop(),
          onToggleChoice: (PlaylistChoice c) => unawaited(_toggleChoice(c)),
          onCreatePlaylistAndAdd: (String title) =>
              unawaited(_createAndAdd(title)),
        );
      },
    );
  }
}
