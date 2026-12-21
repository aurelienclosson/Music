import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/settings.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import 'desktop_detail_sections.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Desktop Search results view with autocomplete chips, filter pills, track
/// table with live overflow menus, error surfacing, and text-scale-aware
/// collection/artist grid.
class DesktopSearchContent extends StatelessWidget {
  const DesktopSearchContent({
    super.key,
    required this.controller,
    required this.actions,
  });

  final AppController controller;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final catalog = controller.catalog;
    final compact = controller.settings.settings.density == UiDensity.compact;

    final entries = catalog.filteredSearchEntries;
    final playable = entries.where((e) => e.isPlayable).toList(growable: false);
    final collections = entries
        .where((e) => !e.isPlayable)
        .toList(growable: false);

    final filters = <(SearchFilter, String)>[
      (SearchFilter.all, strings.searchFilterAll),
      (SearchFilter.songs, strings.searchFilterSongs),
      (SearchFilter.albums, strings.searchFilterAlbums),
      (SearchFilter.artists, strings.searchFilterArtists),
      (SearchFilter.playlists, strings.searchFilterPlaylists),
    ];

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(28.0, 12.0, 28.0, 28.0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Text(
            catalog.searchQuery.isEmpty
                ? strings.searchResultsHeading
                : '${strings.searchResultsFor} « ${sanitizeDisplayText(catalog.searchQuery)} »',
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: SeaowTypography.screenTitle.copyWith(
              color: scheme.onSurface,
            ),
          ),
          if (catalog.searchSuggestions.isNotEmpty) ...<Widget>[
            const SizedBox(height: 12.0),
            Wrap(
              spacing: 8.0,
              runSpacing: 8.0,
              children: catalog.searchSuggestions
                  .map(
                    (String suggestion) => ActionChip(
                      label: Text(
                        sanitizeDisplayText(suggestion),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                      onPressed: () => actions.onSearchSubmitted(suggestion),
                    ),
                  )
                  .toList(growable: false),
            ),
          ],
          const SizedBox(height: 14.0),
          Wrap(
            spacing: 8.0,
            runSpacing: 8.0,
            children: filters
                .map(
                  ((SearchFilter, String) f) => ChoiceChip(
                    label: Text(f.$2),
                    selected: catalog.searchFilter == f.$1,
                    onSelected: (_) => catalog.setSearchFilter(f.$1),
                  ),
                )
                .toList(growable: false),
          ),
          const SizedBox(height: 20.0),
          if (catalog.searchLoading)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 32.0),
              child: Text(
                strings.searchLoading,
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            )
          else if (catalog.searchError != null &&
              catalog.searchError!.isNotEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 32.0),
              child: Text(
                catalog.searchError!,
                style: SeaowTypography.body.copyWith(color: scheme.error),
              ),
            )
          else if (playable.isEmpty && collections.isEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 32.0),
              child: Text(
                strings.searchEmpty,
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            )
          else ...<Widget>[
            if (playable.isNotEmpty) ...<Widget>[
              DesktopDetailTrackHeader(controller: controller),
              const SizedBox(height: 6.0),
              for (var i = 0; i < playable.length; i++) ...<Widget>[
                DesktopDetailTrackRow(
                  controller: controller,
                  tracks: playable,
                  index: i,
                  compact: compact,
                  actions: actions,
                ),
                const SizedBox(height: 2.0),
              ],
              const SizedBox(height: 24.0),
            ],
            if (collections.isNotEmpty) ...<Widget>[
              Text(
                strings.searchCollectionsHeading,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
              const SizedBox(height: 14.0),
              LayoutBuilder(
                builder: (BuildContext context, BoxConstraints gridBox) {
                  return GridView.builder(
                    shrinkWrap: true,
                    physics: const NeverScrollableScrollPhysics(),
                    gridDelegate: buildDesktopMediaCardGridDelegate(
                      context: context,
                      availableWidth: gridBox.maxWidth,
                    ),
                    itemCount: collections.length,
                    itemBuilder: (BuildContext context, int index) {
                      final item = collections[index];
                      return SeaowMediaCard(
                        title: resolveDesktopSafeTitle(item, strings),
                        subtitle: item.subtitle,
                        coverUrl: item.cover,
                        bridge: controller.bridge,
                        seedId: item.id,
                        isArtist: isDesktopArtistKind(item.kind),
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
                      );
                    },
                  );
                },
              ),
            ],
          ],
        ],
      ),
    );
  }
}
