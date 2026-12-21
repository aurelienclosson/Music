import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/lyrics_panel.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';
import 'desktop_sanctuary_panels.dart';

/// Full-bleed Desktop expanded Sanctuary view featuring pure GPU blurred
/// ambient aura, seamless cover dissolve with theme-polarity protective scrim,
/// centered transport with 56px round primary FAB, borderless unboxed lyrics
/// or live queue, and strictly 2 bottom tabs (Lyrics | Queue).
class DesktopSanctuaryView extends StatelessWidget {
  const DesktopSanctuaryView({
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
        controller,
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
        final compact =
            controller.settings.settings.density == UiDensity.compact;
        final isLyricsTab = state.desktopTab == DesktopPlayerTab.lyrics;
        final isLiked =
            track != null &&
            (track.isLiked || controller.library.isLiked(track.id));
        final isOffline =
            track != null &&
            (track.isOffline || controller.library.isDownloaded(track.id));
        final activeRemote = findActiveDesktopRemoteDevice(controller.social);
        final surface = scheme.surface;

        return Scaffold(
          key: const ValueKey<String>('desktop_sanctuary_root'),
          backgroundColor: surface,
          body: LayoutBuilder(
            builder: (BuildContext context, BoxConstraints constraints) {
              final stageH = constraints.maxHeight;
              final leftStageWidth = constraints.maxWidth * 0.56;
              final textScale = math.max(
                1.0,
                MediaQuery.textScalerOf(context).scale(14.0) / 14.0,
              );
              final controlsReserve = 368.0 + (textScale - 1.0) * 180.0;
              final controlsTop = (stageH - controlsReserve).clamp(
                56.0,
                stageH * 0.58,
              );
              final dissolveStart = (controlsTop - 124.0).clamp(
                0.0,
                stageH * 0.44,
              );
              final cNorm = stageH > 0.0
                  ? (controlsTop / stageH).clamp(0.05, 0.90)
                  : 0.58;
              final dNorm = stageH > 0.0
                  ? (dissolveStart / stageH).clamp(0.0, cNorm - 0.02)
                  : 0.44;
              final midNorm = (dNorm + (cNorm - dNorm) * 0.55).clamp(
                dNorm + 0.01,
                cNorm,
              );
              final lowNorm = (cNorm + 0.16).clamp(cNorm + 0.02, 0.96);
              final bandHeight = (stageH - dissolveStart).clamp(0.0, stageH);
              final cLocal = bandHeight > 0.0
                  ? ((controlsTop - dissolveStart) / bandHeight).clamp(
                      0.10,
                      0.55,
                    )
                  : 0.25;
              final midLocal = cLocal * 0.52;
              final afterLocal = (cLocal + (1.0 - cLocal) * 0.35).clamp(
                cLocal + 0.05,
                0.85,
              );
              final rightInset = constraints.maxWidth < 960.0 ? 24.0 : 56.0;

              return Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  ColoredBox(color: surface),
                  if (track != null)
                    IgnorePointer(
                      child: ClipRect(
                        child: ImageFiltered(
                          imageFilter: ui.ImageFilter.blur(
                            sigmaX: 52.0,
                            sigmaY: 52.0,
                          ),
                          child: Opacity(
                            opacity: isDark ? 0.22 : 0.14,
                            child: SeaowArtwork(
                              coverUrl: track.cover,
                              bridge: controller.bridge,
                              borderRadius: 0.0,
                              fit: BoxFit.cover,
                              seedId: track.id,
                            ),
                          ),
                        ),
                      ),
                    ),
                  IgnorePointer(
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.centerLeft,
                          end: Alignment.centerRight,
                          colors: isDark
                              ? <Color>[
                                  surface.withValues(alpha: 0.16),
                                  surface.withValues(alpha: 0.72),
                                  surface.withValues(alpha: 0.90),
                                  surface.withValues(alpha: 0.94),
                                ]
                              : <Color>[
                                  surface.withValues(alpha: 0.12),
                                  surface.withValues(alpha: 0.74),
                                  surface.withValues(alpha: 0.92),
                                  surface.withValues(alpha: 0.96),
                                ],
                          stops: const <double>[0.0, 0.45, 0.75, 1.0],
                        ),
                      ),
                    ),
                  ),
                  Positioned(
                    left: 0.0,
                    top: 0.0,
                    bottom: 0.0,
                    width: leftStageWidth,
                    child: IgnorePointer(
                      child: ShaderMask(
                        key: const ValueKey<String>(
                          'desktop_sanctuary_artwork_dissolve',
                        ),
                        blendMode: BlendMode.dstIn,
                        shaderCallback: (Rect bounds) {
                          return LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: const <Color>[
                              Color(0xFF000000),
                              Color(0xF5000000),
                              Color(0xBD000000),
                              Color(0x6B000000),
                              Color(0x1F000000),
                              Color(0x00000000),
                            ],
                            stops: <double>[
                              0.0,
                              dNorm,
                              midNorm,
                              cNorm,
                              lowNorm,
                              1.0,
                            ],
                          ).createShader(bounds);
                        },
                        child: ShaderMask(
                          blendMode: BlendMode.dstIn,
                          shaderCallback: (Rect bounds) {
                            return const LinearGradient(
                              begin: Alignment.centerLeft,
                              end: Alignment.centerRight,
                              colors: <Color>[
                                Color(0xFF000000),
                                Color(0xFF000000),
                                Color(0xB8000000),
                                Color(0x5C000000),
                                Color(0x1A000000),
                                Color(0x00000000),
                                Color(0x00000000),
                              ],
                              stops: <double>[
                                0.0,
                                0.42,
                                0.62,
                                0.78,
                                0.90,
                                0.96,
                                1.0,
                              ],
                            ).createShader(bounds);
                          },
                          child: SeaowArtwork(
                            coverUrl: track?.cover,
                            bridge: controller.bridge,
                            borderRadius: 0.0,
                            fit: BoxFit.cover,
                            seedId: track?.id ?? 'sanctuary_stage',
                          ),
                        ),
                      ),
                    ),
                  ),
                  Positioned(
                    left: 0.0,
                    right: 0.0,
                    top: 0.0,
                    height: 96.0,
                    child: IgnorePointer(
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: <Color>[
                              surface.withValues(alpha: 0.36),
                              surface.withValues(alpha: 0.12),
                              surface.withValues(alpha: 0.0),
                            ],
                            stops: const <double>[0.0, 0.55, 1.0],
                          ),
                        ),
                      ),
                    ),
                  ),
                  Positioned(
                    left: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    height: bandHeight,
                    child: IgnorePointer(
                      child: DecoratedBox(
                        key: const ValueKey<String>(
                          'desktop_sanctuary_bottom_scrim',
                        ),
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: isDark
                                ? <Color>[
                                    surface.withValues(alpha: 0.0),
                                    surface.withValues(alpha: 0.28),
                                    surface.withValues(alpha: 0.66),
                                    surface.withValues(alpha: 0.84),
                                    surface.withValues(alpha: 0.93),
                                    surface.withValues(alpha: 0.97),
                                  ]
                                : <Color>[
                                    surface.withValues(alpha: 0.0),
                                    surface.withValues(alpha: 0.30),
                                    surface.withValues(alpha: 0.68),
                                    surface.withValues(alpha: 0.85),
                                    surface.withValues(alpha: 0.94),
                                    surface.withValues(alpha: 0.97),
                                  ],
                            stops: <double>[
                              0.0,
                              midLocal,
                              cLocal,
                              afterLocal,
                              0.88,
                              1.0,
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                  Column(
                    children: <Widget>[
                      _SanctuaryTopBar(
                        controller: controller,
                        activeRemote: activeRemote,
                        actions: actions,
                      ),
                      Expanded(
                        child: Row(
                          children: <Widget>[
                            Expanded(
                              flex: 46,
                              child: DesktopSanctuaryLeftControls(
                                controller: controller,
                                isLiked: isLiked,
                                isOffline: isOffline,
                                actions: actions,
                              ),
                            ),
                            Expanded(
                              flex: 54,
                              child: Padding(
                                padding: EdgeInsets.fromLTRB(
                                  16.0,
                                  12.0,
                                  rightInset,
                                  94.0,
                                ),
                                child: isLyricsTab
                                    ? LyricsPanel(
                                        lyrics: state.lyrics.data,
                                        positionSeconds: state.positionSeconds,
                                        strings: strings,
                                        loading: state.lyrics.loading,
                                        hasTrack: state.hasTrack,
                                        errorMessage: state.lyrics.error,
                                        desktop: true,
                                        centered: true,
                                        horizontalPadding: 24.0,
                                        lineSpacing: 18.0,
                                        onSeekLine: (double seconds) {
                                          unawaited(player.seek(seconds));
                                        },
                                      )
                                    : DesktopSanctuaryQueuePane(
                                        controller: controller,
                                        compact: compact,
                                        actions: actions,
                                      ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  Positioned(
                    left: 0.0,
                    right: 0.0,
                    bottom: 24.0,
                    child: Center(
                      child: Container(
                        padding: const EdgeInsets.all(4.0),
                        decoration: BoxDecoration(
                          color: scheme.surfaceContainerHigh.withValues(
                            alpha: isDark ? 0.90 : 0.94,
                          ),
                          borderRadius: SeaowShapes.fullRadius,
                          border: Border.all(color: ext.borderHairline),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            _SanctuaryTabPill(
                              key: const ValueKey<String>(
                                'desktop_sanctuary_tab_lyrics',
                              ),
                              glyph: SeaowIcons.lyrics,
                              label: strings.tabLyrics,
                              selected: isLyricsTab,
                              onTap: () => player.setDesktopTab(
                                DesktopPlayerTab.lyrics,
                              ),
                            ),
                            const SizedBox(width: 4.0),
                            _SanctuaryTabPill(
                              key: const ValueKey<String>(
                                'desktop_sanctuary_tab_queue',
                              ),
                              glyph: SeaowIcons.queue,
                              label: strings.tabQueue,
                              selected: !isLyricsTab,
                              onTap: () =>
                                  player.setDesktopTab(DesktopPlayerTab.queue),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              );
            },
          ),
        );
      },
    );
  }
}

class _SanctuaryTopBar extends StatelessWidget {
  const _SanctuaryTopBar({
    required this.controller,
    required this.activeRemote,
    required this.actions,
  });

  final AppController controller;
  final ConnectDevice? activeRemote;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final maximized = controller.isWindowMaximized;

    return SizedBox(
      height: 56.0,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Positioned.fill(
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onPanStart: (_) {
                unawaited(
                  controller.desktopWindow?.startDrag() ?? Future<void>.value(),
                );
              },
              onDoubleTap: () {
                unawaited(
                  controller.desktopWindow?.toggleMaximize() ??
                      Future<void>.value(),
                );
              },
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 18.0),
            child: Row(
            children: <Widget>[
              Tooltip(
                message: DesktopTooltips.collapsePlayer(strings),
                child: Material(
                  color: isDark
                      ? const Color(0xA8221C19)
                      : const Color(0xD9FFF8F4),
                  shape: SeaowShapes.circleShape,
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    key: const ValueKey<String>(
                      'desktop_sanctuary_collapse_btn',
                    ),
                    onTap: () => controller.player.setExpandedSanctuary(false),
                    customBorder: SeaowShapes.circleShape,
                    child: SizedBox(
                      width: 36.0,
                      height: 36.0,
                      child: Center(
                        child: SeaowIcon(
                          SeaowIcons.chevronDown,
                          size: 18.0,
                          color: scheme.onSurface,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 12.0),
              Expanded(
                child: activeRemote == null
                    ? const SizedBox.shrink()
                    : Align(
                        alignment: Alignment.centerRight,
                        child: Padding(
                          padding: const EdgeInsets.only(right: 6.0),
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 220.0),
                            child: Material(
                              key: const ValueKey<String>(
                                'desktop_sanctuary_output_pill',
                              ),
                              color: scheme.surfaceContainerHigh.withValues(
                                alpha: 0.90,
                              ),
                              shape: SeaowShapes.pillShape,
                              clipBehavior: Clip.antiAlias,
                              child: InkWell(
                                onTap: actions.onToggleDevicesPopover,
                                customBorder: SeaowShapes.pillShape,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 12.0,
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
                                            activeRemote!.deviceName,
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
                        ),
                      ),
              ),
              IconButton(
                tooltip: strings.sysMiniPlayer,
                onPressed: () {
                  unawaited(controller.toggleMiniMode(enabled: true));
                },
                icon: SeaowIcon(
                  SeaowIcons.miniPlayer,
                  size: 18.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
              IconButton(
                tooltip: DesktopTooltips.minimize(strings),
                onPressed: () {
                  unawaited(
                    controller.desktopWindow?.minimize() ?? Future<void>.value(),
                  );
                },
                icon: SeaowIcon(
                  SeaowIcons.minimize,
                  size: 14.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
              IconButton(
                tooltip: DesktopTooltips.maximize(strings, maximized: maximized),
                onPressed: () {
                  unawaited(
                    controller.desktopWindow?.toggleMaximize() ??
                        Future<void>.value(),
                  );
                },
                icon: SeaowIcon(
                  maximized ? SeaowIcons.restore : SeaowIcons.maximize,
                  size: 14.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
              IconButton(
                tooltip: DesktopTooltips.close(strings),
                onPressed: () {
                  unawaited(controller.handleDesktopCloseRequested());
                },
                icon: SeaowIcon(
                  SeaowIcons.close,
                  size: 14.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
        ],
      ),
    );
  }
}

class _SanctuaryTabPill extends StatelessWidget {
  const _SanctuaryTabPill({
    super.key,
    required this.glyph,
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final SeaowIconGlyph glyph;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: selected ? scheme.secondaryContainer : Colors.transparent,
      shape: SeaowShapes.pillShape,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        customBorder: SeaowShapes.pillShape,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 22.0, vertical: 10.0),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              SeaowIcon(
                glyph,
                size: 16.0,
                color: selected
                    ? scheme.onSecondaryContainer
                    : scheme.onSurfaceVariant,
              ),
              const SizedBox(width: 8.0),
              Text(
                label,
                style: SeaowTypography.pillButton.copyWith(
                  fontSize: 13.5,
                  color: selected
                      ? scheme.onSecondaryContainer
                      : scheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
