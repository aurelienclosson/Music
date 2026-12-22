import 'dart:async';

import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../state/player_helpers.dart';
import '../theme/contrast_scrim.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/lyrics_panel.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_motion.dart';
import 'fused_now_playing_pill.dart';
import 'mobile_now_playing_panels.dart';
import 'mobile_now_playing_stage.dart';
import 'mobile_sheet_chrome.dart';
import 'mobile_shell_helpers.dart';

/// Fullscreen Mobile Now Playing overlay coordinating the living animated
/// immersion stage, conditional `Titre | Clip` video stage, Focus active lyric
/// line, 64dp round Play/Pause FAB, inline Lyrics & Queue panels, and [FusedNowPlayingPill].
class MobileNowPlayingScreen extends StatefulWidget {
  const MobileNowPlayingScreen({
    super.key,
    required this.controller,
    required this.onCollapse,
    required this.onOpenDevices,
    required this.onOpenOverflow,
    required this.onOpenPlaylistPicker,
    required this.onOpenArtist,
    this.knownInPlaylistIds = const <String>{},
    this.initialSideTab,
    this.coverSampleColorOverride,
    this.videoClipViewBuilder,
  });

  final AppController controller;
  final VoidCallback onCollapse;
  final VoidCallback onOpenDevices;
  final ValueChanged<TrackItem> onOpenOverflow;
  final ValueChanged<TrackItem> onOpenPlaylistPicker;
  final void Function(String id, String name, String? cover) onOpenArtist;
  final Set<String> knownInPlaylistIds;
  final FusedPillTab? initialSideTab;
  final Color? coverSampleColorOverride;
  final MobileVideoClipViewBuilder? videoClipViewBuilder;

  @override
  State<MobileNowPlayingScreen> createState() => _MobileNowPlayingScreenState();
}

class _MobileNowPlayingScreenState extends State<MobileNowPlayingScreen>
    with WidgetsBindingObserver {
  FusedPillTab? _activeSideTab;
  double _dragOffsetX = 0.0;
  double _dragOffsetY = 0.0;
  bool _draggingY = false;
  bool _horizHapticFired = false;
  int _lastTrackSwipeDir = 1;
  bool _clipLifecyclePaused = false;

  @override
  void initState() {
    super.initState();
    _activeSideTab = widget.initialSideTab;
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void didUpdateWidget(covariant MobileNowPlayingScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.initialSideTab != widget.initialSideTab) {
      _activeSideTab = widget.initialSideTab;
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final shouldPause =
        state == AppLifecycleState.paused ||
        state == AppLifecycleState.inactive ||
        state == AppLifecycleState.hidden;
    if (shouldPause != _clipLifecyclePaused && mounted) {
      setState(() => _clipLifecyclePaused = shouldPause);
    }
  }

  void _toggleSideTab(FusedPillTab tab) {
    unawaited(HapticFeedback.selectionClick());
    setState(() {
      _activeSideTab = _activeSideTab == tab ? null : tab;
    });
  }

  void _handleHorizontalDragUpdate(DragUpdateDetails details) {
    final next = (_dragOffsetX + details.delta.dx).clamp(-220.0, 220.0);
    if (next.abs() >= 64.0 && !_horizHapticFired) {
      _horizHapticFired = true;
      unawaited(HapticFeedback.selectionClick());
    } else if (next.abs() < 52.0 && _horizHapticFired) {
      _horizHapticFired = false;
    }
    setState(() => _dragOffsetX = next);
  }

  void _handleHorizontalDragEnd(DragEndDetails details) {
    final dx = _dragOffsetX;
    final velocity = details.primaryVelocity ?? 0.0;
    final triggerNext = dx <= -64.0 || (velocity < -420.0 && dx <= -32.0);
    final triggerPrev = dx >= 64.0 || (velocity > 420.0 && dx >= 32.0);
    _horizHapticFired = false;
    setState(() {
      _dragOffsetX = 0.0;
      if (triggerNext) _lastTrackSwipeDir = 1;
      if (triggerPrev) _lastTrackSwipeDir = -1;
    });
    if (triggerNext) {
      unawaited(widget.controller.player.skipNext());
    } else if (triggerPrev) {
      unawaited(widget.controller.player.skipPrevious());
    }
  }

  void _handleHorizontalDragCancel() {
    _horizHapticFired = false;
    if (_dragOffsetX != 0.0) {
      setState(() => _dragOffsetX = 0.0);
    }
  }

  void _handleVerticalDragUpdate(DragUpdateDetails details) {
    final next = (_dragOffsetY + details.delta.dy).clamp(0.0, 360.0);
    setState(() {
      _draggingY = true;
      _dragOffsetY = next;
    });
  }

  void _handleVerticalDragEnd(DragEndDetails details) {
    final dy = _dragOffsetY;
    final velocity = details.primaryVelocity ?? 0.0;
    final shouldCollapse = dy >= 84.0 || (velocity > 380.0 && dy >= 28.0);
    setState(() {
      _draggingY = false;
      _dragOffsetY = 0.0;
    });
    if (shouldCollapse) {
      unawaited(HapticFeedback.selectionClick());
      widget.onCollapse();
    }
  }

  void _handleVerticalDragCancel() {
    if (_dragOffsetY != 0.0 || _draggingY) {
      setState(() {
        _draggingY = false;
        _dragOffsetY = 0.0;
      });
    }
  }

  Color _deriveCoverTint(TrackItem track, bool isDark) =>
      widget.coverSampleColorOverride ??
      HSLColor.fromAHSL(
        1.0,
        track.hue.toDouble(),
        isDark ? 0.34 : 0.32,
        isDark ? 0.34 : 0.72,
      ).toColor();

  String? _resolveFocusLyricLine(PlayerStateSnapshot playerState) {
    final lyricsData = playerState.lyrics.data;
    if (!playerState.focusMode || !lyricsData.synced || lyricsData.lines.isEmpty) {
      return null;
    }
    final activeIdx = findActiveLyricIndex(lyricsData.lines, playerState.positionSeconds);
    if (activeIdx < 0 || activeIdx >= lyricsData.lines.length) return null;
    return normalizeLyricDisplayLine(
      lyricsData.lines[activeIdx].text,
      instrumentalMarker: widget.controller.strings.lyricsInstrumentalDots,
    );
  }

  String _resolveOutputLabel(PlayerStateSnapshot playerState) {
    final strings = widget.controller.strings;
    final remoteLabel = resolveMobileRemoteDeviceLabel(widget.controller);
    if (remoteLabel != null && remoteLabel.trim().isNotEmpty) {
      return sanitizeDisplayText(remoteLabel).trim();
    }
    final raw = playerState.activeOutputLabel?.trim() ?? '';
    if (raw.isNotEmpty) return sanitizeDisplayText(raw).trim();
    return switch (playerState.activeOutputKind) {
      'bluetooth' => strings.devicesBluetooth,
      'wired' => strings.devicesWired,
      _ => strings.devicesThisPhone,
    };
  }

  SeaowIconGlyph _resolveOutputGlyph(PlayerStateSnapshot s, bool isRemote) =>
      isRemote
          ? SeaowIcons.devices
          : (s.activeOutputKind == 'speaker'
                ? SeaowIcons.speaker
                : SeaowIcons.headphones);

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final strings = controller.strings;
    final playerState = controller.player.state;
    final track = playerState.currentTrack;

    if (track == null) {
      return Material(
        key: const ValueKey<String>('mobile_now_playing_screen'),
        color: scheme.surface,
        child: SafeArea(
          child: Column(
            children: <Widget>[
              Align(
                alignment: Alignment.centerLeft,
                child: Padding(
                  padding: const EdgeInsets.all(12.0),
                  child: MobileFrostedCircleButton(
                    buttonKey: const ValueKey<String>('mobile_np_collapse_btn'),
                    tooltip: MobileTooltips.collapse(strings),
                    onPressed: widget.onCollapse,
                    child: SeaowIcon(SeaowIcons.chevronDown, size: 22.0, color: scheme.onSurface),
                  ),
                ),
              ),
              Expanded(
                child: Center(
                  child: Text(
                    strings.playerNoTrack,
                    style: SeaowTypography.sectionTitle.copyWith(color: scheme.onSurfaceVariant),
                  ),
                ),
              ),
            ],
          ),
        ),
      );
    }

    final coverTint = _deriveCoverTint(track, isDark);
    final stagePalette = computeAdaptiveStagePalette(
      CoverPaletteSamples.solid(coverTint),
      isDarkTheme: isDark,
    );
    final isLiked = controller.library.isLiked(track.id);
    final isInPlaylist = widget.knownInPlaylistIds.contains(track.id);
    final isDownloaded = controller.library.isDownloaded(track.id);
    final isDownloading = controller.library.isDownloading(track.id);
    final clipActive =
        playerState.hasVideoClip && playerState.videoClipModeActive;
    final showCoverView = _activeSideTab == null;

    final dragT = (_dragOffsetY / 260.0).clamp(0.0, 1.0);
    final dragScale = 1.0 - dragT * 0.06;
    final dragRadius = dragT * 28.0;

    return AnimatedContainer(
      duration: _draggingY ? Duration.zero : const Duration(milliseconds: 240),
      curve: Curves.easeOutCubic,
      transformAlignment: Alignment.topCenter,
      transform: Matrix4.identity()
        ..translateByDouble(0.0, _dragOffsetY * 0.65, 0.0, 1.0)
        ..scaleByDouble(dragScale, dragScale, 1.0, 1.0),
      child: ClipRRect(
        borderRadius: BorderRadius.vertical(top: Radius.circular(dragRadius)),
        child: Material(
          key: const ValueKey<String>('mobile_now_playing_screen'),
          color: scheme.surface,
          child: LayoutBuilder(
            builder: (BuildContext context, BoxConstraints constraints) {
              final coverHeight = constraints.maxHeight * 0.62;
              final compactHeight = constraints.maxHeight < 680.0;

              final Widget activeBody;
              if (showCoverView) {
                activeBody = _buildCoverControlsStage(
                  context,
                  track: track,
                  playerState: playerState,
                  clipActive: clipActive,
                  isLiked: isLiked,
                  isInPlaylist: isInPlaylist,
                  isDownloaded: isDownloaded,
                  isDownloading: isDownloading,
                  overLightArtwork: stagePalette.usesDarkInk,
                  compactHeight: compactHeight,
                );
              } else if (_activeSideTab == FusedPillTab.lyrics) {
                activeBody = MobileNowPlayingLyricsPanel(
                  controller: controller,
                  track: track,
                  playerState: playerState,
                  isLiked: isLiked,
                  isInPlaylist: isInPlaylist,
                  onClosePanel: () => setState(() => _activeSideTab = null),
                  onOpenPlaylistPicker: () => widget.onOpenPlaylistPicker(track),
                );
              } else {
                activeBody = MobileNowPlayingQueuePanel(
                  controller: controller,
                  track: track,
                  playerState: playerState,
                  knownInPlaylistIds: widget.knownInPlaylistIds,
                  onClosePanel: () => setState(() => _activeSideTab = null),
                  onOpenOverflow: widget.onOpenOverflow,
                  onOpenPlaylistPicker: widget.onOpenPlaylistPicker,
                );
              }

              return Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  MobileNowPlayingAmbientBackdrop(
                    controller: controller,
                    track: track,
                    coverTint: coverTint,
                    stagePalette: stagePalette,
                    isDark: isDark,
                    playing: playerState.playing,
                    buffering: playerState.buffering,
                    coverTintOverride: widget.coverSampleColorOverride,
                  ),
                  if (showCoverView && !clipActive)
                    Positioned(
                      top: 0.0,
                      left: 0.0,
                      right: 0.0,
                      height: coverHeight,
                      child: AnimatedSwitcher(
                        duration: const Duration(milliseconds: 280),
                        switchInCurve: Curves.easeOutCubic,
                        switchOutCurve: Curves.easeInCubic,
                        transitionBuilder: (Widget child, Animation<double> anim) {
                          final slide = Tween<Offset>(
                            begin: Offset(0.16 * _lastTrackSwipeDir, 0.0),
                            end: Offset.zero,
                          ).animate(anim);
                          return FadeTransition(
                            opacity: anim,
                            child: SlideTransition(position: slide, child: child),
                          );
                        },
                        child: MobileNowPlayingCoverStage(
                          key: ValueKey<String>('mobile_np_cover_${track.id}'),
                          controller: controller,
                          track: track,
                          coverTint: coverTint,
                          isDark: isDark,
                          dragOffsetX: _dragOffsetX,
                          onHorizontalDragUpdate: _handleHorizontalDragUpdate,
                          onHorizontalDragEnd: _handleHorizontalDragEnd,
                          onHorizontalDragCancel: _handleHorizontalDragCancel,
                        ),
                      ),
                    ),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Expanded(
                        child: TweenAnimationBuilder<double>(
                          key: ValueKey<String>(
                            'mobile_np_panel_${_activeSideTab?.name ?? 'cover'}',
                          ),
                          tween: Tween<double>(begin: 0.0, end: 1.0),
                          duration: const Duration(milliseconds: 220),
                          curve: Curves.easeOutCubic,
                          builder: (BuildContext ctx, double t, Widget? child) {
                            return Opacity(
                              opacity: t.clamp(0.0, 1.0),
                              child: FractionalTranslation(
                                translation: Offset(0.0, 0.025 * (1.0 - t)),
                                child: child,
                              ),
                            );
                          },
                          child: activeBody,
                        ),
                      ),
                      SafeArea(
                        top: false,
                        child: GestureDetector(
                          behavior: HitTestBehavior.translucent,
                          onVerticalDragEnd: (DragEndDetails d) {
                            final v = d.primaryVelocity ?? 0.0;
                            if (v < -300.0 && _activeSideTab == null) {
                              _toggleSideTab(FusedPillTab.queue);
                            } else if (v > 300.0 && _activeSideTab != null) {
                              _toggleSideTab(_activeSideTab!);
                            }
                          },
                          child: Padding(
                            padding: EdgeInsets.fromLTRB(
                              24.0,
                              compactHeight ? 10.0 : 12.0,
                              24.0,
                              14.0,
                            ),
                            child: FusedNowPlayingPill(
                              activeSideTab: _activeSideTab,
                              focusActive: playerState.focusMode,
                              strings: strings,
                              onToggleLyrics: () =>
                                  _toggleSideTab(FusedPillTab.lyrics),
                              onToggleFocus: () => controller.player.setFocusMode(
                                !playerState.focusMode,
                              ),
                              onToggleQueue: () =>
                                  _toggleSideTab(FusedPillTab.queue),
                            ),
                          ),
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

  Widget _buildCoverControlsStage(
    BuildContext context, {
    required TrackItem track,
    required PlayerStateSnapshot playerState,
    required bool clipActive,
    required bool isLiked,
    required bool isInPlaylist,
    required bool isDownloaded,
    required bool isDownloading,
    required bool overLightArtwork,
    required bool compactHeight,
  }) {
    final controller = widget.controller;
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final focusLine = _resolveFocusLyricLine(playerState);
    final remoteLabel = resolveMobileRemoteDeviceLabel(controller);
    final isRemote = remoteLabel != null && remoteLabel.trim().isNotEmpty;
    final outputLabel = _resolveOutputLabel(playerState);
    final outputGlyph = _resolveOutputGlyph(playerState, isRemote);
    final errorMsg = playerState.playbackError?.trim();

    final primaryArtist = track.effectiveArtists.isNotEmpty
        ? track.effectiveArtists.first
        : null;
    final effectiveArtistId = (track.artistId?.trim().isNotEmpty ?? false)
        ? track.artistId!.trim()
        : (primaryArtist?.id.trim() ?? '');
    final canOpenArtist = effectiveArtistId.isNotEmpty;

    final controlsBody = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (focusLine != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 10.0),
            child: Text(
              focusLine,
              key: const ValueKey<String>('mobile_np_focus_lyric'),
              textAlign: TextAlign.center,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: SeaowTypography.sectionTitle.copyWith(
                fontSize: 18.0,
                height: 24.0 / 18.0,
                color: scheme.onSurface,
              ),
            ),
          ),
        Text(
          sanitizeDisplayText(track.title),
          key: const ValueKey<String>('mobile_np_title'),
          textAlign: TextAlign.center,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: SeaowTypography.nowPlayingTitle.copyWith(
            fontSize: compactHeight ? 22.0 : 26.0,
            color: scheme.onSurface,
          ),
        ),
        Center(
          child: InkWell(
            key: const ValueKey<String>('mobile_np_artist_btn'),
            borderRadius: SeaowShapes.fullRadius,
            onTap: canOpenArtist
                ? () {
                    widget.onCollapse();
                    widget.onOpenArtist(
                      effectiveArtistId,
                      track.artist.trim().isNotEmpty
                          ? track.artist
                          : (primaryArtist?.name ?? strings.fallbackArtistTitle),
                      track.cover,
                    );
                  }
                : null,
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 40.0),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12.0,
                  vertical: 6.0,
                ),
                child: Align(
                  widthFactor: 1.0,
                  alignment: Alignment.center,
                  child: Text(
                    sanitizeDisplayText(track.artist),
                    textAlign: TextAlign.center,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.trackSubtitle.copyWith(
                      fontSize: 14.0,
                      fontWeight: FontWeight.w500,
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        Row(
          mainAxisAlignment: MainAxisAlignment.center,
          children: <Widget>[
            IconButton(
              key: const ValueKey<String>('mobile_np_like_btn'),
              tooltip: isLiked ? strings.menuRemoveLiked : strings.menuAddLiked,
              onPressed: () {
                unawaited(HapticFeedback.lightImpact());
                unawaited(controller.library.toggleLike(track));
              },
              style: IconButton.styleFrom(
                minimumSize: const Size.square(42.0),
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              icon: SeaowAnimatedHeartIcon(
                liked: isLiked,
                size: 22.0,
                likedColor: scheme.primary,
                unlikedColor: scheme.onSurfaceVariant,
              ),
            ),
            const SizedBox(width: 8.0),
            IconButton(
              key: const ValueKey<String>('mobile_np_playlist_btn'),
              tooltip: isInPlaylist
                  ? strings.menuManagePlaylists
                  : strings.menuAddPlaylist,
              onPressed: () => widget.onOpenPlaylistPicker(track),
              style: IconButton.styleFrom(
                minimumSize: const Size.square(42.0),
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              icon: SeaowIcon(
                isInPlaylist ? SeaowIcons.playlistDone : SeaowIcons.playlistAdd,
                size: 22.0,
                color: isInPlaylist ? null : scheme.onSurfaceVariant,
              ),
            ),
          ],
        ),
        SizedBox(height: compactHeight ? 4.0 : 10.0),
        PixelWaveScrubber(
          key: const ValueKey<String>('mobile_np_scrubber'),
          positionSeconds: playerState.positionSeconds,
          durationSeconds: playerState.durationSeconds,
          playing: playerState.playing,
          buffering: playerState.buffering,
          showTimestamps: true,
          height: 44.0,
          onSeek: (double seconds) => unawaited(controller.player.seek(seconds)),
        ),
        SizedBox(height: compactHeight ? 2.0 : 4.0),
        MobileNowPlayingOutputPill(
          prefix: strings.devicesPlayingOnPrefix,
          outputLabel: outputLabel,
          outputGlyph: outputGlyph,
          isRemote: isRemote,
          onTap: widget.onOpenDevices,
        ),
        SizedBox(height: compactHeight ? 2.0 : 6.0),
        MobileNowPlayingTransportRow(controller: controller, playerState: playerState),
        SizedBox(height: compactHeight ? 8.0 : 16.0),
      ],
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        MobileNowPlayingTopBar(
          controller: controller,
          track: track,
          playerState: playerState,
          isDownloaded: isDownloaded,
          isDownloading: isDownloading,
          overLightArtwork: overLightArtwork,
          onCollapse: widget.onCollapse,
          onOpenOverflow: () => widget.onOpenOverflow(track),
        ),
        if (errorMsg != null && errorMsg.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(20.0, 4.0, 20.0, 0.0),
            child: Container(
              key: const ValueKey<String>('mobile_np_error_banner'),
              padding: const EdgeInsets.symmetric(horizontal: 14.0, vertical: 8.0),
              decoration: BoxDecoration(
                color: scheme.errorContainer,
                borderRadius: SeaowShapes.mdRadius,
              ),
              child: Text(
                sanitizeDisplayText(errorMsg),
                textAlign: TextAlign.center,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: SeaowTypography.trackSubtitle.copyWith(color: scheme.onErrorContainer),
              ),
            ),
          ),
        if (clipActive)
          Expanded(
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16.0, vertical: 12.0),
              child: MobileNowPlayingClipStage(
                controller: controller,
                track: track,
                clipState: playerState.videoClipState,
                positionSeconds: playerState.positionSeconds,
                playing: playerState.playing,
                lifecyclePaused: _clipLifecyclePaused,
                videoClipViewBuilder: widget.videoClipViewBuilder,
              ),
            ),
          )
        else
          Expanded(
            child: GestureDetector(
              dragStartBehavior: DragStartBehavior.down,
              behavior: HitTestBehavior.translucent,
              onHorizontalDragUpdate: _handleHorizontalDragUpdate,
              onHorizontalDragEnd: _handleHorizontalDragEnd,
              onHorizontalDragCancel: _handleHorizontalDragCancel,
              onVerticalDragUpdate: _handleVerticalDragUpdate,
              onVerticalDragEnd: _handleVerticalDragEnd,
              onVerticalDragCancel: _handleVerticalDragCancel,
              child: const SizedBox.expand(),
            ),
          ),
        Flexible(
          flex: 0,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 24.0),
            child: compactHeight
                ? SingleChildScrollView(
                    physics: const ClampingScrollPhysics(),
                    child: controlsBody,
                  )
                : controlsBody,
          ),
        ),
      ],
    );
  }
}
