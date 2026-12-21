import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'desktop_nav_models.dart';

/// Left-hand metadata, wavy scrubber, 56px round primary FAB transport, and
/// volume column inside Desktop Sanctuary.
class DesktopSanctuaryLeftControls extends StatelessWidget {
  const DesktopSanctuaryLeftControls({
    super.key,
    required this.controller,
    required this.isLiked,
    required this.isOffline,
    required this.actions,
  });

  final AppController controller;
  final bool isLiked;
  final bool isOffline;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final player = controller.player;
    final state = player.state;
    final track = state.currentTrack;
    final bodyInk = scheme.onSurface;
    final mutedInk = scheme.onSurfaceVariant;

    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints box) {
        final narrow = box.maxWidth < 430.0;
        return Padding(
          padding: narrow
              ? const EdgeInsets.fromLTRB(28.0, 16.0, 24.0, 86.0)
              : const EdgeInsets.fromLTRB(56.0, 24.0, 44.0, 94.0),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.end,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
          Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: <Widget>[
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      track != null
                          ? sanitizeDisplayText(track.title)
                          : strings.playerNoTrack,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.nowPlayingTitle.copyWith(
                        color: bodyInk,
                      ),
                    ),
                    if (track != null) ...<Widget>[
                      const SizedBox(height: 4.0),
                      Row(
                        children: <Widget>[
                          if (isOffline) ...<Widget>[
                            SeaowIcon(
                              SeaowIcons.downloadDone,
                              size: 14.0,
                              color: ext.success,
                            ),
                            const SizedBox(width: 6.0),
                          ],
                          Expanded(
                            child: MouseRegion(
                              cursor: track.artistId != null
                                  ? SystemMouseCursors.click
                                  : SystemMouseCursors.basic,
                              child: GestureDetector(
                                onTap: track.artistId == null
                                    ? null
                                    : () {
                                        player.setExpandedSanctuary(false);
                                        actions.onOpenArtist(
                                          id: track.artistId!,
                                          seedName: track.artist,
                                          seedCover: track.cover,
                                        );
                                      },
                                child: Text(
                                  sanitizeDisplayText(track.artist),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.body.copyWith(
                                    color: mutedInk,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ],
                ),
              ),
              if (track != null) ...<Widget>[
                const SizedBox(width: 10.0),
                IconButton(
                  tooltip: isLiked
                      ? strings.menuRemoveLiked
                      : strings.menuAddLiked,
                  onPressed: () {
                    unawaited(controller.library.toggleLike(track));
                  },
                  icon: SeaowIcon(
                    isLiked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
                    size: 20.0,
                    color: isLiked ? scheme.primary : mutedInk,
                  ),
                ),
                IconButton(
                  tooltip: strings.menuAddPlaylist,
                  onPressed: () => actions.onOpenPlaylistPicker(track),
                  icon: SeaowIcon(
                    SeaowIcons.playlistAdd,
                    size: 20.0,
                    color: mutedInk,
                  ),
                ),
                Builder(
                  builder: (BuildContext btnContext) {
                    return IconButton(
                      tooltip: DesktopTooltips.moreOptions(strings),
                      onPressed: () {
                        final box =
                            btnContext.findRenderObject() as RenderBox?;
                        final pos = box != null
                            ? box.localToGlobal(Offset(0.0, box.size.height))
                            : const Offset(480.0, 560.0);
                        actions.onOpenTrackMenu(track, pos);
                      },
                      icon: SeaowIcon(
                        SeaowIcons.moreVert,
                        size: 20.0,
                        color: mutedInk,
                      ),
                    );
                  },
                ),
              ],
            ],
          ),
          const SizedBox(height: 18.0),
          PixelWaveScrubber(
            positionSeconds: state.positionSeconds,
            durationSeconds: state.durationSeconds,
            playing: state.playing,
            buffering: state.buffering,
            showTimestamps: true,
            height: 32.0,
            activeColor: scheme.primary,
            thumbColor: scheme.primary,
            trackColor: mutedInk.withValues(alpha: 0.28),
            onSeek: track == null
                ? null
                : (double seconds) {
                    unawaited(player.seek(seconds));
                  },
          ),
          const SizedBox(height: 16.0),
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              _SanctuaryControlButton(
                tooltip: DesktopTooltips.shuffle(strings),
                glyph: SeaowIcons.shuffle,
                active: state.shuffleMode != ShuffleMode.off,
                color: mutedInk,
                onPressed: track == null
                    ? null
                    : () {
                        unawaited(player.toggleShuffle());
                      },
              ),
              const SizedBox(width: 14.0),
              _SanctuaryControlButton(
                tooltip: DesktopTooltips.previous(strings),
                glyph: SeaowIcons.skipPrevious,
                color: bodyInk,
                size: 22.0,
                onPressed: track == null
                    ? null
                    : () {
                        unawaited(player.skipPrevious());
                      },
              ),
              const SizedBox(width: 18.0),
              SeaowPlayFab(
                size: 56.0,
                playing: state.playing,
                buffering: state.buffering,
                enabled: track != null,
                backgroundColor: scheme.primary,
                foregroundColor: scheme.onPrimary,
                tooltip: state.playing
                    ? DesktopTooltips.pause(strings)
                    : DesktopTooltips.play(strings),
                onPressed: track == null
                    ? null
                    : () {
                        unawaited(player.togglePlayPause());
                      },
              ),
              const SizedBox(width: 18.0),
              _SanctuaryControlButton(
                tooltip: DesktopTooltips.next(strings),
                glyph: SeaowIcons.skipNext,
                color: bodyInk,
                size: 22.0,
                onPressed: track == null
                    ? null
                    : () {
                        unawaited(player.skipNext());
                      },
              ),
              const SizedBox(width: 14.0),
              _SanctuaryControlButton(
                tooltip: DesktopTooltips.repeat(strings),
                glyph: state.repeatMode == RepeatMode.one
                    ? SeaowIcons.repeatOne
                    : SeaowIcons.repeat,
                active: state.repeatMode != RepeatMode.off,
                color: mutedInk,
                onPressed: track == null
                    ? null
                    : () {
                        unawaited(player.cycleRepeatMode());
                      },
              ),
            ],
          ),
          const SizedBox(height: 20.0),
          Row(
            children: <Widget>[
              IconButton(
                tooltip: DesktopTooltips.mute(
                  strings,
                  muted: state.muted || state.volume == 0,
                ),
                visualDensity: VisualDensity.compact,
                onPressed: () {
                  if (state.volume == 0) {
                    unawaited(player.setVolume(50));
                  } else {
                    unawaited(player.toggleMute());
                  }
                },
                icon: SeaowIcon(
                  (state.muted || state.volume == 0)
                      ? SeaowIcons.volumeMute
                      : SeaowIcons.volumeUp,
                  size: 16.0,
                  color: mutedInk,
                ),
              ),
              Expanded(
                child: SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 4.0,
                    thumbShape: const RoundSliderThumbShape(
                      enabledThumbRadius: 6.5,
                    ),
                    activeTrackColor: scheme.primary,
                    inactiveTrackColor: mutedInk.withValues(alpha: 0.25),
                    thumbColor: scheme.primary,
                  ),
                  child: Slider(
                    value: state.muted
                        ? 0.0
                        : state.volume.toDouble().clamp(0.0, 100.0),
                    min: 0.0,
                    max: 100.0,
                    onChanged: (double value) {
                      unawaited(player.setVolume(value.round().clamp(0, 100)));
                    },
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
        );
      },
    );
  }
}

/// Right-hand Queue pane inside Desktop Sanctuary.
class DesktopSanctuaryQueuePane extends StatelessWidget {
  const DesktopSanctuaryQueuePane({
    super.key,
    required this.controller,
    required this.compact,
    required this.actions,
  });

  final AppController controller;
  final bool compact;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final player = controller.player;
    final queue = player.state.queue;
    final hasUpcoming =
        queue.isNotEmpty && player.state.currentIndex + 1 < queue.length;

    if (queue.isEmpty) {
      return Center(
        child: Text(
          strings.queueEmpty,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.only(bottom: 12.0),
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  strings.queueHeadingUpper,
                  style: SeaowTypography.sectionEyebrow.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ),
              if (hasUpcoming)
                FilledButton.tonal(
                  onPressed: () {
                    unawaited(player.clearQueue());
                  },
                  style: FilledButton.styleFrom(
                    shape: SeaowShapes.pillShape,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 14.0,
                      vertical: 8.0,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      SeaowIcon(
                        SeaowIcons.trash,
                        size: 14.0,
                        color: scheme.onSecondaryContainer,
                      ),
                      const SizedBox(width: 6.0),
                      Text(
                        strings.queueClearShort,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          fontWeight: FontWeight.w600,
                          color: scheme.onSecondaryContainer,
                        ),
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ),
        Expanded(
          child: ListView.separated(
            itemCount: queue.length,
            separatorBuilder: (_, _) => const SizedBox(height: 4.0),
            itemBuilder: (BuildContext rowContext, int index) {
              final track = queue[index];
              final isCurrent = index == player.state.currentIndex;
              return SeaowTrackRow(
                track: track,
                mode: SeaowTrackRowMode.desktopCompact,
                isCurrent: isCurrent,
                isPlaying: isCurrent && player.state.playing,
                isLiked: track.isLiked || controller.library.isLiked(track.id),
                isOffline:
                    track.isOffline || controller.library.isDownloaded(track.id),
                showDuration: true,
                showAlbumInline: false,
                compactDensity: compact,
                bridge: controller.bridge,
                strings: strings,
                onTap: () {
                  unawaited(player.jumpToIndex(index));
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
                      : const Offset(1100.0, 320.0);
                  actions.onOpenTrackMenu(track, pos);
                },
              );
            },
          ),
        ),
      ],
    );
  }
}

class _SanctuaryControlButton extends StatelessWidget {
  const _SanctuaryControlButton({
    required this.tooltip,
    required this.glyph,
    required this.color,
    required this.onPressed,
    this.size = 19.0,
    this.active = false,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final Color color;
  final VoidCallback? onPressed;
  final double size;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final effectiveColor = active ? scheme.primary : color;
    return Tooltip(
      message: tooltip,
      child: Material(
        color: Colors.transparent,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onPressed,
          customBorder: SeaowShapes.circleShape,
          child: SizedBox(
            width: 40.0,
            height: 40.0,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                SeaowIcon(
                  glyph,
                  size: size,
                  color: onPressed != null
                      ? effectiveColor
                      : effectiveColor.withValues(alpha: 0.36),
                ),
                if (active) ...<Widget>[
                  const SizedBox(height: 3.0),
                  Container(
                    width: 4.0,
                    height: 4.0,
                    decoration: BoxDecoration(
                      color: scheme.primary,
                      shape: BoxShape.circle,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
