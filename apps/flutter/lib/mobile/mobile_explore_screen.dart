import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_explore_widgets.dart';

/// Mobile Explore and Search screen with rounded pill search field,
/// empty-query category banners, recent searches, numbered trending charts,
/// live autocomplete chips, and filtered ranked search results.
class MobileExploreScreen extends StatefulWidget {
  const MobileExploreScreen({
    super.key,
    required this.controller,
    required this.bottomContentPadding,
    required this.actions,
  });

  final AppController controller;
  final double bottomContentPadding;
  final MobileBrowseActions actions;

  @override
  State<MobileExploreScreen> createState() => _MobileExploreScreenState();
}

class _MobileExploreScreenState extends State<MobileExploreScreen> {
  late final TextEditingController _queryController;
  late final FocusNode _searchFocusNode;
  String _submittedQuery = '';
  bool _draftPendingSubmit = false;

  @override
  void initState() {
    super.initState();
    final initial = widget.controller.catalog.searchQuery;
    _queryController = TextEditingController(text: initial);
    _submittedQuery = initial.trim();
    _searchFocusNode = FocusNode();
  }

  @override
  void didUpdateWidget(covariant MobileExploreScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    final externalQuery = widget.controller.catalog.searchQuery;
    if (_queryController.text != externalQuery) {
      _queryController.value = TextEditingValue(
        text: externalQuery,
        selection: TextSelection.collapsed(offset: externalQuery.length),
      );
      if (externalQuery.trim().isEmpty) {
        _submittedQuery = '';
        _draftPendingSubmit = false;
      }
    }
  }

  @override
  void dispose() {
    _queryController.dispose();
    _searchFocusNode.dispose();
    super.dispose();
  }

  void _runQuery(String raw) {
    final cleaned = sanitizeDisplayText(raw).trim();
    setState(() {
      _submittedQuery = cleaned;
      _draftPendingSubmit = false;
    });
    _queryController.value = TextEditingValue(
      text: cleaned,
      selection: TextSelection.collapsed(offset: cleaned.length),
    );
    _searchFocusNode.unfocus();
    unawaited(widget.controller.catalog.submitSearch(cleaned));
  }

  void _clearQuery() {
    setState(() {
      _submittedQuery = '';
      _draftPendingSubmit = false;
    });
    _queryController.clear();
    unawaited(widget.controller.catalog.submitSearch(''));
  }

  String _filterLabel(SearchFilter filter, SeaowStrings s) => switch (filter) {
    SearchFilter.all => s.searchFilterAll,
    SearchFilter.songs => s.searchFilterSongs,
    SearchFilter.albums => s.searchFilterAlbums,
    SearchFilter.artists => s.searchFilterArtists,
    SearchFilter.playlists => s.searchFilterPlaylists,
  };

  Widget _numberedTracksSection(
    BuildContext context,
    String heading,
    List<TrackItem> tracks,
  ) {
    final scheme = Theme.of(context).colorScheme;
    return SliverToBoxAdapter(
      child: Padding(
        padding: const EdgeInsets.only(bottom: 22.0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Padding(
              padding: const EdgeInsets.fromLTRB(16.0, 0.0, 16.0, 10.0),
              child: Text(
                sanitizeDisplayText(heading),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
            ),
            ...List<Widget>.generate(
              tracks.length,
              (int i) => buildMobileTrackRow(
                controller: widget.controller,
                actions: widget.actions,
                track: tracks[i],
                queueTracks: tracks,
                index: i,
                rankNumber: i + 1,
              ),
            ),
          ],
        ),
      ),
    );
  }

  List<Widget> _buildEmptyQuerySlivers(BuildContext context) {
    final controller = widget.controller;
    final catalog = controller.catalog;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final page = catalog.activeExplorePage;
    final slivers = <Widget>[];

    if (catalog.recentSearches.isNotEmpty) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.only(bottom: 16.0),
            child: MobilePillStrip(
              key: const ValueKey<String>('mobile_recent_searches'),
              children: catalog.recentSearches
                  .map(
                    (String term) => MobilePillChip(
                      label: term,
                      leadingIcon: SeaowIcons.search,
                      onTap: () => _runQuery(term),
                    ),
                  )
                  .toList(growable: false),
            ),
          ),
        ),
      );
    }

    slivers.add(
      SliverToBoxAdapter(
        child: Padding(
          key: const ValueKey<String>('mobile_explore_categories'),
          padding: const EdgeInsets.fromLTRB(16.0, 0.0, 16.0, 22.0),
          child: Column(
            children: <Widget>[
              MobileExploreCategoryCard(
                key: const ValueKey<String>('mobile_explore_cat_newReleases'),
                kicker: strings.exploreBannerNewKicker,
                title: strings.exploreTabNew,
                subtitle: strings.exploreCardNewSub,
                containerColor: scheme.primaryContainer,
                foregroundColor: scheme.onPrimaryContainer,
                icon: SeaowIcons.album,
                active: catalog.exploreSection == ExploreSection.newReleases,
                onTap: () => unawaited(
                  catalog.loadExplore(
                    catalog.exploreSection == ExploreSection.newReleases
                        ? ExploreSection.featured
                        : ExploreSection.newReleases,
                  ),
                ),
              ),
              const SizedBox(height: 10.0),
              MobileExploreCategoryCard(
                key: const ValueKey<String>('mobile_explore_cat_charts'),
                kicker: strings.exploreBannerChartsKicker,
                title: strings.exploreTabCharts,
                subtitle: strings.exploreCardChartsSub,
                containerColor: scheme.secondaryContainer,
                foregroundColor: scheme.onSecondaryContainer,
                icon: SeaowIcons.explore,
                active: catalog.exploreSection == ExploreSection.charts,
                onTap: () => unawaited(
                  catalog.loadExplore(
                    catalog.exploreSection == ExploreSection.charts
                        ? ExploreSection.featured
                        : ExploreSection.charts,
                  ),
                ),
              ),
              const SizedBox(height: 10.0),
              MobileExploreCategoryCard(
                key: const ValueKey<String>('mobile_explore_cat_podcasts'),
                kicker: strings.exploreBannerPodcastsKicker,
                title: strings.navPodcasts,
                subtitle: strings.exploreCardPodcastsSub,
                containerColor: scheme.tertiaryContainer,
                foregroundColor: scheme.onTertiaryContainer,
                icon: SeaowIcons.podcasts,
                active: catalog.exploreSection == ExploreSection.podcasts,
                onTap: () => unawaited(
                  catalog.loadExplore(
                    catalog.exploreSection == ExploreSection.podcasts
                        ? ExploreSection.featured
                        : ExploreSection.podcasts,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );

    if (catalog.exploreLoading && page.isEmpty) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 36.0),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                CircularProgressIndicator(color: scheme.primary),
                const SizedBox(height: 12.0),
                Text(
                  strings.exploreLoading,
                  style: SeaowTypography.body.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      return slivers;
    }

    if (catalog.exploreError != null && page.isEmpty) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 24.0,
              vertical: 28.0,
            ),
            child: Column(
              children: <Widget>[
                Text(
                  sanitizeDisplayText(catalog.exploreError!),
                  textAlign: TextAlign.center,
                  style: SeaowTypography.body.copyWith(color: scheme.error),
                ),
                const SizedBox(height: 12.0),
                FilledButton.tonal(
                  onPressed: () =>
                      unawaited(catalog.loadExplore(catalog.exploreSection)),
                  child: Text(strings.aboutRetry),
                ),
              ],
            ),
          ),
        ),
      );
      return slivers;
    }

    if (page.tracks.isNotEmpty) {
      final heading =
          sanitizeDisplayText(page.header?.title ?? '').trim().isNotEmpty
          ? page.header!.title
          : strings.exploreTrendingCharts;
      slivers.add(
        _numberedTracksSection(
          context,
          heading,
          page.tracks.take(15).toList(growable: false),
        ),
      );
    }

    for (final shelf in page.shelves) {
      if (shelf.entries.isEmpty) {
        continue;
      }
      final playable = shelf.entries
          .where((TrackItem e) => e.isPlayable)
          .length;
      final isTrackShelf =
          shelf.entries.length <= 12 && playable * 10 >= shelf.entries.length * 7;
      if (isTrackShelf) {
        final tracks = shelf.entries
            .where((TrackItem e) => e.isPlayable)
            .take(10)
            .toList(growable: false);
        if (tracks.isNotEmpty) {
          slivers.add(
            _numberedTracksSection(
              context,
              shelf.title.isNotEmpty
                  ? shelf.title
                  : strings.exploreTrendingCharts,
              tracks,
            ),
          );
        }
      } else {
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 22.0),
              child: SeaowMediaShelf(
                title: shelf.title,
                spacing: 14.0,
                padding: const EdgeInsets.symmetric(horizontal: 16.0),
                children: shelf.entries
                    .take(12)
                    .map(
                      (TrackItem entry) => buildMobileMediaCard(
                        controller: controller,
                        actions: widget.actions,
                        entry: entry,
                        siblings: shelf.entries,
                      ),
                    )
                    .toList(growable: false),
              ),
            ),
          ),
        );
      }
    }
    return slivers;
  }

  List<Widget> _buildActiveQuerySlivers(BuildContext context) {
    final controller = widget.controller;
    final catalog = controller.catalog;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final slivers = <Widget>[];

    if (catalog.searchSuggestions.isNotEmpty) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.only(bottom: 12.0),
            child: MobilePillStrip(
              key: const ValueKey<String>('mobile_search_suggestions'),
              children: catalog.searchSuggestions
                  .map(
                    (String s) => MobilePillChip(
                      label: s,
                      onTap: () => _runQuery(s),
                    ),
                  )
                  .toList(growable: false),
            ),
          ),
        ),
      );
    }

    slivers.add(
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.only(bottom: 14.0),
          child: MobilePillStrip(
            key: const ValueKey<String>('mobile_search_filters'),
            children: SearchFilter.values
                .map(
                  (SearchFilter f) => MobilePillChip(
                    key: ValueKey<String>('mobile_search_filter_${f.name}'),
                    label: _filterLabel(f, strings),
                    active: catalog.searchFilter == f,
                    minHeight: 40.0,
                    inactiveColor: scheme.surfaceContainer,
                    onTap: () => catalog.setSearchFilter(f),
                  ),
                )
                .toList(growable: false),
          ),
        ),
      ),
    );

    if (catalog.searchLoading) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 42.0),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                CircularProgressIndicator(color: scheme.primary),
                const SizedBox(height: 12.0),
                Text(
                  strings.searchLoading,
                  style: SeaowTypography.body.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      return slivers;
    }

    if (catalog.searchError != null) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 24.0,
              vertical: 28.0,
            ),
            child: Text(
              sanitizeDisplayText(catalog.searchError!),
              textAlign: TextAlign.center,
              style: SeaowTypography.body.copyWith(color: scheme.error),
            ),
          ),
        ),
      );
      return slivers;
    }

    final currentQuery = sanitizeDisplayText(catalog.searchQuery).trim();
    final querySubmitted =
        !_draftPendingSubmit &&
        (_submittedQuery == currentQuery ||
            (catalog.recentSearches.isNotEmpty &&
                catalog.recentSearches.first == currentQuery));
    final filtered = catalog.filteredSearchEntries;
    if (filtered.isEmpty) {
      if (!querySubmitted) {
        return slivers;
      }
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 24.0,
              vertical: 36.0,
            ),
            child: Text(
              strings.searchEmpty,
              textAlign: TextAlign.center,
              style: SeaowTypography.body.copyWith(
                color: scheme.onSurfaceVariant,
              ),
            ),
          ),
        ),
      );
      return slivers;
    }

    final playableResults = filtered
        .where((TrackItem e) => e.isPlayable)
        .toList(growable: false);

    slivers.add(
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16.0, 2.0, 16.0, 10.0),
          child: Text(
            '${strings.searchResultsHeading} (${filtered.length})',
            style: SeaowTypography.sectionTitle.copyWith(
              color: scheme.onSurface,
            ),
          ),
        ),
      ),
    );
    slivers.add(
      SliverList(
        delegate: SliverChildBuilderDelegate((BuildContext context, int index) {
          final entry = filtered[index];
          if (entry.isPlayable) {
            final idx = playableResults.indexWhere(
              (TrackItem t) => t.id == entry.id,
            );
            return buildMobileTrackRow(
              controller: controller,
              actions: widget.actions,
              track: entry,
              queueTracks: playableResults,
              index: idx >= 0 ? idx : 0,
            );
          }
          return MobileExploreEntityRow(
            item: entry,
            strings: strings,
            bridge: controller.bridge,
            onTap: () =>
                widget.actions.openCatalogItem(entry, <TrackItem>[entry]),
          );
        }, childCount: filtered.length),
      ),
    );
    return slivers;
  }

  @override
  Widget build(BuildContext context) {
    final catalog = widget.controller.catalog;
    final strings = widget.controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final hasQuery = catalog.searchQuery.trim().isNotEmpty;

    return SafeArea(
      bottom: false,
      child: CustomScrollView(
        key: const ValueKey<String>('mobile_explore_scroll'),
        slivers: <Widget>[
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(16.0, 12.0, 16.0, 16.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    strings.navSearch,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.screenTitle.copyWith(
                      fontSize: 24.0,
                      color: scheme.onSurface,
                    ),
                  ),
                  const SizedBox(height: 12.0),
                  TextField(
                    key: const ValueKey<String>('mobile_search_field'),
                    controller: _queryController,
                    focusNode: _searchFocusNode,
                    textInputAction: TextInputAction.search,
                    onChanged: (String value) {
                      final trimmed = sanitizeDisplayText(value).trim();
                      setState(() {
                        _draftPendingSubmit = trimmed.isNotEmpty;
                        if (trimmed.isEmpty) {
                          _submittedQuery = '';
                        }
                      });
                      catalog.updateSearchQuery(value);
                    },
                    onSubmitted: _runQuery,
                    decoration: InputDecoration(
                      hintText: strings.searchPlaceholder,
                      fillColor: scheme.surfaceContainerHigh,
                      filled: true,
                      prefixIcon: Padding(
                        padding: const EdgeInsets.only(left: 14.0, right: 8.0),
                        child: SeaowIcon(
                          SeaowIcons.search,
                          size: 18.0,
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                      prefixIconConstraints: const BoxConstraints(
                        minWidth: 40.0,
                        minHeight: 40.0,
                      ),
                      suffixIcon: hasQuery
                          ? IconButton(
                              key: const ValueKey<String>(
                                'mobile_search_clear_btn',
                              ),
                              tooltip: strings.commonCancel,
                              onPressed: _clearQuery,
                              icon: SeaowIcon(
                                SeaowIcons.close,
                                size: 16.0,
                                color: scheme.onSurfaceVariant,
                              ),
                            )
                          : null,
                      enabledBorder: OutlineInputBorder(
                        borderRadius: SeaowShapes.fullRadius,
                        borderSide: BorderSide(
                          color: scheme.outlineVariant.withValues(alpha: 0.72),
                        ),
                      ),
                      focusedBorder: OutlineInputBorder(
                        borderRadius: SeaowShapes.fullRadius,
                        borderSide: BorderSide(
                          color: scheme.primary,
                          width: 1.5,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (hasQuery)
            ..._buildActiveQuerySlivers(context)
          else
            ..._buildEmptyQuerySlivers(context),
          SliverToBoxAdapter(
            child: SizedBox(height: widget.bottomContentPadding),
          ),
        ],
      ),
    );
  }
}
