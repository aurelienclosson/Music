import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../state/player_controller.dart';
import 'desktop_detail_view.dart';
import 'desktop_explore_view.dart';
import 'desktop_home_view.dart';
import 'desktop_library_view.dart';
import 'desktop_nav_models.dart';

/// Triggers catalog fetch side-effects for a newly activated [entry].
void activateDesktopEntrySideEffects(
  AppController controller,
  DesktopNavEntry entry,
) {
  switch (entry.section) {
    case DesktopSection.explore:
      unawaited(controller.catalog.loadExplore(ExploreSection.featured));
    case DesktopSection.podcasts:
      unawaited(controller.catalog.loadExplore(ExploreSection.podcasts));
    case DesktopSection.collection:
      if (entry.targetId != null && entry.targetId!.isNotEmpty) {
        unawaited(
          controller.catalog.openCollection(
            id: entry.targetId!,
            kind: entry.targetKind ?? 'playlist',
            seedTitle: entry.seedTitle,
            seedSubtitle: entry.seedSubtitle,
            seedCover: entry.seedCover,
          ),
        );
      }
    case DesktopSection.artist:
      if (entry.targetId != null && entry.targetId!.isNotEmpty) {
        unawaited(
          controller.catalog.openArtist(
            id: entry.targetId!,
            seedName: entry.seedTitle,
            seedCover: entry.seedCover,
          ),
        );
      }
    case DesktopSection.home:
    case DesktopSection.search:
    case DesktopSection.library:
    case DesktopSection.liked:
    case DesktopSection.downloads:
      break;
  }
}

/// Returns true when the current primary focus sits inside an [EditableText],
/// guarding global Space play/pause so text typing is never hijacked.
bool isDesktopEditableTextFocused() {
  final primary = FocusManager.instance.primaryFocus;
  final ctx = primary?.context;
  if (ctx == null) {
    return false;
  }
  if (ctx.widget is EditableText) {
    return true;
  }
  return ctx.findAncestorWidgetOfExactType<EditableText>() != null;
}

/// Dispatches global Desktop keyboard shortcuts with strict Escape unwind
/// precedence: dialogs -> Mini-Player -> Settings -> Popovers -> Sanctuary.
bool handleDesktopGlobalShortcut({
  required KeyEvent event,
  required BuildContext context,
  required AppController controller,
  required FocusNode searchFocusNode,
  required bool settingsOpen,
  required bool popoverOpen,
  required VoidCallback closeOverlays,
  required VoidCallback closeSettings,
  required VoidCallback closePopovers,
}) {
  if (event is! KeyDownEvent) {
    return false;
  }
  final key = event.logicalKey;
  final hw = HardwareKeyboard.instance;
  final ctrlOrMeta = hw.isControlPressed || hw.isMetaPressed;
  final shift = hw.isShiftPressed;

  if (ctrlOrMeta && !shift && key == LogicalKeyboardKey.keyK) {
    final nav = Navigator.maybeOf(context);
    final poppedModal = nav != null && nav.canPop();
    if (poppedModal) {
      nav.popUntil((Route<dynamic> route) => route.isFirst);
    }
    final hadOverlay = settingsOpen || popoverOpen;
    closeOverlays();

    void requestSearchFocus({required bool deferToNextFrame}) {
      void applyFocus() {
        if (!context.mounted) {
          return;
        }
        if (searchFocusNode.context != null) {
          searchFocusNode.requestFocus();
        }
      }

      if (!deferToNextFrame && searchFocusNode.context != null) {
        applyFocus();
        return;
      }
      WidgetsBinding.instance.addPostFrameCallback((_) => applyFocus());
      WidgetsBinding.instance.ensureVisualUpdate();
    }

    if (controller.isMiniMode) {
      unawaited(() async {
        await controller.toggleMiniMode(enabled: false);
        if (!context.mounted) {
          return;
        }
        final reopenedSanctuary = controller.player.state.expandedSanctuary;
        if (reopenedSanctuary) {
          controller.player.setExpandedSanctuary(false);
        }
        requestSearchFocus(
          deferToNextFrame:
              reopenedSanctuary ||
              poppedModal ||
              hadOverlay ||
              searchFocusNode.context == null,
        );
      }());
      return true;
    }

    final closedSanctuary = controller.player.state.expandedSanctuary;
    if (closedSanctuary) {
      controller.player.setExpandedSanctuary(false);
    }
    requestSearchFocus(
      deferToNextFrame: closedSanctuary || poppedModal || hadOverlay,
    );
    return true;
  }

  if (ctrlOrMeta && shift && key == LogicalKeyboardKey.keyM) {
    if (controller.auth.signedIn) {
      closeOverlays();
      unawaited(controller.toggleMiniMode());
    }
    return true;
  }

  if (ctrlOrMeta && shift && key == LogicalKeyboardKey.keyR) {
    unawaited(
      controller.desktopWindow?.showAndFocus() ?? Future<void>.value(),
    );
    return true;
  }

  if (key == LogicalKeyboardKey.space && !ctrlOrMeta) {
    if (isDesktopEditableTextFocused()) {
      return false;
    }
    if (controller.auth.signedIn && controller.player.state.hasTrack) {
      unawaited(controller.player.togglePlayPause());
      return true;
    }
    return false;
  }

  if (key == LogicalKeyboardKey.escape) {
    final nav = Navigator.maybeOf(context);
    if (nav != null && nav.canPop()) {
      nav.pop();
      return true;
    }
    if (controller.isMiniMode) {
      unawaited(controller.toggleMiniMode(enabled: false));
      return true;
    }
    if (settingsOpen) {
      closeSettings();
      return true;
    }
    if (popoverOpen) {
      closePopovers();
      return true;
    }
    if (controller.player.state.expandedSanctuary) {
      controller.player.setExpandedSanctuary(false);
      return true;
    }
  }

  return false;
}

/// Builds the active main content widget for [entry].
Widget buildDesktopMainContent({
  required AppController controller,
  required DesktopNavEntry entry,
  required DesktopShellActions actions,
  int? currentHourOverride,
}) {
  switch (entry.section) {
    case DesktopSection.home:
      return DesktopHomeView(
        controller: controller,
        actions: actions,
        currentHourOverride: currentHourOverride,
      );
    case DesktopSection.explore:
    case DesktopSection.podcasts:
      return DesktopExploreView(
        controller: controller,
        isSearchMode: false,
        actions: actions,
      );
    case DesktopSection.search:
      return DesktopExploreView(
        controller: controller,
        isSearchMode: true,
        actions: actions,
      );
    case DesktopSection.library:
      return DesktopLibraryView(controller: controller, actions: actions);
    case DesktopSection.liked:
    case DesktopSection.downloads:
    case DesktopSection.collection:
    case DesktopSection.artist:
      return DesktopDetailView(
        controller: controller,
        entry: entry,
        actions: actions,
      );
  }
}

/// Hydrates and starts playing a collection entry (optionally shuffled).
Future<void> playDesktopCollectionItem({
  required AppController controller,
  required TrackItem collection,
  bool shuffle = false,
}) async {
  if (collection.isPlayable) {
    await controller.player.loadQueue(
      <TrackItem>[collection],
      startIndex: 0,
      autoPlay: true,
    );
    return;
  }
  final cleanId = normalizeCollectionId(collection.id);
  if (cleanId.isEmpty) {
    return;
  }
  var tracks = <TrackItem>[];
  try {
    final page = await controller.bridge.page(
      kind: collection.kind.wireValue,
      id: cleanId,
    );
    tracks = page.tracks;
  } catch (_) {
    // Fallback below.
  }
  if (tracks.isEmpty) {
    try {
      tracks = await controller.bridge.playlistTracks(cleanId);
    } catch (_) {
      tracks = controller.catalog.homePage.tracks;
    }
  }
  if (tracks.isEmpty) {
    return;
  }
  final queue = List<TrackItem>.from(tracks);
  if (shuffle) {
    queue.shuffle();
  }
  await controller.player.loadQueue(queue, startIndex: 0, autoPlay: true);
}
