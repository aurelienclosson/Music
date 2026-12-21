import 'dart:async';
import 'dart:ui';

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/social.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../state/social_controller.dart';
import 'desktop_nav_models.dart';

/// Returns `true` when [kind] represents an artist or profile page.
bool isDesktopArtistKind(CatalogItemKind kind) =>
    kind == CatalogItemKind.artist || kind == CatalogItemKind.profile;

/// Returns a sanitized consumer title, replacing raw opaque collection IDs
/// (`PL...`, `VL...`, `OLAK...`, `RD...`, `MPREb_...`) or blank strings with
/// the localized fallback for [item.kind].
String resolveDesktopSafeTitle(TrackItem item, SeaowStrings strings) {
  final clean = sanitizeDisplayText(item.title).trim();
  if (item.isPlayable) {
    return clean;
  }
  if (clean.isEmpty || isRawCollectionId(clean, targetId: item.id)) {
    return strings.fallbackTitleForKind(item.kind.wireValue);
  }
  return clean;
}

/// Returns a non-raw seed title for collection/artist navigation (`null` when
/// raw or blank so `CatalogController.openCollection` can recover any cached
/// library title instead of shadowing it with a generic fallback label).
String? desktopSafeSeedTitle(TrackItem item) {
  final clean = sanitizeDisplayText(item.title).trim();
  if (clean.isEmpty) {
    return null;
  }
  if (!item.isPlayable && isRawCollectionId(clean, targetId: item.id)) {
    return null;
  }
  return clean;
}

/// Opens a catalog card item according to its kind: playable tracks start
/// playback immediately, artists/profiles open Artist Detail, and collections
/// open Collection Detail with safe non-raw seed titles.
void openDesktopCatalogItem({
  required AppController controller,
  required DesktopShellActions actions,
  required TrackItem item,
}) {
  if (item.isPlayable) {
    unawaited(controller.player.loadQueue(<TrackItem>[item], autoPlay: true));
    return;
  }
  final seedTitle = desktopSafeSeedTitle(item);
  if (isDesktopArtistKind(item.kind)) {
    actions.onOpenArtist(
      id: item.id,
      seedName: seedTitle,
      seedCover: item.cover,
    );
    return;
  }
  actions.onOpenCollection(
    id: item.id,
    kind: item.kind.wireValue,
    seedTitle: seedTitle,
    seedSubtitle: item.subtitle,
    seedCover: item.cover,
  );
}

/// Returns the quick-play callback for a Desktop media card: plays single
/// playable items directly, omits quick-play on artist profiles, and hydrates
/// collections via [DesktopShellActions.onPlayCollection].
VoidCallback? desktopCardQuickPlay({
  required AppController controller,
  required DesktopShellActions actions,
  required TrackItem item,
}) {
  if (item.isPlayable) {
    return () {
      unawaited(controller.player.loadQueue(<TrackItem>[item], autoPlay: true));
    };
  }
  if (isDesktopArtistKind(item.kind)) {
    return null;
  }
  return () => actions.onPlayCollection(item);
}

/// Returns paired remote devices excluding this computer under both its client
/// [SocialController.localDeviceId] and any server-assigned
/// [ConnectCredentials.deviceId].
List<ConnectDevice> desktopRemoteDevices(SocialController social) {
  final localId = social.localDeviceId.trim();
  final credsId = social.connectCreds?.deviceId.trim() ?? '';
  return social.remoteDevices
      .where((ConnectDevice device) {
        final id = device.deviceId.trim();
        if (id.isEmpty) {
          return false;
        }
        if (localId.isNotEmpty && id == localId) {
          return false;
        }
        if (credsId.isNotEmpty && id == credsId) {
          return false;
        }
        return true;
      })
      .toList(growable: false);
}

/// Returns the currently active online remote peer, strictly excluding local
/// device identifiers.
ConnectDevice? findActiveDesktopRemoteDevice(SocialController social) {
  final activeId = social.activeConnectDeviceId?.trim();
  if (activeId == null || activeId.isEmpty) {
    return null;
  }
  for (final device in desktopRemoteDevices(social)) {
    if (device.deviceId.trim() == activeId && device.online) {
      return device;
    }
  }
  return null;
}

/// Sorts Desktop Library track tables (`Titres` / `Téléchargés`) according to
/// the active [LibrarySortMode] without mutating the source list.
List<TrackItem> sortDesktopLibraryTracks({
  required List<TrackItem> tracks,
  required LibrarySortMode sortMode,
  TrackItem? currentTrack,
  List<TrackItem> recentContext = const <TrackItem>[],
}) {
  if (tracks.length <= 1 || sortMode == LibrarySortMode.recentlyAdded) {
    return tracks;
  }
  final copy = List<TrackItem>.from(tracks);
  if (sortMode == LibrarySortMode.alphabetical) {
    copy.sort((TrackItem a, TrackItem b) {
      final titleCmp = sanitizeDisplayText(a.title)
          .trim()
          .toLowerCase()
          .compareTo(sanitizeDisplayText(b.title).trim().toLowerCase());
      if (titleCmp != 0) {
        return titleCmp;
      }
      return sanitizeDisplayText(a.artist)
          .trim()
          .toLowerCase()
          .compareTo(sanitizeDisplayText(b.artist).trim().toLowerCase());
    });
    return List<TrackItem>.unmodifiable(copy);
  }
  final rankById = <String, int>{};
  if (currentTrack != null && currentTrack.id.isNotEmpty) {
    rankById[currentTrack.id] = 0;
  }
  var nextRank = 1;
  for (final item in recentContext) {
    if (item.id.isNotEmpty) {
      rankById.putIfAbsent(item.id, () => nextRank++);
    }
  }
  if (rankById.isEmpty) {
    return tracks;
  }
  final originalIndex = <String, int>{
    for (var i = 0; i < copy.length; i++) copy[i].id: i,
  };
  copy.sort((TrackItem a, TrackItem b) {
    final ra = rankById[a.id];
    final rb = rankById[b.id];
    if (ra != null && rb != null) {
      return ra.compareTo(rb);
    }
    if (ra != null) {
      return -1;
    }
    if (rb != null) {
      return 1;
    }
    return (originalIndex[a.id] ?? 0).compareTo(originalIndex[b.id] ?? 0);
  });
  return List<TrackItem>.unmodifiable(copy);
}

class _DesktopSlopPointerState extends MultiDragPointerState {
  _DesktopSlopPointerState(
    super.initialPosition,
    super.kind,
    super.gestureSettings,
  );

  @override
  void checkForResolutionAfterMove() {
    assert(pendingDelta != null);
    final slop = kind == PointerDeviceKind.mouse
        ? 6.0
        : computeHitSlop(kind, gestureSettings);
    if (pendingDelta!.distance > slop) {
      resolve(GestureDisposition.accepted);
    }
  }

  @override
  void accepted(GestureMultiDragStartCallback starter) {
    starter(initialPosition);
  }
}

class _DesktopSlopMultiDragGestureRecognizer
    extends MultiDragGestureRecognizer {
  _DesktopSlopMultiDragGestureRecognizer({super.allowedButtonsFilter})
    : super(debugOwner: null);

  @override
  MultiDragPointerState createNewPointerState(PointerDownEvent event) {
    return _DesktopSlopPointerState(
      event.position,
      event.kind,
      gestureSettings,
    );
  }

  @override
  String get debugDescription => 'desktop slop multidrag';
}

/// Mouse-friendly [Draggable] that preserves normal [InkWell] clicks while
/// starting a drag immediately once the pointer moves past a small slop in any
/// direction (1D sidebar list or 2D library grid).
class DesktopSlopDraggable<T extends Object> extends Draggable<T> {
  const DesktopSlopDraggable({
    super.key,
    required super.child,
    required super.feedback,
    super.data,
    super.axis,
    super.childWhenDragging,
    super.feedbackOffset,
    super.dragAnchorStrategy,
    super.maxSimultaneousDrags,
    super.onDragStarted,
    super.onDragUpdate,
    super.onDraggableCanceled,
    super.onDragEnd,
    super.onDragCompleted,
    super.ignoringFeedbackSemantics,
    super.ignoringFeedbackPointer,
    super.rootOverlay,
    super.hitTestBehavior,
    super.allowedButtonsFilter,
  });

  @override
  MultiDragGestureRecognizer createRecognizer(
    GestureMultiDragStartCallback onStart,
  ) {
    return _DesktopSlopMultiDragGestureRecognizer(
      allowedButtonsFilter: allowedButtonsFilter,
    )..onStart = onStart;
  }
}

