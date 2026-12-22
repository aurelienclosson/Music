import 'dart:async';

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_motion.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_home_hero.dart';

/// Mobile Home screen featuring waveform emblem greeting, scrollbar-free mood
/// pills, 276dp rounded Hero Spotlight pager, borderless media carousels, and
/// personalized quick tracks.
class MobileHomeScreen extends StatelessWidget {
  const MobileHomeScreen({
    super.key,
    required this.controller,
    required this.bottomContentPadding,
    required this.actions,
    this.showIdleNoTrackHint = false,
    this.currentHourOverride,
  });

  final AppController controller;
  final double bottomContentPadding;
  final MobileBrowseActions actions;
  final bool showIdleNoTrackHint;
  final int? currentHourOverride;

  String _moodLabel(HomeMood mood, SeaowStrings s) => switch (mood) {
    HomeMood.forYou => s.homeMoodForYou,
    HomeMood.chill => s.homeMoodChill,
    HomeMood.focus => s.homeMoodFocus,
    HomeMood.night => s.homeMoodNight,
    HomeMood.podcasts => s.homeMoodPodcasts,
  };

  List<CatalogShelf> _visibleShelves(CatalogController catalog) {
    final mood = catalog.homeMood;
    if (mood == HomeMood.forYou) {
      return catalog.homePage.shelves;
    }
    final moodPage = catalog.pageForMood(mood);
    if (moodPage.shelves.isNotEmpty) {
      return moodPage.shelves;
    }
    if (mood == HomeMood.podcasts) {
      final filtered = catalog.homePage.shelves
          .where(
            (CatalogShelf shelf) => shelf.entries.any(
              (TrackItem e) =>
                  e.kind == CatalogItemKind.podcast ||
                  e.kind == CatalogItemKind.episode,
            ),
          )
          .toList(growable: false);
      if (filtered.isNotEmpty) {
        return filtered;
      }
    }
    if (catalog.isMoodLoading(mood)) {
      return const <CatalogShelf>[];
    }
    return catalog.homePage.shelves;
  }

  void _playSlide(MobileHomeHeroSlide slide, {required bool shuffle}) {
    final item = slide.item;
    if (item.isPlayable) {
      final pool = controller.catalog.forYouNow;
      final index = pool.indexWhere((TrackItem t) => t.id == item.id);
      actions.onPlayTracks(
        index >= 0 ? pool : <TrackItem>[item],
        index >= 0 ? index : 0,
        shuffle: shuffle,
      );
      return;
    }
    if (item.kind == CatalogItemKind.artist ||
        item.kind == CatalogItemKind.profile) {
      actions.onOpenArtist(item.id, item.title, item.cover);
      return;
    }
    actions.onPlayCollection(item.kind.wireValue, item.id, shuffle: shuffle);
  }

  bool _isTrackMajorityShelf(CatalogShelf shelf) {
    if (shelf.entries.isEmpty || shelf.entries.length > 10) {
      return false;
    }
    final playable = shelf.entries.where((TrackItem e) => e.isPlayable).length;
    return playable * 4 >= shelf.entries.length * 3;
  }

  Widget _sectionHeader(
    BuildContext context,
    String title, {
    String? actionLabel,
    VoidCallback? onAction,
    bool showChevron = false,
  }) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16.0, 0.0, 12.0, 10.0),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Row(
              children: <Widget>[
                Flexible(
                  child: Text(
                    sanitizeDisplayText(title),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.sectionTitle.copyWith(
                      color: scheme.onSurface,
                    ),
                  ),
                ),
                if (showChevron) ...<Widget>[
                  const SizedBox(width: 4.0),
                  SeaowIcon(
                    SeaowIcons.chevronRight,
                    size: 16.0,
                    color: scheme.onSurfaceVariant,
                  ),
                ],
              ],
            ),
          ),
          if (actionLabel != null && onAction != null)
            TextButton(onPressed: onAction, child: Text(actionLabel)),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final catalog = controller.catalog;
    final library = controller.library;
    final auth = controller.auth;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final hour = currentHourOverride ?? DateTime.now().hour;
    final greeting = strings.greetingForHour(hour, firstName: auth.firstName);
    final mood = catalog.homeMood;
    final moodPage = catalog.pageForMood(mood);
    final shelves = _visibleShelves(catalog);
    final slides = buildMobileHomeHeroSlides(
      shelves: shelves,
      forYouNow: mood == HomeMood.forYou ? catalog.forYouNow : moodPage.tracks,
      strings: strings,
      hour: hour,
    );
    final isMoodLoading =
        mood != HomeMood.forYou &&
        catalog.isMoodLoading(mood) &&
        shelves.isEmpty &&
        moodPage.tracks.isEmpty;
    final isInitialLoading =
        mood == HomeMood.forYou &&
        catalog.homeLoading &&
        shelves.isEmpty &&
        catalog.forYouNow.isEmpty &&
        library.likedTracks.isEmpty;

    final slivers = <Widget>[
      SliverToBoxAdapter(
        child: Padding(
          key: const ValueKey<String>('mobile_home_header'),
          padding: const EdgeInsets.fromLTRB(16.0, 12.0, 16.0, 14.0),
          child: Row(
            children: <Widget>[
              const SeaowEmblem(size: 38.0),
              const SizedBox(width: 12.0),
              Expanded(
                child: Text(
                  sanitizeDisplayText(greeting),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.screenTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
              ),
              const SizedBox(width: 12.0),
              MobileAccountAvatarButton(
                key: const ValueKey<String>('mobile_home_avatar_btn'),
                avatarUrl: auth.snapshot.avatarUrl,
                initials: auth.initials,
                tooltip: strings.settingsTitle,
                onTap: actions.onOpenSettings,
              ),
            ],
          ),
        ),
      ),
      SliverToBoxAdapter(
        child: Padding(
          padding: const EdgeInsets.only(bottom: 18.0),
          child: MobilePillStrip(
            key: const ValueKey<String>('mobile_home_mood_chips'),
            children: HomeMood.values
                .map(
                  (HomeMood m) => MobilePillChip(
                    key: ValueKey<String>('mobile_mood_${m.name}'),
                    label: _moodLabel(m, strings),
                    active: mood == m,
                    onTap: () {
                      unawaited(HapticFeedback.selectionClick());
                      unawaited(catalog.setHomeMood(m));
                    },
                  ),
                )
                .toList(growable: false),
          ),
        ),
      ),
    ];

    if (showIdleNoTrackHint) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16.0, 4.0, 16.0, 16.0),
            child: Container(
              width: double.infinity,
              padding: const EdgeInsets.all(16.0),
              decoration: BoxDecoration(
                color: scheme.surfaceContainer,
                borderRadius: SeaowShapes.lgRadius,
              ),
              child: Text(
                strings.playerNoTrack,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ),
          ),
        ),
      );
    } else if (isMoodLoading || isInitialLoading) {
      slivers.add(
        const SliverToBoxAdapter(child: SeaowSkeletonTrackList(itemCount: 6)),
      );
    } else if (catalog.homeError != null &&
        mood == HomeMood.forYou &&
        shelves.isEmpty &&
        catalog.forYouNow.isEmpty) {
      slivers.add(
        SliverToBoxAdapter(
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 24.0,
              vertical: 40.0,
            ),
            child: Column(
              children: <Widget>[
                Text(
                  sanitizeDisplayText(catalog.homeError!),
                  textAlign: TextAlign.center,
                  style: SeaowTypography.body.copyWith(color: scheme.error),
                ),
                const SizedBox(height: 14.0),
                FilledButton.tonal(
                  onPressed: () => unawaited(catalog.loadHome()),
                  child: Text(strings.aboutRetry),
                ),
              ],
            ),
          ),
        ),
      );
    } else {
      if (slides.isNotEmpty) {
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 24.0),
              child: MobileHomeHeroPager(
                slides: slides,
                strings: strings,
                bridge: controller.bridge,
                onTapSlide: (MobileHomeHeroSlide s) =>
                    actions.openCatalogItem(s.item, <TrackItem>[s.item]),
                onPlaySlide: _playSlide,
              ),
            ),
          ),
        );
      }

      if (shelves.isNotEmpty) {
        final first = shelves.first;
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 24.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  _sectionHeader(
                    context,
                    first.title.trim().isNotEmpty
                        ? first.title
                        : strings.homeRecentlyPlayed,
                    showChevron: true,
                  ),
                  SeaowMediaShelf(
                    spacing: 14.0,
                    padding: const EdgeInsets.symmetric(horizontal: 16.0),
                    children: first.entries
                        .take(12)
                        .map(
                          (TrackItem entry) => buildMobileMediaCard(
                            controller: controller,
                            actions: actions,
                            entry: entry,
                            siblings: first.entries,
                          ),
                        )
                        .toList(growable: false),
                  ),
                ],
              ),
            ),
          ),
        );
      }

      if (mood == HomeMood.forYou && catalog.forYouNow.isNotEmpty) {
        final quick = catalog.forYouNow.take(6).toList(growable: false);
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 24.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  _sectionHeader(
                    context,
                    strings.homeForYouNow,
                    actionLabel: strings.playAll,
                    onAction: () => actions.onPlayTracks(catalog.forYouNow, 0),
                  ),
                  ...List<Widget>.generate(
                    quick.length,
                    (int i) => buildMobileTrackRow(
                      controller: controller,
                      actions: actions,
                      track: quick[i],
                      queueTracks: quick,
                      index: i,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      } else if (mood != HomeMood.forYou &&
          shelves.isEmpty &&
          moodPage.tracks.isNotEmpty) {
        final moodTracks = moodPage.tracks.take(8).toList(growable: false);
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 24.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  _sectionHeader(
                    context,
                    _moodLabel(mood, strings),
                    actionLabel: strings.playAll,
                    onAction: () => actions.onPlayTracks(moodPage.tracks, 0),
                  ),
                  ...List<Widget>.generate(
                    moodTracks.length,
                    (int i) => buildMobileTrackRow(
                      controller: controller,
                      actions: actions,
                      track: moodTracks[i],
                      queueTracks: moodTracks,
                      index: i,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      }

      if (mood == HomeMood.forYou && library.likedTracks.isNotEmpty) {
        final liked = library.likedTracks.take(6).toList(growable: false);
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(bottom: 24.0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  _sectionHeader(
                    context,
                    strings.navLiked,
                    actionLabel: strings.commonViewAll,
                    onAction: () => actions.onOpenCollection(
                      'playlist',
                      'LM',
                      strings.navLiked,
                      '',
                      null,
                    ),
                  ),
                  ...List<Widget>.generate(
                    liked.length,
                    (int i) => buildMobileTrackRow(
                      controller: controller,
                      actions: actions,
                      track: liked[i],
                      queueTracks: liked,
                      index: i,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      }

      for (final shelf in shelves.skip(1)) {
        if (shelf.entries.isEmpty) {
          continue;
        }
        if (_isTrackMajorityShelf(shelf)) {
          final tracks = shelf.entries
              .where((TrackItem e) => e.isPlayable)
              .take(8)
              .toList(growable: false);
          if (tracks.isEmpty) {
            continue;
          }
          slivers.add(
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.only(bottom: 24.0),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    _sectionHeader(
                      context,
                      shelf.title.isNotEmpty
                          ? shelf.title
                          : strings.homeOnRotation,
                    ),
                    ...List<Widget>.generate(
                      tracks.length,
                      (int i) => buildMobileTrackRow(
                        controller: controller,
                        actions: actions,
                        track: tracks[i],
                        queueTracks: tracks,
                        index: i,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
        } else {
          slivers.add(
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.only(bottom: 24.0),
                child: SeaowMediaShelf(
                  title: shelf.title,
                  spacing: 14.0,
                  padding: const EdgeInsets.symmetric(horizontal: 16.0),
                  children: shelf.entries
                      .take(12)
                      .map(
                        (TrackItem entry) => buildMobileMediaCard(
                          controller: controller,
                          actions: actions,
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

      if (slides.isEmpty &&
          shelves.isEmpty &&
          (mood != HomeMood.forYou ||
              (catalog.forYouNow.isEmpty && library.likedTracks.isEmpty))) {
        slivers.add(
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: 24.0,
                vertical: 40.0,
              ),
              child: Text(
                strings.homeEmpty,
                textAlign: TextAlign.center,
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ),
          ),
        );
      }
    }

    slivers.add(
      SliverToBoxAdapter(child: SizedBox(height: bottomContentPadding)),
    );

    return SafeArea(
      bottom: false,
      child: RefreshIndicator(
        color: scheme.primary,
        onRefresh: () => Future.wait<void>(<Future<void>>[
          mood == HomeMood.forYou ? catalog.loadHome() : catalog.loadMood(mood),
          library.refreshAll(),
        ]),
        child: CustomScrollView(
          key: const ValueKey<String>('mobile_home_scroll'),
          scrollCacheExtent: const ScrollCacheExtent.pixels(900.0),
          physics: const AlwaysScrollableScrollPhysics(),
          slivers: slivers,
        ),
      ),
    );
  }
}
