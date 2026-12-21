import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import '../widgets/seaow_track_row.dart';
import 'desktop_detail_banner.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

/// Shared `# / TITRE / ALBUM / DURÉE` column header for Desktop detail views,
/// sub-pixel aligned with [SeaowTrackRowMode.desktopTable].
class DesktopDetailTrackHeader extends StatelessWidget {
  const DesktopDetailTrackHeader({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final style = SeaowTypography.sectionEyebrow.copyWith(
      color: scheme.onSurfaceVariant,
    );
    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints constraints) {
        final maxWidth = constraints.maxWidth;
        final isBounded = maxWidth.isFinite;
        final showAlbum = !isBounded || maxWidth >= 460.0;
        final showDuration = !isBounded || maxWidth >= 390.0;
        final showActionsSpacer = !isBounded || maxWidth >= 300.0;
        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12.0, vertical: 6.0),
          child: Row(
            children: <Widget>[
              SizedBox(
                width: 28.0,
                child: Center(child: Text('#', style: style)),
              ),
              const SizedBox(width: 8.0),
              const SizedBox(width: 52.0),
              Expanded(
                flex: showAlbum ? 6 : 1,
                child: Text(
                  strings.tableColTitle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: style,
                ),
              ),
              if (showAlbum)
                Expanded(
                  flex: 4,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10.0),
                    child: Text(
                      strings.tableColAlbum,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: style,
                    ),
                  ),
                ),
              if (showDuration)
                Padding(
                  padding: const EdgeInsets.only(left: 8.0),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minWidth: 46.0),
                    child: Text(
                      strings.tableColDuration,
                      textAlign: TextAlign.right,
                      maxLines: 1,
                      softWrap: false,
                      style: style,
                    ),
                  ),
                ),
              if (showActionsSpacer) const SizedBox(width: 124.0),
            ],
          ),
        );
      },
    );
  }
}

/// Shared track row wrapper binding playback, album navigation, like, and menu.
class DesktopDetailTrackRow extends StatelessWidget {
  const DesktopDetailTrackRow({
    super.key,
    required this.controller,
    required this.tracks,
    required this.index,
    required this.compact,
    required this.actions,
  });

  final AppController controller;
  final List<TrackItem> tracks;
  final int index;
  final bool compact;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final track = tracks[index];
    final player = controller.player;
    final library = controller.library;
    final isCurrent = player.currentTrack?.id == track.id;

    return SeaowTrackRow(
      track: track,
      mode: SeaowTrackRowMode.desktopTable,
      rankNumber: index + 1,
      isCurrent: isCurrent,
      isPlaying: isCurrent && player.state.playing,
      isLiked: track.isLiked || library.isLiked(track.id),
      isOffline: track.isOffline || library.isDownloaded(track.id),
      showAlbumColumn: true,
      showDuration: true,
      compactDensity: compact,
      bridge: controller.bridge,
      strings: controller.strings,
      onTap: () {
        unawaited(player.loadQueue(tracks, startIndex: index, autoPlay: true));
      },
      onAlbumTap: (track.albumId == null || track.albumId!.isEmpty)
          ? null
          : () {
              actions.onOpenCollection(
                id: track.albumId!,
                kind: 'album',
                seedTitle: track.album,
                seedCover: track.cover,
              );
            },
      onToggleLike: () {
        unawaited(library.toggleLike(track));
      },
      onAddToPlaylist: () => actions.onOpenPlaylistPicker(track),
      onOpenOverflow: () {
        final box = context.findRenderObject() as RenderBox?;
        final pos = box != null
            ? box.localToGlobal(
                Offset(box.size.width - 24.0, box.size.height),
              )
            : const Offset(1100.0, 460.0);
        actions.onOpenTrackMenu(track, pos);
      },
    );
  }
}

/// Full-bleed detail view for Liked Songs and Downloads collections.
class DesktopStaticCollectionDetail extends StatelessWidget {
  const DesktopStaticCollectionDetail({
    super.key,
    required this.controller,
    required this.overline,
    required this.title,
    required this.tracks,
    required this.seedId,
    required this.actions,
  });

  final AppController controller;
  final String overline;
  final String title;
  final List<TrackItem> tracks;
  final String seedId;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final player = controller.player;
    final compact = controller.settings.settings.density == UiDensity.compact;
    final cover = tracks.isNotEmpty ? tracks.first.cover : null;

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: 28.0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          DesktopDetailBanner(
            minHeight: 256.0,
            coverUrl: cover,
            bridge: controller.bridge,
            seedId: seedId,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32.0, 28.0, 32.0, 18.0),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.end,
                children: <Widget>[
                  Text(
                    overline,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.sectionEyebrow.copyWith(
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(height: 6.0),
                  Text(
                    title,
                    textAlign: TextAlign.center,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.heroTitle.copyWith(
                      fontSize: 36.0,
                      color: scheme.onSurface,
                    ),
                  ),
                  const SizedBox(height: 6.0),
                  Text(
                    strings.trackCountLabel(tracks.length),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.body.copyWith(
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(height: 16.0),
                  ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: 44.0),
                    child: FilledButton(
                      onPressed: tracks.isEmpty
                          ? null
                          : () {
                              unawaited(
                                player.loadQueue(
                                  tracks,
                                  startIndex: 0,
                                  autoPlay: true,
                                ),
                              );
                            },
                      style: FilledButton.styleFrom(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 24.0,
                          vertical: 10.0,
                        ),
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          SeaowIcon(
                            SeaowIcons.play,
                            size: 18.0,
                            color: scheme.onPrimary,
                            applyOpticalPlayOffset: true,
                          ),
                          const SizedBox(width: 8.0),
                          Flexible(
                            child: Text(
                              strings.playAll,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.pillButton.copyWith(
                                color: scheme.onPrimary,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(28.0, 14.0, 28.0, 0.0),
            child: tracks.isEmpty
                ? Padding(
                    padding: const EdgeInsets.symmetric(vertical: 40.0),
                    child: Center(
                      child: Text(
                        strings.commonNothingHere,
                        style: SeaowTypography.body.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  )
                : Column(
                    children: <Widget>[
                      DesktopDetailTrackHeader(controller: controller),
                      const SizedBox(height: 6.0),
                      for (var i = 0; i < tracks.length; i++) ...<Widget>[
                        DesktopDetailTrackRow(
                          controller: controller,
                          tracks: tracks,
                          index: i,
                          compact: compact,
                          actions: actions,
                        ),
                        const SizedBox(height: 2.0),
                      ],
                    ],
                  ),
          ),
        ],
      ),
    );
  }
}

/// Full-bleed Artist detail view with subscribe button, top tracks, and shelves.
class DesktopArtistDetail extends StatelessWidget {
  const DesktopArtistDetail({
    super.key,
    required this.controller,
    required this.artist,
    required this.actions,
  });

  final AppController controller;
  final ArtistDetailState? artist;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final compact = controller.settings.settings.density == UiDensity.compact;
    if (artist == null) {
      return Center(
        child: Text(
          strings.artistNotLoaded,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      );
    }

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: 28.0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          DesktopDetailBanner(
            minHeight: 280.0,
            coverUrl: artist!.cover,
            bridge: controller.bridge,
            seedId: artist!.id,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32.0, 44.0, 32.0, 20.0),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.end,
                children: <Widget>[
                  Text(
                    strings.overlineArtist,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.sectionEyebrow.copyWith(
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(height: 6.0),
                  Text(
                    sanitizeDisplayText(artist!.name),
                    textAlign: TextAlign.center,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.heroTitle.copyWith(
                      fontSize: 38.0,
                      color: scheme.onSurface,
                    ),
                  ),
                  if (artist!.subtitle.isNotEmpty) ...<Widget>[
                    const SizedBox(height: 6.0),
                    Text(
                      sanitizeDisplayText(artist!.subtitle),
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.body.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                  const SizedBox(height: 16.0),
                  Wrap(
                    alignment: WrapAlignment.center,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    spacing: 12.0,
                    runSpacing: 10.0,
                    children: <Widget>[
                      ConstrainedBox(
                        constraints: const BoxConstraints(minHeight: 42.0),
                        child: FilledButton(
                          onPressed: artist!.tracks.isEmpty
                              ? null
                              : () {
                                  unawaited(
                                    controller.player.loadQueue(
                                      artist!.tracks,
                                      startIndex: 0,
                                      autoPlay: true,
                                    ),
                                  );
                                },
                          style: FilledButton.styleFrom(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 20.0,
                              vertical: 10.0,
                            ),
                            shape: SeaowShapes.pillShape,
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              SeaowIcon(
                                SeaowIcons.play,
                                size: 18.0,
                                color: scheme.onPrimary,
                                applyOpticalPlayOffset: true,
                              ),
                              const SizedBox(width: 8.0),
                              Flexible(
                                child: Text(
                                  strings.heroListenCta,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.pillButton.copyWith(
                                    color: scheme.onPrimary,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      ConstrainedBox(
                        constraints: const BoxConstraints(minHeight: 42.0),
                        child: OutlinedButton(
                          onPressed: () {
                            unawaited(
                              controller.catalog.toggleArtistSubscribe(),
                            );
                          },
                          style: OutlinedButton.styleFrom(
                            backgroundColor: scheme.surface.withValues(
                              alpha: 0.45,
                            ),
                            shape: SeaowShapes.pillShape,
                          ),
                          child: Text(
                            artist!.subscribed
                                ? strings.artistSubscribed
                                : strings.artistSubscribe,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(28.0, 16.0, 28.0, 0.0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                if (artist!.error != null &&
                    artist!.error!.isNotEmpty) ...<Widget>[
                  Padding(
                    padding: const EdgeInsets.only(bottom: 16.0),
                    child: Text(
                      artist!.error!,
                      style: SeaowTypography.body.copyWith(color: scheme.error),
                    ),
                  ),
                ],
                if (artist!.loading &&
                    artist!.tracks.isEmpty &&
                    artist!.shelves.isEmpty)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32.0),
                    child: Center(
                      child: Text(
                        strings.artistLoading,
                        style: SeaowTypography.body.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  )
                else if (artist!.tracks.isEmpty &&
                    artist!.shelves.isEmpty &&
                    (artist!.error == null || artist!.error!.isEmpty))
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32.0),
                    child: Center(
                      child: Text(
                        strings.commonNothingHere,
                        style: SeaowTypography.body.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  ),
                if (artist!.tracks.isNotEmpty) ...<Widget>[
                  Text(
                    strings.artistTopSongs,
                    style: SeaowTypography.sectionTitle.copyWith(
                      color: scheme.onSurface,
                    ),
                  ),
                  const SizedBox(height: 10.0),
                  for (var i = 0; i < artist!.tracks.length; i++) ...<Widget>[
                    DesktopDetailTrackRow(
                      controller: controller,
                      tracks: artist!.tracks,
                      index: i,
                      compact: compact,
                      actions: actions,
                    ),
                    const SizedBox(height: 2.0),
                  ],
                  const SizedBox(height: 24.0),
                ],
                for (final shelf in artist!.shelves) ...<Widget>[
                  SeaowMediaShelf(
                    title: sanitizeDisplayText(shelf.title),
                    padding: EdgeInsets.zero,
                    children: shelf.entries
                        .map(
                          (TrackItem item) => SeaowMediaCard(
                            title: resolveDesktopSafeTitle(item, strings),
                            subtitle: item.subtitle,
                            coverUrl: item.cover,
                            bridge: controller.bridge,
                            seedId: item.id,
                            isArtist: isDesktopArtistKind(item.kind),
                            width: 168.0,
                            onTap: () => openDesktopCatalogItem(
                              controller: controller,
                              actions: actions,
                              item: item,
                            ),
                            onQuickPlay: desktopCardQuickPlay(
                              controller: controller,
                              actions: actions,
                              item: item,
                            ),
                          ),
                        )
                        .toList(growable: false),
                  ),
                  const SizedBox(height: 24.0),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}
