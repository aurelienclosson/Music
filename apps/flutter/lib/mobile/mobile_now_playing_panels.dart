import 'dart:async';
import 'dart:io' show Platform;
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart' show StandardMessageCodec;
import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/protocol_constants.dart';
import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/lyrics_panel.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'mobile_sheet_chrome.dart';

/// Optional builder seam allowing tests to inspect Android video clip
/// `PlatformView` creation parameters cleanly on non-Android hosts.
typedef MobileVideoClipViewBuilder =
    Widget Function(Map<String, dynamic> creationParams);

/// 16:9 rounded video clip stage shown when `Titre | Clip` is toggled to Clip.
/// Hosts the native Android `PlatformView` strictly on Android hosts while
/// rendering a clean muted visual preview on non-Android hosts/goldens.
class MobileNowPlayingClipStage extends StatelessWidget {
  const MobileNowPlayingClipStage({
    super.key,
    required this.controller,
    required this.track,
    required this.clipState,
    required this.positionSeconds,
    required this.playing,
    required this.lifecyclePaused,
    this.videoClipViewBuilder,
  });

  final AppController controller;
  final TrackItem track;
  final VideoClipState clipState;
  final double positionSeconds;
  final bool playing;
  final bool lifecyclePaused;
  final MobileVideoClipViewBuilder? videoClipViewBuilder;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final stream = clipState.stream;
    final isNativeAndroid = !kIsWeb && Platform.isAndroid;

    Widget stageContent;
    if (clipState.loading) {
      stageContent = Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Opacity(
            opacity: 0.35,
            child: SeaowArtwork(
              coverUrl: track.cover,
              bridge: controller.bridge,
              borderRadius: 0.0,
              seedId: track.id,
              hue: track.hue.toDouble(),
              showFallbackGlyph: false,
            ),
          ),
          Center(
            child: CircularProgressIndicator(
              strokeWidth: 2.8,
              color: scheme.primary,
            ),
          ),
        ],
      );
    } else if (stream == null || stream.videoUrl.trim().isEmpty) {
      final rawErr = clipState.error?.trim() ?? '';
      final errText = rawErr.isNotEmpty
          ? sanitizeDisplayText(rawErr)
          : strings.clipUnavailable;
      stageContent = Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 20.0),
          child: Text(
            errText,
            textAlign: TextAlign.center,
            style: SeaowTypography.trackSubtitle.copyWith(
              color: Colors.white.withValues(alpha: 0.84),
            ),
          ),
        ),
      );
    } else {
      final videoId = (clipState.videoId?.trim().isNotEmpty ?? false)
          ? clipState.videoId!.trim()
          : track.id;
      final creationParams = <String, dynamic>{
        'videoId': videoId,
        'streamUrl': stream.videoUrl,
        'userAgent': stream.userAgent,
        'positionSeconds': positionSeconds,
        'playing': playing && !lifecyclePaused,
      };
      if (videoClipViewBuilder != null) {
        stageContent = videoClipViewBuilder!(creationParams);
      } else if (isNativeAndroid) {
        stageContent = AndroidView(
          key: ValueKey<String>(
            'mobile_video_clip_platform_${videoId}_${stream.videoUrl.hashCode}',
          ),
          viewType: ProtocolConstants.androidVideoClipViewType,
          creationParams: creationParams,
          creationParamsCodec: const StandardMessageCodec(),
        );
      } else {
        stageContent = _ClipPreviewSurface(
          controller: controller,
          track: track,
          playing: playing && !lifecyclePaused,
        );
      }
    }

    return Center(
      child: AspectRatio(
        key: const ValueKey<String>('mobile_np_clip_stage'),
        aspectRatio: 16.0 / 9.0,
        child: ClipRRect(
          borderRadius: SeaowShapes.xlRadius,
          clipBehavior: Clip.antiAlias,
          child: ColoredBox(color: Colors.black, child: stageContent),
        ),
      ),
    );
  }
}

class _ClipPreviewSurface extends StatelessWidget {
  const _ClipPreviewSurface({
    required this.controller,
    required this.track,
    required this.playing,
  });

  final AppController controller;
  final TrackItem track;
  final bool playing;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Stack(
      key: const ValueKey<String>('mobile_video_clip_preview'),
      fit: StackFit.expand,
      children: <Widget>[
        SeaowArtwork(
          coverUrl: track.cover,
          bridge: controller.bridge,
          borderRadius: 0.0,
          seedId: track.id,
          hue: track.hue.toDouble(),
          showFallbackGlyph: false,
        ),
        DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: <Color>[
                Colors.black.withValues(alpha: 0.25),
                Colors.black.withValues(alpha: 0.12),
                Colors.black.withValues(alpha: 0.50),
              ],
            ),
          ),
        ),
        Positioned(
          left: 14.0,
          bottom: 12.0,
          child: Container(
            padding: const EdgeInsets.symmetric(
              horizontal: 10.0,
              vertical: 4.0,
            ),
            decoration: BoxDecoration(
              color: Colors.black.withValues(alpha: 0.62),
              borderRadius: SeaowShapes.fullRadius,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                SeaowEqualizerBars(
                  playing: playing,
                  size: 12.0,
                  color: scheme.primary,
                ),
                const SizedBox(width: 6.0),
                Text(
                  controller.strings.clipModeVideo,
                  style: SeaowTypography.pillTabLabel.copyWith(
                    color: Colors.white,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// Shared compact track header pinned above inline Lyrics and Queue panels.
class _NowPlayingCompactHeader extends StatelessWidget {
  const _NowPlayingCompactHeader({
    required this.controller,
    required this.track,
    required this.subtitle,
    required this.highlightSubtitle,
    required this.showTrackActions,
    required this.isLiked,
    required this.isInPlaylist,
    required this.onClosePanel,
    required this.onToggleLike,
    required this.onOpenPlaylistPicker,
  });

  final AppController controller;
  final TrackItem track;
  final String subtitle;
  final bool highlightSubtitle;
  final bool showTrackActions;
  final bool isLiked;
  final bool isInPlaylist;
  final VoidCallback onClosePanel;
  final VoidCallback onToggleLike;
  final VoidCallback onOpenPlaylistPicker;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;

    return SafeArea(
      bottom: false,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16.0, 8.0, 8.0, 8.0),
        child: Row(
          children: <Widget>[
            Expanded(
              child: InkWell(
                borderRadius: SeaowShapes.mdRadius,
                onTap: onClosePanel,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    vertical: 4.0,
                    horizontal: 2.0,
                  ),
                  child: Row(
                    children: <Widget>[
                      SeaowArtwork(
                        coverUrl: track.cover,
                        bridge: controller.bridge,
                        size: 50.0,
                        borderRadius: SeaowShapes.md,
                        seedId: track.id,
                        hue: track.hue.toDouble(),
                      ),
                      const SizedBox(width: 10.0),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            Text(
                              sanitizeDisplayText(track.title),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.trackTitle.copyWith(
                                fontSize: 16.0,
                                fontWeight: FontWeight.w700,
                                color: scheme.onSurface,
                              ),
                            ),
                            const SizedBox(height: 2.0),
                            Text(
                              sanitizeDisplayText(subtitle),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.trackSubtitle.copyWith(
                                color: highlightSubtitle
                                    ? scheme.primary
                                    : scheme.onSurfaceVariant,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            if (showTrackActions) ...<Widget>[
              IconButton(
                key: const ValueKey<String>('mobile_np_panel_like_btn'),
                tooltip: isLiked ? strings.menuRemoveLiked : strings.menuAddLiked,
                onPressed: onToggleLike,
                style: IconButton.styleFrom(
                  minimumSize: const Size.square(42.0),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                icon: SeaowIcon(
                  isLiked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
                  size: 20.0,
                  color: isLiked ? scheme.primary : scheme.onSurfaceVariant,
                ),
              ),
              IconButton(
                key: const ValueKey<String>('mobile_np_panel_playlist_btn'),
                tooltip: isInPlaylist
                    ? strings.menuManagePlaylists
                    : strings.menuAddPlaylist,
                onPressed: onOpenPlaylistPicker,
                style: IconButton.styleFrom(
                  minimumSize: const Size.square(42.0),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                icon: SeaowIcon(
                  isInPlaylist
                      ? SeaowIcons.playlistDone
                      : SeaowIcons.playlistAdd,
                  size: 20.0,
                  color: isInPlaylist ? null : scheme.onSurfaceVariant,
                ),
              ),
            ],
            IconButton(
              key: const ValueKey<String>('mobile_np_panel_close_btn'),
              tooltip: MobileTooltips.collapse(strings),
              onPressed: onClosePanel,
              style: IconButton.styleFrom(
                minimumSize: const Size.square(42.0),
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              icon: SeaowIcon(
                SeaowIcons.chevronDown,
                size: 22.0,
                color: scheme.onSurface,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Inline centered borderless lyrics panel with shared [LyricsPanel],
/// scrubber, and compact 52dp round Play/Pause transport.
class MobileNowPlayingLyricsPanel extends StatelessWidget {
  const MobileNowPlayingLyricsPanel({
    super.key,
    required this.controller,
    required this.track,
    required this.playerState,
    required this.isLiked,
    required this.isInPlaylist,
    required this.onClosePanel,
    required this.onOpenPlaylistPicker,
  });

  final AppController controller;
  final TrackItem track;
  final PlayerStateSnapshot playerState;
  final bool isLiked;
  final bool isInPlaylist;
  final VoidCallback onClosePanel;
  final VoidCallback onOpenPlaylistPicker;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;

    return Column(
      key: const ValueKey<String>('mobile_np_lyrics_panel'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _NowPlayingCompactHeader(
          controller: controller,
          track: track,
          subtitle: track.artist,
          highlightSubtitle: false,
          showTrackActions: true,
          isLiked: isLiked,
          isInPlaylist: isInPlaylist,
          onClosePanel: onClosePanel,
          onToggleLike: () => unawaited(controller.library.toggleLike(track)),
          onOpenPlaylistPicker: onOpenPlaylistPicker,
        ),
        Expanded(
          child: LyricsPanel(
            lyrics: playerState.lyrics.data,
            positionSeconds: playerState.positionSeconds,
            strings: strings,
            loading: playerState.lyrics.loading,
            hasTrack: true,
            errorMessage: playerState.lyrics.error,
            desktop: false,
            centered: true,
            horizontalPadding: 24.0,
            lineSpacing: 18.0,
            onSeekLine: (double seconds) {
              unawaited(controller.player.seek(seconds));
            },
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(24.0, 6.0, 24.0, 4.0),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              PixelWaveScrubber(
                key: const ValueKey<String>('mobile_np_lyrics_scrubber'),
                positionSeconds: playerState.positionSeconds,
                durationSeconds: playerState.durationSeconds,
                playing: playerState.playing,
                buffering: playerState.buffering,
                showTimestamps: false,
                height: 36.0,
                onSeek: (double seconds) {
                  unawaited(controller.player.seek(seconds));
                },
              ),
              const SizedBox(height: 6.0),
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: <Widget>[
                  IconButton(
                    key: const ValueKey<String>('mobile_np_lyrics_prev_btn'),
                    tooltip: MobileTooltips.previous(strings),
                    onPressed: () => unawaited(controller.player.skipPrevious()),
                    style: IconButton.styleFrom(
                      minimumSize: const Size.square(46.0),
                    ),
                    icon: SeaowIcon(
                      SeaowIcons.skipPrevious,
                      size: 24.0,
                      color: scheme.onSurface,
                    ),
                  ),
                  const SizedBox(width: 18.0),
                  SeaowPlayFab(
                    key: const ValueKey<String>('mobile_np_lyrics_play_fab'),
                    size: 52.0,
                    playing: playerState.playing,
                    buffering: playerState.buffering,
                    tooltip: playerState.playing
                        ? MobileTooltips.pause(strings)
                        : MobileTooltips.play(strings),
                    onPressed: () =>
                        unawaited(controller.player.togglePlayPause()),
                  ),
                  const SizedBox(width: 18.0),
                  IconButton(
                    key: const ValueKey<String>('mobile_np_lyrics_next_btn'),
                    tooltip: MobileTooltips.next(strings),
                    onPressed: () => unawaited(controller.player.skipNext()),
                    style: IconButton.styleFrom(
                      minimumSize: const Size.square(46.0),
                    ),
                    icon: SeaowIcon(
                      SeaowIcons.skipNext,
                      size: 24.0,
                      color: scheme.onSurface,
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// Inline queue panel showing `À suivre (N)`, non-destructive `"Vider"`
/// (clearing only upcoming tracks while keeping the current track playing),
/// and single full-width rounded active highlight via [SeaowTrackRow].
class MobileNowPlayingQueuePanel extends StatelessWidget {
  const MobileNowPlayingQueuePanel({
    super.key,
    required this.controller,
    required this.track,
    required this.playerState,
    required this.knownInPlaylistIds,
    required this.onClosePanel,
    required this.onOpenOverflow,
    required this.onOpenPlaylistPicker,
  });

  final AppController controller;
  final TrackItem track;
  final PlayerStateSnapshot playerState;
  final Set<String> knownInPlaylistIds;
  final VoidCallback onClosePanel;
  final ValueChanged<TrackItem> onOpenOverflow;
  final ValueChanged<TrackItem> onOpenPlaylistPicker;

  void _clearUpcomingTracks() {
    final queue = playerState.queue;
    final currentIndex = playerState.currentIndex;
    if (currentIndex < 0 || currentIndex >= queue.length - 1) {
      return;
    }
    for (var i = queue.length - 1; i > currentIndex; i--) {
      controller.player.removeFromQueue(i);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final queue = playerState.queue;
    final currentIndex = playerState.currentIndex;
    final upNextCount = math.max(0, queue.length - currentIndex - 1);

    return Column(
      key: const ValueKey<String>('mobile_np_queue_panel'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _NowPlayingCompactHeader(
          controller: controller,
          track: track,
          subtitle:
              '${strings.playerNowPlayingPrefix} \u00B7 '
              '${sanitizeDisplayText(track.artist)}',
          highlightSubtitle: true,
          showTrackActions: false,
          isLiked: controller.library.isLiked(track.id),
          isInPlaylist: knownInPlaylistIds.contains(track.id),
          onClosePanel: onClosePanel,
          onToggleLike: () => unawaited(controller.library.toggleLike(track)),
          onOpenPlaylistPicker: () => onOpenPlaylistPicker(track),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 20.0, vertical: 4.0),
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  '${strings.queueUpNext} ($upNextCount)',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.sectionTitle.copyWith(
                    fontSize: 16.0,
                    color: scheme.onSurface,
                  ),
                ),
              ),
              if (upNextCount > 0)
                TextButton(
                  key: const ValueKey<String>('mobile_np_queue_clear_btn'),
                  onPressed: _clearUpcomingTracks,
                  style: TextButton.styleFrom(
                    minimumSize: const Size(
                      SeaowTypography.minTouchTarget,
                      SeaowTypography.minTouchTarget,
                    ),
                    foregroundColor: scheme.primary,
                    shape: SeaowShapes.pillShape,
                  ),
                  child: Text(
                    strings.queueClearShort,
                    style: SeaowTypography.trackTitle.copyWith(
                      fontSize: 13.0,
                      fontWeight: FontWeight.w600,
                      color: scheme.primary,
                    ),
                  ),
                ),
            ],
          ),
        ),
        Expanded(
          child: queue.isEmpty
              ? Center(
                  child: Padding(
                    padding: const EdgeInsets.all(24.0),
                    child: Text(
                      strings.queueEmpty,
                      textAlign: TextAlign.center,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ),
                )
              : ListView.builder(
                  padding: const EdgeInsets.fromLTRB(12.0, 4.0, 12.0, 12.0),
                  itemCount: queue.length,
                  itemBuilder: (BuildContext context, int index) {
                    final item = queue[index];
                    final isCurrent = index == currentIndex;
                    return SeaowTrackRow(
                      key: ValueKey<String>('mobile_np_queue_row_$index'),
                      track: item,
                      mode: SeaowTrackRowMode.mobile,
                      isCurrent: isCurrent,
                      isPlaying: isCurrent && playerState.playing,
                      isLiked: controller.library.isLiked(item.id),
                      isInPlaylist: knownInPlaylistIds.contains(item.id),
                      isOffline: controller.library.isDownloaded(item.id),
                      bridge: controller.bridge,
                      strings: strings,
                      onTap: () => unawaited(controller.player.jumpToIndex(index)),
                      onToggleLike: () =>
                          unawaited(controller.library.toggleLike(item)),
                      onAddToPlaylist: () => onOpenPlaylistPicker(item),
                      onOpenOverflow: () => onOpenOverflow(item),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
