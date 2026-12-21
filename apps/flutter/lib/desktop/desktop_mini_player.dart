import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../state/app_controller.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_nav_models.dart';

/// Compact `372×128` Desktop Mini-Player filling 100% of its native window
/// bounds with borderless tonal surface, draggable metadata region, always-on-
/// top pin toggle, interactive wavy scrubber, and live ticking timer.
class DesktopMiniPlayer extends StatelessWidget {
  const DesktopMiniPlayer({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller,
        controller.player,
        controller.library,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final player = controller.player;
        final state = player.state;
        final track = state.currentTrack;
        final pinned = controller.miniAlwaysOnTop;
        final isLiked =
            track != null &&
            (track.isLiked || controller.library.isLiked(track.id));
        final timerLabel =
            '${formatDurationSeconds(state.positionSeconds)} / ${formatDurationSeconds(state.durationSeconds)}';

        return SizedBox.expand(
          key: const ValueKey<String>('desktop_mini_player_root'),
          child: Material(
            color: ext.desktopDockBg,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12.0, 10.0, 12.0, 10.0),
              child: Column(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: <Widget>[
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      Expanded(
                        child: GestureDetector(
                          behavior: HitTestBehavior.opaque,
                          onPanStart: (_) {
                            unawaited(
                              controller.desktopWindow?.startDrag() ??
                                  Future<void>.value(),
                            );
                          },
                          child: Row(
                            children: <Widget>[
                              SeaowArtwork(
                                coverUrl: track?.cover,
                                bridge: controller.bridge,
                                size: 52.0,
                                borderRadius: SeaowShapes.md,
                                seedId: track?.id ?? 'mini_cover',
                              ),
                              const SizedBox(width: 10.0),
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  mainAxisSize: MainAxisSize.min,
                                  children: <Widget>[
                                    Text(
                                      track != null
                                          ? sanitizeDisplayText(track.title)
                                          : strings.playerNoTrack,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: SeaowTypography.trackTitle
                                          .copyWith(
                                            fontSize: 13.5,
                                            color: scheme.onSurface,
                                          ),
                                    ),
                                    if (track != null &&
                                        track.artist.isNotEmpty) ...<Widget>[
                                      const SizedBox(height: 2.0),
                                      Text(
                                        sanitizeDisplayText(track.artist),
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: SeaowTypography.trackSubtitle
                                            .copyWith(
                                              fontSize: 12.0,
                                              color: scheme.onSurfaceVariant,
                                            ),
                                      ),
                                    ],
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      const SizedBox(width: 4.0),
                      _MiniIconButton(
                        tooltip: isLiked
                            ? strings.menuRemoveLiked
                            : strings.menuAddLiked,
                        glyph: isLiked
                            ? SeaowIcons.heartFilled
                            : SeaowIcons.heartOutline,
                        color: isLiked
                            ? scheme.primary
                            : scheme.onSurfaceVariant,
                        onPressed: track == null
                            ? null
                            : () {
                                unawaited(controller.library.toggleLike(track));
                              },
                      ),
                      const SizedBox(width: 2.0),
                      _MiniIconButton(
                        key: const ValueKey<String>('desktop_mini_pin_btn'),
                        tooltip: DesktopTooltips.pinWindow(
                          strings,
                          pinned: pinned,
                        ),
                        glyph: SeaowIcons.pin,
                        active: pinned,
                        onPressed: () {
                          unawaited(controller.setMiniAlwaysOnTop(!pinned));
                        },
                      ),
                      const SizedBox(width: 2.0),
                      _MiniIconButton(
                        key: const ValueKey<String>('desktop_mini_restore_btn'),
                        tooltip: DesktopTooltips.restoreWindow(strings),
                        glyph: SeaowIcons.expand,
                        onPressed: () {
                          unawaited(controller.toggleMiniMode(enabled: false));
                        },
                      ),
                    ],
                  ),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      _MiniIconButton(
                        tooltip: DesktopTooltips.previous(strings),
                        glyph: SeaowIcons.skipPrevious,
                        size: 26.0,
                        iconSize: 15.0,
                        onPressed: track == null
                            ? null
                            : () {
                                unawaited(player.skipPrevious());
                              },
                      ),
                      const SizedBox(width: 4.0),
                      SeaowPlayFab(
                        size: 32.0,
                        playing: state.playing,
                        buffering: state.buffering,
                        enabled: track != null,
                        tooltip: state.playing
                            ? DesktopTooltips.pause(strings)
                            : DesktopTooltips.play(strings),
                        onPressed: track == null
                            ? null
                            : () {
                                unawaited(player.togglePlayPause());
                              },
                      ),
                      const SizedBox(width: 4.0),
                      _MiniIconButton(
                        tooltip: DesktopTooltips.next(strings),
                        glyph: SeaowIcons.skipNext,
                        size: 26.0,
                        iconSize: 15.0,
                        onPressed: track == null
                            ? null
                            : () {
                                unawaited(player.skipNext());
                              },
                      ),
                      const SizedBox(width: 10.0),
                      Expanded(
                        child: PixelWaveScrubber(
                          positionSeconds: state.positionSeconds,
                          durationSeconds: state.durationSeconds,
                          playing: state.playing,
                          buffering: state.buffering,
                          mini: true,
                          interactiveInMini: true,
                          showTimestamps: false,
                          height: 14.0,
                          onSeek: track == null
                              ? null
                              : (double seconds) {
                                  unawaited(player.seek(seconds));
                                },
                        ),
                      ),
                      const SizedBox(width: 10.0),
                      Text(
                        timerLabel,
                        key: const ValueKey<String>(
                          'desktop_mini_elapsed_label',
                        ),
                        style: SeaowTypography.timestamp.copyWith(
                          fontSize: 11.0,
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

class _MiniIconButton extends StatelessWidget {
  const _MiniIconButton({
    super.key,
    required this.tooltip,
    required this.glyph,
    required this.onPressed,
    this.active = false,
    this.color,
    this.size = 28.0,
    this.iconSize = 15.0,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final VoidCallback? onPressed;
  final bool active;
  final Color? color;
  final double size;
  final double iconSize;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fg =
        color ??
        (active ? scheme.onSecondaryContainer : scheme.onSurfaceVariant);

    return Tooltip(
      message: tooltip,
      child: Material(
        color: active ? scheme.secondaryContainer : Colors.transparent,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onPressed,
          customBorder: SeaowShapes.circleShape,
          child: SizedBox(
            width: size,
            height: size,
            child: Center(
              child: SeaowIcon(
                glyph,
                size: iconSize,
                color: onPressed != null ? fg : fg.withValues(alpha: 0.35),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
