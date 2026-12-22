import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../core/cover_disk_cache.dart';
import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'seaow_artwork.dart';
import 'seaow_icons.dart';
import 'seaow_motion.dart';

/// Borderless rounded cover card (circular for artists) showing a discreet dark
/// frosted circular Play button strictly on desktop hover or mobile press.
class SeaowMediaCard extends StatefulWidget {
  const SeaowMediaCard({
    super.key,
    required this.title,
    this.subtitle = '',
    this.coverUrl,
    this.imageProvider,
    this.bridge,
    this.hue,
    this.seedId,
    this.isArtist = false,
    this.isOffline = false,
    this.width,
    this.titleMaxLines = 2,
    this.subtitleMaxLines = 1,
    this.playTooltip,
    this.onTap,
    this.onQuickPlay,
  });

  static const Key quickPlayButtonKey = ValueKey<String>(
    'media_card_quick_play',
  );
  static const Key offlineBadgeKey = ValueKey<String>(
    'media_card_offline_badge',
  );
  static const Key artworkClipKey = ValueKey<String>('media_card_artwork_clip');

  final String title;
  final String subtitle;
  final String? coverUrl;
  final ImageProvider<Object>? imageProvider;
  final SeaowCoreBridge? bridge;
  final double? hue;
  final String? seedId;
  final bool isArtist;
  final bool isOffline;
  final double? width;
  final int titleMaxLines;
  final int subtitleMaxLines;
  final String? playTooltip;
  final VoidCallback? onTap;
  final VoidCallback? onQuickPlay;

  @override
  State<SeaowMediaCard> createState() => _SeaowMediaCardState();
}

class _SeaowMediaCardState extends State<SeaowMediaCard> {
  bool _hovered = false;
  bool _pressed = false;

  bool get _showQuickPlay =>
      widget.onQuickPlay != null && (_hovered || _pressed);

  void _setHovered(bool value) {
    if (_hovered == value) {
      return;
    }
    setState(() {
      _hovered = value;
    });
  }

  void _setPressed(bool value) {
    if (_pressed == value) {
      return;
    }
    setState(() {
      _pressed = value;
    });
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final cleanTitle = sanitizeDisplayText(widget.title).trim();
    final cleanSubtitle = sanitizeDisplayText(widget.subtitle).trim();
    final align = widget.isArtist ? TextAlign.center : TextAlign.start;

    final cover = AspectRatio(
      aspectRatio: 1.0,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          SeaowArtwork(
            key: SeaowMediaCard.artworkClipKey,
            coverUrl: widget.coverUrl,
            imageProvider: widget.imageProvider,
            bridge: widget.bridge,
            targetPixels: 544,
            hue: widget.hue,
            seedId: widget.seedId ?? cleanTitle,
            circular: widget.isArtist,
            borderRadius: widget.isArtist ? SeaowShapes.full : SeaowShapes.lg,
          ),
          if (widget.isOffline)
            Positioned(
              top: 8.0,
              left: 8.0,
              child: DecoratedBox(
                key: SeaowMediaCard.offlineBadgeKey,
                decoration: BoxDecoration(
                  color: scheme.surface.withValues(alpha: 0.90),
                  shape: BoxShape.circle,
                  boxShadow: <BoxShadow>[
                    BoxShadow(
                      color: const Color(0xFF000000).withValues(alpha: 0.22),
                      blurRadius: 6.0,
                      offset: const Offset(0.0, 2.0),
                    ),
                  ],
                ),
                child: const SizedBox.square(
                  dimension: 26.0,
                  child: Center(
                    child: SeaowIcon(SeaowIcons.downloadDone, size: 15.0),
                  ),
                ),
              ),
            ),
          if (_showQuickPlay)
            Positioned(
              right: 10.0,
              bottom: 10.0,
              child: _FrostedQuickPlayButton(
                key: SeaowMediaCard.quickPlayButtonKey,
                tooltip: widget.playTooltip,
                onPressed: widget.onQuickPlay!,
              ),
            ),
        ],
      ),
    );

    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: widget.isArtist
          ? CrossAxisAlignment.center
          : CrossAxisAlignment.start,
      children: <Widget>[
        cover,
        const SizedBox(height: 8.0),
        Text(
          cleanTitle,
          maxLines: widget.titleMaxLines,
          overflow: TextOverflow.ellipsis,
          textAlign: align,
          style: SeaowTypography.trackTitle.copyWith(
            fontSize: 14.0,
            height: 18.0 / 14.0,
            color: scheme.onSurface,
          ),
        ),
        if (cleanSubtitle.isNotEmpty) ...<Widget>[
          const SizedBox(height: 2.0),
          Text(
            cleanSubtitle,
            maxLines: widget.subtitleMaxLines,
            overflow: TextOverflow.ellipsis,
            textAlign: align,
            style: SeaowTypography.trackSubtitle.copyWith(
              fontSize: 12.0,
              height: 16.0 / 12.0,
              color: scheme.onSurfaceVariant,
            ),
          ),
        ],
      ],
    );

    final interactive = SeaowPressableScale(
      pressedScale: 0.965,
      enabled: widget.onTap != null,
      child: MouseRegion(
        cursor: widget.onTap != null || widget.onQuickPlay != null
            ? SystemMouseCursors.click
            : MouseCursor.defer,
        onEnter: (_) => _setHovered(true),
        onExit: (_) => _setHovered(false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          onTapDown: (_) => _setPressed(true),
          onTapUp: (_) => _setPressed(false),
          onTapCancel: () => _setPressed(false),
          child: content,
        ),
      ),
    );

    if (widget.width != null) {
      return SizedBox(width: widget.width, child: interactive);
    }
    return interactive;
  }
}

class _FrostedQuickPlayButton extends StatelessWidget {
  const _FrostedQuickPlayButton({
    super.key,
    required this.onPressed,
    this.tooltip,
  });

  final VoidCallback onPressed;
  final String? tooltip;

  @override
  Widget build(BuildContext context) {
    Widget button = SizedBox.square(
      dimension: 38.0,
      child: ClipOval(
        clipBehavior: Clip.antiAlias,
        child: BackdropFilter(
          filter: ui.ImageFilter.blur(sigmaX: 10.0, sigmaY: 10.0),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: SeaowDarkColors.surfaceContainer.withValues(alpha: 0.80),
              shape: BoxShape.circle,
              border: Border.all(
                color: SeaowDarkColors.onSurface.withValues(alpha: 0.18),
                width: 1.0,
              ),
            ),
            child: Material(
              type: MaterialType.transparency,
              child: InkWell(
                customBorder: SeaowShapes.circleShape,
                onTap: onPressed,
                splashColor: SeaowDarkColors.onSurface.withValues(alpha: 0.16),
                child: const Center(
                  child: SeaowIcon(
                    SeaowIcons.play,
                    size: 18.0,
                    color: SeaowDarkColors.onSurface,
                    applyOpticalPlayOffset: true,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );

    if (tooltip != null && tooltip!.isNotEmpty) {
      button = Tooltip(message: tooltip!, child: button);
    }

    return Semantics(button: true, child: button);
  }
}

/// Borderless horizontal rail of media cards with zero visible horizontal
/// scrollbar and intrinsic vertical height safe at 1.3x text scaling.
class SeaowMediaShelf extends StatelessWidget {
  const SeaowMediaShelf({
    super.key,
    required this.children,
    this.title,
    this.trailing,
    this.spacing = 16.0,
    this.padding = const EdgeInsets.symmetric(horizontal: 16.0),
    this.controller,
  });

  final List<Widget> children;
  final String? title;
  final Widget? trailing;
  final double spacing;
  final EdgeInsetsGeometry padding;
  final ScrollController? controller;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final cleanTitle = sanitizeNullableDisplayText(title)?.trim() ?? '';
    final viewportWidth = MediaQuery.maybeSizeOf(context)?.width ?? 420.0;
    final visibleHeadCount = ((viewportWidth / 160.0).ceil() + 1).clamp(3, 8);
    final spaced = <Widget>[];
    for (var i = 0; i < children.length; i++) {
      if (i > 0) {
        spaced.add(SizedBox(width: spacing));
      }
      final item = children[i];
      spaced.add(
        i < visibleHeadCount
            ? item
            : SeaowCoverPriorityScope(
                priority: CoverFetchPriority.normal,
                child: item,
              ),
      );
    }

    final scroller = ScrollConfiguration(
      behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
      child: SingleChildScrollView(
        controller: controller,
        scrollDirection: Axis.horizontal,
        padding: padding,
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: spaced,
        ),
      ),
    );

    if (cleanTitle.isEmpty && trailing == null) {
      return scroller;
    }

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Padding(
          padding: padding,
          child: Row(
            children: <Widget>[
              if (cleanTitle.isNotEmpty)
                Expanded(
                  child: Text(
                    cleanTitle,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.sectionTitle.copyWith(
                      color: scheme.onSurface,
                    ),
                  ),
                )
              else
                const Spacer(),
              if (trailing != null) ...<Widget>[
                const SizedBox(width: 8.0),
                trailing!,
              ],
            ],
          ),
        ),
        const SizedBox(height: 12.0),
        scroller,
      ],
    );
  }
}
