import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/player_state.dart';
import '../models/update_state.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/pixel_wave_scrubber.dart';
import '../widgets/play_fab.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';

export 'mobile_browse_widgets.dart'
    show MobileAccountAvatarButton, MobileOtaUpdateBanner;

/// Top-level mobile navigation tabs housed inside the floating bottom capsule.
enum MobileNavTab { home, search, library }

/// Stacked floating bottom chrome: discreet OTA banner, swipe-to-skip &
/// swipe-up-to-expand Mini-Player, and the 3-tab navigation capsule.
class MobileBottomChromeStack extends StatelessWidget {
  const MobileBottomChromeStack({
    super.key,
    required this.activeTab,
    required this.onSelectTab,
    required this.playerState,
    required this.updateState,
    required this.showUpdateBanner,
    required this.strings,
    required this.bridge,
    required this.onExpandPlayer,
    required this.onTogglePlayPause,
    required this.onSkipNext,
    required this.onSkipPrevious,
    required this.onOpenDevices,
    required this.onUpdateAction,
    required this.onDismissUpdate,
    this.tabPageProgress,
    this.isCurrentTrackOffline = false,
    this.activeRemoteDeviceLabel,
  });

  final MobileNavTab activeTab;
  final ValueChanged<MobileNavTab> onSelectTab;
  final PlayerStateSnapshot playerState;
  final UpdateState updateState;
  final bool showUpdateBanner;
  final SeaowStrings strings;
  final SeaowCoreBridge bridge;
  final double? tabPageProgress;
  final bool isCurrentTrackOffline;
  final String? activeRemoteDeviceLabel;
  final VoidCallback onExpandPlayer;
  final VoidCallback onTogglePlayPause;
  final VoidCallback onSkipNext;
  final VoidCallback onSkipPrevious;
  final VoidCallback onOpenDevices;
  final VoidCallback onUpdateAction;
  final VoidCallback onDismissUpdate;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final showBanner = showUpdateBanner && !updateState.isStoreManaged;
    final hasTrack = playerState.currentTrack != null;

    return Stack(
      alignment: Alignment.bottomCenter,
      children: <Widget>[
        Positioned.fill(
          child: IgnorePointer(
            child: DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  stops: const <double>[0.0, 0.34, 0.72, 1.0],
                  colors: <Color>[
                    scheme.surface.withValues(alpha: 0.0),
                    scheme.surface.withValues(alpha: 0.78),
                    scheme.surface.withValues(alpha: 0.96),
                    scheme.surface,
                  ],
                ),
              ),
            ),
          ),
        ),
        SafeArea(
          top: false,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(14.0, 12.0, 14.0, 10.0),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: <Widget>[
                if (showBanner) ...<Widget>[
                  MobileOtaUpdateBanner(
                    state: updateState,
                    strings: strings,
                    onAction: onUpdateAction,
                    onDismiss: onDismissUpdate,
                  ),
                  const SizedBox(height: 8.0),
                ],
                AnimatedSwitcher(
                  duration: const Duration(milliseconds: 240),
                  switchInCurve: Curves.easeOutCubic,
                  switchOutCurve: Curves.easeInCubic,
                  transitionBuilder:
                      (Widget child, Animation<double> animation) {
                        final slide = Tween<Offset>(
                          begin: const Offset(0.0, 0.25),
                          end: Offset.zero,
                        ).animate(animation);
                        return FadeTransition(
                          opacity: animation,
                          child: SlideTransition(position: slide, child: child),
                        );
                      },
                  child: hasTrack
                      ? Padding(
                          key: const ValueKey<String>(
                            'mobile_mini_player_slot',
                          ),
                          padding: const EdgeInsets.only(bottom: 8.0),
                          child: MobileFloatingMiniPlayer(
                            snapshot: playerState,
                            strings: strings,
                            bridge: bridge,
                            isOfflineTrack: isCurrentTrackOffline,
                            activeRemoteDeviceLabel: activeRemoteDeviceLabel,
                            onExpand: onExpandPlayer,
                            onTogglePlayPause: onTogglePlayPause,
                            onSkipNext: onSkipNext,
                            onSkipPrevious: onSkipPrevious,
                            onOpenDevices: onOpenDevices,
                          ),
                        )
                      : const SizedBox.shrink(
                          key: ValueKey<String>('mobile_mini_player_empty'),
                        ),
                ),
                MobileFloatingNavCapsule(
                  activeTab: activeTab,
                  tabPageProgress: tabPageProgress,
                  strings: strings,
                  onSelectTab: onSelectTab,
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// Floating 24dp rounded Mini-Player supporting 1:1 horizontal swipe-to-skip,
/// vertical swipe-up-to-expand, round 42dp Play/Pause FAB, devices trigger,
/// and harmoniously inset slim wavy progress bar.
class MobileFloatingMiniPlayer extends StatefulWidget {
  const MobileFloatingMiniPlayer({
    super.key,
    required this.snapshot,
    required this.strings,
    required this.bridge,
    required this.onExpand,
    required this.onTogglePlayPause,
    required this.onSkipNext,
    required this.onSkipPrevious,
    required this.onOpenDevices,
    this.isOfflineTrack = false,
    this.activeRemoteDeviceLabel,
  });

  final PlayerStateSnapshot snapshot;
  final SeaowStrings strings;
  final SeaowCoreBridge bridge;
  final bool isOfflineTrack;
  final String? activeRemoteDeviceLabel;
  final VoidCallback onExpand;
  final VoidCallback onTogglePlayPause;
  final VoidCallback onSkipNext;
  final VoidCallback onSkipPrevious;
  final VoidCallback onOpenDevices;

  @override
  State<MobileFloatingMiniPlayer> createState() =>
      _MobileFloatingMiniPlayerState();
}

class _MobileFloatingMiniPlayerState extends State<MobileFloatingMiniPlayer> {
  static const double _swipeThreshold = 52.0;
  static const double _minFlickDistance = 30.0;
  static const double _swipeVelocityThreshold = 380.0;
  double? _dragStartX;
  double _dragDx = 0.0;
  double _dragDy = 0.0;
  bool _draggingHorizontal = false;
  bool _draggingVertical = false;
  bool _hapticFired = false;
  int _lastSwipeDirection = 1;

  void _handleHorizontalUpdate(DragUpdateDetails details) {
    final rawDx = _dragStartX != null
        ? (details.globalPosition.dx - _dragStartX!)
        : (_dragDx + details.delta.dx);
    final clamped = rawDx.clamp(-140.0, 140.0);
    if (clamped.abs() >= _swipeThreshold && !_hapticFired) {
      _hapticFired = true;
      unawaited(HapticFeedback.selectionClick());
    } else if (clamped.abs() < _swipeThreshold - 10.0 && _hapticFired) {
      _hapticFired = false;
    }
    setState(() {
      _draggingHorizontal = true;
      _dragDx = clamped;
    });
  }

  void _handleHorizontalEnd(DragEndDetails details) {
    final velocity = details.primaryVelocity ?? 0.0;
    final dx = _dragDx;
    _dragStartX = null;
    _hapticFired = false;
    final next =
        dx <= -_swipeThreshold ||
        (dx <= -_minFlickDistance && velocity < -_swipeVelocityThreshold);
    final prev =
        dx >= _swipeThreshold ||
        (dx >= _minFlickDistance && velocity > _swipeVelocityThreshold);
    setState(() {
      _draggingHorizontal = false;
      _dragDx = 0.0;
      if (next) _lastSwipeDirection = 1;
      if (prev) _lastSwipeDirection = -1;
    });
    if (next) {
      widget.onSkipNext();
    } else if (prev) {
      widget.onSkipPrevious();
    }
  }

  void _handleVerticalUpdate(DragUpdateDetails details) {
    final next = (_dragDy + details.delta.dy).clamp(-48.0, 8.0);
    setState(() {
      _draggingVertical = true;
      _dragDy = next;
    });
  }

  void _handleVerticalEnd(DragEndDetails details) {
    final dy = _dragDy;
    final vy = details.primaryVelocity ?? 0.0;
    final shouldExpand = dy <= -24.0 || vy < -300.0;
    setState(() {
      _draggingVertical = false;
      _dragDy = 0.0;
    });
    if (shouldExpand) {
      unawaited(HapticFeedback.selectionClick());
      widget.onExpand();
    }
  }

  SeaowIconGlyph _outputGlyph(bool isRemote, String? kind) {
    if (isRemote) {
      return SeaowIcons.devices;
    }
    return kind == 'bluetooth' ? SeaowIcons.bluetooth : SeaowIcons.headphones;
  }

  @override
  Widget build(BuildContext context) {
    final track = widget.snapshot.currentTrack;
    if (track == null) {
      return const SizedBox.shrink();
    }
    final scheme = Theme.of(context).colorScheme;
    final explicitRemote = sanitizeDisplayText(
      widget.activeRemoteDeviceLabel ?? '',
    ).trim();
    final isRemote = explicitRemote.isNotEmpty;
    final remoteLabel = explicitRemote;
    final outputKind = widget.snapshot.activeOutputKind?.trim().toLowerCase();
    final outputHighlighted =
        isRemote || outputKind == 'bluetooth' || outputKind == 'wired';
    final isOffline = !isRemote && (widget.isOfflineTrack || track.isOffline);

    return AnimatedContainer(
      duration: _draggingVertical
          ? Duration.zero
          : const Duration(milliseconds: 220),
      curve: Curves.easeOutCubic,
      transform: Matrix4.translationValues(0.0, _dragDy * 0.45, 0.0),
      child: ConstrainedBox(
        key: const ValueKey<String>('mobile_mini_player'),
        constraints: const BoxConstraints(maxWidth: 460.0),
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: scheme.surfaceContainerHigh,
            borderRadius: SeaowShapes.miniPlayerRadius,
            border: Border.all(
              color: scheme.outlineVariant.withValues(alpha: 0.62),
            ),
            boxShadow: const <BoxShadow>[
              BoxShadow(
                color: Color(0x42000000),
                blurRadius: 16.0,
                offset: Offset(0.0, 5.0),
              ),
            ],
          ),
          child: ClipRRect(
            borderRadius: SeaowShapes.miniPlayerRadius,
            clipBehavior: Clip.antiAlias,
            child: Material(
              type: MaterialType.transparency,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                dragStartBehavior: DragStartBehavior.down,
                onTap: widget.onExpand,
                onHorizontalDragDown: (DragDownDetails d) {
                  _dragStartX = d.globalPosition.dx;
                  _dragDx = 0.0;
                  _hapticFired = false;
                },
                onHorizontalDragUpdate: _handleHorizontalUpdate,
                onHorizontalDragCancel: () {
                  _dragStartX = null;
                  _hapticFired = false;
                  if (_dragDx != 0.0 || _draggingHorizontal) {
                    setState(() {
                      _draggingHorizontal = false;
                      _dragDx = 0.0;
                    });
                  }
                },
                onHorizontalDragEnd: _handleHorizontalEnd,
                onVerticalDragUpdate: _handleVerticalUpdate,
                onVerticalDragEnd: _handleVerticalEnd,
                onVerticalDragCancel: () {
                  if (_dragDy != 0.0 || _draggingVertical) {
                    setState(() {
                      _draggingVertical = false;
                      _dragDy = 0.0;
                    });
                  }
                },
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Padding(
                      padding: const EdgeInsets.fromLTRB(10.0, 8.0, 8.0, 4.0),
                      child: Row(
                        children: <Widget>[
                          Expanded(
                            child: ClipRect(
                              child: AnimatedContainer(
                                duration: _draggingHorizontal
                                    ? Duration.zero
                                    : const Duration(milliseconds: 220),
                                curve: Curves.easeOutBack,
                                transform: Matrix4.translationValues(
                                  _dragDx * 0.42,
                                  0.0,
                                  0.0,
                                ),
                                child: AnimatedSwitcher(
                                  duration: const Duration(milliseconds: 220),
                                  switchInCurve: Curves.easeOutCubic,
                                  switchOutCurve: Curves.easeInCubic,
                                  transitionBuilder:
                                      (
                                        Widget child,
                                        Animation<double> animation,
                                      ) {
                                        final slide = Tween<Offset>(
                                          begin: Offset(
                                            0.14 * _lastSwipeDirection,
                                            0.0,
                                          ),
                                          end: Offset.zero,
                                        ).animate(animation);
                                        return FadeTransition(
                                          opacity: animation,
                                          child: SlideTransition(
                                            position: slide,
                                            child: child,
                                          ),
                                        );
                                      },
                                  child: Row(
                                    key: ValueKey<String>(
                                      'mini_track_${track.id}',
                                    ),
                                    children: <Widget>[
                                      SeaowArtwork(
                                        coverUrl: track.cover,
                                        bridge: widget.bridge,
                                        size: 44.0,
                                        borderRadius: SeaowShapes.md,
                                        seedId: track.id,
                                        hue: track.hue.toDouble(),
                                        overlay: widget.snapshot.playing
                                            ? ColoredBox(
                                                color: SeaowDarkColors
                                                    .background
                                                    .withValues(alpha: 0.52),
                                                child: const Center(
                                                  child: SeaowEqualizerBars(
                                                    playing: true,
                                                    size: 14.0,
                                                    color:
                                                        SeaowDarkColors.primary,
                                                  ),
                                                ),
                                              )
                                            : null,
                                      ),
                                      const SizedBox(width: 10.0),
                                      Expanded(
                                        child: Column(
                                          mainAxisSize: MainAxisSize.min,
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          children: <Widget>[
                                            Text(
                                              sanitizeDisplayText(track.title),
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: SeaowTypography.trackTitle
                                                  .copyWith(
                                                    color: scheme.onSurface,
                                                  ),
                                            ),
                                            const SizedBox(height: 1.0),
                                            Row(
                                              children: <Widget>[
                                                if (isOffline)
                                                  const Padding(
                                                    padding: EdgeInsets.only(
                                                      right: 4.0,
                                                    ),
                                                    child: SeaowIcon(
                                                      SeaowIcons.downloadDone,
                                                      key: ValueKey<String>(
                                                        'mobile_mini_offline_badge',
                                                      ),
                                                      size: 14.0,
                                                    ),
                                                  ),
                                                Expanded(
                                                  child: Text(
                                                    isRemote
                                                        ? remoteLabel
                                                        : sanitizeDisplayText(
                                                            track.artist,
                                                          ),
                                                    maxLines: 1,
                                                    overflow:
                                                        TextOverflow.ellipsis,
                                                    style: SeaowTypography
                                                        .trackSubtitle
                                                        .copyWith(
                                                          color: isRemote
                                                              ? scheme.primary
                                                              : scheme
                                                                    .onSurfaceVariant,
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
                            ),
                          ),
                          IconButton(
                            key: const ValueKey<String>(
                              'mobile_mini_devices_btn',
                            ),
                            tooltip: widget.strings.navDevices,
                            onPressed: widget.onOpenDevices,
                            constraints: const BoxConstraints(
                              minWidth: 40.0,
                              minHeight: 40.0,
                            ),
                            padding: EdgeInsets.zero,
                            style: IconButton.styleFrom(
                              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                            ),
                            icon: SeaowIcon(
                              _outputGlyph(isRemote, outputKind),
                              size: 18.0,
                              color: outputHighlighted
                                  ? scheme.primary
                                  : scheme.onSurfaceVariant,
                            ),
                          ),
                          const SizedBox(width: 2.0),
                          SeaowPlayFab(
                            key: const ValueKey<String>('mobile_mini_play_fab'),
                            size: 42.0,
                            playing: widget.snapshot.playing,
                            buffering: widget.snapshot.buffering,
                            useContainerWhenPaused: true,
                            onPressed: widget.onTogglePlayPause,
                          ),
                          const SizedBox(width: 2.0),
                          IconButton(
                            key: const ValueKey<String>('mobile_mini_next_btn'),
                            onPressed: widget.onSkipNext,
                            constraints: const BoxConstraints(
                              minWidth: 40.0,
                              minHeight: 40.0,
                            ),
                            padding: EdgeInsets.zero,
                            style: IconButton.styleFrom(
                              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                            ),
                            icon: SeaowIcon(
                              SeaowIcons.skipNext,
                              size: 18.0,
                              color: scheme.onSurface,
                            ),
                          ),
                        ],
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.fromLTRB(22.0, 0.0, 22.0, 6.0),
                      child: PixelWaveScrubber(
                        key: const ValueKey<String>('mobile_mini_player_progress'),
                        positionSeconds: widget.snapshot.positionSeconds,
                        durationSeconds: widget.snapshot.durationSeconds,
                        playing: widget.snapshot.playing,
                        buffering: widget.snapshot.buffering,
                        mini: true,
                        height: 8.0,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Floating 3-tab bottom navigation capsule with continuous finger-tracked pill.
class MobileFloatingNavCapsule extends StatelessWidget {
  const MobileFloatingNavCapsule({
    super.key,
    required this.activeTab,
    required this.strings,
    required this.onSelectTab,
    this.tabPageProgress,
  });

  final MobileNavTab activeTab;
  final SeaowStrings strings;
  final ValueChanged<MobileNavTab> onSelectTab;
  final double? tabPageProgress;

  String _label(MobileNavTab tab) => switch (tab) {
    MobileNavTab.home => strings.navHome,
    MobileNavTab.search => strings.navSearch,
    MobileNavTab.library => strings.navLibrary,
  };

  SeaowIconGlyph _glyph(MobileNavTab tab) => switch (tab) {
    MobileNavTab.home => SeaowIcons.home,
    MobileNavTab.search => SeaowIcons.search,
    MobileNavTab.library => SeaowIcons.library,
  };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final pillX = tabPageProgress != null
        ? (-1.0 + tabPageProgress!.clamp(0.0, 2.0))
        : (-1.0 + activeTab.index * 1.0);
    final isContinuous = tabPageProgress != null;

    return ConstrainedBox(
      key: const ValueKey<String>('mobile_bottom_nav_capsule'),
      constraints: const BoxConstraints(maxWidth: 324.0),
      child: SizedBox(
        width: double.infinity,
        height: 58.0,
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: ext.navCapsuleBackground.withValues(alpha: 1.0),
            borderRadius: SeaowShapes.xlRadius,
            border: Border.all(color: ext.navCapsuleRim),
            boxShadow: const <BoxShadow>[
              BoxShadow(color: Color(0x47000000), blurRadius: 18.0, offset: Offset(0.0, 6.0)),
            ],
          ),
          child: Padding(
            padding: const EdgeInsets.all(4.0),
            child: Stack(
              children: <Widget>[
                AnimatedAlign(
                  duration: isContinuous
                      ? Duration.zero
                      : const Duration(milliseconds: 240),
                  curve: Curves.easeOutCubic,
                  alignment: Alignment(pillX, 0.0),
                  child: FractionallySizedBox(
                    widthFactor: 1.0 / 3.0,
                    heightFactor: 1.0,
                    child: DecoratedBox(
                      key: const ValueKey<String>('mobile_nav_active_pill'),
                      decoration: BoxDecoration(
                        color: scheme.secondaryContainer,
                        borderRadius: SeaowShapes.fullRadius,
                      ),
                    ),
                  ),
                ),
                Material(
                  type: MaterialType.transparency,
                  child: Row(
                    children: MobileNavTab.values.map((MobileNavTab tab) {
                      final selected = tab == activeTab;
                      final ink = selected
                          ? scheme.onSecondaryContainer
                          : scheme.onSurfaceVariant;
                      return Expanded(
                        child: InkWell(
                          key: ValueKey<String>('mobile_nav_tab_${tab.name}'),
                          customBorder: SeaowShapes.pillShape,
                          onTap: () {
                            unawaited(HapticFeedback.selectionClick());
                            onSelectTab(tab);
                          },
                          child: Center(
                            child: Padding(
                              padding: const EdgeInsets.symmetric(horizontal: 4.0),
                              child: Column(
                                mainAxisSize: MainAxisSize.min,
                                mainAxisAlignment: MainAxisAlignment.center,
                                children: <Widget>[
                                  SeaowIcon(_glyph(tab), size: 19.0, color: ink),
                                  const SizedBox(height: 2.0),
                                  Text(
                                    _label(tab),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    textAlign: TextAlign.center,
                                    style: SeaowTypography.pillTabLabel.copyWith(
                                      fontWeight: selected
                                          ? FontWeight.w600
                                          : FontWeight.w500,
                                      color: ink,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      );
                    }).toList(growable: false),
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
