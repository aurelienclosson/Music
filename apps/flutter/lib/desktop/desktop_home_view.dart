import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_motion.dart';
import 'desktop_helpers.dart';
import 'desktop_home_hero.dart';
import 'desktop_nav_models.dart';

/// Desktop Home view featuring greeting, 5 mood tabs, 58%/42% Hero + En
/// rotation split, and borderless scrollbar-free media carousels.
class DesktopHomeView extends StatefulWidget {
  const DesktopHomeView({
    super.key,
    required this.controller,
    required this.actions,
    this.currentHourOverride,
  });

  final AppController controller;
  final DesktopShellActions actions;
  final int? currentHourOverride;

  @override
  State<DesktopHomeView> createState() => _DesktopHomeViewState();
}

class _DesktopHomeViewState extends State<DesktopHomeView> {
  int _heroIndex = 0;

  @override
  void initState() {
    super.initState();
    final catalog = widget.controller.catalog;
    if (catalog.homeMood != HomeMood.forYou &&
        catalog.pageForMood(catalog.homeMood).isEmpty) {
      unawaited(catalog.loadMood(catalog.homeMood));
    }
  }

  Future<void> _selectMood(CatalogController catalog, HomeMood mood) async {
    if (_heroIndex != 0 && mounted) {
      setState(() => _heroIndex = 0);
    }
    await catalog.setHomeMood(mood);
  }

  List<TrackItem> _buildHeroSlides(CatalogPage page, List<TrackItem> lib) {
    final candidates = <TrackItem>[];
    final seen = <String>{};

    void addIfEligible(TrackItem item) {
      if (item.id.isEmpty || !seen.add(item.id)) {
        return;
      }
      if (item.kind == CatalogItemKind.playlist ||
          item.kind == CatalogItemKind.album ||
          item.kind == CatalogItemKind.podcast) {
        candidates.add(item);
      }
    }

    for (final shelf in page.shelves) {
      for (final entry in shelf.entries) {
        addIfEligible(entry);
      }
    }
    if (candidates.isEmpty) {
      for (final item in lib) {
        addIfEligible(item);
      }
    }

    candidates.sort((TrackItem a, TrackItem b) {
      final aCover = (a.cover != null && a.cover!.isNotEmpty) ? 0 : 1;
      final bCover = (b.cover != null && b.cover!.isNotEmpty) ? 0 : 1;
      return aCover.compareTo(bCover);
    });
    return candidates.take(4).toList(growable: false);
  }

  List<TrackItem> _resolveRotationTracks(
    CatalogController catalog,
    HomeMood mood,
    CatalogPage moodPage,
  ) {
    if (mood == HomeMood.forYou) {
      return catalog.forYouNow.isNotEmpty
          ? catalog.forYouNow
          : catalog.homePage.tracks;
    }
    if (moodPage.tracks.isNotEmpty) {
      return moodPage.tracks;
    }
    final playable = <TrackItem>[];
    for (final shelf in moodPage.shelves) {
      for (final entry in shelf.entries) {
        if (entry.isPlayable) {
          playable.add(entry);
        }
      }
    }
    if (playable.isNotEmpty) {
      return playable;
    }
    return catalog.forYouNow.isNotEmpty
        ? catalog.forYouNow
        : catalog.homePage.tracks;
  }

  List<CatalogShelf> _resolveMoodShelves(
    CatalogController catalog,
    HomeMood mood,
    CatalogPage moodPage,
  ) {
    if (mood == HomeMood.forYou) {
      return catalog.homePage.shelves;
    }
    if (moodPage.shelves.isNotEmpty) {
      return moodPage.shelves;
    }
    if (catalog.isMoodLoading(mood)) {
      return const <CatalogShelf>[];
    }
    final keywords = switch (mood) {
      HomeMood.chill => const <String>['détente', 'calme', 'chill', 'soft'],
      HomeMood.focus => const <String>['travail', 'calme', 'study', 'ambient'],
      HomeMood.night => const <String>['nuit', 'soir', 'night', 'midnight'],
      HomeMood.podcasts => const <String>['podcast', 'épisode', 'emission'],
      HomeMood.forYou => const <String>[],
    };
    final matched = catalog.homePage.shelves
        .where((CatalogShelf shelf) {
          final haystack =
              '${shelf.title} ${shelf.entries.map((e) => e.title).join(' ')}'
                  .toLowerCase();
          return keywords.any(haystack.contains);
        })
        .toList(growable: false);
    return matched.isNotEmpty ? matched : catalog.homePage.shelves;
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        widget.controller.auth,
        widget.controller.catalog,
        widget.controller.library,
        widget.controller.player,
        widget.controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = widget.controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final catalog = widget.controller.catalog;
        final library = widget.controller.library;
        final compact =
            widget.controller.settings.settings.density == UiDensity.compact;

        final nowHour = widget.currentHourOverride ?? DateTime.now().hour;
        final greeting = strings.greetingForHour(
          nowHour,
          firstName: widget.controller.auth.firstName,
        );
        final mood = catalog.homeMood;
        final moodPage = catalog.pageForMood(mood);
        final shelves = _resolveMoodShelves(catalog, mood, moodPage);
        final heroSourcePage = mood == HomeMood.forYou || moodPage.isEmpty
            ? catalog.homePage
            : moodPage;
        final heroSlides = _buildHeroSlides(heroSourcePage, library.playlists);
        final safeHeroIdx = heroSlides.isEmpty
            ? 0
            : _heroIndex.clamp(0, heroSlides.length - 1);
        final rotationTracks = _resolveRotationTracks(catalog, mood, moodPage);
        final visibleRotation = rotationTracks.take(4).toList(growable: false);
        final isMoodLoading =
            mood != HomeMood.forYou &&
            catalog.isMoodLoading(mood) &&
            shelves.isEmpty;

        return SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(28.0, 12.0, 28.0, 28.0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              LayoutBuilder(
                builder: (BuildContext context, BoxConstraints box) {
                  final textScale = math.max(
                    1.0,
                    MediaQuery.textScalerOf(context).scale(14.0) / 14.0,
                  );
                  final titleWidget = Text(
                    sanitizeDisplayText(greeting),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.heroTitle.copyWith(
                      color: scheme.onSurface,
                    ),
                  );
                  if (box.maxWidth >= kDesktopSplitBreakpoint * textScale) {
                    return Row(
                      crossAxisAlignment: CrossAxisAlignment.center,
                      children: <Widget>[
                        Expanded(child: titleWidget),
                        const SizedBox(width: 16.0),
                        _HomeMoodBar(
                          activeMood: mood,
                          strings: strings,
                          wrapped: false,
                          onSelectMood: (HomeMood m) {
                            unawaited(_selectMood(catalog, m));
                          },
                        ),
                      ],
                    );
                  }
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      titleWidget,
                      const SizedBox(height: 10.0),
                      _HomeMoodBar(
                        activeMood: mood,
                        strings: strings,
                        wrapped: true,
                        onSelectMood: (HomeMood m) {
                          unawaited(_selectMood(catalog, m));
                        },
                      ),
                    ],
                  );
                },
              ),
              const SizedBox(height: 18.0),
              if ((mood == HomeMood.forYou &&
                      catalog.homeLoading &&
                      heroSlides.isEmpty &&
                      visibleRotation.isEmpty) ||
                  isMoodLoading)
                const SeaowSkeletonTrackList(
                  itemCount: 6,
                  horizontalPadding: 0.0,
                )
              else
                AnimatedSwitcher(
                  duration: const Duration(milliseconds: 220),
                  switchInCurve: Curves.easeOutCubic,
                  switchOutCurve: Curves.easeInCubic,
                  child: Column(
                    key: ValueKey<String>('desktop_home_mood_${mood.name}'),
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      LayoutBuilder(
                        builder: (BuildContext context, BoxConstraints splitBox) {
                          final heroCard = DesktopHeroCard(
                            controller: widget.controller,
                            slides: heroSlides,
                            activeIndex: safeHeroIdx,
                            isEvening: nowHour >= 18,
                            onSelectSlide: (int idx) {
                              setState(() {
                                _heroIndex = idx;
                              });
                            },
                            actions: widget.actions,
                          );
                          final rotationColumn = DesktopOnRotationColumn(
                            controller: widget.controller,
                            tracks: visibleRotation,
                            compact: compact,
                            actions: widget.actions,
                          );
                          if (splitBox.maxWidth >= kDesktopSplitBreakpoint) {
                            return Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Expanded(flex: 58, child: heroCard),
                                const SizedBox(width: 28.0),
                                Expanded(flex: 42, child: rotationColumn),
                              ],
                            );
                          }
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: <Widget>[
                              heroCard,
                              const SizedBox(height: 24.0),
                              rotationColumn,
                            ],
                          );
                        },
                      ),
                      const SizedBox(height: 28.0),
                  for (final shelf in shelves) ...<Widget>[
                    SeaowMediaShelf(
                      title: sanitizeDisplayText(shelf.title),
                      padding: EdgeInsets.zero,
                      spacing: 18.0,
                      trailing: TextButton(
                        onPressed: () {
                          widget.actions.onNavigateSection(
                            DesktopSection.explore,
                          );
                        },
                        child: Text(
                          strings.commonViewAll,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: scheme.primary,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                      children: shelf.entries
                          .map((TrackItem item) {
                            final offline = library.offlineSnapshot.collections
                                .any(
                                  (c) =>
                                      normalizeCollectionId(c.id) ==
                                      normalizeCollectionId(item.id),
                                );
                            return SeaowMediaCard(
                              title: resolveDesktopSafeTitle(item, strings),
                              subtitle: item.subtitle.isNotEmpty
                                  ? item.subtitle
                                  : item.artist,
                              coverUrl: item.cover,
                              bridge: widget.controller.bridge,
                              seedId: item.id,
                              isArtist: isDesktopArtistKind(item.kind),
                              isOffline: offline || item.isOffline,
                              width: 168.0,
                              onTap: () => openDesktopCatalogItem(
                                controller: widget.controller,
                                actions: widget.actions,
                                item: item,
                              ),
                              onQuickPlay: desktopCardQuickPlay(
                                controller: widget.controller,
                                actions: widget.actions,
                                item: item,
                              ),
                            );
                          })
                          .toList(growable: false),
                    ),
                      const SizedBox(height: 24.0),
                    ],
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _HomeMoodBar extends StatelessWidget {
  const _HomeMoodBar({
    required this.activeMood,
    required this.strings,
    required this.wrapped,
    required this.onSelectMood,
  });

  final HomeMood activeMood;
  final SeaowStrings strings;
  final bool wrapped;
  final ValueChanged<HomeMood> onSelectMood;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final items = <(HomeMood, String)>[
      (HomeMood.forYou, strings.homeMoodForYou),
      (HomeMood.chill, strings.homeMoodChill),
      (HomeMood.focus, strings.homeMoodFocus),
      (HomeMood.night, strings.homeMoodNight),
      (HomeMood.podcasts, strings.homeMoodPodcasts),
    ];

    Widget buildChip((HomeMood, String) entry) {
      return MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          onTap: () => onSelectMood(entry.$1),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Text(
                entry.$2,
                style: SeaowTypography.trackSubtitle.copyWith(
                  fontWeight: entry.$1 == activeMood
                      ? FontWeight.w600
                      : FontWeight.w500,
                  color: entry.$1 == activeMood
                      ? scheme.onSurface
                      : scheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(height: 4.0),
              AnimatedContainer(
                duration: const Duration(milliseconds: 160),
                width: 5.0,
                height: 5.0,
                decoration: BoxDecoration(
                  color: entry.$1 == activeMood
                      ? scheme.primary
                      : Colors.transparent,
                  shape: BoxShape.circle,
                ),
              ),
            ],
          ),
        ),
      );
    }

    if (wrapped) {
      return Wrap(
        spacing: 18.0,
        runSpacing: 8.0,
        children: <Widget>[for (final entry in items) buildChip(entry)],
      );
    }

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        for (final entry in items)
          Padding(
            padding: const EdgeInsets.only(left: 18.0),
            child: buildChip(entry),
          ),
      ],
    );
  }
}
