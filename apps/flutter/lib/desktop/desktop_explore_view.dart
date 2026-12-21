import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import 'desktop_detail_sections.dart';
import 'desktop_explore_sections.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';
import 'desktop_search_view.dart';

/// Desktop Explore and Live Search view with 3 distinct rounded banners,
/// responsive 58%/42% notable releases + numbered charts split, and filterable
/// search.
class DesktopExploreView extends StatelessWidget {
  const DesktopExploreView({
    super.key,
    required this.controller,
    required this.isSearchMode,
    required this.actions,
  });

  final AppController controller;
  final bool isSearchMode;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.catalog,
        controller.library,
        controller.player,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        if (isSearchMode) {
          return DesktopSearchContent(controller: controller, actions: actions);
        }
        return _DesktopExploreContent(controller: controller, actions: actions);
      },
    );
  }
}

class _DesktopExploreContent extends StatelessWidget {
  const _DesktopExploreContent({
    required this.controller,
    required this.actions,
  });

  final AppController controller;
  final DesktopShellActions actions;

  List<String?> _pickDistinctCovers(List<TrackItem> pool) {
    final covers = <String?>[];
    final used = <String>{};
    for (final item in pool) {
      final cover = item.cover?.trim();
      if (cover != null && cover.isNotEmpty && used.add(cover)) {
        covers.add(cover);
        if (covers.length == 3) {
          break;
        }
      }
    }
    while (covers.length < 3) {
      covers.add(null);
    }
    return covers;
  }

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final catalog = controller.catalog;
    final library = controller.library;
    final compact = controller.settings.settings.density == UiDensity.compact;
    final page = catalog.activeExplorePage;
    final pool = <TrackItem>[
      ...page.shelves.expand((s) => s.entries),
      ...page.tracks,
      ...library.playlists,
    ];
    final bannerCovers = _pickDistinctCovers(pool);

    final tabs = <(ExploreSection, String)>[
      (ExploreSection.featured, strings.exploreTabFeatured),
      (ExploreSection.newReleases, strings.exploreTabNew),
      (ExploreSection.charts, strings.exploreTabCharts),
      (ExploreSection.podcasts, strings.navPodcasts),
    ];

    final notableShelf = page.shelves.isNotEmpty ? page.shelves.first : null;
    final podcastShelf = page.shelves.length > 1 ? page.shelves[1] : null;
    final extraShelves = page.shelves.length > 2
        ? page.shelves.sublist(2)
        : const <CatalogShelf>[];
    final chartTracks = page.tracks.take(5).toList(growable: false);

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(28.0, 12.0, 28.0, 28.0),
      child: LayoutBuilder(
        builder: (BuildContext context, BoxConstraints contentBox) {
          final contentWidth = contentBox.maxWidth;
          final textScale = math.max(
            1.0,
            MediaQuery.textScalerOf(context).scale(14.0) / 14.0,
          );
          final wideBanners = contentWidth >= 760.0;
          final wideSplit = contentWidth >= 800.0;
          final leftColWidth = wideSplit
              ? (contentWidth - 28.0) * 0.58
              : contentWidth;

          final bannerHeight = wideBanners ? 176.0 : 124.0;
          final bannerCards = <Widget>[
            DesktopExploreBannerCard(
              title: strings.exploreTabNew,
              subtitle: strings.exploreCardNewSub,
              coverUrl: bannerCovers[0],
              seedId: 'explore_new',
              controller: controller,
              minHeight: bannerHeight,
              onTap: () {
                unawaited(catalog.loadExplore(ExploreSection.newReleases));
              },
            ),
            DesktopExploreBannerCard(
              title: strings.exploreTabCharts,
              subtitle: strings.exploreCardChartsSub,
              coverUrl: bannerCovers[1],
              seedId: 'explore_charts',
              controller: controller,
              minHeight: bannerHeight,
              onTap: () {
                unawaited(catalog.loadExplore(ExploreSection.charts));
              },
            ),
            DesktopExploreBannerCard(
              title: strings.navPodcasts,
              subtitle: strings.exploreCardPodcastsSub,
              coverUrl: bannerCovers[2],
              seedId: 'explore_podcasts',
              controller: controller,
              minHeight: bannerHeight,
              onTap: () {
                unawaited(catalog.loadExplore(ExploreSection.podcasts));
              },
            ),
          ];

          final notableItems = notableShelf != null
              ? notableShelf.entries.take(3).toList(growable: false)
              : const <TrackItem>[];
          final podcastItems = podcastShelf != null
              ? podcastShelf.entries.take(2).toList(growable: false)
              : const <TrackItem>[];

          final leftSection = Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(
                strings.exploreNotableReleases,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
              const SizedBox(height: 14.0),
              if (notableItems.isNotEmpty)
                leftColWidth >= 420.0
                    ? Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          for (var i = 0; i < notableItems.length; i++) ...<
                            Widget
                          >[
                            Expanded(
                              child: SeaowMediaCard(
                                title: resolveDesktopSafeTitle(
                                  notableItems[i],
                                  strings,
                                ),
                                subtitle: notableItems[i].subtitle.isNotEmpty
                                    ? notableItems[i].subtitle
                                    : notableItems[i].artist,
                                coverUrl: notableItems[i].cover,
                                bridge: controller.bridge,
                                seedId: notableItems[i].id,
                                isArtist: isDesktopArtistKind(
                                  notableItems[i].kind,
                                ),
                                onTap: () => openDesktopCatalogItem(
                                  controller: controller,
                                  actions: actions,
                                  item: notableItems[i],
                                ),
                                onQuickPlay: desktopCardQuickPlay(
                                  controller: controller,
                                  actions: actions,
                                  item: notableItems[i],
                                ),
                              ),
                            ),
                            if (i + 1 < notableItems.length)
                              const SizedBox(width: 16.0),
                          ],
                        ],
                      )
                    : SeaowMediaShelf(
                        title: '',
                        padding: EdgeInsets.zero,
                        children: notableItems
                            .map(
                              (TrackItem item) => SeaowMediaCard(
                                title: resolveDesktopSafeTitle(item, strings),
                                subtitle: item.subtitle.isNotEmpty
                                    ? item.subtitle
                                    : item.artist,
                                coverUrl: item.cover,
                                bridge: controller.bridge,
                                seedId: item.id,
                                isArtist: isDesktopArtistKind(item.kind),
                                width: 148.0,
                                onTap: () => openDesktopCatalogItem(
                                  controller: controller,
                                  actions: actions,
                                  item: item,
                                ),
                                onQuickPlay: desktopCardQuickPlay(
                                  controller: controller,
                                  actions: actions,
                                  item: item,
                                ),
                              ),
                            )
                            .toList(growable: false),
                      ),
              const SizedBox(height: 24.0),
              Text(
                strings.exploreTrendingPodcasts,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.sectionTitle.copyWith(
                  fontSize: 16.0,
                  color: scheme.onSurface,
                ),
              ),
              const SizedBox(height: 12.0),
              if (podcastItems.isNotEmpty)
                leftColWidth >= 440.0
                    ? Row(
                        children: <Widget>[
                          for (var i = 0; i < podcastItems.length; i++) ...<
                            Widget
                          >[
                            Expanded(
                              child: DesktopPodcastCompactTile(
                                item: podcastItems[i],
                                controller: controller,
                                onTap: () => openDesktopCatalogItem(
                                  controller: controller,
                                  actions: actions,
                                  item: podcastItems[i],
                                ),
                              ),
                            ),
                            if (i + 1 < podcastItems.length)
                              const SizedBox(width: 16.0),
                          ],
                        ],
                      )
                    : Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          for (var i = 0; i < podcastItems.length; i++) ...<
                            Widget
                          >[
                            DesktopPodcastCompactTile(
                              item: podcastItems[i],
                              controller: controller,
                              onTap: () => openDesktopCatalogItem(
                                controller: controller,
                                actions: actions,
                                item: podcastItems[i],
                              ),
                            ),
                            if (i + 1 < podcastItems.length)
                              const SizedBox(height: 8.0),
                          ],
                        ],
                      ),
            ],
          );

          final chartsSection = DesktopExploreTrendingChartsColumn(
            controller: controller,
            chartTracks: chartTracks,
            compact: compact,
            actions: actions,
          );

          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              DesktopExploreHeaderBar(
                title: strings.navExplore,
                tabs: tabs,
                activeSection: catalog.exploreSection,
                contentWidth: contentWidth,
                textScale: textScale,
                onSelectTab: (ExploreSection section) {
                  unawaited(catalog.loadExplore(section));
                },
              ),
              const SizedBox(height: 20.0),
              if (catalog.exploreLoading && page.isEmpty)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 48.0),
                  child: Center(
                    child: Text(
                      strings.exploreLoading,
                      style: SeaowTypography.body.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ),
                )
              else if (catalog.exploreSection ==
                  ExploreSection.featured) ...<Widget>[
                if (wideBanners)
                  Row(
                    children: <Widget>[
                      Expanded(child: bannerCards[0]),
                      const SizedBox(width: 18.0),
                      Expanded(child: bannerCards[1]),
                      const SizedBox(width: 18.0),
                      Expanded(child: bannerCards[2]),
                    ],
                  )
                else
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      bannerCards[0],
                      const SizedBox(height: 12.0),
                      bannerCards[1],
                      const SizedBox(height: 12.0),
                      bannerCards[2],
                    ],
                  ),
                const SizedBox(height: 28.0),
                if (wideSplit)
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Expanded(flex: 58, child: leftSection),
                      const SizedBox(width: 28.0),
                      Expanded(flex: 42, child: chartsSection),
                    ],
                  )
                else
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      leftSection,
                      const SizedBox(height: 24.0),
                      chartsSection,
                    ],
                  ),
                if (extraShelves.isNotEmpty) ...<Widget>[
                  const SizedBox(height: 24.0),
                  for (final shelf in extraShelves) ...<Widget>[
                    SeaowMediaShelf(
                      title: sanitizeDisplayText(shelf.title),
                      padding: EdgeInsets.zero,
                      children: shelf.entries
                          .map(
                            (TrackItem item) => SeaowMediaCard(
                              title: resolveDesktopSafeTitle(item, strings),
                              subtitle: item.subtitle,
                              coverUrl: item.cover,
                              bridge: controller.bridge,
                              seedId: item.id,
                              isArtist: isDesktopArtistKind(item.kind),
                              width: 168.0,
                              onTap: () => openDesktopCatalogItem(
                                controller: controller,
                                actions: actions,
                                item: item,
                              ),
                              onQuickPlay: desktopCardQuickPlay(
                                controller: controller,
                                actions: actions,
                                item: item,
                              ),
                            ),
                          )
                          .toList(growable: false),
                    ),
                    const SizedBox(height: 24.0),
                  ],
                ],
              ] else ...<Widget>[
                for (final shelf in page.shelves) ...<Widget>[
                  SeaowMediaShelf(
                    title: sanitizeDisplayText(shelf.title),
                    padding: EdgeInsets.zero,
                    children: shelf.entries
                        .map(
                          (TrackItem item) => SeaowMediaCard(
                            title: resolveDesktopSafeTitle(item, strings),
                            subtitle: item.subtitle.isNotEmpty
                                ? item.subtitle
                                : item.artist,
                            coverUrl: item.cover,
                            bridge: controller.bridge,
                            seedId: item.id,
                            isArtist: isDesktopArtistKind(item.kind),
                            width: 168.0,
                            onTap: () => openDesktopCatalogItem(
                              controller: controller,
                              actions: actions,
                              item: item,
                            ),
                            onQuickPlay: desktopCardQuickPlay(
                              controller: controller,
                              actions: actions,
                              item: item,
                            ),
                          ),
                        )
                        .toList(growable: false),
                  ),
                  const SizedBox(height: 24.0),
                ],
                if (page.tracks.isNotEmpty) ...<Widget>[
                  DesktopDetailTrackHeader(controller: controller),
                  const SizedBox(height: 6.0),
                  for (var i = 0; i < page.tracks.length; i++) ...<Widget>[
                    DesktopDetailTrackRow(
                      controller: controller,
                      tracks: page.tracks,
                      index: i,
                      compact: compact,
                      actions: actions,
                    ),
                    const SizedBox(height: 2.0),
                  ],
                ],
              ],
            ],
          );
        },
      ),
    );
  }
}
