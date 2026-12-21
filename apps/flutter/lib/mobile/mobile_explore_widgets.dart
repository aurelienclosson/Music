import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';

/// Rounded category banner card rendered in the Explore empty-query state.
class MobileExploreCategoryCard extends StatelessWidget {
  const MobileExploreCategoryCard({
    super.key,
    required this.kicker,
    required this.title,
    required this.subtitle,
    required this.containerColor,
    required this.foregroundColor,
    required this.icon,
    required this.active,
    required this.onTap,
  });

  final String kicker;
  final String title;
  final String subtitle;
  final Color containerColor;
  final Color foregroundColor;
  final SeaowIconGlyph icon;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: containerColor,
      borderRadius: SeaowShapes.miniPlayerRadius,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        borderRadius: SeaowShapes.miniPlayerRadius,
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minHeight: 72.0),
          decoration: BoxDecoration(
            borderRadius: SeaowShapes.miniPlayerRadius,
            border: Border.all(
              color: active
                  ? scheme.primary
                  : foregroundColor.withValues(alpha: 0.14),
              width: active ? 1.5 : 1.0,
            ),
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: <Color>[
                containerColor,
                containerColor.withValues(alpha: 0.80),
              ],
            ),
          ),
          padding: const EdgeInsets.symmetric(horizontal: 16.0, vertical: 14.0),
          child: Row(
            children: <Widget>[
              Container(
                width: 40.0,
                height: 40.0,
                decoration: BoxDecoration(
                  color: foregroundColor.withValues(alpha: 0.14),
                  shape: BoxShape.circle,
                ),
                child: Center(
                  child: SeaowIcon(icon, size: 19.0, color: foregroundColor),
                ),
              ),
              const SizedBox(width: 14.0),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Text(
                      sanitizeDisplayText(kicker),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.sectionEyebrow.copyWith(
                        color: foregroundColor.withValues(alpha: 0.78),
                      ),
                    ),
                    const SizedBox(height: 2.0),
                    Text(
                      sanitizeDisplayText(title),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.sectionTitle.copyWith(
                        color: foregroundColor,
                      ),
                    ),
                    const SizedBox(height: 2.0),
                    Text(
                      sanitizeDisplayText(subtitle),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: foregroundColor.withValues(alpha: 0.85),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 8.0),
              SeaowIcon(
                SeaowIcons.chevronRight,
                size: 18.0,
                color: foregroundColor,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Clean non-track result row for albums, playlists, artists, and podcasts in
/// Explore search results.
class MobileExploreEntityRow extends StatelessWidget {
  const MobileExploreEntityRow({
    super.key,
    required this.item,
    required this.strings,
    required this.bridge,
    required this.onTap,
  });

  final TrackItem item;
  final SeaowStrings strings;
  final SeaowCoreBridge bridge;
  final VoidCallback onTap;

  String _kindLabel() => switch (item.kind) {
    CatalogItemKind.album => strings.fallbackAlbumTitle,
    CatalogItemKind.artist ||
    CatalogItemKind.profile => strings.fallbackArtistTitle,
    CatalogItemKind.podcast => strings.fallbackPodcastTitle,
    _ => strings.fallbackPlaylistTitle,
  };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isArtist =
        item.kind == CatalogItemKind.artist ||
        item.kind == CatalogItemKind.profile;
    final rawSub = sanitizeDisplayText(
      item.subtitle.isNotEmpty ? item.subtitle : item.artist,
    ).trim();
    final kindLabel = _kindLabel();
    final subtitleText = rawSub.isEmpty ? kindLabel : '$kindLabel · $rawSub';

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16.0, vertical: 4.0),
      child: Material(
        color: scheme.surfaceContainerLow,
        borderRadius: SeaowShapes.lgRadius,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          borderRadius: SeaowShapes.lgRadius,
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 12.0,
              vertical: 10.0,
            ),
            child: Row(
              children: <Widget>[
                SeaowArtwork(
                  coverUrl: item.cover,
                  bridge: bridge,
                  size: 48.0,
                  circular: isArtist,
                  borderRadius: isArtist ? SeaowShapes.full : SeaowShapes.md,
                  seedId: item.id,
                  hue: item.hue.toDouble(),
                ),
                const SizedBox(width: 12.0),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Text(
                        sanitizeDisplayText(item.title),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackTitle.copyWith(
                          color: scheme.onSurface,
                        ),
                      ),
                      const SizedBox(height: 2.0),
                      Text(
                        subtitleText,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 8.0),
                SeaowIcon(
                  SeaowIcons.chevronRight,
                  size: 18.0,
                  color: scheme.onSurfaceVariant,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
