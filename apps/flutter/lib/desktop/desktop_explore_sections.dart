import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Responsive Explore header with typographic section tabs that stack cleanly
/// into a wrapped row on narrow viewports or scaled text settings.
class DesktopExploreHeaderBar extends StatelessWidget {
  const DesktopExploreHeaderBar({
    super.key,
    required this.title,
    required this.tabs,
    required this.activeSection,
    required this.contentWidth,
    required this.textScale,
    required this.onSelectTab,
  });

  final String title;
  final List<(ExploreSection, String)> tabs;
  final ExploreSection activeSection;
  final double contentWidth;
  final double textScale;
  final ValueChanged<ExploreSection> onSelectTab;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final titleWidget = Text(
      title,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: SeaowTypography.heroTitle.copyWith(color: scheme.onSurface),
    );

    Widget buildTabItem((ExploreSection, String) tab, {required bool leftPad}) {
      final selected = tab.$1 == activeSection;
      final item = MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(
          onTap: () => onSelectTab(tab.$1),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Text(
                tab.$2,
                style: SeaowTypography.trackSubtitle.copyWith(
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                  color: selected ? scheme.onSurface : scheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(height: 4.0),
              Container(
                width: 5.0,
                height: 5.0,
                decoration: BoxDecoration(
                  color: selected ? scheme.primary : Colors.transparent,
                  shape: BoxShape.circle,
                ),
              ),
            ],
          ),
        ),
      );
      if (!leftPad) {
        return item;
      }
      return Padding(padding: const EdgeInsets.only(left: 18.0), child: item);
    }

    if (contentWidth >= 660.0 * textScale) {
      return Row(
        children: <Widget>[
          Expanded(child: titleWidget),
          const SizedBox(width: 16.0),
          Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              for (final tab in tabs) buildTabItem(tab, leftPad: true),
            ],
          ),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        titleWidget,
        const SizedBox(height: 10.0),
        Wrap(
          spacing: 18.0,
          runSpacing: 8.0,
          children: <Widget>[
            for (final tab in tabs) buildTabItem(tab, leftPad: false),
          ],
        ),
      ],
    );
  }
}

/// Wide `24px` rounded Explore category banner with intrinsic minimum height so
/// text scaling never triggers vertical overflow.
class DesktopExploreBannerCard extends StatelessWidget {
  const DesktopExploreBannerCard({
    super.key,
    required this.title,
    required this.subtitle,
    required this.coverUrl,
    required this.seedId,
    required this.controller,
    required this.onTap,
    this.minHeight = 176.0,
  });

  final String title;
  final String subtitle;
  final String? coverUrl;
  final String seedId;
  final AppController controller;
  final VoidCallback onTap;
  final double minHeight;

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(24.0),
      clipBehavior: Clip.antiAlias,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: minHeight),
            child: Stack(
              children: <Widget>[
                Positioned.fill(
                  child: SeaowArtwork(
                    coverUrl: coverUrl,
                    bridge: controller.bridge,
                    borderRadius: 0.0,
                    fit: BoxFit.cover,
                    seedId: seedId,
                  ),
                ),
                const Positioned.fill(
                  child: IgnorePointer(
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.topCenter,
                          end: Alignment.bottomCenter,
                          colors: <Color>[
                            Color(0x14161210),
                            Color(0x5A161210),
                            Color(0xCC161210),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
                ConstrainedBox(
                  constraints: BoxConstraints(
                    minWidth: double.infinity,
                    minHeight: minHeight,
                  ),
                  child: Align(
                    alignment: Alignment.bottomCenter,
                    child: Padding(
                      padding: const EdgeInsets.all(20.0),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.end,
                        children: <Widget>[
                          Expanded(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  title,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.screenTitle.copyWith(
                                    color: const Color(0xFFFFFFFF),
                                  ),
                                ),
                                const SizedBox(height: 4.0),
                                Text(
                                  subtitle,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.trackSubtitle.copyWith(
                                    color: const Color(0xCCF4EAE2),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 10.0),
                          Container(
                            width: 34.0,
                            height: 34.0,
                            decoration: const BoxDecoration(
                              color: Color(0x66161210),
                              shape: BoxShape.circle,
                            ),
                            alignment: Alignment.center,
                            child: const SeaowIcon(
                              SeaowIcons.chevronRight,
                              size: 16.0,
                              color: Color(0xFFFFFFFF),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Compact podcast tile in Explore Featured with universal raw-ID protection.
class DesktopPodcastCompactTile extends StatelessWidget {
  const DesktopPodcastCompactTile({
    super.key,
    required this.item,
    required this.controller,
    required this.onTap,
  });

  final TrackItem item;
  final AppController controller;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final safeTitle = resolveDesktopSafeTitle(item, controller.strings);
    return Material(
      color: Colors.transparent,
      borderRadius: SeaowShapes.mdRadius,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        borderRadius: SeaowShapes.mdRadius,
        child: Padding(
          padding: const EdgeInsets.all(6.0),
          child: Row(
            children: <Widget>[
              SeaowArtwork(
                coverUrl: item.cover,
                bridge: controller.bridge,
                size: 54.0,
                borderRadius: SeaowShapes.md,
                seedId: item.id,
              ),
              const SizedBox(width: 12.0),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Text(
                      safeTitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.trackTitle.copyWith(
                        fontSize: 14.0,
                        color: scheme.onSurface,
                      ),
                    ),
                    const SizedBox(height: 2.0),
                    Text(
                      sanitizeDisplayText(item.subtitle),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        fontSize: 12.0,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Numbered `1..5` Trending Charts column for Desktop Explore Featured.
class DesktopExploreTrendingChartsColumn extends StatelessWidget {
  const DesktopExploreTrendingChartsColumn({
    super.key,
    required this.controller,
    required this.chartTracks,
    required this.compact,
    required this.actions,
  });

  final AppController controller;
  final List<TrackItem> chartTracks;
  final bool compact;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final catalog = controller.catalog;
    final library = controller.library;
    final player = controller.player;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Row(
          children: <Widget>[
            Expanded(
              child: Text(
                strings.exploreTrendingCharts,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
            ),
            TextButton(
              onPressed: () {
                unawaited(catalog.loadExplore(ExploreSection.charts));
              },
              child: Text(
                strings.commonViewAll,
                style: SeaowTypography.trackSubtitle.copyWith(
                  color: scheme.primary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 8.0),
        for (var i = 0; i < chartTracks.length; i++) ...<Widget>[
          Builder(
            builder: (BuildContext rowContext) {
              final track = chartTracks[i];
              final isCurrent = player.currentTrack?.id == track.id;
              return SeaowTrackRow(
                track: track,
                mode: SeaowTrackRowMode.desktopCompact,
                rankNumber: i + 1,
                isCurrent: isCurrent,
                isPlaying: isCurrent && player.state.playing,
                isLiked: track.isLiked || library.isLiked(track.id),
                isOffline: track.isOffline || library.isDownloaded(track.id),
                showAlbumInline: false,
                compactDensity: compact,
                bridge: controller.bridge,
                strings: strings,
                onTap: () {
                  unawaited(
                    player.loadQueue(chartTracks, startIndex: i, autoPlay: true),
                  );
                },
                onToggleLike: () {
                  unawaited(library.toggleLike(track));
                },
                onAddToPlaylist: () => actions.onOpenPlaylistPicker(track),
                onOpenOverflow: () {
                  final box = rowContext.findRenderObject() as RenderBox?;
                  final pos = box != null
                      ? box.localToGlobal(
                          Offset(box.size.width - 24.0, box.size.height),
                        )
                      : const Offset(1100.0, 420.0);
                  actions.onOpenTrackMenu(track, pos);
                },
              );
            },
          ),
          const SizedBox(height: 4.0),
        ],
      ],
    );
  }
}
