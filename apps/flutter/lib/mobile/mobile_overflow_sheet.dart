import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_sheet_chrome.dart';

/// Material 3 track overflow modal sheet presenting all 9 localized track
/// actions including Sleep Timer (with active countdown badge) and Share.
class MobileOverflowSheet extends StatelessWidget {
  const MobileOverflowSheet({
    super.key,
    required this.controller,
    required this.track,
    required this.onClose,
    required this.onOpenSleepTimer,
    required this.onOpenPlaylistPicker,
    required this.onOpenCollection,
    required this.onOpenArtist,
    this.knownInPlaylistIds = const <String>{},
  });

  final AppController controller;
  final TrackItem track;
  final VoidCallback onClose;
  final VoidCallback onOpenSleepTimer;
  final ValueChanged<TrackItem> onOpenPlaylistPicker;
  final void Function(
    String kind,
    String id,
    String title,
    String subtitle,
    String? cover,
  )
  onOpenCollection;
  final void Function(String id, String name, String? cover) onOpenArtist;
  final Set<String> knownInPlaylistIds;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final library = controller.library;
    final player = controller.player;
    final sleepTimer = player.state.sleepTimer;

    final isLiked = library.isLiked(track.id);
    final isInPlaylist = knownInPlaylistIds.contains(track.id);
    final isDownloaded = library.isDownloaded(track.id);
    final isDownloading = library.isDownloading(track.id);

    final String sleepLabel;
    if (sleepTimer.isActive) {
      final badge = sleepTimer.endOfTrack
          ? strings.sleepTimerEndOfTrackShort
          : formatDurationSeconds((sleepTimer.remainingSeconds ?? 0).toDouble());
      sleepLabel = '${strings.sleepTimerTitle} \u00B7 $badge';
    } else {
      sleepLabel = strings.sleepTimerTitle;
    }

    final albumId = track.albumId?.trim() ?? '';
    final primaryArtist = track.effectiveArtists.isNotEmpty
        ? track.effectiveArtists.first
        : null;
    final artistId = (track.artistId?.trim().isNotEmpty ?? false)
        ? track.artistId!.trim()
        : (primaryArtist?.id.trim() ?? '');

    final downloadLabel = isDownloading
        ? strings.menuDownloading
        : (isDownloaded ? strings.menuRemoveDownload : strings.menuDownload);

    return MobileSheetBackdrop(
      sheetKey: const ValueKey<String>('mobile_overflow_sheet'),
      onClose: onClose,
      contentPadding: const EdgeInsets.fromLTRB(16.0, 4.0, 16.0, 20.0),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4.0, vertical: 4.0),
            child: Row(
              children: <Widget>[
                SeaowArtwork(
                  coverUrl: track.cover,
                  bridge: controller.bridge,
                  size: 52.0,
                  borderRadius: SeaowShapes.md,
                  seedId: track.id,
                  hue: track.hue.toDouble(),
                ),
                const SizedBox(width: 12.0),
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
                        sanitizeDisplayText(track.artist),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
          Divider(height: 16.0, thickness: 1.0, color: scheme.outlineVariant),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_play_next'),
            icon: SeaowIcons.playNext,
            label: strings.menuPlayNext,
            onTap: () {
              player.playNext(track);
              onClose();
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_add_queue'),
            icon: SeaowIcons.queue,
            label: strings.menuAddQueue,
            onTap: () {
              player.addToQueue(track);
              onClose();
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_playlist'),
            icon: isInPlaylist
                ? SeaowIcons.playlistDone
                : SeaowIcons.playlistAdd,
            iconColor: isInPlaylist ? null : scheme.onSurfaceVariant,
            useDefaultGlyphColor: isInPlaylist,
            label: isInPlaylist
                ? strings.menuManagePlaylists
                : strings.menuAddPlaylist,
            onTap: () {
              onClose();
              onOpenPlaylistPicker(track);
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_like'),
            icon: isLiked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
            iconColor: isLiked ? scheme.primary : scheme.onSurfaceVariant,
            label: isLiked ? strings.menuRemoveLiked : strings.menuAddLiked,
            onTap: () {
              unawaited(library.toggleLike(track));
              onClose();
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_download'),
            icon: isDownloaded ? SeaowIcons.downloadDone : SeaowIcons.download,
            iconColor: isDownloaded ? null : scheme.onSurfaceVariant,
            useDefaultGlyphColor: isDownloaded,
            label: downloadLabel,
            enabled: !isDownloading,
            onTap: () {
              if (isDownloaded) {
                unawaited(library.removeOfflineTrack(track.id));
              } else {
                unawaited(library.downloadTrack(track));
              }
              onClose();
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_sleep_timer'),
            icon: SeaowIcons.sleepTimer,
            iconColor: sleepTimer.isActive
                ? scheme.primary
                : scheme.onSurfaceVariant,
            label: sleepLabel,
            highlightLabel: sleepTimer.isActive,
            onTap: () {
              onClose();
              onOpenSleepTimer();
            },
          ),
          _OverflowActionRow(
            key: const ValueKey<String>('mobile_overflow_share'),
            icon: SeaowIcons.share,
            label: strings.menuShare,
            onTap: () {
              final platform = controller.mobilePlatform;
              if (platform != null) {
                unawaited(
                  platform.shareTrack(
                    videoId: track.id,
                    title: sanitizeDisplayText(track.title).trim(),
                    artist: sanitizeDisplayText(track.artist).trim(),
                  ),
                );
              }
              onClose();
            },
          ),
          if (albumId.isNotEmpty)
            _OverflowActionRow(
              key: const ValueKey<String>('mobile_overflow_go_album'),
              icon: SeaowIcons.album,
              label: strings.menuGoAlbum,
              onTap: () {
                onClose();
                onOpenCollection(
                  'album',
                  albumId,
                  track.album.trim().isNotEmpty
                      ? track.album
                      : strings.fallbackAlbumTitle,
                  track.artist,
                  track.cover,
                );
              },
            ),
          if (artistId.isNotEmpty)
            _OverflowActionRow(
              key: const ValueKey<String>('mobile_overflow_go_artist'),
              icon: SeaowIcons.artist,
              label: strings.menuGoArtist,
              onTap: () {
                onClose();
                onOpenArtist(
                  artistId,
                  track.artist.trim().isNotEmpty
                      ? track.artist
                      : (primaryArtist?.name ?? strings.fallbackArtistTitle),
                  track.cover,
                );
              },
            ),
        ],
      ),
    );
  }
}

class _OverflowActionRow extends StatelessWidget {
  const _OverflowActionRow({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.iconColor,
    this.useDefaultGlyphColor = false,
    this.highlightLabel = false,
    this.enabled = true,
  });

  final SeaowIconGlyph icon;
  final String label;
  final VoidCallback onTap;
  final Color? iconColor;
  final bool useDefaultGlyphColor;
  final bool highlightLabel;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final effectiveColor = useDefaultGlyphColor
        ? null
        : (iconColor ?? scheme.onSurfaceVariant);

    return Opacity(
      opacity: enabled ? 1.0 : 0.55,
      child: InkWell(
        borderRadius: SeaowShapes.mdRadius,
        onTap: enabled ? onTap : null,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48.0),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 8.0,
              vertical: 10.0,
            ),
            child: Row(
              children: <Widget>[
                SizedBox(
                  width: 24.0,
                  height: 24.0,
                  child: Center(
                    child: SeaowIcon(icon, size: 20.0, color: effectiveColor),
                  ),
                ),
                const SizedBox(width: 14.0),
                Expanded(
                  child: Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.trackTitle.copyWith(
                      fontSize: 15.0,
                      fontWeight: highlightLabel
                          ? FontWeight.w600
                          : FontWeight.w500,
                      color: highlightLabel ? scheme.primary : scheme.onSurface,
                    ),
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
