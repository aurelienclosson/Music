import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_playlist_dialogs.dart';

/// Mobile Library screen with 5 typographic Espresso-accented tabs, sort &
/// create playlist bar, true 2-column borderless cover grids (with long-press
/// drag reordering for playlists), liked songs, and offline downloads.
class MobileLibraryScreen extends StatelessWidget {
  const MobileLibraryScreen({
    super.key,
    required this.controller,
    required this.bottomContentPadding,
    required this.actions,
  });

  final AppController controller;
  final double bottomContentPadding;
  final MobileBrowseActions actions;

  String _tabLabel(LibraryTab tab, SeaowStrings s) => switch (tab) {
    LibraryTab.playlists => s.libTabPlaylists,
    LibraryTab.songs => s.libTabSongs,
    LibraryTab.albums => s.libTabAlbums,
    LibraryTab.artists => s.libTabArtists,
    LibraryTab.downloaded => s.libTabDownloaded,
  };

  String _sortLabel(LibrarySortMode mode, SeaowStrings s) => switch (mode) {
    LibrarySortMode.recentlyAdded => s.libSortRecent,
    LibrarySortMode.alphabetical => s.libSortAlpha,
    LibrarySortMode.recentlyPlayed => s.libSortPlayed,
  };

  double _computeTileWidth(BuildContext context) {
    final mediaWidth = MediaQuery.sizeOf(context).width;
    return math.max(120.0, (mediaWidth - 32.0 - 14.0) / 2.0);
  }

  double _computeGridExtent(BuildContext context) {
    final tileWidth = _computeTileWidth(context);
    final textScale = MediaQuery.textScalerOf(context).scale(1.0);
    return tileWidth + 12.0 + 44.0 * textScale;
  }

  Future<void> _showSortSheet(BuildContext context) {
    final library = controller.library;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    return showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      barrierColor: context.seaowColors.modalScrim,
      builder: (BuildContext ctx) {
        return SafeArea(
          top: false,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              maxHeight: MediaQuery.sizeOf(ctx).height * 0.85,
            ),
            child: Container(
              key: const ValueKey<String>('mobile_library_sort_sheet'),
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
                    children: <Widget>[
                      Container(
                        width: 36.0,
                        height: 4.0,
                        margin: const EdgeInsets.only(bottom: 14.0),
                        decoration: BoxDecoration(
                          color: scheme.outlineVariant,
                          borderRadius: SeaowShapes.fullRadius,
                        ),
                      ),
                      ...LibrarySortMode.values.map((LibrarySortMode mode) {
                        final selected = library.sortMode == mode;
                        return Padding(
                          padding: const EdgeInsets.only(bottom: 6.0),
                          child: Material(
                            color: selected
                                ? scheme.secondaryContainer
                                : scheme.surfaceContainer,
                            borderRadius: SeaowShapes.lgRadius,
                            clipBehavior: Clip.antiAlias,
                            child: InkWell(
                              key: ValueKey<String>(
                                'mobile_lib_sort_${mode.name}',
                              ),
                              borderRadius: SeaowShapes.lgRadius,
                              onTap: () {
                                library.setSortMode(mode);
                                Navigator.of(ctx).pop();
                              },
                              child: ConstrainedBox(
                                constraints: const BoxConstraints(
                                  minHeight: 50.0,
                                ),
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 16.0,
                                    vertical: 12.0,
                                  ),
                                  child: Row(
                                    children: <Widget>[
                                      Expanded(
                                        child: Text(
                                          _sortLabel(mode, strings),
                                          style: SeaowTypography.trackTitle
                                              .copyWith(
                                                color: selected
                                                    ? scheme
                                                          .onSecondaryContainer
                                                    : scheme.onSurface,
                                              ),
                                        ),
                                      ),
                                      if (selected)
                                        SeaowIcon(
                                          SeaowIcons.check,
                                          size: 18.0,
                                          color: scheme.primary,
                                        ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          ),
                        );
                      }),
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

  Future<void> _showCreatePlaylistDialog(BuildContext context) {
    return showDialog<void>(
      context: context,
      barrierColor: context.seaowColors.modalScrim,
      builder: (BuildContext ctx) => MobileCreatePlaylistDialog(
        strings: controller.strings,
        onCreate:
            ({
              required String title,
              required String description,
              required String privacy,
            }) => controller.library.createPlaylist(
              title: title,
              description: description,
              privacy: privacy,
            ),
      ),
    );
  }

  Widget _buildEmptyList(BuildContext context, String message) {
    final scheme = Theme.of(context).colorScheme;
    return ListView(
      physics: const AlwaysScrollableScrollPhysics(),
      padding: EdgeInsets.fromLTRB(24.0, 48.0, 24.0, bottomContentPadding),
      children: <Widget>[
        Text(
          message,
          textAlign: TextAlign.center,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      ],
    );
  }

  Widget _buildEntityGrid(
    BuildContext context, {
    required LibraryTab tab,
    required List<TrackItem> entries,
  }) {
    if (entries.isEmpty) {
      return _buildEmptyList(context, controller.strings.commonNothingHere);
    }
    final isArtistTab = tab == LibraryTab.artists;
    final canReorder = tab == LibraryTab.playlists && entries.length > 1;
    final tileWidth = _computeTileWidth(context);
    return GridView.builder(
      key: ValueKey<String>('mobile_lib_grid_${tab.name}'),
      scrollCacheExtent: const ScrollCacheExtent.pixels(900.0),
      physics: const AlwaysScrollableScrollPhysics(),
      padding: EdgeInsets.fromLTRB(16.0, 8.0, 16.0, bottomContentPadding),
      gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: 2,
        crossAxisSpacing: 14.0,
        mainAxisSpacing: 18.0,
        mainAxisExtent: _computeGridExtent(context),
      ),
      itemCount: entries.length,
      itemBuilder: (BuildContext context, int index) {
        final card = buildMobileMediaCard(
          controller: controller,
          actions: actions,
          entry: entries[index],
          siblings: entries,
          width: null,
          forceArtist: isArtistTab,
          titleMaxLines: 1,
          subtitleMaxLines: 1,
        );
        if (!canReorder) {
          return card;
        }
        return MobileReorderablePlaylistSlot(
          key: ValueKey<String>('mobile_lib_playlist_slot_${entries[index].id}'),
          index: index,
          totalCount: entries.length,
          tileWidth: tileWidth,
          onReorder: (int oldIdx, int newIdx) {
            unawaited(controller.library.reorderPlaylist(oldIdx, newIdx));
          },
          child: card,
        );
      },
    );
  }

  Widget _buildSongsList(BuildContext context) {
    final library = controller.library;
    final songs = List<TrackItem>.from(library.likedTracks);
    if (library.sortMode == LibrarySortMode.alphabetical) {
      songs.sort(
        (TrackItem a, TrackItem b) =>
            a.title.toLowerCase().compareTo(b.title.toLowerCase()),
      );
    }
    if (songs.isEmpty) {
      return _buildEmptyList(context, controller.strings.commonNothingHere);
    }
    return ListView.builder(
      key: const ValueKey<String>('mobile_lib_songs_list'),
      scrollCacheExtent: const ScrollCacheExtent.pixels(900.0),
      physics: const AlwaysScrollableScrollPhysics(),
      padding: EdgeInsets.only(top: 6.0, bottom: bottomContentPadding),
      itemCount: songs.length,
      itemBuilder: (BuildContext context, int i) => buildMobileTrackRow(
        controller: controller,
        actions: actions,
        track: songs[i],
        queueTracks: songs,
        index: i,
      ),
    );
  }

  Widget _buildDownloadedView(BuildContext context) {
    final library = controller.library;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final collections = List<OfflineCollection>.from(
      library.offlineSnapshot.collections,
    );
    if (library.sortMode == LibrarySortMode.alphabetical) {
      collections.sort(
        (OfflineCollection a, OfflineCollection b) =>
            a.title.toLowerCase().compareTo(b.title.toLowerCase()),
      );
    }
    final tracks = library.downloadedTracks;

    if (collections.isEmpty && tracks.isEmpty) {
      return _buildEmptyList(context, strings.downloadsSub);
    }

    return ListView(
      key: const ValueKey<String>('mobile_lib_downloaded_list'),
      physics: const AlwaysScrollableScrollPhysics(),
      padding: EdgeInsets.only(top: 6.0, bottom: bottomContentPadding),
      children: <Widget>[
        if (collections.isNotEmpty) ...<Widget>[
          Padding(
            padding: const EdgeInsets.fromLTRB(16.0, 2.0, 16.0, 10.0),
            child: Text(
              strings.libTabPlaylists,
              style: SeaowTypography.sectionTitle.copyWith(
                color: scheme.onSurface,
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16.0),
            child: GridView.builder(
              key: const ValueKey<String>('mobile_lib_grid_downloaded'),
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                crossAxisCount: 2,
                crossAxisSpacing: 14.0,
                mainAxisSpacing: 18.0,
                mainAxisExtent: _computeGridExtent(context),
              ),
              itemCount: collections.length,
              itemBuilder: (BuildContext context, int index) {
                final OfflineCollection col = collections[index];
                final subtitle = strings.trackCountLabel(col.downloadedCount);
                final offlineCover = (col.coverHash?.trim().isNotEmpty ?? false)
                    ? col.coverHash!.trim()
                    : col.cover;
                return SeaowMediaCard(
                  title: col.title,
                  subtitle: subtitle,
                  coverUrl: offlineCover,
                  bridge: controller.bridge,
                  seedId: col.id,
                  hue: stableHueForId(col.id).toDouble(),
                  isOffline: true,
                  titleMaxLines: 1,
                  subtitleMaxLines: 1,
                  playTooltip: strings.heroListenCta,
                  onTap: () => actions.onOpenCollection(
                    col.kind,
                    col.id,
                    col.title,
                    subtitle,
                    offlineCover,
                  ),
                  onQuickPlay: () => actions.onPlayCollection(col.kind, col.id),
                );
              },
            ),
          ),
          const SizedBox(height: 18.0),
        ],
        if (tracks.isNotEmpty) ...<Widget>[
          Padding(
            padding: const EdgeInsets.fromLTRB(16.0, 2.0, 16.0, 10.0),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    '${tracks.length} ${strings.downloadsTracksSuffix}',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.sectionTitle.copyWith(
                      color: scheme.onSurface,
                    ),
                  ),
                ),
                TextButton(
                  onPressed: () => actions.onPlayTracks(tracks, 0),
                  child: Text(strings.playAll),
                ),
              ],
            ),
          ),
          ...List<Widget>.generate(
            tracks.length,
            (int i) => buildMobileTrackRow(
              controller: controller,
              actions: actions,
              track: tracks[i],
              queueTracks: tracks,
              index: i,
              forceOffline: true,
            ),
          ),
        ],
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final library = controller.library;
    final auth = controller.auth;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final activeTab = library.activeTab;

    final Widget content =
        (library.loading &&
            library.libraryEntries.isEmpty &&
            library.likedTracks.isEmpty &&
            library.downloadedTracks.isEmpty)
        ? Center(child: CircularProgressIndicator(color: scheme.primary))
        : switch (activeTab) {
            LibraryTab.playlists => _buildEntityGrid(
              context,
              tab: LibraryTab.playlists,
              entries: library.playlists,
            ),
            LibraryTab.albums => _buildEntityGrid(
              context,
              tab: LibraryTab.albums,
              entries: library.albums,
            ),
            LibraryTab.artists => _buildEntityGrid(
              context,
              tab: LibraryTab.artists,
              entries: library.artists,
            ),
            LibraryTab.songs => _buildSongsList(context),
            LibraryTab.downloaded => _buildDownloadedView(context),
          };

    return SafeArea(
      bottom: false,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Padding(
            padding: const EdgeInsets.fromLTRB(16.0, 12.0, 16.0, 4.0),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    strings.navLibrary,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.screenTitle.copyWith(
                      fontSize: 24.0,
                      color: scheme.onSurface,
                    ),
                  ),
                ),
                const SizedBox(width: 12.0),
                MobileAccountAvatarButton(
                  key: const ValueKey<String>('mobile_library_avatar_btn'),
                  avatarUrl: auth.snapshot.avatarUrl,
                  initials: auth.initials,
                  tooltip: strings.settingsTitle,
                  onTap: actions.onOpenSettings,
                ),
              ],
            ),
          ),
          ScrollConfiguration(
            behavior: ScrollConfiguration.of(
              context,
            ).copyWith(scrollbars: false),
            child: SingleChildScrollView(
              key: const ValueKey<String>('mobile_library_tabs'),
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: 16.0),
              child: Row(
                children: LibraryTab.values.map((LibraryTab tab) {
                  final active = tab == activeTab;
                  return Padding(
                    padding: const EdgeInsets.only(right: 18.0),
                    child: InkWell(
                      key: ValueKey<String>('mobile_lib_tab_${tab.name}'),
                      borderRadius: SeaowShapes.mdRadius,
                      onTap: () => library.setActiveTab(tab),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                          minWidth: SeaowTypography.minTouchTarget,
                          minHeight: 42.0,
                        ),
                        child: Center(
                          widthFactor: 1.0,
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: <Widget>[
                              Text(
                                _tabLabel(tab, strings),
                                maxLines: 1,
                                style: SeaowTypography.trackTitle.copyWith(
                                  fontWeight: active
                                      ? FontWeight.w700
                                      : FontWeight.w500,
                                  color: active
                                      ? scheme.onSurface
                                      : scheme.onSurfaceVariant,
                                ),
                              ),
                              const SizedBox(height: 5.0),
                              AnimatedContainer(
                                key: active
                                    ? ValueKey<String>(
                                        'mobile_lib_tab_dot_${tab.name}',
                                      )
                                    : null,
                                duration: const Duration(milliseconds: 180),
                                width: active ? 5.0 : 0.0,
                                height: 5.0,
                                decoration: BoxDecoration(
                                  shape: BoxShape.circle,
                                  color: scheme.primary,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  );
                }).toList(growable: false),
              ),
            ),
          ),
          Padding(
            key: const ValueKey<String>('mobile_library_sort_bar'),
            padding: const EdgeInsets.fromLTRB(12.0, 2.0, 12.0, 4.0),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: <Widget>[
                Flexible(
                  child: InkWell(
                    key: const ValueKey<String>('mobile_library_sort_btn'),
                    borderRadius: SeaowShapes.fullRadius,
                    onTap: () => unawaited(_showSortSheet(context)),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: SeaowTypography.minTouchTarget,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 8.0,
                          vertical: 8.0,
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            CustomPaint(
                              size: const Size.square(16.0),
                              painter: MobileSortArrowsPainter(
                                color: scheme.onSurfaceVariant,
                              ),
                            ),
                            const SizedBox(width: 8.0),
                            Flexible(
                              child: Text(
                                _sortLabel(library.sortMode, strings),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: SeaowTypography.trackSubtitle.copyWith(
                                  fontWeight: FontWeight.w500,
                                  color: scheme.onSurfaceVariant,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
                const SizedBox(width: 8.0),
                Tooltip(
                  message: strings.libNewPlaylist,
                  child: Material(
                    color: scheme.surfaceContainerHigh,
                    shape: SeaowShapes.circleShape,
                    clipBehavior: Clip.antiAlias,
                    child: InkWell(
                      key: const ValueKey<String>('mobile_library_create_btn'),
                      customBorder: SeaowShapes.circleShape,
                      onTap: () => unawaited(_showCreatePlaylistDialog(context)),
                      child: SizedBox(
                        width: 40.0,
                        height: 40.0,
                        child: Center(
                          child: SeaowIcon(
                            SeaowIcons.plus,
                            size: 20.0,
                            color: scheme.onSurface,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: RefreshIndicator(
              color: scheme.primary,
              onRefresh: library.refreshAll,
              child: TweenAnimationBuilder<double>(
                key: ValueKey<String>('mobile_lib_tab_anim_${activeTab.name}'),
                tween: Tween<double>(begin: 0.0, end: 1.0),
                duration: const Duration(milliseconds: 190),
                curve: Curves.easeOutCubic,
                builder: (BuildContext ctx, double t, Widget? child) {
                  return Opacity(
                    opacity: t.clamp(0.0, 1.0),
                    child: FractionalTranslation(
                      translation: Offset(0.0, 0.018 * (1.0 - t)),
                      child: child,
                    ),
                  );
                },
                child: content,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
