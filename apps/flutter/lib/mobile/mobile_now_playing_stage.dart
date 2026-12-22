import 'dart:async';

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
import '../widgets/animated_immersion_backdrop.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_sheet_chrome.dart';

/// Plane 0: Living GPU-animated cover-color immersion backdrop with smooth
/// 700ms cross-fade and counter-flowing ambient orbs that breathe with playback.
class MobileNowPlayingAmbientBackdrop extends StatelessWidget {
  const MobileNowPlayingAmbientBackdrop({
    super.key,
    required this.controller,
    required this.track,
    required this.coverTint,
    required this.stagePalette,
    required this.isDark,
    this.playing = false,
    this.buffering = false,
    this.coverTintOverride,
  });

  final AppController controller;
  final TrackItem track;
  final Color coverTint;
  final AdaptiveStagePalette stagePalette;
  final bool isDark;
  final bool playing;
  final bool buffering;
  final Color? coverTintOverride;

  @override
  Widget build(BuildContext context) {
    return SeaowAnimatedImmersionBackdrop(
      seedId: track.id,
      hue: track.hue.toDouble(),
      coverUrl: track.cover,
      bridge: controller.bridge,
      playing: playing,
      buffering: buffering,
      isDark: isDark,
      coverTintOverride: coverTintOverride,
      isDesktop: false,
    );
  }
}

/// Plane 1: Edge-to-edge top 62% cover stage with elastic swipe-to-skip
/// translation & tilt, WCAG AA top veil, and seamless alpha dissolve directly
/// into the living animated immersion backdrop.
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
    final normDrag = (dragOffsetX / 220.0).clamp(-1.0, 1.0);
    final swipeOpacity = (1.0 - dragOffsetX.abs() / 680.0).clamp(0.46, 1.0);
    final swipeScale = (1.0 - dragOffsetX.abs() / 2200.0).clamp(0.92, 1.0);
    final swipeTilt = normDrag * 0.032;

    return GestureDetector(
      key: const ValueKey<String>('mobile_np_cover_stage'),
      dragStartBehavior: DragStartBehavior.down,
      behavior: HitTestBehavior.translucent,
      onHorizontalDragUpdate: onHorizontalDragUpdate,
      onHorizontalDragEnd: onHorizontalDragEnd,
      onHorizontalDragCancel: onHorizontalDragCancel,
      child: AnimatedContainer(
        duration: dragOffsetX == 0.0
            ? const Duration(milliseconds: 240)
            : Duration.zero,
        curve: Curves.easeOutBack,
        transformAlignment: Alignment.center,
        transform: Matrix4.identity()
          ..translateByDouble(dragOffsetX * 0.56, 0.0, 0.0, 1.0)
          ..rotateZ(swipeTilt)
          ..scaleByDouble(swipeScale, swipeScale, 1.0, 1.0),
        child: Opacity(
          opacity: swipeOpacity,
          child: ShaderMask(
            blendMode: BlendMode.dstIn,
            shaderCallback: (Rect bounds) {
              return LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                stops: isDark
                    ? const <double>[0.0, 0.54, 0.74, 0.90, 1.0]
                    : const <double>[0.0, 0.48, 0.70, 0.88, 1.0],
                colors: const <Color>[
                  Color(0xFF000000),
                  Color(0xFF000000),
                  Color(0xB8000000),
                  Color(0x38000000),
                  Color(0x00000000),
                ],
              ).createShader(bounds);
            },
            child: AdaptiveContrastScrim(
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

/// Primary Now Playing transport row with Shuffle, Previous, 64dp 100% round
/// [SeaowPlayFab], Next, and Repeat controls.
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
        ],
      ),
    );
  }
}

