import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../state/library_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_detail_banner.dart';
import 'desktop_detail_sections.dart';
import 'desktop_nav_models.dart';

/// Full-bleed edge-to-edge Desktop detail view for Playlists, Albums,
/// Podcasts, Liked Songs, Downloads, and Artist profiles. Never renders raw
/// collection IDs as titles and uses zero top-left clipping masks.
class DesktopDetailView extends StatelessWidget {
  const DesktopDetailView({
    super.key,
    required this.controller,
    required this.entry,
    required this.actions,
  });

  final AppController controller;
  final DesktopNavEntry entry;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.catalog,
        controller.library,
        controller.player,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        if (entry.section == DesktopSection.artist) {
          final rawArtist = controller.catalog.activeArtist;
          final targetArtistId = entry.targetId?.trim() ?? '';
          final activeArtist =
              rawArtist != null &&
                  (targetArtistId.isEmpty ||
                      rawArtist.id.trim() == targetArtistId)
              ? rawArtist
              : null;
          return DesktopArtistDetail(
            controller: controller,
            artist: activeArtist,
            actions: actions,
          );
        }
        if (entry.section == DesktopSection.liked) {
          return DesktopStaticCollectionDetail(
            controller: controller,
            overline: controller.strings.overlinePlaylist,
            title: controller.strings.navLiked,
            tracks: controller.library.likedTracks,
            seedId: 'liked_songs',
            actions: actions,
          );
        }
        if (entry.section == DesktopSection.downloads) {
          return DesktopStaticCollectionDetail(
            controller: controller,
            overline: controller.strings.overlineDownloads,
            title: controller.strings.navDownloads,
            tracks: controller.library.downloadedTracks,
            seedId: 'downloads_collection',
            actions: actions,
          );
        }
        return _DesktopCollectionDetail(
          controller: controller,
          detail: controller.catalog.activeCollection,
          entry: entry,
          actions: actions,
        );
      },
    );
  }
}

class _DesktopCollectionDetail extends StatelessWidget {
  const _DesktopCollectionDetail({
    required this.controller,
    required this.detail,
    required this.entry,
    required this.actions,
  });

  final AppController controller;
  final CollectionDetailState? detail;
  final DesktopNavEntry entry;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final library = controller.library;
    final player = controller.player;
    final compact = controller.settings.settings.density == UiDensity.compact;

    final targetId = entry.targetId?.trim() ?? '';
    final detailMatches =
        detail != null &&
        (targetId.isEmpty ||
            normalizeCollectionId(detail!.id) ==
                normalizeCollectionId(targetId));
    final activeDetail = detailMatches ? detail : null;
    final kind = activeDetail?.kind ?? entry.targetKind ?? 'playlist';
    final id = activeDetail?.id ?? targetId;
    final cachedTitle = library.playlists
        .where(
          (TrackItem pl) =>
              normalizeCollectionId(pl.id) == normalizeCollectionId(id),
        )
        .map((TrackItem pl) => pl.title)
        .firstOrNull;
    final safeTitle = resolveSafeCollectionTitle(
      headerTitle: activeDetail?.title,
      knownTitle: entry.seedTitle,
      cachedTitle: cachedTitle,
      kind: kind,
      targetId: id,
      fallbackPlaylist: strings.fallbackPlaylistTitle,
      fallbackAlbum: strings.fallbackAlbumTitle,
      fallbackPodcast: strings.fallbackPodcastTitle,
    );

    final tracks = activeDetail?.tracks ?? const <TrackItem>[];
    final cover =
        activeDetail?.cover ??
        entry.seedCover ??
        (tracks.isNotEmpty ? tracks.first.cover : null);
    final subtitle = sanitizeDisplayText(
      activeDetail?.subtitle.isNotEmpty == true
          ? activeDetail!.subtitle
          : (activeDetail?.stats ?? entry.seedSubtitle ?? ''),
    ).trim();
    final description = sanitizeDisplayText(
      activeDetail?.description ?? '',
    ).trim();

    final isEditablePlaylist =
        kind == 'playlist' &&
        library.playlists.any(
          (TrackItem pl) =>
              normalizeCollectionId(pl.id) == normalizeCollectionId(id),
        );
    final isOfflineCollection = library.offlineSnapshot.collections.any(
      (c) => normalizeCollectionId(c.id) == normalizeCollectionId(id),
    );
    final isDownloading = library.isDownloading(id);

    final overline = switch (kind) {
      'album' => strings.overlineAlbum,
      'podcast' => strings.overlinePodcast,
      _ => strings.overlinePlaylist,
    };

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: 28.0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          DesktopDetailBanner(
            key: const ValueKey<String>('desktop_detail_banner'),
            minHeight: 288.0,
            coverUrl: cover,
            bridge: controller.bridge,
            seedId: id.isEmpty ? 'detail_banner' : id,
            topRightOverlay: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                if (isEditablePlaylist) ...<Widget>[
                  _DetailGlassIcon(
                    tooltip: strings.actionEdit,
                    glyph: SeaowIcons.edit,
                    onPressed: () {
                      actions.onOpenEditPlaylist(
                        playlistId: id,
                        currentTitle: safeTitle,
                        currentDescription: description,
                      );
                    },
                  ),
                  const SizedBox(width: 10.0),
                ],
                _DetailGlassIcon(
                  tooltip: isOfflineCollection
                      ? strings.menuRemoveDownload
                      : strings.menuDownload,
                  glyph: isOfflineCollection
                      ? SeaowIcons.downloadDone
                      : SeaowIcons.download,
                  iconColor: isOfflineCollection ? ext.success : null,
                  onPressed: isDownloading
                      ? null
                      : () {
                          if (isOfflineCollection) {
                            unawaited(library.removeOfflineCollection(id));
                          } else {
                            unawaited(
                              library.downloadCollection(kind: kind, id: id),
                            );
                          }
                        },
                ),
                if (isEditablePlaylist) ...<Widget>[
                  const SizedBox(width: 10.0),
                  _DetailGlassIcon(
                    tooltip: strings.actionDelete,
                    glyph: SeaowIcons.trash,
                    onPressed: () {
                      actions.onOpenDeletePlaylist(
                        playlistId: id,
                        playlistTitle: safeTitle,
                      );
                    },
                  ),
                ],
              ],
            ),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32.0, 58.0, 32.0, 18.0),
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
                    safeTitle,
                    key: const ValueKey<String>('desktop_detail_title'),
                    textAlign: TextAlign.center,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.heroTitle.copyWith(
                      fontSize: 38.0,
                      height: 1.10,
                      color: scheme.onSurface,
                    ),
                  ),
                  if (subtitle.isNotEmpty) ...<Widget>[
                    const SizedBox(height: 8.0),
                    Text(
                      subtitle,
                      textAlign: TextAlign.center,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.body.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                  const SizedBox(height: 18.0),
                  Wrap(
                    alignment: WrapAlignment.center,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    spacing: 12.0,
                    runSpacing: 10.0,
                    children: <Widget>[
                      _DetailGlassIcon(
                        tooltip: DesktopTooltips.shuffle(strings),
                        glyph: SeaowIcons.shuffle,
                        size: 42.0,
                        onPressed: tracks.isEmpty
                            ? null
                            : () {
                                final shuffled = List<TrackItem>.from(tracks)
                                  ..shuffle();
                                unawaited(
                                  player.loadQueue(
                                    shuffled,
                                    startIndex: 0,
                                    autoPlay: true,
                                  ),
                                );
                              },
                      ),
                      ConstrainedBox(
                        constraints: const BoxConstraints(minHeight: 44.0),
                        child: FilledButton(
                          key: const ValueKey<String>(
                            'desktop_detail_play_btn',
                          ),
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
                      _DetailGlassIcon(
                        tooltip: (activeDetail?.inLibrary ?? false)
                            ? strings.actionRemoveFromLibrary
                            : strings.actionSaveToLibrary,
                        glyph: (activeDetail?.inLibrary ?? false)
                            ? SeaowIcons.check
                            : SeaowIcons.plus,
                        size: 42.0,
                        onPressed: activeDetail == null
                            ? null
                            : () {
                                unawaited(
                                  controller.catalog
                                      .toggleSaveActiveCollection(),
                                );
                              },
                      ),
                    ],
                  ),
                  if (description.isNotEmpty) ...<Widget>[
                    const SizedBox(height: 12.0),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 620.0),
                      child: Text(
                        description,
                        textAlign: TextAlign.center,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(28.0, 14.0, 28.0, 0.0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                if (activeDetail?.error != null &&
                    activeDetail!.error!.isNotEmpty &&
                    tracks.isNotEmpty) ...<Widget>[
                  Padding(
                    padding: const EdgeInsets.only(bottom: 12.0),
                    child: Text(
                      activeDetail.error!,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: scheme.error,
                      ),
                    ),
                  ),
                ],
                if ((activeDetail == null || activeDetail.loading) &&
                    tracks.isEmpty &&
                    (activeDetail?.error == null ||
                        activeDetail!.error!.isEmpty))
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 40.0),
                    child: Center(
                      child: Text(
                        strings.collectionLoading,
                        style: SeaowTypography.body.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  )
                else if (tracks.isEmpty)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 40.0),
                    child: Center(
                      child: Text(
                        activeDetail?.error ?? strings.collectionNotLoaded,
                        style: SeaowTypography.body.copyWith(
                          color:
                              activeDetail?.error != null &&
                                  activeDetail!.error!.isNotEmpty
                              ? scheme.error
                              : scheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  )
                else ...<Widget>[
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
                  if (activeDetail?.continuation != null) ...<Widget>[
                    const SizedBox(height: 16.0),
                    Center(
                      child: OutlinedButton(
                        onPressed: activeDetail!.loadingMore
                            ? null
                            : () {
                                unawaited(
                                  controller.catalog.continueCollection(),
                                );
                              },
                        child: Text(
                          activeDetail.loadingMore
                              ? strings.actionLoadingMore
                              : strings.actionLoadMore,
                        ),
                      ),
                    ),
                  ],
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _DetailGlassIcon extends StatelessWidget {
  const _DetailGlassIcon({
    required this.tooltip,
    required this.glyph,
    required this.onPressed,
    this.size = 38.0,
    this.iconColor,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final VoidCallback? onPressed;
  final double size;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final bg = isDark ? const Color(0x9E221C19) : const Color(0xD9FFF8F4);
    final fg =
        iconColor ??
        (isDark ? const Color(0xFFF4EAE2) : const Color(0xFF211A16));
    return Tooltip(
      message: tooltip,
      child: Material(
        color: bg,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onPressed,
          customBorder: SeaowShapes.circleShape,
          child: SizedBox(
            width: size,
            height: size,
            child: Center(
              child: SeaowIcon(
                glyph,
                size: 17.0,
                color: onPressed != null ? fg : fg.withValues(alpha: 0.40),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
