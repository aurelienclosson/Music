import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Pure GPU `ClipRRect(28)` Hero spotlight pager for Desktop Home.
class DesktopHeroCard extends StatelessWidget {
  const DesktopHeroCard({
    super.key,
    required this.controller,
    required this.slides,
    required this.activeIndex,
    required this.isEvening,
    required this.onSelectSlide,
    required this.actions,
  });

  final AppController controller;
  final List<TrackItem> slides;
  final int activeIndex;
  final bool isEvening;
  final ValueChanged<int> onSelectSlide;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final hero = slides.isNotEmpty ? slides[activeIndex] : null;
    final kicker = isEvening ? strings.heroKickerTonight : strings.heroKickerNow;
    final title = hero != null
        ? resolveDesktopSafeTitle(hero, strings)
        : strings.homeForYouNow;
    final subtitle = hero != null
        ? sanitizeDisplayText(
            hero.subtitle.isNotEmpty ? hero.subtitle : hero.artist,
          )
        : '';

    return DecoratedBox(
      key: const ValueKey<String>('desktop_home_hero_card'),
      decoration: BoxDecoration(
        borderRadius: SeaowShapes.xlRadius,
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: isDark ? const Color(0x38000000) : const Color(0x14211A16),
            blurRadius: isDark ? 24.0 : 18.0,
            offset: Offset(0.0, isDark ? 8.0 : 5.0),
          ),
        ],
      ),
      child: ClipRRect(
        borderRadius: SeaowShapes.xlRadius,
        clipBehavior: Clip.antiAlias,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 304.0),
          child: Stack(
            children: <Widget>[
              Positioned.fill(
                child: SeaowArtwork(
                  coverUrl: hero?.cover,
                  bridge: controller.bridge,
                  targetPixels: SeaowArtwork.cardBucketPx,
                  borderRadius: 0.0,
                  fit: BoxFit.cover,
                  seedId: hero?.id ?? 'home_hero',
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
                          Color(0x18161210),
                          Color(0x8A161210),
                          Color(0xBD161210),
                          Color(0xD9161210),
                          Color(0xEB161210),
                        ],
                        stops: <double>[0.0, 0.28, 0.46, 0.72, 1.0],
                      ),
                    ),
                  ),
                ),
              ),
              ConstrainedBox(
                constraints: const BoxConstraints(
                  minWidth: double.infinity,
                  minHeight: 304.0,
                ),
                child: Padding(
                  padding: const EdgeInsets.all(28.0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: <Widget>[
                      Text(
                        kicker,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.sectionEyebrow.copyWith(
                          color: const Color(0xDDF4EAE2),
                        ),
                      ),
                      const SizedBox(height: 6.0),
                      MouseRegion(
                        cursor: hero != null
                            ? SystemMouseCursors.click
                            : SystemMouseCursors.basic,
                        child: GestureDetector(
                          onTap: hero == null
                              ? null
                              : () {
                                  actions.onOpenCollection(
                                    id: hero.id,
                                    kind: hero.kind.wireValue,
                                    seedTitle: desktopSafeSeedTitle(hero),
                                    seedSubtitle: hero.subtitle,
                                    seedCover: hero.cover,
                                  );
                                },
                          child: Text(
                            title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.heroTitle.copyWith(
                              fontSize: 32.0,
                              height: 1.12,
                              color: const Color(0xFFFFFFFF),
                            ),
                          ),
                        ),
                      ),
                      if (subtitle.isNotEmpty) ...<Widget>[
                        const SizedBox(height: 6.0),
                        Text(
                          subtitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.body.copyWith(
                            color: const Color(0xCCF4EAE2),
                          ),
                        ),
                      ],
                      const SizedBox(height: 18.0),
                      SizedBox(
                        width: double.infinity,
                        child: Wrap(
                          alignment: WrapAlignment.spaceBetween,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          spacing: 12.0,
                          runSpacing: 10.0,
                          children: <Widget>[
                            Row(
                              mainAxisSize: MainAxisSize.min,
                              children: <Widget>[
                                ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    minHeight: 44.0,
                                  ),
                                  child: FilledButton(
                                    onPressed: hero == null
                                        ? null
                                        : () => actions.onPlayCollection(hero),
                                    style: FilledButton.styleFrom(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 22.0,
                                        vertical: 10.0,
                                      ),
                                      shape: SeaowShapes.pillShape,
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: <Widget>[
                                        SeaowIcon(
                                          SeaowIcons.play,
                                          size: 18.0,
                                          color: scheme.onPrimary,
                                          applyOpticalPlayOffset: true,
                                        ),
                                        const SizedBox(width: 8.0),
                                        Flexible(
                                          child: Text(
                                            strings.heroListenCta,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: SeaowTypography.pillButton
                                                .copyWith(
                                                  color: scheme.onPrimary,
                                                ),
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 10.0),
                                Material(
                                  color: const Color(0x52161210),
                                  shape: SeaowShapes.circleShape,
                                  clipBehavior: Clip.antiAlias,
                                  child: InkWell(
                                    onTap: hero == null
                                        ? null
                                        : () => actions.onPlayCollection(
                                            hero,
                                            shuffle: true,
                                          ),
                                    customBorder: SeaowShapes.circleShape,
                                    child: const SizedBox(
                                      width: 44.0,
                                      height: 44.0,
                                      child: Center(
                                        child: SeaowIcon(
                                          SeaowIcons.shuffle,
                                          size: 18.0,
                                          color: Color(0xFFF4EAE2),
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ],
                            ),
                            if (slides.length > 1)
                              Row(
                                mainAxisSize: MainAxisSize.min,
                                children: <Widget>[
                                  for (var i = 0; i < slides.length; i++)
                                    Padding(
                                      padding: const EdgeInsets.only(left: 6.0),
                                      child: MouseRegion(
                                        cursor: SystemMouseCursors.click,
                                        child: GestureDetector(
                                          onTap: () => onSelectSlide(i),
                                          child: AnimatedContainer(
                                            duration: const Duration(
                                              milliseconds: 180,
                                            ),
                                            width: i == activeIndex
                                                ? 20.0
                                                : 6.0,
                                            height: 6.0,
                                            decoration: BoxDecoration(
                                              color: i == activeIndex
                                                  ? const Color(0xFFFFFFFF)
                                                  : const Color(0x66FFFFFF),
                                              borderRadius:
                                                  SeaowShapes.fullRadius,
                                            ),
                                          ),
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Right-hand `En rotation` track list column on Desktop Home.
class DesktopOnRotationColumn extends StatelessWidget {
  const DesktopOnRotationColumn({
    super.key,
    required this.controller,
    required this.tracks,
    required this.compact,
    required this.actions,
  });

  final AppController controller;
  final List<TrackItem> tracks;
  final bool compact;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final player = controller.player;
    final currentId = player.currentTrack?.id;

    return Column(
      key: const ValueKey<String>('desktop_home_rotation'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Row(
          children: <Widget>[
            Expanded(
              child: Text(
                strings.homeOnRotation,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.sectionTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
            ),
            TextButton(
              onPressed: () {
                actions.onNavigateSection(DesktopSection.liked);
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
        if (tracks.isEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 20.0),
            child: Text(
              strings.homeEmpty,
              style: SeaowTypography.body.copyWith(
                color: scheme.onSurfaceVariant,
              ),
            ),
          )
        else
          for (var i = 0; i < tracks.length; i++) ...<Widget>[
            Builder(
              builder: (BuildContext rowContext) {
                final track = tracks[i];
                final isCurrent = currentId != null && currentId == track.id;
                return SeaowTrackRow(
                  track: track,
                  mode: SeaowTrackRowMode.desktopCompact,
                  isCurrent: isCurrent,
                  isPlaying: isCurrent && player.state.playing,
                  isLiked:
                      track.isLiked || controller.library.isLiked(track.id),
                  isOffline:
                      track.isOffline ||
                      controller.library.isDownloaded(track.id),
                  showAlbumInline: false,
                  compactDensity: compact,
                  bridge: controller.bridge,
                  strings: strings,
                  onTap: () {
                    unawaited(
                      player.loadQueue(tracks, startIndex: i, autoPlay: true),
                    );
                  },
                  onToggleLike: () {
                    unawaited(controller.library.toggleLike(track));
                  },
                  onAddToPlaylist: () => actions.onOpenPlaylistPicker(track),
                  onOpenOverflow: () {
                    final box = rowContext.findRenderObject() as RenderBox?;
                    final pos = box != null
                        ? box.localToGlobal(
                            Offset(box.size.width - 24.0, box.size.height),
                          )
                        : const Offset(1100.0, 260.0);
                    actions.onOpenTrackMenu(track, pos);
                  },
                );
              },
            ),
            if (i + 1 < tracks.length) const SizedBox(height: 4.0),
          ],
      ],
    );
  }
}
