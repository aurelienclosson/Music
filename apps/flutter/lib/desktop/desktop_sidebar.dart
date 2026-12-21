import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Resizable and collapsible Desktop navigation sidebar with emblem-only brand
/// identity, rounded pill indicators, scrollable playlists, and devices footer.
class DesktopSidebar extends StatelessWidget {
  const DesktopSidebar({
    super.key,
    required this.controller,
    required this.width,
    required this.collapsed,
    required this.currentEntry,
    required this.onToggleCollapse,
    required this.actions,
  });

  final AppController controller;
  final double width;
  final bool collapsed;
  final DesktopNavEntry currentEntry;
  final VoidCallback onToggleCollapse;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.settings,
        controller.library,
        controller.social,
        controller.player,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final library = controller.library;
        final likedCount = library.likedTracks.length;
        final downloadedCount = library.downloadedTracks.length;
        final remoteCount = desktopRemoteDevices(controller.social).length;
        final playlists = library.playlists;
        final offlineColIds = library.offlineSnapshot.collections
            .map((c) => normalizeCollectionId(c.id))
            .toSet();
        final activeColId = currentEntry.section == DesktopSection.collection
            ? normalizeCollectionId(currentEntry.targetId ?? '')
            : '';

        return SizedBox(
          key: const ValueKey<String>('desktop_sidebar'),
          width: width,
          child: ColoredBox(
            color: ext.desktopSidebarBg,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                _SidebarHeader(
                  collapsed: collapsed,
                  toggleTooltip: DesktopTooltips.toggleSidebar(
                    strings,
                    collapsed: collapsed,
                  ),
                  onEmblemTap: () {
                    if (collapsed) {
                      onToggleCollapse();
                    } else {
                      actions.onNavigateSection(DesktopSection.home);
                    }
                  },
                  onToggleCollapse: onToggleCollapse,
                ),
                Padding(
                  padding: EdgeInsets.symmetric(
                    horizontal: collapsed ? 10.0 : 12.0,
                  ),
                  child: Column(
                    children: <Widget>[
                      _SidebarNavPill(
                        key: const ValueKey<String>('desktop_nav_home'),
                        glyph: SeaowIcons.home,
                        label: strings.navHome,
                        active: currentEntry.section == DesktopSection.home,
                        collapsed: collapsed,
                        onTap: () =>
                            actions.onNavigateSection(DesktopSection.home),
                      ),
                      const SizedBox(height: 2.0),
                      _SidebarNavPill(
                        key: const ValueKey<String>('desktop_nav_explore'),
                        glyph: SeaowIcons.explore,
                        label: strings.navExplore,
                        active:
                            currentEntry.section == DesktopSection.explore ||
                            currentEntry.section == DesktopSection.search,
                        collapsed: collapsed,
                        onTap: () =>
                            actions.onNavigateSection(DesktopSection.explore),
                      ),
                      const SizedBox(height: 2.0),
                      _SidebarNavPill(
                        key: const ValueKey<String>('desktop_nav_library'),
                        glyph: SeaowIcons.library,
                        label: strings.navLibrary,
                        active: currentEntry.section == DesktopSection.library,
                        collapsed: collapsed,
                        onTap: () =>
                            actions.onNavigateSection(DesktopSection.library),
                      ),
                      const SizedBox(height: 10.0),
                      _SidebarNavPill(
                        key: const ValueKey<String>('desktop_nav_liked'),
                        glyph: SeaowIcons.heartOutline,
                        label: strings.navLiked,
                        badgeCount: likedCount,
                        active: currentEntry.section == DesktopSection.liked,
                        collapsed: collapsed,
                        onTap: () =>
                            actions.onNavigateSection(DesktopSection.liked),
                      ),
                      const SizedBox(height: 2.0),
                      _SidebarNavPill(
                        key: const ValueKey<String>('desktop_nav_downloads'),
                        glyph: SeaowIcons.download,
                        label: strings.navDownloads,
                        badgeCount: downloadedCount,
                        active:
                            currentEntry.section == DesktopSection.downloads,
                        collapsed: collapsed,
                        onTap: () =>
                            actions.onNavigateSection(DesktopSection.downloads),
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 16.0),
                if (!collapsed)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(18.0, 0.0, 10.0, 6.0),
                    child: Row(
                      children: <Widget>[
                        Expanded(
                          child: Text(
                            strings.sidebarPlaylists,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.trackSubtitle.copyWith(
                              fontWeight: FontWeight.w600,
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                        ),
                        IconButton(
                          key: const ValueKey<String>(
                            'desktop_sidebar_new_playlist_btn',
                          ),
                          tooltip: strings.libNewPlaylist,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints.tightFor(
                            width: 30.0,
                            height: 30.0,
                          ),
                          onPressed: actions.onOpenCreatePlaylist,
                          icon: SeaowIcon(
                            SeaowIcons.plus,
                            size: 16.0,
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                Expanded(
                  child: playlists.isEmpty
                      ? (collapsed
                            ? const SizedBox.shrink()
                            : Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 18.0,
                                  vertical: 8.0,
                                ),
                                child: Text(
                                  strings.commonNothingHere,
                                  style: SeaowTypography.trackSubtitle.copyWith(
                                    color: scheme.onSurfaceVariant.withValues(
                                      alpha: 0.72,
                                    ),
                                  ),
                                ),
                              ))
                      : ListView.separated(
                          padding: EdgeInsets.symmetric(
                            horizontal: collapsed ? 10.0 : 12.0,
                            vertical: 4.0,
                          ),
                          itemCount: playlists.length,
                          separatorBuilder: (_, _) =>
                              const SizedBox(height: 4.0),
                          itemBuilder: (BuildContext context, int index) {
                            final pl = playlists[index];
                            final cleanId = normalizeCollectionId(pl.id);
                            final isActive =
                                activeColId.isNotEmpty &&
                                activeColId == cleanId;
                            final isOffline = offlineColIds.contains(cleanId);
                            final tile = _SidebarPlaylistTile(
                              playlist: pl,
                              displayTitle: resolveDesktopSafeTitle(
                                pl,
                                strings,
                              ),
                              bridge: controller.bridge,
                              collapsed: collapsed,
                              active: isActive,
                              isOffline: isOffline,
                              isPlaying:
                                  isActive && controller.player.state.playing,
                              fallbackSubtitle: strings.fallbackPlaylistTitle,
                              onTap: () {
                                actions.onOpenCollection(
                                  id: pl.id,
                                  kind: 'playlist',
                                  seedTitle: desktopSafeSeedTitle(pl),
                                  seedSubtitle: pl.subtitle,
                                  seedCover: pl.cover,
                                );
                              },
                            );
                            if (playlists.length <= 1) {
                              return tile;
                            }
                            final feedbackWidth = collapsed
                                ? (width - 20.0).clamp(44.0, 56.0)
                                : (width - 24.0).clamp(160.0, 320.0);
                            return DragTarget<int>(
                              onWillAcceptWithDetails:
                                  (DragTargetDetails<int> details) =>
                                      details.data != index &&
                                      details.data >= 0 &&
                                      details.data < playlists.length,
                              onAcceptWithDetails:
                                  (DragTargetDetails<int> details) {
                                    unawaited(
                                      controller.library.reorderPlaylist(
                                        details.data,
                                        index,
                                      ),
                                    );
                                  },
                              builder:
                                  (
                                    BuildContext ctx,
                                    List<int?> candidateData,
                                    List<dynamic> _,
                                  ) {
                                    final isDropTarget =
                                        candidateData.isNotEmpty;
                                    return AnimatedContainer(
                                      duration: const Duration(
                                        milliseconds: 140,
                                      ),
                                      curve: Curves.easeOutCubic,
                                      decoration: isDropTarget
                                          ? BoxDecoration(
                                              borderRadius:
                                                  SeaowShapes.mdRadius,
                                              border: Border.all(
                                                color: scheme.primary,
                                                width: 1.5,
                                              ),
                                              color: scheme.primaryContainer
                                                  .withValues(alpha: 0.22),
                                            )
                                          : const BoxDecoration(),
                                      child: DesktopSlopDraggable<int>(
                                        data: index,
                                        axis: Axis.vertical,
                                        maxSimultaneousDrags: 1,
                                        feedback: Material(
                                          color: Colors.transparent,
                                          child: SizedBox(
                                            width: feedbackWidth,
                                            child: DecoratedBox(
                                              decoration: BoxDecoration(
                                                color:
                                                    scheme.surfaceContainerHigh,
                                                borderRadius:
                                                    SeaowShapes.mdRadius,
                                                boxShadow: const <BoxShadow>[
                                                  BoxShadow(
                                                    color: Color(0x4D000000),
                                                    blurRadius: 16.0,
                                                    offset: Offset(0.0, 6.0),
                                                  ),
                                                ],
                                              ),
                                              child: tile,
                                            ),
                                          ),
                                        ),
                                        childWhenDragging: Opacity(
                                          opacity: 0.34,
                                          child: tile,
                                        ),
                                        child: tile,
                                      ),
                                    );
                                  },
                            );
                          },
                        ),
                ),
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    collapsed ? 10.0 : 12.0,
                    6.0,
                    collapsed ? 10.0 : 12.0,
                    10.0,
                  ),
                  child: _SidebarNavPill(
                    key: const ValueKey<String>('desktop_nav_devices'),
                    glyph: SeaowIcons.devices,
                    label: strings.navDevices,
                    badgeCount: remoteCount,
                    active: false,
                    collapsed: collapsed,
                    onTap: actions.onToggleDevicesPopover,
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}

class _SidebarHeader extends StatelessWidget {
  const _SidebarHeader({
    required this.collapsed,
    required this.toggleTooltip,
    required this.onEmblemTap,
    required this.onToggleCollapse,
  });

  final bool collapsed;
  final String toggleTooltip;
  final VoidCallback onEmblemTap;
  final VoidCallback onToggleCollapse;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return SizedBox(
      height: 56.0,
      child: Padding(
        padding: EdgeInsets.symmetric(horizontal: collapsed ? 10.0 : 16.0),
        child: Row(
          mainAxisAlignment: collapsed
              ? MainAxisAlignment.center
              : MainAxisAlignment.spaceBetween,
          children: <Widget>[
            InkWell(
              onTap: onEmblemTap,
              customBorder: SeaowShapes.circleShape,
              child: const Padding(
                padding: EdgeInsets.all(2.0),
                child: SeaowEmblem(size: 32.0),
              ),
            ),
            if (!collapsed)
              IconButton(
                key: const ValueKey<String>('desktop_sidebar_collapse_btn'),
                tooltip: toggleTooltip,
                visualDensity: VisualDensity.compact,
                onPressed: onToggleCollapse,
                icon: SeaowIcon(
                  SeaowIcons.sidebarToggle,
                  size: 18.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _SidebarNavPill extends StatelessWidget {
  const _SidebarNavPill({
    super.key,
    required this.glyph,
    required this.label,
    required this.active,
    required this.collapsed,
    required this.onTap,
    this.badgeCount = 0,
  });

  final SeaowIconGlyph glyph;
  final String label;
  final bool active;
  final bool collapsed;
  final VoidCallback onTap;
  final int badgeCount;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fg = active ? scheme.onSecondaryContainer : scheme.onSurface;
    final resolvedIconColor =
        active ? scheme.primary : scheme.onSurfaceVariant;

    final content = Material(
      color: active ? scheme.secondaryContainer : Colors.transparent,
      shape: SeaowShapes.pillShape,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        customBorder: SeaowShapes.pillShape,
        child: SizedBox(
          height: 40.0,
          child: Padding(
            padding: EdgeInsets.symmetric(horizontal: collapsed ? 0.0 : 14.0),
            child: collapsed
                ? Center(
                    child: SeaowIcon(
                      glyph,
                      size: 18.0,
                      color: resolvedIconColor,
                    ),
                  )
                : Row(
                    children: <Widget>[
                      SeaowIcon(glyph, size: 18.0, color: resolvedIconColor),
                      const SizedBox(width: 12.0),
                      Expanded(
                        child: Text(
                          label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.pillButton.copyWith(
                            fontSize: 13.5,
                            fontWeight: active
                                ? FontWeight.w600
                                : FontWeight.w500,
                            color: fg,
                          ),
                        ),
                      ),
                      if (badgeCount > 0) ...<Widget>[
                        const SizedBox(width: 8.0),
                        Text(
                          '$badgeCount',
                          style: SeaowTypography.timestamp.copyWith(
                            fontSize: 12.0,
                            color: active
                                ? scheme.onSecondaryContainer.withValues(
                                    alpha: 0.85,
                                  )
                                : scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ],
                  ),
          ),
        ),
      ),
    );

    if (collapsed) {
      return Tooltip(message: label, child: content);
    }
    return content;
  }
}

class _SidebarPlaylistTile extends StatelessWidget {
  const _SidebarPlaylistTile({
    required this.playlist,
    required this.displayTitle,
    required this.bridge,
    required this.collapsed,
    required this.active,
    required this.isOffline,
    required this.isPlaying,
    required this.fallbackSubtitle,
    required this.onTap,
  });

  final TrackItem playlist;
  final String displayTitle;
  final SeaowCoreBridge bridge;
  final bool collapsed;
  final bool active;
  final bool isOffline;
  final bool isPlaying;
  final String fallbackSubtitle;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final title = displayTitle;
    final cleanSub = sanitizeDisplayText(playlist.subtitle).trim();
    final subtitle = cleanSub.isEmpty ? fallbackSubtitle : cleanSub;

    final tile = Material(
      key: ValueKey<String>('desktop_sidebar_playlist_${playlist.id}'),
      color: active ? scheme.secondaryContainer : Colors.transparent,
      borderRadius: SeaowShapes.mdRadius,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        borderRadius: SeaowShapes.mdRadius,
        child: Padding(
          padding: EdgeInsets.symmetric(
            horizontal: collapsed ? 8.0 : 8.0,
            vertical: 6.0,
          ),
          child: collapsed
              ? Center(
                  child: SeaowArtwork(
                    coverUrl: playlist.cover,
                    bridge: bridge,
                    size: 32.0,
                    borderRadius: SeaowShapes.sm,
                    seedId: playlist.id,
                  ),
                )
              : Row(
                  children: <Widget>[
                    SeaowArtwork(
                      coverUrl: playlist.cover,
                      bridge: bridge,
                      size: 34.0,
                      borderRadius: SeaowShapes.sm,
                      seedId: playlist.id,
                    ),
                    const SizedBox(width: 10.0),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Text(
                            title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.trackSubtitle.copyWith(
                              fontWeight: FontWeight.w600,
                              color: active
                                  ? scheme.onSecondaryContainer
                                  : scheme.onSurface,
                            ),
                          ),
                          const SizedBox(height: 1.0),
                          Row(
                            children: <Widget>[
                              if (isOffline) ...<Widget>[
                                SeaowIcon(
                                  SeaowIcons.downloadDone,
                                  size: 12.0,
                                  color: ext.success,
                                ),
                                const SizedBox(width: 4.0),
                              ],
                              Expanded(
                                child: Text(
                                  subtitle,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.timestamp.copyWith(
                                    fontSize: 11.5,
                                    color: active
                                        ? scheme.onSecondaryContainer
                                              .withValues(alpha: 0.78)
                                        : scheme.onSurfaceVariant,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    if (isPlaying) ...<Widget>[
                      const SizedBox(width: 6.0),
                      SeaowEqualizerBars(
                        playing: true,
                        size: 14.0,
                        color: scheme.primary,
                      ),
                    ],
                  ],
                ),
        ),
      ),
    );

    if (collapsed) {
      return Tooltip(message: title, child: tile);
    }
    return tile;
  }
}
