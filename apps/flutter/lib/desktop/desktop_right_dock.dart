import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../models/player_state.dart';
import '../models/settings.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/lyrics_panel.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'desktop_nav_models.dart';

/// Optional `340px` right slide-out dock displaying synced Lyrics or the live
/// playback Queue. Defaults to closed until explicitly opened from PlayerBar.
class DesktopRightDock extends StatelessWidget {
  const DesktopRightDock({
    super.key,
    required this.controller,
    required this.actions,
    this.width = 340.0,
  });

  final AppController controller;
  final DesktopShellActions actions;
  final double width;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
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
        final isLyrics = state.desktopTab == DesktopPlayerTab.lyrics;
        final compact =
            controller.settings.settings.density == UiDensity.compact;
        final hasUpcoming =
            state.queue.isNotEmpty &&
            state.currentIndex + 1 < state.queue.length;

        return Container(
          key: const ValueKey<String>('desktop_right_dock'),
          width: width,
          decoration: BoxDecoration(
            color: scheme.surfaceContainerLow,
            border: Border(left: BorderSide(color: ext.borderHairline)),
          ),
          child: Column(
            children: <Widget>[
              Padding(
                padding: const EdgeInsets.fromLTRB(14.0, 12.0, 10.0, 10.0),
                child: Row(
                  children: <Widget>[
                    Expanded(
                      child: Container(
                        padding: const EdgeInsets.all(3.0),
                        decoration: BoxDecoration(
                          color: scheme.surfaceContainerHigh,
                          borderRadius: SeaowShapes.fullRadius,
                        ),
                        child: Row(
                          children: <Widget>[
                            Expanded(
                              child: _DockTabPill(
                                glyph: SeaowIcons.lyrics,
                                label: strings.tabLyrics,
                                selected: isLyrics,
                                onTap: () => player.setDesktopTab(
                                  DesktopPlayerTab.lyrics,
                                ),
                              ),
                            ),
                            Expanded(
                              child: _DockTabPill(
                                glyph: SeaowIcons.queue,
                                label: strings.tabQueue,
                                selected: !isLyrics,
                                onTap: () => player.setDesktopTab(
                                  DesktopPlayerTab.queue,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(width: 6.0),
                    IconButton(
                      tooltip: DesktopTooltips.close(strings),
                      visualDensity: VisualDensity.compact,
                      onPressed: () => player.setRightDockOpen(false),
                      icon: SeaowIcon(
                        SeaowIcons.close,
                        size: 16.0,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: isLyrics
                    ? LyricsPanel(
                        lyrics: state.lyrics.data,
                        positionSeconds: state.positionSeconds,
                        strings: strings,
                        loading: state.lyrics.loading,
                        hasTrack: state.hasTrack,
                        errorMessage: state.lyrics.error,
                        desktop: true,
                        centered: true,
                        horizontalPadding: 18.0,
                        lineSpacing: 14.0,
                        onSeekLine: (double seconds) {
                          unawaited(player.seek(seconds));
                        },
                      )
                    : _DockQueueList(
                        controller: controller,
                        compact: compact,
                        hasUpcoming: hasUpcoming,
                        actions: actions,
                      ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _DockTabPill extends StatelessWidget {
  const _DockTabPill({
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
          padding: const EdgeInsets.symmetric(horizontal: 10.0, vertical: 7.0),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              SeaowIcon(
                glyph,
                size: 14.0,
                color: selected
                    ? scheme.onSecondaryContainer
                    : scheme.onSurfaceVariant,
              ),
              const SizedBox(width: 6.0),
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.pillButton.copyWith(
                    fontSize: 12.5,
                    color: selected
                        ? scheme.onSecondaryContainer
                        : scheme.onSurfaceVariant,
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

class _DockQueueList extends StatelessWidget {
  const _DockQueueList({
    required this.controller,
    required this.compact,
    required this.hasUpcoming,
    required this.actions,
  });

  final AppController controller;
  final bool compact;
  final bool hasUpcoming;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final player = controller.player;
    final queue = player.state.queue;

    if (queue.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24.0),
          child: Text(
            strings.queueEmpty,
            textAlign: TextAlign.center,
            style: SeaowTypography.body.copyWith(
              color: scheme.onSurfaceVariant,
            ),
          ),
        ),
      );
    }

    return Column(
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.fromLTRB(16.0, 2.0, 12.0, 8.0),
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  strings.queueHeadingUpper,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.sectionEyebrow.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ),
              if (hasUpcoming)
                TextButton(
                  onPressed: () {
                    unawaited(player.clearQueue());
                  },
                  child: Text(
                    strings.queueClearShort,
                    style: SeaowTypography.trackSubtitle.copyWith(
                      color: scheme.primary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
            ],
          ),
        ),
        Expanded(
          child: ListView.separated(
            padding: const EdgeInsets.fromLTRB(10.0, 0.0, 10.0, 16.0),
            itemCount: queue.length,
            separatorBuilder: (_, _) => const SizedBox(height: 2.0),
            itemBuilder: (BuildContext context, int index) {
              final track = queue[index];
              final isCurrent = index == player.state.currentIndex;
              return Row(
                children: <Widget>[
                  Expanded(
                    child: SeaowTrackRow(
                      track: track,
                      mode: SeaowTrackRowMode.desktopCompact,
                      isCurrent: isCurrent,
                      isPlaying: isCurrent && player.state.playing,
                      isLiked:
                          track.isLiked || controller.library.isLiked(track.id),
                      isOffline:
                          track.isOffline ||
                          controller.library.isDownloaded(track.id),
                      showActions: false,
                      compactDensity: compact,
                      bridge: controller.bridge,
                      strings: strings,
                      onTap: () {
                        unawaited(player.jumpToIndex(index));
                      },
                    ),
                  ),
                  if (!isCurrent)
                    IconButton(
                      tooltip: DesktopTooltips.remove(strings),
                      visualDensity: VisualDensity.compact,
                      constraints: const BoxConstraints.tightFor(
                        width: 28.0,
                        height: 28.0,
                      ),
                      padding: EdgeInsets.zero,
                      onPressed: () => player.removeFromQueue(index),
                      icon: SeaowIcon(
                        SeaowIcons.close,
                        size: 13.0,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                ],
              );
            },
          ),
        ),
      ],
    );
  }
}
