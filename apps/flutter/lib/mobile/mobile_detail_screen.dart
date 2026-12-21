import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_detail_hero.dart';
import 'mobile_playlist_dialogs.dart';

export 'mobile_artist_detail_screen.dart';

/// Mobile Collection Detail screen (Playlist, Album, or Podcast) with full-bleed
/// 1:1 cover dissolve, raw-ID title protection, optical triptych, track list,
/// continuation loading, and playlist management overflow actions.
class MobileCollectionDetailScreen extends StatefulWidget {
  const MobileCollectionDetailScreen({
    super.key,
    required this.controller,
    required this.state,
    required this.bottomContentPadding,
    required this.actions,
    required this.isDownloaded,
    required this.isDownloading,
    required this.onBack,
    required this.onToggleSaveLibrary,
    required this.onToggleDownload,
    required this.onLoadMore,
    required this.onShareCollection,
    required this.onRenamePlaylist,
    required this.onDeletePlaylist,
  });

  final AppController controller;
  final CollectionDetailState state;
  final double bottomContentPadding;
  final MobileBrowseActions actions;
  final bool isDownloaded;
  final bool isDownloading;
  final VoidCallback onBack;
  final VoidCallback onToggleSaveLibrary;
  final VoidCallback onToggleDownload;
  final VoidCallback onLoadMore;
  final VoidCallback onShareCollection;
  final Future<bool> Function(String newTitle, String newDescription)
  onRenamePlaylist;
  final Future<bool> Function() onDeletePlaylist;

  @override
  State<MobileCollectionDetailScreen> createState() =>
      _MobileCollectionDetailScreenState();
}

class _MobileCollectionDetailScreenState
    extends State<MobileCollectionDetailScreen> {
  bool _blurbExpanded = false;

  bool get _isEditablePlaylist {
    final cleanId = normalizeCollectionId(widget.state.id);
    return widget.state.kind == 'playlist' &&
        cleanId.isNotEmpty &&
        cleanId != 'LM' &&
        cleanId != 'SE' &&
        !cleanId.startsWith('RD') &&
        !cleanId.startsWith('OLAK');
  }

  String _resolveDisplayTitle() {
    final strings = widget.controller.strings;
    return resolveSafeCollectionTitle(
      headerTitle: widget.state.title,
      kind: widget.state.kind,
      targetId: widget.state.id,
      fallbackPlaylist: strings.fallbackPlaylistTitle,
      fallbackAlbum: strings.fallbackAlbumTitle,
      fallbackPodcast: strings.fallbackPodcastTitle,
    );
  }

  String _buildMetadataLine() {
    final state = widget.state;
    final strings = widget.controller.strings;
    final parts = <String>[];
    final cleanSubtitle = sanitizeDisplayText(state.subtitle).trim();
    final cleanStats = sanitizeDisplayText(state.stats).trim();
    final cleanDescription = sanitizeDisplayText(state.description).trim();
    final includeSubtitle =
        cleanSubtitle.isNotEmpty &&
        (cleanDescription.isEmpty || cleanSubtitle != cleanDescription);
    if (includeSubtitle) {
      parts.add(cleanSubtitle);
    }
    if (cleanStats.isNotEmpty &&
        (!includeSubtitle || cleanStats != cleanSubtitle)) {
      parts.add(cleanStats);
    }
    if (parts.isEmpty && state.tracks.isNotEmpty) {
      parts.add(strings.trackCountLabel(state.tracks.length));
    }
    final totalSecs = state.tracks.fold<int>(
      0,
      (int sum, TrackItem t) => sum + t.durationSeconds,
    );
    final durationLabel = formatCollectionDuration(totalSecs);
    if (durationLabel.isNotEmpty &&
        !parts.any((String p) => p.contains(durationLabel))) {
      parts.add(durationLabel);
    }
    return parts.join(' · ');
  }

  Future<void> _showOverflowSheet(BuildContext context, String displayTitle) {
    final strings = widget.controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final state = widget.state;

    return showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      barrierColor: ext.modalScrim,
      builder: (BuildContext ctx) {
        return SafeArea(
          top: false,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              maxHeight: MediaQuery.sizeOf(ctx).height * 0.85,
            ),
            child: Container(
              key: const ValueKey<String>('mobile_detail_overflow_sheet'),
              decoration: BoxDecoration(
                color: scheme.surfaceContainerHigh,
                borderRadius: SeaowShapes.sheetTopRadius,
              ),
              child: ScrollConfiguration(
                behavior: ScrollConfiguration.of(
                  ctx,
                ).copyWith(scrollbars: false),
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(16.0, 12.0, 16.0, 18.0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Center(
                        child: Container(
                          width: 36.0,
                          height: 4.0,
                          margin: const EdgeInsets.only(bottom: 14.0),
                          decoration: BoxDecoration(
                            color: scheme.outlineVariant,
                            borderRadius: SeaowShapes.fullRadius,
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.fromLTRB(4.0, 0.0, 4.0, 12.0),
                        child: Text(
                          displayTitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.sectionTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                      ),
                      if (state.tracks.isNotEmpty) ...<Widget>[
                        MobileDetailSheetActionTile(
                          icon: SeaowIcons.play,
                          label: strings.playAll,
                          onTap: () {
                            Navigator.of(ctx).pop();
                            widget.actions.onPlayTracks(state.tracks, 0);
                          },
                        ),
                        const SizedBox(height: 8.0),
                      ],
                      MobileDetailSheetActionTile(
                        icon: widget.isDownloaded
                            ? SeaowIcons.downloadDone
                            : SeaowIcons.download,
                        iconColor: widget.isDownloaded ? ext.success : null,
                        label: widget.isDownloading
                            ? strings.menuDownloading
                            : (widget.isDownloaded
                                  ? strings.menuRemoveDownload
                                  : strings.menuDownload),
                        onTap: () {
                          Navigator.of(ctx).pop();
                          if (!widget.isDownloading) {
                            widget.onToggleDownload();
                          }
                        },
                      ),
                      const SizedBox(height: 8.0),
                      MobileDetailSheetActionTile(
                        icon: state.inLibrary
                            ? SeaowIcons.check
                            : SeaowIcons.plus,
                        iconColor: state.inLibrary ? ext.success : null,
                        label: state.inLibrary
                            ? strings.actionRemoveFromLibrary
                            : strings.actionSaveToLibrary,
                        onTap: () {
                          Navigator.of(ctx).pop();
                          widget.onToggleSaveLibrary();
                        },
                      ),
                      const SizedBox(height: 8.0),
                      MobileDetailSheetActionTile(
                        key: const ValueKey<String>(
                          'mobile_detail_share_action',
                        ),
                        icon: SeaowIcons.share,
                        label: strings.menuShare,
                        onTap: () {
                          Navigator.of(ctx).pop();
                          widget.onShareCollection();
                        },
                      ),
                      if (_isEditablePlaylist) ...<Widget>[
                        const SizedBox(height: 8.0),
                        MobileDetailSheetActionTile(
                          key: const ValueKey<String>(
                            'mobile_detail_rename_action',
                          ),
                          icon: SeaowIcons.edit,
                          label: strings.actionRename,
                          onTap: () {
                            Navigator.of(ctx).pop();
                            unawaited(_showRenameDialog(context, displayTitle));
                          },
                        ),
                        const SizedBox(height: 8.0),
                        MobileDetailSheetActionTile(
                          key: const ValueKey<String>(
                            'mobile_detail_delete_action',
                          ),
                          icon: SeaowIcons.trash,
                          label: strings.deletePlaylistCta,
                          destructive: true,
                          onTap: () {
                            Navigator.of(ctx).pop();
                            unawaited(_showDeleteDialog(context, displayTitle));
                          },
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  Future<void> _showRenameDialog(BuildContext context, String currentTitle) {
    return showDialog<void>(
      context: context,
      barrierColor: context.seaowColors.modalScrim,
      builder: (BuildContext ctx) => MobileRenamePlaylistDialog(
        strings: widget.controller.strings,
        initialTitle: currentTitle,
        initialDescription: widget.state.description,
        onSave: widget.onRenamePlaylist,
      ),
    );
  }

  Future<void> _showDeleteDialog(BuildContext context, String displayTitle) {
    final strings = widget.controller.strings;
    final scheme = Theme.of(context).colorScheme;
    return showDialog<void>(
      context: context,
      barrierColor: context.seaowColors.modalScrim,
      builder: (BuildContext ctx) {
        var deleting = false;
        return StatefulBuilder(
          builder: (BuildContext dialogCtx, StateSetter setDialogState) {
            return AlertDialog(
              key: const ValueKey<String>('mobile_delete_playlist_dialog'),
              backgroundColor: scheme.surfaceContainerHigh,
              shape: SeaowShapes.roundedShape(SeaowShapes.xl),
              title: Text(
                strings.deletePlaylistTitle,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
              content: Text(
                '${strings.deletePlaylistConfirmPrefix} "$displayTitle" ${strings.deletePlaylistConfirmSuffix}',
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
              actions: <Widget>[
                TextButton(
                  onPressed: deleting
                      ? null
                      : () => Navigator.of(dialogCtx).pop(),
                  child: Text(strings.commonCancel),
                ),
                FilledButton(
                  key: const ValueKey<String>(
                    'mobile_delete_playlist_confirm',
                  ),
                  style: FilledButton.styleFrom(
                    backgroundColor: scheme.error,
                    foregroundColor: scheme.onError,
                  ),
                  onPressed: deleting
                      ? null
                      : () async {
                          setDialogState(() => deleting = true);
                          final ok = await widget.onDeletePlaylist();
                          if (dialogCtx.mounted) {
                            Navigator.of(dialogCtx).pop();
                          }
                          if (ok && mounted) {
                            widget.onBack();
                          }
                        },
                  child: Text(
                    deleting ? strings.commonDeleting : strings.actionDelete,
                  ),
                ),
              ],
            );
          },
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final strings = controller.strings;
    final state = widget.state;
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final tint = resolveDetailAmbientTint(state.id, isDark: isDark);
    final displayTitle = _resolveDisplayTitle();
    final cleanArtist = sanitizeDisplayText(state.artist).trim();
    final metadataLine = _buildMetadataLine();
    final cleanDescription = sanitizeDisplayText(state.description).trim();
    final canOpenArtist =
        cleanArtist.isNotEmpty &&
        state.artistId != null &&
        state.artistId!.trim().isNotEmpty;
    final hasContinuation =
        state.continuation != null && state.continuation!.trim().isNotEmpty;

    return ColoredBox(
      key: const ValueKey<String>('mobile_collection_detail_screen'),
      color: scheme.surface,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Positioned.fill(
            child: MobileDetailRadialAura(tint: tint, isDark: isDark),
          ),
          CustomScrollView(
            key: const ValueKey<String>('mobile_collection_detail_scroll'),
            slivers: <Widget>[
              SliverToBoxAdapter(
                child: MobileDetailFullBleedHero(
                  seedId: state.id,
                  title: displayTitle,
                  coverUrl: state.cover,
                  coverTint: tint,
                  bridge: controller.bridge,
                ),
              ),
              SliverToBoxAdapter(
                child: Transform.translate(
                  offset: const Offset(0.0, -18.0),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 20.0),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.center,
                      children: <Widget>[
                        Text(
                          displayTitle,
                          key: const ValueKey<String>('mobile_detail_title'),
                          textAlign: TextAlign.center,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.nowPlayingTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                        if (cleanArtist.isNotEmpty) ...<Widget>[
                          const SizedBox(height: 6.0),
                          InkWell(
                            key: const ValueKey<String>(
                              'mobile_detail_artist_link',
                            ),
                            borderRadius: SeaowShapes.fullRadius,
                            onTap: canOpenArtist
                                ? () => widget.actions.onOpenArtist(
                                    state.artistId!.trim(),
                                    cleanArtist,
                                    state.cover,
                                  )
                                : null,
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(
                                minWidth: SeaowTypography.minTouchTarget,
                                minHeight: SeaowTypography.minTouchTarget,
                              ),
                              child: Center(
                                widthFactor: 1.0,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 12.0,
                                    vertical: 8.0,
                                  ),
                                  child: Text(
                                    cleanArtist,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: SeaowTypography.trackTitle.copyWith(
                                      color: canOpenArtist
                                          ? scheme.primary
                                          : scheme.onSurfaceVariant,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ],
                        if (metadataLine.isNotEmpty) ...<Widget>[
                          const SizedBox(height: 4.0),
                          Text(
                            metadataLine,
                            key: const ValueKey<String>(
                              'mobile_detail_metadata',
                            ),
                            textAlign: TextAlign.center,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.trackSubtitle.copyWith(
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                        const SizedBox(height: 18.0),
                        MobileDetailOpticalTriptych(
                          strings: strings,
                          saved: state.inLibrary,
                          canPlay: state.tracks.isNotEmpty,
                          saveTooltip: state.inLibrary
                              ? strings.actionRemoveFromLibrary
                              : strings.actionSaveToLibrary,
                          onPlay: () => widget.actions.onPlayTracks(
                            state.tracks,
                            0,
                            shuffle: false,
                          ),
                          onShuffle: () => widget.actions.onPlayTracks(
                            state.tracks,
                            0,
                            shuffle: true,
                          ),
                          onToggleSave: widget.onToggleSaveLibrary,
                        ),
                        if (cleanDescription.isNotEmpty) ...<Widget>[
                          const SizedBox(height: 14.0),
                          GestureDetector(
                            onTap: () => setState(
                              () => _blurbExpanded = !_blurbExpanded,
                            ),
                            child: Text(
                              cleanDescription,
                              textAlign: TextAlign.center,
                              maxLines: _blurbExpanded ? 24 : 2,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.trackSubtitle.copyWith(
                                fontSize: 12.5,
                                color: scheme.onSurfaceVariant,
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
              ),
              if (state.loading && state.tracks.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32.0),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        CircularProgressIndicator(color: scheme.primary),
                        const SizedBox(height: 12.0),
                        Text(
                          strings.collectionLoading,
                          style: SeaowTypography.body.copyWith(
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                )
              else if (state.error != null && state.tracks.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 24.0,
                      vertical: 28.0,
                    ),
                    child: Text(
                      sanitizeDisplayText(state.error!),
                      textAlign: TextAlign.center,
                      style: SeaowTypography.body.copyWith(color: scheme.error),
                    ),
                  ),
                )
              else
                SliverList(
                  delegate: SliverChildBuilderDelegate(
                    (BuildContext context, int i) => buildMobileTrackRow(
                      controller: controller,
                      actions: widget.actions,
                      track: state.tracks[i],
                      queueTracks: state.tracks,
                      index: i,
                      rankNumber: state.kind == 'album' ? i + 1 : null,
                    ),
                    childCount: state.tracks.length,
                  ),
                ),
              if (hasContinuation)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(16.0, 14.0, 16.0, 8.0),
                    child: Center(
                      child: FilledButton.tonal(
                        key: const ValueKey<String>(
                          'mobile_detail_load_more_btn',
                        ),
                        onPressed: state.loadingMore ? null : widget.onLoadMore,
                        style: FilledButton.styleFrom(
                          shape: SeaowShapes.pillShape,
                          padding: const EdgeInsets.symmetric(
                            horizontal: 22.0,
                            vertical: 12.0,
                          ),
                        ),
                        child: Text(
                          state.loadingMore
                              ? strings.actionLoadingMore
                              : strings.actionLoadMore,
                        ),
                      ),
                    ),
                  ),
                ),
              SliverToBoxAdapter(
                child: SizedBox(height: widget.bottomContentPadding),
              ),
            ],
          ),
          Positioned(
            top: 0.0,
            left: 0.0,
            right: 0.0,
            child: MobileDetailFloatingTopBar(
              onBack: widget.onBack,
              showDownload: true,
              isDownloaded: widget.isDownloaded,
              isDownloading: widget.isDownloading,
              downloadTooltip: widget.isDownloaded
                  ? strings.menuRemoveDownload
                  : strings.menuDownload,
              onToggleDownload: widget.onToggleDownload,
              onMore: () => unawaited(_showOverflowSheet(context, displayTitle)),
            ),
          ),
        ],
      ),
    );
  }
}
