import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_detail_sections.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Desktop Library view with 5 typographic tabs, responsive text-scale-aware
/// multi-column `GridView` for Playlists/Albums/Artists, and sortable editorial
/// track tables for Songs and Downloads.
class DesktopLibraryView extends StatelessWidget {
  const DesktopLibraryView({
    super.key,
    required this.controller,
    required this.actions,
  });

  final AppController controller;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.library,
        controller.player,
        controller.catalog,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final library = controller.library;
        final compact =
            controller.settings.settings.density == UiDensity.compact;

        final tabs = <(LibraryTab, String)>[
          (LibraryTab.playlists, strings.libTabPlaylists),
          (LibraryTab.songs, strings.libTabSongs),
          (LibraryTab.albums, strings.libTabAlbums),
          (LibraryTab.artists, strings.libTabArtists),
          (LibraryTab.downloaded, strings.libTabDownloaded),
        ];

        final sorts = <(LibrarySortMode, String)>[
          (LibrarySortMode.recentlyAdded, strings.libSortRecent),
          (LibrarySortMode.alphabetical, strings.libSortAlpha),
          (LibrarySortMode.recentlyPlayed, strings.libSortPlayed),
        ];

        return Padding(
          padding: const EdgeInsets.fromLTRB(28.0, 12.0, 28.0, 0.0),
          child: LayoutBuilder(
            builder: (BuildContext context, BoxConstraints box) {
              final textScale =
                  MediaQuery.textScalerOf(context).scale(14.0) / 14.0;
              final scaleFactor = math.max(1.0, textScale);
              final wideTitleRow = box.maxWidth >= 460.0 * scaleFactor;
              final wideTabRow = box.maxWidth >= 900.0 * scaleFactor;

              final titleWidget = Text(
                strings.navLibrary,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.heroTitle.copyWith(
                  color: scheme.onSurface,
                ),
              );
              final createButton = ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 38.0),
                child: FilledButton(
                  onPressed: actions.onOpenCreatePlaylist,
                  style: FilledButton.styleFrom(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 18.0,
                      vertical: 8.0,
                    ),
                    shape: SeaowShapes.pillShape,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      SeaowIcon(
                        SeaowIcons.plus,
                        size: 16.0,
                        color: scheme.onPrimary,
                      ),
                      const SizedBox(width: 8.0),
                      Flexible(
                        child: Text(
                          strings.libNewPlaylist,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.pillButton.copyWith(
                            color: scheme.onPrimary,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              );

              final tabsWrap = Wrap(
                spacing: 22.0,
                runSpacing: 8.0,
                children: <Widget>[
                  for (final tab in tabs)
                    MouseRegion(
                      cursor: SystemMouseCursors.click,
                      child: GestureDetector(
                        onTap: () => library.setActiveTab(tab.$1),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            Text(
                              tab.$2,
                              style: SeaowTypography.trackTitle.copyWith(
                                fontSize: 14.5,
                                fontWeight: library.activeTab == tab.$1
                                    ? FontWeight.w700
                                    : FontWeight.w500,
                                color: library.activeTab == tab.$1
                                    ? scheme.onSurface
                                    : scheme.onSurfaceVariant,
                              ),
                            ),
                            const SizedBox(height: 5.0),
                            Container(
                              width: 5.0,
                              height: 5.0,
                              decoration: BoxDecoration(
                                color: library.activeTab == tab.$1
                                    ? scheme.primary
                                    : Colors.transparent,
                                shape: BoxShape.circle,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              );

              final sortsWrap = Wrap(
                spacing: 6.0,
                runSpacing: 6.0,
                children: sorts
                    .map(
                      ((LibrarySortMode, String) s) => ChoiceChip(
                        label: Text(
                          s.$2,
                          style: SeaowTypography.timestamp.copyWith(
                            fontSize: 12.0,
                          ),
                        ),
                        selected: library.sortMode == s.$1,
                        onSelected: (_) => library.setSortMode(s.$1),
                      ),
                    )
                    .toList(growable: false),
              );

              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  if (wideTitleRow)
                    Row(
                      children: <Widget>[
                        Expanded(child: titleWidget),
                        const SizedBox(width: 12.0),
                        createButton,
                      ],
                    )
                  else
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        titleWidget,
                        const SizedBox(height: 10.0),
                        createButton,
                      ],
                    ),
                  SizedBox(height: wideTabRow ? 16.0 : 10.0),
                  if (wideTabRow)
                    Row(
                      children: <Widget>[
                        Expanded(child: tabsWrap),
                        const SizedBox(width: 16.0),
                        sortsWrap,
                      ],
                    )
                  else
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        tabsWrap,
                        const SizedBox(height: 10.0),
                        sortsWrap,
                      ],
                    ),
                  SizedBox(height: wideTabRow ? 18.0 : 12.0),
                  Expanded(
                    child: _buildTabBody(
                      context: context,
                      tab: library.activeTab,
                      compact: compact,
                    ),
                  ),
                ],
              );
            },
          ),
        );
      },
    );
  }

  Widget _buildTabBody({
    required BuildContext context,
    required LibraryTab tab,
    required bool compact,
  }) {
    final library = controller.library;
    switch (tab) {
      case LibraryTab.playlists:
        return _buildCardGrid(
          context: context,
          items: library.playlists,
          isArtist: false,
          allowReorder: true,
        );
      case LibraryTab.albums:
        return _buildCardGrid(
          context: context,
          items: library.albums,
          isArtist: false,
        );
      case LibraryTab.artists:
        return _buildCardGrid(
          context: context,
          items: library.artists,
          isArtist: true,
        );
      case LibraryTab.songs:
        final sorted = sortDesktopLibraryTracks(
          tracks: library.likedTracks,
          sortMode: library.sortMode,
          currentTrack: controller.player.currentTrack,
          recentContext: controller.catalog.forYouNow,
        );
        return _buildTrackTable(
          context: context,
          tracks: sorted,
          compact: compact,
        );
      case LibraryTab.downloaded:
        final sorted = sortDesktopLibraryTracks(
          tracks: library.downloadedTracks,
          sortMode: library.sortMode,
          currentTrack: controller.player.currentTrack,
          recentContext: controller.catalog.forYouNow,
        );
        return _buildTrackTable(
          context: context,
          tracks: sorted,
          compact: compact,
        );
    }
  }

  Widget _buildCardGrid({
    required BuildContext context,
    required List<TrackItem> items,
    required bool isArtist,
    bool allowReorder = false,
  }) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final offlineIds = controller.library.offlineSnapshot.collections
        .map((c) => normalizeCollectionId(c.id))
        .toSet();

    if (items.isEmpty) {
      return Center(
        child: Text(
          strings.commonNothingHere,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      );
    }

    final canReorder = allowReorder && items.length > 1;
    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints gridBox) {
        return GridView.builder(
          key: const ValueKey<String>('desktop_library_grid'),
          scrollCacheExtent: const ScrollCacheExtent.pixels(900.0),
          padding: const EdgeInsets.only(bottom: 28.0),
          gridDelegate: buildDesktopMediaCardGridDelegate(
            context: context,
            availableWidth: gridBox.maxWidth,
          ),
          itemCount: items.length,
          itemBuilder: (BuildContext context, int index) {
            final item = items[index];
            final isOffline = offlineIds.contains(
              normalizeCollectionId(item.id),
            );
            final safeSeed = desktopSafeSeedTitle(item);
            final card = SeaowMediaCard(
              title: resolveDesktopSafeTitle(item, strings),
              subtitle: item.subtitle.isNotEmpty
                  ? item.subtitle
                  : (isArtist
                        ? ''
                        : strings.fallbackTitleForKind(item.kind.wireValue)),
              coverUrl: item.cover,
              bridge: controller.bridge,
              seedId: item.id,
              isArtist: isArtist,
              isOffline: isOffline || item.isOffline,
              onTap: () {
                if (isArtist) {
                  actions.onOpenArtist(
                    id: item.id,
                    seedName: safeSeed,
                    seedCover: item.cover,
                  );
                } else {
                  actions.onOpenCollection(
                    id: item.id,
                    kind: item.kind.wireValue,
                    seedTitle: safeSeed,
                    seedSubtitle: item.subtitle,
                    seedCover: item.cover,
                  );
                }
              },
              onQuickPlay: isArtist
                  ? null
                  : () => actions.onPlayCollection(item),
            );
            if (!canReorder) {
              return card;
            }
            return DragTarget<int>(
              onWillAcceptWithDetails: (DragTargetDetails<int> details) =>
                  details.data != index &&
                  details.data >= 0 &&
                  details.data < items.length,
              onAcceptWithDetails: (DragTargetDetails<int> details) {
                controller.library.reorderPlaylist(details.data, index);
              },
              builder:
                  (
                    BuildContext ctx,
                    List<int?> candidateData,
                    List<dynamic> rejectedData,
                  ) {
                    final isDropTarget = candidateData.isNotEmpty;
                    return AnimatedContainer(
                      duration: const Duration(milliseconds: 160),
                      curve: Curves.easeOutCubic,
                      decoration: isDropTarget
                          ? BoxDecoration(
                              borderRadius: SeaowShapes.xlRadius,
                              border: Border.all(
                                color: scheme.primary,
                                width: 2.0,
                              ),
                            )
                          : const BoxDecoration(),
                      padding: isDropTarget
                          ? const EdgeInsets.all(4.0)
                          : EdgeInsets.zero,
                      child: DesktopSlopDraggable<int>(
                        data: index,
                        maxSimultaneousDrags: 1,
                        feedback: Material(
                          color: Colors.transparent,
                          child: SizedBox(width: 176.0, child: card),
                        ),
                        childWhenDragging: Opacity(opacity: 0.34, child: card),
                        child: card,
                      ),
                    );
                  },
            );
          },
        );
      },
    );
  }

  Widget _buildTrackTable({
    required BuildContext context,
    required List<TrackItem> tracks,
    required bool compact,
  }) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;

    if (tracks.isEmpty) {
      return Center(
        child: Text(
          strings.commonNothingHere,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      );
    }

    return Column(
      children: <Widget>[
        DesktopDetailTrackHeader(controller: controller),
        const SizedBox(height: 6.0),
        Expanded(
          child: ListView.separated(
            scrollCacheExtent: const ScrollCacheExtent.pixels(900.0),
            padding: const EdgeInsets.only(bottom: 28.0),
            itemCount: tracks.length,
            separatorBuilder: (_, _) => const SizedBox(height: 2.0),
            itemBuilder: (BuildContext rowContext, int index) {
              return DesktopDetailTrackRow(
                controller: controller,
                tracks: tracks,
                index: index,
                compact: compact,
                actions: actions,
              );
            },
          ),
        ),
      ],
    );
  }
}
