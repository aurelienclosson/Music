import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'seaow_artwork.dart';
import 'seaow_icons.dart';

/// Density and column layout modes for [SeaowTrackRow].
enum SeaowTrackRowMode {
  /// Mobile default: 16dp row radius, 48dp thumb (12dp radius), inline subtitle.
  mobile,

  /// Desktop compact editorial row: 12dp row radius, 44dp thumb (12dp radius).
  desktopCompact,

  /// Desktop table row: 12dp row radius, 40dp thumb (8dp radius), leading rank
  /// or equalizer slot, plus optional album and duration columns.
  desktopTable,
}

/// Canonical shared track row enforcing strictly one full-width rounded
/// `secondaryContainer` active highlight and uniform `[heart][playlist][more]`
/// action controls.
class SeaowTrackRow extends StatelessWidget {
  const SeaowTrackRow({
    super.key,
    required this.track,
    this.mode = SeaowTrackRowMode.mobile,
    this.isCurrent = false,
    this.isPlaying = false,
    this.isLiked,
    this.isInPlaylist = false,
    this.isOffline,
    this.rankNumber,
    this.subtitleOverride,
    this.showAlbumInline = true,
    this.showAlbumColumn = false,
    this.showDuration = false,
    this.showActions = true,
    this.compactDensity = false,
    this.bridge,
    this.coverImageProvider,
    this.strings,
    this.onTap,
    this.onAlbumTap,
    this.onToggleLike,
    this.onAddToPlaylist,
    this.onOpenOverflow,
  });

  static const Key highlightSurfaceKey = ValueKey<String>(
    'track_row_highlight',
  );
  static const Key likeButtonKey = ValueKey<String>('track_row_like_btn');
  static const Key playlistButtonKey = ValueKey<String>(
    'track_row_playlist_btn',
  );
  static const Key overflowButtonKey = ValueKey<String>(
    'track_row_overflow_btn',
  );
  static const Key offlineBadgeKey = ValueKey<String>(
    'track_row_offline_badge',
  );
  static const Key equalizerKey = ValueKey<String>('track_row_equalizer');

  final TrackItem track;
  final SeaowTrackRowMode mode;
  final bool isCurrent;
  final bool isPlaying;
  final bool? isLiked;
  final bool isInPlaylist;
  final bool? isOffline;
  final int? rankNumber;
  final String? subtitleOverride;
  final bool showAlbumInline;
  final bool showAlbumColumn;
  final bool showDuration;
  final bool showActions;
  final bool compactDensity;
  final SeaowCoreBridge? bridge;
  final ImageProvider<Object>? coverImageProvider;
  final SeaowStrings? strings;
  final VoidCallback? onTap;
  final VoidCallback? onAlbumTap;
  final VoidCallback? onToggleLike;
  final VoidCallback? onAddToPlaylist;
  final VoidCallback? onOpenOverflow;

  String _resolveSubtitle() {
    if (subtitleOverride != null) {
      return sanitizeDisplayText(subtitleOverride!).trim();
    }
    final cleanArtist = sanitizeDisplayText(track.artist).trim();
    final cleanAlbum = sanitizeDisplayText(track.album).trim();
    if (mode == SeaowTrackRowMode.mobile &&
        showAlbumInline &&
        cleanArtist.isNotEmpty &&
        cleanAlbum.isNotEmpty) {
      return '$cleanArtist \u{00B7} $cleanAlbum';
    }
    if (cleanArtist.isNotEmpty) {
      return cleanArtist;
    }
    return sanitizeDisplayText(track.subtitle).trim();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final s = strings ?? SeaowStrings.of(SeaowLocale.fr);
    final effectiveLiked = isLiked ?? track.isLiked;
    final effectiveOffline = isOffline ?? track.isOffline;

    final rowRadius = mode == SeaowTrackRowMode.mobile
        ? SeaowShapes.lgRadius
        : SeaowShapes.mdRadius;
    final double thumbSize;
    final double thumbRadius;
    final double minRowHeight;
    final EdgeInsetsGeometry rowPadding;
    switch (mode) {
      case SeaowTrackRowMode.mobile:
        thumbSize = 48.0;
        thumbRadius = SeaowShapes.md;
        minRowHeight = compactDensity ? 54.0 : 60.0;
        rowPadding = EdgeInsets.symmetric(
          horizontal: 10.0,
          vertical: compactDensity ? 5.0 : 6.0,
        );
      case SeaowTrackRowMode.desktopCompact:
        thumbSize = 44.0;
        thumbRadius = SeaowShapes.md;
        minRowHeight = compactDensity ? 50.0 : 56.0;
        rowPadding = EdgeInsets.symmetric(
          horizontal: 10.0,
          vertical: compactDensity ? 4.0 : 6.0,
        );
      case SeaowTrackRowMode.desktopTable:
        thumbSize = 40.0;
        thumbRadius = SeaowShapes.sm;
        minRowHeight = compactDensity ? 48.0 : 54.0;
        rowPadding = EdgeInsets.symmetric(
          horizontal: 12.0,
          vertical: compactDensity ? 4.0 : 6.0,
        );
    }

    final titleColor = isCurrent
        ? scheme.onSecondaryContainer
        : scheme.onSurface;
    final subtitleColor = isCurrent
        ? scheme.onSecondaryContainer.withValues(alpha: 0.86)
        : scheme.onSurfaceVariant;
    final actionInk = subtitleColor;
    final iconSize = mode == SeaowTrackRowMode.mobile ? 19.0 : 18.0;

    final cleanTitle = sanitizeDisplayText(track.title).trim();
    final cleanSubtitle = _resolveSubtitle();
    final cleanAlbumColumn = sanitizeDisplayText(
      track.album.isNotEmpty ? track.album : track.artist,
    ).trim();

    Widget? thumbOverlay;
    if (isCurrent && mode != SeaowTrackRowMode.desktopTable) {
      thumbOverlay = ColoredBox(
        color: SeaowDarkColors.background.withValues(alpha: 0.66),
        child: Center(
          child: SeaowEqualizerBars(
            key: equalizerKey,
            playing: isPlaying,
            size: 14.0,
            color: SeaowDarkColors.primary,
          ),
        ),
      );
    }

    final leadingChildren = <Widget>[];
    if (mode == SeaowTrackRowMode.desktopTable) {
      leadingChildren.add(
        ConstrainedBox(
          constraints: const BoxConstraints(minWidth: 28.0),
          child: Center(
            child: isCurrent
                ? SeaowEqualizerBars(
                    key: equalizerKey,
                    playing: isPlaying,
                    size: 15.0,
                    color: scheme.primary,
                  )
                : (rankNumber != null
                      ? Text(
                          '$rankNumber',
                          maxLines: 1,
                          softWrap: false,
                          style: SeaowTypography.timestamp.copyWith(
                            color: subtitleColor,
                          ),
                        )
                      : const SizedBox.shrink()),
          ),
        ),
      );
      leadingChildren.add(const SizedBox(width: 8.0));
    } else if (rankNumber != null) {
      leadingChildren.add(
        ConstrainedBox(
          constraints: const BoxConstraints(minWidth: 24.0),
          child: Center(
            child: Text(
              '$rankNumber',
              maxLines: 1,
              softWrap: false,
              style: SeaowTypography.timestamp.copyWith(color: subtitleColor),
            ),
          ),
        ),
      );
      leadingChildren.add(const SizedBox(width: 6.0));
    }

    final artwork = SeaowArtwork(
      coverUrl: track.cover,
      imageProvider: coverImageProvider,
      bridge: bridge,
      size: thumbSize,
      borderRadius: thumbRadius,
      seedId: track.id,
      hue: track.hue.toDouble(),
      overlay: thumbOverlay,
    );

    Widget? actionsSlot;
    if (showActions) {
      const btnConstraints = BoxConstraints(
        minWidth: SeaowTypography.minTouchTarget,
        minHeight: SeaowTypography.minTouchTarget,
      );
      actionsSlot = Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          IconButton(
            key: likeButtonKey,
            onPressed: onToggleLike,
            tooltip: effectiveLiked ? s.menuRemoveLiked : s.menuAddLiked,
            constraints: btnConstraints,
            padding: EdgeInsets.zero,
            visualDensity: VisualDensity.standard,
            style: IconButton.styleFrom(
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              effectiveLiked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
              size: iconSize,
              color: effectiveLiked ? scheme.primary : actionInk,
            ),
          ),
          IconButton(
            key: playlistButtonKey,
            onPressed: onAddToPlaylist,
            tooltip: isInPlaylist ? s.menuManagePlaylists : s.menuAddPlaylist,
            constraints: btnConstraints,
            padding: EdgeInsets.zero,
            visualDensity: VisualDensity.standard,
            style: IconButton.styleFrom(
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: isInPlaylist
                ? SeaowIcon(SeaowIcons.playlistDone, size: iconSize)
                : SeaowIcon(
                    SeaowIcons.playlistAdd,
                    size: iconSize,
                    color: actionInk,
                  ),
          ),
          IconButton(
            key: overflowButtonKey,
            onPressed: onOpenOverflow,
            constraints: btnConstraints,
            padding: EdgeInsets.zero,
            visualDensity: VisualDensity.standard,
            style: IconButton.styleFrom(
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              SeaowIcons.moreVert,
              size: iconSize,
              color: actionInk,
            ),
          ),
        ],
      );
    }

    final hasLeadingRank =
        rankNumber != null || mode == SeaowTrackRowMode.desktopTable;

    return Material(
      key: highlightSurfaceKey,
      color: isCurrent ? scheme.secondaryContainer : Colors.transparent,
      borderRadius: rowRadius,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        borderRadius: rowRadius,
        hoverColor: scheme.onSurface.withValues(alpha: isDark ? 0.06 : 0.05),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: minRowHeight),
          child: LayoutBuilder(
            builder: (BuildContext context, BoxConstraints constraints) {
              final maxWidth = constraints.maxWidth;
              final isBounded = maxWidth.isFinite;
              final effectiveShowAlbum =
                  showAlbumColumn && (!isBounded || maxWidth >= 460.0);
              final effectiveShowDuration =
                  showDuration &&
                  (!isBounded ||
                      (maxWidth >= 360.0 &&
                          !(maxWidth < 390.0 &&
                              showActions &&
                              hasLeadingRank)));

              final titleColumn = Expanded(
                flex: effectiveShowAlbum ? 6 : 1,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      cleanTitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.trackTitle.copyWith(
                        color: titleColor,
                        fontWeight: isCurrent
                            ? FontWeight.w700
                            : FontWeight.w600,
                      ),
                    ),
                    if (effectiveOffline || cleanSubtitle.isNotEmpty) ...<Widget>[
                      const SizedBox(height: 2.0),
                      LayoutBuilder(
                        builder:
                            (BuildContext context, BoxConstraints subBox) {
                              final canShowBadge =
                                  effectiveOffline &&
                                  (!subBox.maxWidth.isFinite ||
                                      subBox.maxWidth >= 24.0);
                              return Row(
                                children: <Widget>[
                                  if (canShowBadge)
                                    const Padding(
                                      padding: EdgeInsets.only(right: 5.0),
                                      child: SeaowIcon(
                                        SeaowIcons.downloadDone,
                                        key: offlineBadgeKey,
                                        size: 15.0,
                                      ),
                                    ),
                                  Expanded(
                                    child: Text(
                                      cleanSubtitle,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: SeaowTypography.trackSubtitle
                                          .copyWith(color: subtitleColor),
                                    ),
                                  ),
                                ],
                              );
                            },
                      ),
                    ],
                  ],
                ),
              );

              Widget? albumSlot;
              if (effectiveShowAlbum) {
                final albumText = Text(
                  cleanAlbumColumn,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: subtitleColor,
                  ),
                );
                albumSlot = Expanded(
                  flex: 4,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10.0),
                    child: onAlbumTap != null
                        ? InkWell(
                            borderRadius: SeaowShapes.smRadius,
                            onTap: onAlbumTap,
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 4.0,
                                vertical: 4.0,
                              ),
                              child: albumText,
                            ),
                          )
                        : albumText,
                  ),
                );
              }

              Widget? durationSlot;
              if (effectiveShowDuration) {
                durationSlot = Padding(
                  padding: const EdgeInsets.only(left: 8.0),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minWidth: 46.0),
                    child: Text(
                      formatDurationSeconds(track.durationSeconds.toDouble()),
                      textAlign: TextAlign.right,
                      maxLines: 1,
                      softWrap: false,
                      style: SeaowTypography.timestamp.copyWith(
                        color: subtitleColor,
                      ),
                    ),
                  ),
                );
              }

              return Padding(
                padding: rowPadding,
                child: Row(
                  children: <Widget>[
                    ...leadingChildren,
                    artwork,
                    const SizedBox(width: 12.0),
                    titleColumn,
                    ?albumSlot,
                    ?durationSlot,
                    if (actionsSlot != null) ...<Widget>[
                      const SizedBox(width: 4.0),
                      actionsSlot,
                    ],
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}
