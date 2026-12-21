import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../state/player_controller.dart';
import '../theme/contrast_scrim.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/adaptive_contrast_scrim.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_sheet_chrome.dart';

/// Plane 0: Blurred artwork layer + 4-zone radial ambient aura settling cleanly
/// into the Espresso/Crema lower control stage.
class MobileNowPlayingAmbientBackdrop extends StatelessWidget {
  const MobileNowPlayingAmbientBackdrop({
    super.key,
    required this.controller,
    required this.track,
    required this.coverTint,
    required this.stagePalette,
    required this.isDark,
  });

  final AppController controller;
  final TrackItem track;
  final Color coverTint;
  final AdaptiveStagePalette stagePalette;
  final bool isDark;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final blendedGlow = mixColor(coverTint, scheme.primary, 0.22);

    return IgnorePointer(
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          ColoredBox(color: scheme.surface),
          ClipRect(
            child: ImageFiltered(
              imageFilter: ui.ImageFilter.blur(sigmaX: 52.0, sigmaY: 52.0),
              child: Opacity(
                opacity: isDark ? 0.22 : 0.12,
                child: SeaowArtwork(
                  coverUrl: track.cover,
                  bridge: controller.bridge,
                  borderRadius: 0.0,
                  seedId: track.id,
                  hue: track.hue.toDouble(),
                  showFallbackGlyph: false,
                ),
              ),
            ),
          ),
          CustomPaint(
            painter: _FourZoneAmbientAuraPainter(
              glowColor: blendedGlow,
              surfaceColor: scheme.surface,
              accentColor: scheme.primary,
              isDark: isDark,
              scrimBoost: stagePalette.scrimAlpha,
            ),
          ),
        ],
      ),
    );
  }
}

/// Plane 1: Edge-to-edge top 62% cover stage with swipe-to-skip translation,
/// WCAG AA [AdaptiveContrastScrim], and seamless bottom dissolve.
class MobileNowPlayingCoverStage extends StatelessWidget {
  const MobileNowPlayingCoverStage({
    super.key,
    required this.controller,
    required this.track,
    required this.coverTint,
    required this.isDark,
    required this.dragOffsetX,
    required this.onHorizontalDragUpdate,
    required this.onHorizontalDragEnd,
    required this.onHorizontalDragCancel,
  });

  final AppController controller;
  final TrackItem track;
  final Color coverTint;
  final bool isDark;
  final double dragOffsetX;
  final GestureDragUpdateCallback onHorizontalDragUpdate;
  final GestureDragEndCallback onHorizontalDragEnd;
  final VoidCallback onHorizontalDragCancel;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final swipeOpacity = (1.0 - dragOffsetX.abs() / 820.0).clamp(0.52, 1.0);

    return GestureDetector(
      key: const ValueKey<String>('mobile_np_cover_stage'),
      dragStartBehavior: DragStartBehavior.down,
      behavior: HitTestBehavior.translucent,
      onHorizontalDragUpdate: onHorizontalDragUpdate,
      onHorizontalDragEnd: onHorizontalDragEnd,
      onHorizontalDragCancel: onHorizontalDragCancel,
      child: Transform.translate(
        offset: Offset(dragOffsetX * 0.42, 0.0),
        child: Opacity(
          opacity: swipeOpacity,
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              AdaptiveContrastScrim(
                dissolve: ScrimDissolveDirection.bottom,
                includeTopVeil: true,
                bottomLocalizedOnly: true,
                backdropColor: Colors.transparent,
                coverSampleColor: coverTint,
                foregroundTextColor: scheme.onSurface,
                background: SeaowArtwork(
                  coverUrl: track.cover,
                  bridge: controller.bridge,
                  borderRadius: 0.0,
                  fit: BoxFit.cover,
                  seedId: track.id,
                  hue: track.hue.toDouble(),
                  semanticLabel: sanitizeDisplayText(track.title),
                ),
              ),
              IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      begin: Alignment.topCenter,
                      end: Alignment.bottomCenter,
                      stops: isDark
                          ? const <double>[0.0, 0.46, 0.68, 0.86, 1.0]
                          : const <double>[0.0, 0.40, 0.62, 0.82, 1.0],
                      colors: <Color>[
                        Colors.transparent,
                        Colors.transparent,
                        scheme.surface.withValues(alpha: isDark ? 0.42 : 0.48),
                        scheme.surface.withValues(alpha: isDark ? 0.84 : 0.88),
                        scheme.surface,
                      ],
                    ),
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

/// Plane 2: Floating top bar with 40dp frosted collapse, conditional
/// `Titre | Clip` capsule (STRICTLY when `hasVideoClip == true`), download
/// toggle, and `···` overflow trigger.
class MobileNowPlayingTopBar extends StatelessWidget {
  const MobileNowPlayingTopBar({
    super.key,
    required this.controller,
    required this.track,
    required this.playerState,
    required this.isDownloaded,
    required this.isDownloading,
    required this.overLightArtwork,
    required this.onCollapse,
    required this.onOpenOverflow,
  });

  final AppController controller;
  final TrackItem track;
  final PlayerStateSnapshot playerState;
  final bool isDownloaded;
  final bool isDownloading;
  final bool overLightArtwork;
  final VoidCallback onCollapse;
  final VoidCallback onOpenOverflow;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final strings = controller.strings;
    final downloadTooltip = isDownloading
        ? strings.menuDownloading
        : (isDownloaded ? strings.menuRemoveDownload : strings.menuDownload);

    return SafeArea(
      bottom: false,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12.0, vertical: 6.0),
        child: SizedBox(
          height: 48.0,
          child: LayoutBuilder(
            builder: (BuildContext context, BoxConstraints constraints) {
              final balanceLeft = constraints.maxWidth >= 340.0;
              return Row(
                children: <Widget>[
                  MobileFrostedCircleButton(
                    buttonKey: const ValueKey<String>('mobile_np_collapse_btn'),
                    tooltip: MobileTooltips.collapse(strings),
                    overLightArtwork: overLightArtwork,
                    onPressed: onCollapse,
                    child: SeaowIcon(
                      SeaowIcons.chevronDown,
                      size: 20.0,
                      color: scheme.onSurface,
                    ),
                  ),
                  if (balanceLeft) const SizedBox(width: 48.0),
                  const SizedBox(width: 8.0),
              Expanded(
                child: Center(
                  child: playerState.hasVideoClip
                      ? FittedBox(
                          fit: BoxFit.scaleDown,
                          child: _TrackClipTogglePill(
                            clipActive: playerState.videoClipModeActive,
                            trackLabel: strings.clipModeTrack,
                            clipLabel: strings.clipModeVideo,
                            isDark: isDark,
                            overLightArtwork: overLightArtwork,
                            onSelectClip: (bool clip) {
                              unawaited(
                                controller.player.setVideoClipMode(clip),
                              );
                            },
                          ),
                        )
                      : const SizedBox.shrink(),
                ),
              ),
              const SizedBox(width: 8.0),
              Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  MobileFrostedCircleButton(
                    buttonKey: const ValueKey<String>(
                      'mobile_np_download_btn',
                    ),
                    tooltip: downloadTooltip,
                    overLightArtwork: overLightArtwork,
                    onPressed: isDownloading
                        ? null
                        : () {
                            if (isDownloaded) {
                              unawaited(
                                controller.library.removeOfflineTrack(
                                  track.id,
                                ),
                              );
                            } else {
                              unawaited(
                                controller.library.downloadTrack(track),
                              );
                            }
                          },
                    child: isDownloading
                        ? SizedBox(
                            width: 16.0,
                            height: 16.0,
                            child: CircularProgressIndicator(
                              strokeWidth: 2.0,
                              color: scheme.primary,
                            ),
                          )
                        : SeaowIcon(
                            isDownloaded
                                ? SeaowIcons.downloadDone
                                : SeaowIcons.download,
                            size: 18.0,
                            color: isDownloaded ? null : scheme.onSurface,
                          ),
                  ),
                  const SizedBox(width: 8.0),
                  MobileFrostedCircleButton(
                    buttonKey: const ValueKey<String>(
                      'mobile_np_overflow_btn',
                    ),
                    tooltip: MobileTooltips.moreOptions(strings),
                    overLightArtwork: overLightArtwork,
                    onPressed: onOpenOverflow,
                    child: SeaowIcon(
                      SeaowIcons.moreHoriz,
                      size: 18.0,
                      color: scheme.onSurface,
                    ),
                  ),
                ],
              ),
            ],
          );
            },
          ),
        ),
      ),
    );
  }
}

class _TrackClipTogglePill extends StatelessWidget {
  const _TrackClipTogglePill({
    required this.clipActive,
    required this.trackLabel,
    required this.clipLabel,
    required this.isDark,
    required this.overLightArtwork,
    required this.onSelectClip,
  });

  final bool clipActive;
  final String trackLabel;
  final String clipLabel;
  final bool isDark;
  final bool overLightArtwork;
  final ValueChanged<bool> onSelectClip;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final plateColor = isDark
        ? (overLightArtwork ? const Color(0xBD161210) : const Color(0xA61D1815))
        : const Color(0xD9FFF8F4);
    final rimColor = isDark
        ? Colors.white.withValues(alpha: 0.18)
        : const Color(0x26211A16);
    final activeBg = isDark
        ? scheme.secondaryContainer.withValues(alpha: 0.88)
        : scheme.surfaceContainerLowest;

    Widget buildHalf({
      required Key key,
      required String label,
      required bool active,
      required VoidCallback onTap,
    }) {
      return Material(
        color: active ? activeBg : Colors.transparent,
        shape: SeaowShapes.pillShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: key,
          customBorder: SeaowShapes.pillShape,
          onTap: onTap,
          child: Container(
            constraints: const BoxConstraints(minHeight: 36.0),
            padding: const EdgeInsets.symmetric(horizontal: 14.0),
            alignment: Alignment.center,
            child: Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: SeaowTypography.trackTitle.copyWith(
                fontSize: 12.5,
                fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                color: active
                    ? (isDark
                          ? scheme.onSecondaryContainer
                          : scheme.onSurface)
                    : scheme.onSurfaceVariant,
              ),
            ),
          ),
        ),
      );
    }

    return Container(
      key: const ValueKey<String>('mobile_np_clip_toggle'),
      height: 40.0,
      padding: const EdgeInsets.all(2.0),
      decoration: BoxDecoration(
        color: plateColor,
        borderRadius: SeaowShapes.fullRadius,
        border: Border.all(color: rimColor, width: 1.0),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          buildHalf(
            key: const ValueKey<String>('mobile_np_mode_track'),
            label: trackLabel,
            active: !clipActive,
            onTap: () => onSelectClip(false),
          ),
          buildHalf(
            key: const ValueKey<String>('mobile_np_mode_clip'),
            label: clipLabel,
            active: clipActive,
            onTap: () => onSelectClip(true),
          ),
        ],
      ),
    );
  }
}

class _FourZoneAmbientAuraPainter extends CustomPainter {
  const _FourZoneAmbientAuraPainter({
    required this.glowColor,
    required this.surfaceColor,
    required this.accentColor,
    required this.isDark,
    required this.scrimBoost,
  });

  final Color glowColor;
  final Color surfaceColor;
  final Color accentColor;
  final bool isDark;
  final double scrimBoost;

  @override
  void paint(Canvas canvas, Size size) {
    final w = math.max(1.0, size.width);
    final h = math.max(1.0, size.height);
    final rect = Offset.zero & size;

    void paintGlow(Offset center, double radius, Color color, double alpha) {
      final paint = Paint()
        ..shader = RadialGradient(
          colors: <Color>[
            color.withValues(alpha: alpha),
            color.withValues(alpha: 0.0),
          ],
        ).createShader(Rect.fromCircle(center: center, radius: radius));
      canvas.drawRect(rect, paint);
    }

    paintGlow(
      Offset(w * 0.16, h * 0.14),
      w * 0.95,
      glowColor,
      isDark ? 0.22 : 0.12,
    );
    paintGlow(
      Offset(w * 0.86, h * 0.24),
      w * 0.90,
      accentColor,
      isDark ? 0.14 : 0.09,
    );
    paintGlow(
      Offset(w * 0.50, h * 0.48),
      w * 0.92,
      glowColor,
      isDark ? 0.16 : 0.10,
    );

    final topAlpha = (isDark ? 0.14 : 0.12) + (scrimBoost * 0.08);
    final settlePaint = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        stops: const <double>[0.0, 0.38, 0.60, 1.0],
        colors: <Color>[
          surfaceColor.withValues(alpha: topAlpha.clamp(0.0, 0.35)),
          surfaceColor.withValues(alpha: 0.52),
          surfaceColor,
          surfaceColor,
        ],
      ).createShader(rect);
    canvas.drawRect(rect, settlePaint);
  }

  @override
  bool shouldRepaint(covariant _FourZoneAmbientAuraPainter oldDelegate) {
    return oldDelegate.glowColor != glowColor ||
        oldDelegate.surfaceColor != surfaceColor ||
        oldDelegate.accentColor != accentColor ||
        oldDelegate.isDark != isDark ||
        oldDelegate.scrimBoost != scrimBoost;
  }
}

/// Centered active output pill tapping through to [MobileDevicesSheet].
class MobileNowPlayingOutputPill extends StatelessWidget {
  const MobileNowPlayingOutputPill({
    super.key,
    required this.prefix,
    required this.outputLabel,
    required this.outputGlyph,
    required this.isRemote,
    required this.onTap,
  });

  final String prefix;
  final String outputLabel;
  final SeaowIconGlyph outputGlyph;
  final bool isRemote;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Center(
      child: InkWell(
        key: const ValueKey<String>('mobile_np_output_pill'),
        borderRadius: SeaowShapes.fullRadius,
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: SeaowTypography.minTouchTarget,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 12.0,
              vertical: 6.0,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                SeaowIcon(outputGlyph, size: 15.0, color: scheme.primary),
                const SizedBox(width: 6.0),
                Flexible(
                  child: Text.rich(
                    TextSpan(
                      children: <InlineSpan>[
                        TextSpan(
                          text: '$prefix ',
                          style: SeaowTypography.timestamp.copyWith(
                            fontSize: 12.0,
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                        TextSpan(
                          text: outputLabel,
                          style: SeaowTypography.timestamp.copyWith(
                            fontSize: 12.0,
                            fontWeight: FontWeight.w600,
                            color: isRemote ? scheme.primary : scheme.onSurface,
                          ),
                        ),
                      ],
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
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

/// Primary Now Playing transport row with Repeat, Previous, 64dp 100% round
/// [SeaowPlayFab], Next, and Shuffle controls.
class MobileNowPlayingTransportRow extends StatelessWidget {
  const MobileNowPlayingTransportRow({
    super.key,
    required this.controller,
    required this.playerState,
  });

  final AppController controller;
  final PlayerStateSnapshot playerState;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4.0),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: <Widget>[
          IconButton(
            key: const ValueKey<String>('mobile_np_repeat_btn'),
            tooltip: MobileTooltips.repeat(strings),
            onPressed: () => unawaited(controller.player.cycleRepeatMode()),
            style: IconButton.styleFrom(
              minimumSize: const Size.square(44.0),
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              playerState.repeatMode == RepeatMode.one
                  ? SeaowIcons.repeatOne
                  : SeaowIcons.repeat,
              size: 20.0,
              color: playerState.repeatMode != RepeatMode.off
                  ? scheme.primary
                  : scheme.onSurfaceVariant,
            ),
          ),
          IconButton(
            key: const ValueKey<String>('mobile_np_prev_btn'),
            tooltip: MobileTooltips.previous(strings),
            onPressed: () => unawaited(controller.player.skipPrevious()),
            style: IconButton.styleFrom(
              minimumSize: const Size.square(48.0),
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              SeaowIcons.skipPrevious,
              size: 24.0,
              color: scheme.onSurface,
            ),
          ),
          SeaowPlayFab(
            key: const ValueKey<String>('mobile_np_play_fab'),
            size: 64.0,
            playing: playerState.playing,
            buffering: playerState.buffering,
            tooltip: playerState.playing
                ? MobileTooltips.pause(strings)
                : MobileTooltips.play(strings),
            onPressed: () => unawaited(controller.player.togglePlayPause()),
          ),
          IconButton(
            key: const ValueKey<String>('mobile_np_next_btn'),
            tooltip: MobileTooltips.next(strings),
            onPressed: () => unawaited(controller.player.skipNext()),
            style: IconButton.styleFrom(
              minimumSize: const Size.square(48.0),
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              SeaowIcons.skipNext,
              size: 24.0,
              color: scheme.onSurface,
            ),
          ),
          IconButton(
            key: const ValueKey<String>('mobile_np_shuffle_btn'),
            tooltip: MobileTooltips.shuffle(strings),
            onPressed: () => unawaited(controller.player.toggleShuffle()),
            style: IconButton.styleFrom(
              minimumSize: const Size.square(44.0),
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            icon: SeaowIcon(
              SeaowIcons.shuffle,
              size: 20.0,
              color: playerState.shuffleMode != ShuffleMode.off
                  ? scheme.primary
                  : scheme.onSurfaceVariant,
            ),
          ),
        ],
      ),
    );
  }
}

