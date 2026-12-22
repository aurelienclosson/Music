import 'dart:async';

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../models/update_state.dart';
import '../state/app_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_motion.dart';
import '../widgets/seaow_track_row.dart';

/// Builder seam for the full-screen Now Playing overlay (wired in M3A-2).
typedef MobileNowPlayingBuilder =
    Widget Function(
      BuildContext context,
      AppController controller, {
      required VoidCallback onCollapse,
      required VoidCallback onOpenDevices,
      required ValueChanged<TrackItem> onOpenOverflow,
      required ValueChanged<TrackItem> onOpenPlaylistPicker,
      required void Function(String id, String name, String? cover)
      onOpenArtist,
    });

/// Builder seam for modal overlay sheets (`Devices`, `Settings`, `SleepTimer`).
typedef MobileOverlaySheetBuilder =
    Widget Function(
      BuildContext context,
      AppController controller, {
      required VoidCallback onClose,
    });

/// Builder seam for the Track Overflow sheet (wired in M3A-2).
typedef MobileTrackOverflowBuilder =
    Widget Function(
      BuildContext context,
      AppController controller,
      TrackItem track, {
      required VoidCallback onClose,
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
      required void Function(String id, String name, String? cover)
      onOpenArtist,
    });

/// Reusable 40dp circular account avatar tapping through to Settings.
class MobileAccountAvatarButton extends StatelessWidget {
  const MobileAccountAvatarButton({
    super.key,
    required this.initials,
    required this.tooltip,
    required this.onTap,
    this.avatarUrl,
    this.size = 40.0,
  });

  final String? avatarUrl;
  final String initials;
  final String tooltip;
  final VoidCallback onTap;
  final double size;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final trimmedUrl = avatarUrl?.trim() ?? '';
    final cleanInitials = sanitizeDisplayText(initials).trim();
    final fallbackText = cleanInitials.isEmpty ? '?' : cleanInitials;

    final provider = SeaowArtwork.resolveImageProvider(
      coverUrl: trimmedUrl,
      targetPixels: 256,
    );
    final initialsPlate = Center(
      child: Text(
        fallbackText,
        maxLines: 1,
        style: SeaowTypography.trackTitle.copyWith(
          fontSize: 14.0,
          fontWeight: FontWeight.w700,
          color: scheme.onPrimaryContainer,
        ),
      ),
    );

    return Tooltip(
      message: tooltip,
      child: Material(
        color: scheme.primaryContainer,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          customBorder: SeaowShapes.circleShape,
          onTap: onTap,
          child: SizedBox(
            width: size,
            height: size,
            child: provider == null
                ? initialsPlate
                : Stack(
                    fit: StackFit.expand,
                    children: <Widget>[
                      initialsPlate,
                      Image(
                        image: provider,
                        fit: BoxFit.cover,
                        filterQuality: FilterQuality.medium,
                        gaplessPlayback: true,
                        errorBuilder: (_, _, _) => const SizedBox.shrink(),
                      ),
                    ],
                  ),
          ),
        ),
      ),
    );
  }
}

/// Discreet floating update card rendered exclusively for direct builds.
class MobileOtaUpdateBanner extends StatelessWidget {
  const MobileOtaUpdateBanner({
    super.key,
    required this.state,
    required this.strings,
    required this.onAction,
    required this.onDismiss,
  });

  final UpdateState state;
  final SeaowStrings strings;
  final VoidCallback onAction;
  final VoidCallback onDismiss;

  String _statusText() {
    final pct = state.percent.clamp(0, 100);
    return switch (state.stage) {
      UpdateStage.installing => '${strings.aboutInstallingPrefix} $pct%',
      UpdateStage.preparing ||
      UpdateStage.downloading => '${strings.aboutDownloadingPrefix} $pct%',
      UpdateStage.error => strings.aboutUpdateError,
      UpdateStage.ready ||
      UpdateStage.permission ||
      UpdateStage.confirmation => strings.aboutInstallUpdate,
      _ => strings.aboutUpdateAvailable,
    };
  }

  String _actionLabel() {
    return switch (state.stage) {
      UpdateStage.ready ||
      UpdateStage.permission ||
      UpdateStage.confirmation => strings.aboutInstallShort,
      UpdateStage.error => strings.aboutRetry,
      _ => strings.aboutUpdateCta,
    };
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final pct = state.percent.clamp(0, 100);
    return ConstrainedBox(
      key: const ValueKey<String>('mobile_ota_banner'),
      constraints: const BoxConstraints(maxWidth: 460.0),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: scheme.surfaceContainerHighest.withValues(alpha: 0.96),
          borderRadius: BorderRadius.circular(20.0),
          border: Border.all(
            color: scheme.outlineVariant.withValues(alpha: 0.60),
          ),
          boxShadow: const <BoxShadow>[
            BoxShadow(
              color: Color(0x30000000),
              blurRadius: 12.0,
              offset: Offset(0.0, 4.0),
            ),
          ],
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14.0, vertical: 10.0),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  Expanded(
                    child: Text(
                      sanitizeDisplayText(_statusText()),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.trackTitle.copyWith(
                        fontSize: 13.0,
                        color: scheme.onSurface,
                      ),
                    ),
                  ),
                  if (!state.isBusy) ...<Widget>[
                    const SizedBox(width: 8.0),
                    FilledButton(
                      key: const ValueKey<String>('mobile_ota_action_btn'),
                      onPressed: onAction,
                      style: FilledButton.styleFrom(
                        minimumSize: const Size(
                          0.0,
                          SeaowTypography.minTouchTarget,
                        ),
                        padding: const EdgeInsets.symmetric(
                          horizontal: 14.0,
                          vertical: 8.0,
                        ),
                        shape: SeaowShapes.pillShape,
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                      ),
                      child: Text(
                        _actionLabel(),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                    const SizedBox(width: 4.0),
                    IconButton(
                      key: const ValueKey<String>('mobile_ota_dismiss_btn'),
                      tooltip: strings.commonCancel,
                      onPressed: onDismiss,
                      constraints: const BoxConstraints(
                        minWidth: SeaowTypography.minTouchTarget,
                        minHeight: SeaowTypography.minTouchTarget,
                      ),
                      padding: EdgeInsets.zero,
                      style: IconButton.styleFrom(
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                      ),
                      icon: SeaowIcon(
                        SeaowIcons.close,
                        size: 16.0,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ],
              ),
              if (state.isBusy) ...<Widget>[
                const SizedBox(height: 8.0),
                ClipRRect(
                  borderRadius: SeaowShapes.fullRadius,
                  child: SizedBox(
                    height: 5.0,
                    child: LinearProgressIndicator(
                      key: const ValueKey<String>('mobile_ota_progress'),
                      value: pct > 0 ? pct / 100.0 : null,
                      color: scheme.primary,
                      backgroundColor: scheme.surfaceContainer,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// Shared navigation and playback callbacks threaded from [MobileShell] into
/// browse, library, and detail screens.
@immutable
class MobileBrowseActions {
  const MobileBrowseActions({
    required this.knownInPlaylistIds,
    required this.downloadedCollectionIds,
    required this.onOpenSettings,
    required this.onPlayTracks,
    required this.onPlayCollection,
    required this.onOpenCollection,
    required this.onOpenArtist,
    required this.onAddToPlaylist,
    required this.onOpenTrackOverflow,
  });

  final Set<String> knownInPlaylistIds;
  final Set<String> downloadedCollectionIds;
  final VoidCallback onOpenSettings;
  final void Function(List<TrackItem> tracks, int startIndex, {bool? shuffle})
  onPlayTracks;
  final void Function(String kind, String id, {bool shuffle}) onPlayCollection;
  final void Function(
    String kind,
    String id,
    String title,
    String subtitle,
    String? cover,
  )
  onOpenCollection;
  final void Function(String id, String name, String? cover) onOpenArtist;
  final ValueChanged<TrackItem> onAddToPlaylist;
  final ValueChanged<TrackItem> onOpenTrackOverflow;

  void openCatalogItem(TrackItem item, List<TrackItem> siblings) {
    if (item.isPlayable) {
      final playable = siblings
          .where((TrackItem e) => e.isPlayable)
          .toList(growable: false);
      final idx = playable.indexWhere((TrackItem e) => e.id == item.id);
      onPlayTracks(
        idx >= 0 ? playable : <TrackItem>[item],
        idx >= 0 ? idx : 0,
      );
      return;
    }
    if (item.kind == CatalogItemKind.artist ||
        item.kind == CatalogItemKind.profile) {
      onOpenArtist(item.id, item.title, item.cover);
      return;
    }
    onOpenCollection(
      item.kind.wireValue,
      item.id,
      item.title,
      item.subtitle.isNotEmpty ? item.subtitle : item.artist,
      item.cover,
    );
  }
}

/// Builds a canonical mobile [SeaowTrackRow] connected to [controller] and
/// [actions].
Widget buildMobileTrackRow({
  required AppController controller,
  required MobileBrowseActions actions,
  required TrackItem track,
  required List<TrackItem> queueTracks,
  required int index,
  int? rankNumber,
  bool forceOffline = false,
  bool enableSwipeToQueue = false,
}) {
  final isCurrent = controller.player.currentTrack?.id == track.id;
  final row = Padding(
    padding: const EdgeInsets.symmetric(horizontal: 10.0),
    child: SeaowTrackRow(
      track: track,
      mode: SeaowTrackRowMode.mobile,
      isCurrent: isCurrent,
      isPlaying: isCurrent && controller.player.state.playing,
      isLiked: controller.library.isLiked(track.id),
      isInPlaylist: actions.knownInPlaylistIds.contains(track.id),
      isOffline:
          forceOffline ||
          controller.library.isDownloaded(track.id) ||
          track.isOffline,
      rankNumber: rankNumber,
      bridge: controller.bridge,
      strings: controller.strings,
      onTap: () => actions.onPlayTracks(queueTracks, index),
      onToggleLike: () => unawaited(controller.library.toggleLike(track)),
      onAddToPlaylist: () => actions.onAddToPlaylist(track),
      onOpenOverflow: () => actions.onOpenTrackOverflow(track),
    ),
  );
  if (!enableSwipeToQueue) {
    return row;
  }
  return SeaowSwipeToQueueRow(
    rowKey: ValueKey<String>('mobile_swipe_queue_${track.id}_$index'),
    label: controller.strings.menuAddQueue,
    onQueue: () => controller.player.addToQueue(track),
    child: row,
  );
}

/// Builds a borderless mobile [SeaowMediaCard] with offline detection and
/// optional quick-play.
Widget buildMobileMediaCard({
  required AppController controller,
  required MobileBrowseActions actions,
  required TrackItem entry,
  required List<TrackItem> siblings,
  double? width = 156.0,
  bool? forceArtist,
  int titleMaxLines = 2,
  int subtitleMaxLines = 1,
}) {
  final isArtist =
      forceArtist ??
      (entry.kind == CatalogItemKind.artist ||
          entry.kind == CatalogItemKind.profile);
  final normId = normalizeCollectionId(entry.id);
  final isOffline =
      entry.isOffline ||
      controller.library.isDownloaded(entry.id) ||
      actions.downloadedCollectionIds.contains(normId);
  final subtitle = entry.subtitle.isNotEmpty ? entry.subtitle : entry.artist;

  return SeaowMediaCard(
    title: entry.title,
    subtitle: subtitle,
    coverUrl: entry.cover,
    bridge: controller.bridge,
    seedId: entry.id,
    hue: entry.hue.toDouble(),
    isArtist: isArtist,
    isOffline: isOffline,
    width: width,
    titleMaxLines: titleMaxLines,
    subtitleMaxLines: subtitleMaxLines,
    playTooltip: controller.strings.heroListenCta,
    onTap: () => actions.openCatalogItem(entry, siblings),
    onQuickPlay: isArtist
        ? null
        : () {
            if (entry.isPlayable) {
              actions.openCatalogItem(entry, siblings);
            } else {
              actions.onPlayCollection(entry.kind.wireValue, entry.id);
            }
          },
  );
}

/// Scrollbar-free horizontal strip hosting pill chips.
class MobilePillStrip extends StatelessWidget {
  const MobilePillStrip({
    super.key,
    required this.children,
    this.padding = const EdgeInsets.symmetric(horizontal: 16.0),
    this.spacing = 8.0,
  });

  final List<Widget> children;
  final EdgeInsetsGeometry padding;
  final double spacing;

  @override
  Widget build(BuildContext context) {
    return ScrollConfiguration(
      behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: padding,
        child: Row(
          children: List<Widget>.generate(children.length, (int i) {
            return Padding(
              padding: EdgeInsets.only(
                right: i < children.length - 1 ? spacing : 0.0,
              ),
              child: children[i],
            );
          }),
        ),
      ),
    );
  }
}

/// Rounded pill chip with Espresso tonal active/inactive surfaces.
class MobilePillChip extends StatelessWidget {
  const MobilePillChip({
    super.key,
    required this.label,
    required this.onTap,
    this.active = false,
    this.leadingIcon,
    this.minHeight = SeaowTypography.minTouchTarget,
    this.inactiveColor,
  });

  final String label;
  final VoidCallback onTap;
  final bool active;
  final SeaowIconGlyph? leadingIcon;
  final double minHeight;
  final Color? inactiveColor;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final bg = active
        ? scheme.secondaryContainer
        : (inactiveColor ?? scheme.surfaceContainerLow);
    final fg = active ? scheme.onSecondaryContainer : scheme.onSurface;

    final labelText = Text(
      sanitizeDisplayText(label),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: SeaowTypography.trackSubtitle.copyWith(
        fontWeight: active ? FontWeight.w600 : FontWeight.w500,
        color: fg,
      ),
    );
    final Widget content = leadingIcon == null
        ? labelText
        : Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              SeaowIcon(
                leadingIcon!,
                size: 14.0,
                color: active ? fg : scheme.onSurfaceVariant,
              ),
              const SizedBox(width: 6.0),
              Flexible(child: labelText),
            ],
          );

    return Material(
      color: bg,
      shape: StadiumBorder(
        side: BorderSide(
          color: active
              ? Colors.transparent
              : scheme.outlineVariant.withValues(alpha: 0.70),
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        customBorder: SeaowShapes.pillShape,
        onTap: onTap,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: SeaowTypography.minTouchTarget,
            minHeight: minHeight,
          ),
          child: Center(
            widthFactor: 1.0,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: 15.0,
                vertical: 8.0,
              ),
              child: content,
            ),
          ),
        ),
      ),
    );
  }
}

/// Long-press draggable & drop-target wrapper enabling tactile 2-column
/// playlist grid reordering with haptic feedback and elevated drag preview.
class MobileReorderablePlaylistSlot extends StatelessWidget {
  const MobileReorderablePlaylistSlot({
    super.key,
    required this.index,
    required this.totalCount,
    required this.tileWidth,
    required this.onReorder,
    required this.child,
  });

  final int index;
  final int totalCount;
  final double tileWidth;
  final void Function(int oldIndex, int newIndex) onReorder;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return DragTarget<int>(
      onWillAcceptWithDetails: (DragTargetDetails<int> details) =>
          details.data != index &&
          details.data >= 0 &&
          details.data < totalCount,
      onAcceptWithDetails: (DragTargetDetails<int> details) {
        unawaited(HapticFeedback.selectionClick());
        onReorder(details.data, index);
      },
      builder: (BuildContext ctx, List<int?> candidateData, List<dynamic> _) {
        final isDropTarget = candidateData.isNotEmpty;
        return AnimatedContainer(
          duration: const Duration(milliseconds: 160),
          curve: Curves.easeOutCubic,
          decoration: isDropTarget
              ? BoxDecoration(
                  borderRadius: SeaowShapes.xlRadius,
                  border: Border.all(color: scheme.primary, width: 2.0),
                  color: scheme.primaryContainer.withValues(alpha: 0.18),
                )
              : const BoxDecoration(),
          padding: isDropTarget ? const EdgeInsets.all(4.0) : EdgeInsets.zero,
          child: LongPressDraggable<int>(
            data: index,
            delay: const Duration(milliseconds: 280),
            onDragStarted: () => unawaited(HapticFeedback.mediumImpact()),
            feedback: Material(
              color: Colors.transparent,
              child: Transform.scale(
                scale: 1.04,
                child: SizedBox(
                  width: tileWidth,
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      color: scheme.surfaceContainerHigh,
                      borderRadius: SeaowShapes.xlRadius,
                      boxShadow: const <BoxShadow>[
                        BoxShadow(
                          color: Color(0x55000000),
                          blurRadius: 20.0,
                          offset: Offset(0.0, 8.0),
                        ),
                      ],
                    ),
                    child: Padding(padding: const EdgeInsets.all(6.0), child: child),
                  ),
                ),
              ),
            ),
            childWhenDragging: Opacity(opacity: 0.34, child: child),
            child: child,
          ),
        );
      },
    );
  }
}
