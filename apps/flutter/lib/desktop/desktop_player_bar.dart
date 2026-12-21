import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Borderless tonal floating Desktop bottom player dock (`84px` height,
/// `22px` GPU `ClipRRect`, zero perimeter stroke, subtle theme-calibrated
/// shadow). Strictly excludes mobile-only controls.
class DesktopPlayerBar extends StatelessWidget {
  const DesktopPlayerBar({
    super.key,
    required this.controller,
    required this.actions,
  });

  final AppController controller;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.player,
        controller.library,
        controller.social,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final isDark = Theme.of(context).brightness == Brightness.dark;
        final player = controller.player;
        final state = player.state;
        final track = state.currentTrack;
        final isLiked =
            track != null &&
            (track.isLiked || controller.library.isLiked(track.id));
        final isOffline =
            track != null &&
            (track.isOffline || controller.library.isDownloaded(track.id));
        final activeRemote = findActiveDesktopRemoteDevice(controller.social);

        final lyricsOpen =
            state.rightDockOpen && state.desktopTab == DesktopPlayerTab.lyrics;
        final queueOpen =
            state.rightDockOpen && state.desktopTab == DesktopPlayerTab.queue;

        return DecoratedBox(
          key: const ValueKey<String>('desktop_player_bar'),
          decoration: BoxDecoration(
            color: ext.desktopDockBg,
            borderRadius: SeaowShapes.dockRadius,
            boxShadow: <BoxShadow>[
              BoxShadow(
                color: isDark
                    ? const Color(0x47000000)
                    : const Color(0x10211A16),
                blurRadius: isDark ? 24.0 : 14.0,
                offset: Offset(0.0, isDark ? 6.0 : 3.0),
              ),
            ],
          ),
          child: ClipRRect(
            key: const ValueKey<String>('desktop_player_bar_surface'),
            borderRadius: SeaowShapes.dockRadius,
            clipBehavior: Clip.antiAlias,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 20.0),
              child: Row(
                children: <Widget>[
                  Expanded(
                    flex: 3,
                    child: _PlayerTrackMeta(
                      controller: controller,
                      track: track,
                      isLiked: isLiked,
                      isOffline: isOffline,
                      actions: actions,
                    ),
                  ),
                  const SizedBox(width: 16.0),
                  Expanded(
                    flex: 5,
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: <Widget>[
                        Row(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: <Widget>[
                            _TransportGlyphButton(
                              tooltip: DesktopTooltips.shuffle(strings),
                              glyph: SeaowIcons.shuffle,
                              active: state.shuffleMode != ShuffleMode.off,
                              onPressed: track == null
                                  ? null
                                  : () {
                                      unawaited(player.toggleShuffle());
                                    },
                            ),
                            const SizedBox(width: 6.0),
                            _TransportGlyphButton(
                              tooltip: DesktopTooltips.previous(strings),
                              glyph: SeaowIcons.skipPrevious,
                              onPressed: track == null
                                  ? null
                                  : () {
                                      unawaited(player.skipPrevious());
                                    },
                            ),
                            const SizedBox(width: 10.0),
                            SeaowPlayFab(
                              size: 40.0,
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
                            const SizedBox(width: 10.0),
                            _TransportGlyphButton(
                              tooltip: DesktopTooltips.next(strings),
                              glyph: SeaowIcons.skipNext,
                              onPressed: track == null
                                  ? null
                                  : () {
                                      unawaited(player.skipNext());
                                    },
                            ),
                            const SizedBox(width: 6.0),
                            _TransportGlyphButton(
                              tooltip: DesktopTooltips.repeat(strings),
                              glyph: state.repeatMode == RepeatMode.one
                                  ? SeaowIcons.repeatOne
                                  : SeaowIcons.repeat,
                              active: state.repeatMode != RepeatMode.off,
                              onPressed: track == null
                                  ? null
                                  : () {
                                      unawaited(player.cycleRepeatMode());
                                    },
                            ),
                          ],
                        ),
                        const SizedBox(height: 2.0),
                        Row(
                          children: <Widget>[
                            ConstrainedBox(
                              constraints: const BoxConstraints(minWidth: 38.0),
                              child: Text(
                                formatDurationSeconds(state.positionSeconds),
                                textAlign: TextAlign.right,
                                maxLines: 1,
                                softWrap: false,
                                style: SeaowTypography.timestamp.copyWith(
                                  color: scheme.onSurfaceVariant,
                                ),
                              ),
                            ),
                            const SizedBox(width: 10.0),
                            Expanded(
                              child: PixelWaveScrubber(
                                positionSeconds: state.positionSeconds,
                                durationSeconds: state.durationSeconds,
                                playing: state.playing,
                                buffering: state.buffering,
                                mini: false,
                                showTimestamps: false,
                                height: 22.0,
                                onSeek: track == null
                                    ? null
                                    : (double seconds) {
                                        unawaited(player.seek(seconds));
                                      },
                              ),
                            ),
                            const SizedBox(width: 10.0),
                            ConstrainedBox(
                              constraints: const BoxConstraints(minWidth: 38.0),
                              child: Text(
                                formatDurationSeconds(state.durationSeconds),
                                maxLines: 1,
                                softWrap: false,
                                style: SeaowTypography.timestamp.copyWith(
                                  color: scheme.onSurfaceVariant,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 16.0),
                  Expanded(
                    flex: 3,
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.end,
                      children: <Widget>[
                        _TransportGlyphButton(
                          key: const ValueKey<String>(
                            'desktop_player_lyrics_btn',
                          ),
                          tooltip: strings.tabLyrics,
                          glyph: SeaowIcons.lyrics,
                          active: lyricsOpen,
                          onPressed: () {
                            if (lyricsOpen) {
                              player.setRightDockOpen(false);
                            } else {
                              player.setDesktopTab(DesktopPlayerTab.lyrics);
                              player.setRightDockOpen(true);
                            }
                          },
                        ),
                        const SizedBox(width: 2.0),
                        _TransportGlyphButton(
                          key: const ValueKey<String>(
                            'desktop_player_queue_btn',
                          ),
                          tooltip: strings.tabQueue,
                          glyph: SeaowIcons.queue,
                          active: queueOpen,
                          onPressed: () {
                            if (queueOpen) {
                              player.setRightDockOpen(false);
                            } else {
                              player.setDesktopTab(DesktopPlayerTab.queue);
                              player.setRightDockOpen(true);
                            }
                          },
                        ),
                        if (activeRemote != null) ...<Widget>[
                          const SizedBox(width: 6.0),
                          Flexible(
                            child: Material(
                              key: const ValueKey<String>(
                                'desktop_player_output_pill',
                              ),
                              color: scheme.surfaceContainerHigh,
                              shape: SeaowShapes.pillShape,
                              clipBehavior: Clip.antiAlias,
                              child: InkWell(
                                onTap: actions.onToggleDevicesPopover,
                                customBorder: SeaowShapes.pillShape,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 10.0,
                                    vertical: 6.0,
                                  ),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: <Widget>[
                                      Container(
                                        width: 6.0,
                                        height: 6.0,
                                        decoration: BoxDecoration(
                                          color: ext.success,
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 6.0),
                                      Flexible(
                                        child: Text(
                                          sanitizeDisplayText(
                                            activeRemote.deviceName,
                                          ),
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: SeaowTypography.timestamp
                                              .copyWith(
                                                color: scheme.onSurface,
                                                fontWeight: FontWeight.w600,
                                              ),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ],
                        const SizedBox(width: 4.0),
                        _TransportGlyphButton(
                          key: const ValueKey<String>(
                            'desktop_player_mute_btn',
                          ),
                          tooltip: DesktopTooltips.mute(
                            strings,
                            muted: state.muted || state.volume == 0,
                          ),
                          glyph: (state.muted || state.volume == 0)
                              ? SeaowIcons.volumeMute
                              : SeaowIcons.volumeUp,
                          onPressed: () {
                            if (state.volume == 0) {
                              unawaited(player.setVolume(50));
                            } else {
                              unawaited(player.toggleMute());
                            }
                          },
                        ),
                        Flexible(
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 84.0),
                            child: SliderTheme(
                              data: SliderTheme.of(context).copyWith(
                                trackHeight: 3.5,
                                thumbShape: const RoundSliderThumbShape(
                                  enabledThumbRadius: 5.5,
                                ),
                                overlayShape: const RoundSliderOverlayShape(
                                  overlayRadius: 12.0,
                                ),
                                activeTrackColor: scheme.primary,
                                inactiveTrackColor: ext.waveTrack,
                                thumbColor: scheme.primary,
                              ),
                              child: Slider(
                                key: const ValueKey<String>(
                                  'desktop_player_volume_slider',
                                ),
                                value: state.muted
                                    ? 0.0
                                    : state.volume.toDouble().clamp(0.0, 100.0),
                                min: 0.0,
                                max: 100.0,
                                onChanged: (double value) {
                                  final rounded = value.round().clamp(0, 100);
                                  unawaited(player.setVolume(rounded));
                                },
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 2.0),
                        _TransportGlyphButton(
                          key: const ValueKey<String>(
                            'desktop_player_expand_btn',
                          ),
                          tooltip: DesktopTooltips.expandPlayer(strings),
                          glyph: SeaowIcons.expand,
                          onPressed: track == null
                              ? null
                              : () {
                                  player.setExpandedSanctuary(true);
                                },
                        ),
                      ],
                    ),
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

class _PlayerTrackMeta extends StatelessWidget {
  const _PlayerTrackMeta({
    required this.controller,
    required this.track,
    required this.isLiked,
    required this.isOffline,
    required this.actions,
  });

  final AppController controller;
  final TrackItem? track;
  final bool isLiked;
  final bool isOffline;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    if (track == null) {
      return Row(
        children: <Widget>[
          Container(
            width: 48.0,
            height: 48.0,
            decoration: BoxDecoration(
              color: scheme.surfaceContainerHigh,
              borderRadius: SeaowShapes.mdRadius,
            ),
            alignment: Alignment.center,
            child: const SeaowEmblem(size: 24.0, showCircularBackdrop: false),
          ),
          const SizedBox(width: 12.0),
          Expanded(
            child: Text(
              strings.playerNoTrack,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: SeaowTypography.trackSubtitle.copyWith(
                color: scheme.onSurfaceVariant,
              ),
            ),
          ),
        ],
      );
    }

    final current = controller.player.currentTrack!;
    final title = sanitizeDisplayText(current.title);
    final artist = sanitizeDisplayText(current.artist);
    return Row(
      children: <Widget>[
        MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(
            onTap: () => controller.player.setExpandedSanctuary(true),
            child: SeaowArtwork(
              coverUrl: current.cover,
              bridge: controller.bridge,
              size: 48.0,
              borderRadius: SeaowShapes.md,
              seedId: current.id,
            ),
          ),
        ),
        const SizedBox(width: 12.0),
        Expanded(
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              MouseRegion(
                cursor: SystemMouseCursors.click,
                child: GestureDetector(
                  onTap: () => controller.player.setExpandedSanctuary(true),
                  child: Text(
                    title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.trackTitle.copyWith(
                      fontSize: 14.0,
                      color: scheme.onSurface,
                    ),
                  ),
                ),
              ),
              const SizedBox(height: 2.0),
              Row(
                children: <Widget>[
                  if (isOffline) ...<Widget>[
                    SeaowIcon(
                      SeaowIcons.downloadDone,
                      size: 13.0,
                      color: ext.success,
                    ),
                    const SizedBox(width: 4.0),
                  ],
                  Expanded(
                    child: MouseRegion(
                      cursor: current.artistId != null
                          ? SystemMouseCursors.click
                          : SystemMouseCursors.basic,
                      child: GestureDetector(
                        onTap: current.artistId == null
                            ? null
                            : () {
                                actions.onOpenArtist(
                                  id: current.artistId!,
                                  seedName: artist,
                                  seedCover: current.cover,
                                );
                              },
                        child: Text(
                          artist,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            fontSize: 12.5,
                            color: scheme.onSurfaceVariant,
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
        const SizedBox(width: 6.0),
        _TransportGlyphButton(
          tooltip: isLiked ? strings.menuRemoveLiked : strings.menuAddLiked,
          glyph: isLiked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
          iconColor: isLiked ? scheme.primary : scheme.onSurfaceVariant,
          onPressed: () {
            unawaited(controller.library.toggleLike(current));
          },
        ),
        _TransportGlyphButton(
          tooltip: strings.menuAddPlaylist,
          glyph: SeaowIcons.playlistAdd,
          onPressed: () => actions.onOpenPlaylistPicker(current),
        ),
      ],
    );
  }
}

class _TransportGlyphButton extends StatelessWidget {
  const _TransportGlyphButton({
    super.key,
    required this.tooltip,
    required this.glyph,
    required this.onPressed,
    this.active = false,
    this.iconColor,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final VoidCallback? onPressed;
  final bool active;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final enabled = onPressed != null;
    final baseColor =
        iconColor ?? (active ? scheme.primary : scheme.onSurfaceVariant);
    final resolvedColor = enabled
        ? baseColor
        : baseColor.withValues(alpha: 0.34);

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
            width: 32.0,
            height: 32.0,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                SeaowIcon(glyph, size: 17.0, color: resolvedColor),
                if (active) ...<Widget>[
                  const SizedBox(height: 2.0),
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
