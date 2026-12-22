import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/adaptive_contrast_scrim.dart';
import '../widgets/cover_palette_extractor.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';

/// Formats an aggregate collection duration using plain ASCII spaces.
String formatCollectionDuration(int totalSeconds) {
  if (totalSeconds <= 0) {
    return '';
  }
  final totalMinutes = math.max(1, (totalSeconds / 60.0).round());
  if (totalMinutes < 60) {
    return '$totalMinutes min';
  }
  final hours = totalMinutes ~/ 60;
  final minutes = totalMinutes % 60;
  if (minutes == 0) {
    return '$hours h';
  }
  return '$hours h ${minutes.toString().padLeft(2, '0')}';
}

/// Derives a subtle deterministic ambient accent tint from an entity ID.
Color resolveDetailAmbientTint(String seedId, {required bool isDark}) {
  final hue = stableHueForId(seedId).toDouble();
  return HSLColor.fromAHSL(
    1.0,
    hue,
    isDark ? 0.36 : 0.34,
    isDark ? 0.30 : 0.72,
  ).toColor();
}

/// Subtle cover-tinted radial aura painted behind detail scroll surfaces with
/// automatic real album-art color extraction and smooth 500ms cross-fade.
class MobileDetailRadialAura extends StatefulWidget {
  const MobileDetailRadialAura({
    super.key,
    required this.tint,
    required this.isDark,
    this.coverUrl,
    this.bridge,
    this.seedId = '',
  });

  final Color tint;
  final bool isDark;
  final String? coverUrl;
  final SeaowCoreBridge? bridge;
  final String seedId;

  @override
  State<MobileDetailRadialAura> createState() => _MobileDetailRadialAuraState();
}

class _MobileDetailRadialAuraState extends State<MobileDetailRadialAura> {
  Color? _extractedColor;
  String? _activeKey;

  @override
  void initState() {
    super.initState();
    _extractCoverColor();
  }

  @override
  void didUpdateWidget(covariant MobileDetailRadialAura oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.coverUrl != widget.coverUrl ||
        oldWidget.seedId != widget.seedId) {
      _extractCoverColor();
    }
  }

  void _extractCoverColor() {
    final raw = widget.coverUrl?.trim() ?? '';
    if (raw.isEmpty) {
      _activeKey = null;
      _extractedColor = null;
      return;
    }
    final key = SeaowArtwork.upgradeCoverUrlHiRes(
      raw,
      targetPx: SeaowArtwork.thumbBucketPx,
    );
    _activeKey = key;
    final cached = SeaowCoverPaletteExtractor.getCached(key);
    if (cached != null) {
      _extractedColor = cached.vibrantColor;
      return;
    }
    final provider = SeaowArtwork.resolvePaletteImageProvider(
      coverUrl: raw,
      bridge: widget.bridge,
    );
    if (provider == null) return;
    unawaited(
      SeaowCoverPaletteExtractor.extract(
        provider,
        cacheKey: key,
        fallbackHue: stableHueForId(widget.seedId).toDouble(),
      ).then((SeaowCoverPalette palette) {
        if (!mounted || _activeKey != key) return;
        setState(() => _extractedColor = palette.vibrantColor);
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final effective = _extractedColor ?? widget.tint;
    final targetGlow = effective.withValues(alpha: widget.isDark ? 0.30 : 0.18);
    return IgnorePointer(
      child: TweenAnimationBuilder<Color?>(
        tween: ColorTween(end: targetGlow),
        duration: const Duration(milliseconds: 500),
        curve: Curves.easeOutCubic,
        builder: (BuildContext context, Color? color, Widget? _) {
          return CustomPaint(
            painter: _DetailRadialAuraPainter(glowColor: color ?? targetGlow),
          );
        },
      ),
    );
  }
}

class _DetailRadialAuraPainter extends CustomPainter {
  const _DetailRadialAuraPainter({required this.glowColor});

  final Color glowColor;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width * 0.50, size.width * 0.72);
    final radius = math.max(1.0, size.width * 1.25);
    final paint = Paint()
      ..shader = RadialGradient(
        stops: const <double>[0.0, 0.55, 1.0],
        colors: <Color>[
          glowColor,
          glowColor.withValues(alpha: glowColor.a * 0.35),
          glowColor.withValues(alpha: 0.0),
        ],
      ).createShader(Rect.fromCircle(center: center, radius: radius));
    canvas.drawRect(Offset.zero & size, paint);
  }

  @override
  bool shouldRepaint(covariant _DetailRadialAuraPainter oldDelegate) {
    return oldDelegate.glowColor != glowColor;
  }
}

/// Full-bleed edge-to-edge 1:1 square artwork hero dissolving cleanly into
/// the scaffold surface behind the status bar.
class MobileDetailFullBleedHero extends StatelessWidget {
  const MobileDetailFullBleedHero({
    super.key,
    required this.seedId,
    required this.title,
    required this.bridge,
    this.coverUrl,
    this.coverTint,
  });

  final String seedId;
  final String title;
  final String? coverUrl;
  final Color? coverTint;
  final SeaowCoreBridge bridge;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final tint = coverTint ?? resolveDetailAmbientTint(seedId, isDark: isDark);

    return AspectRatio(
      key: const ValueKey<String>('mobile_detail_hero_artwork'),
      aspectRatio: 1.0,
      child: AdaptiveContrastScrim(
        dissolve: ScrimDissolveDirection.bottom,
        includeTopVeil: true,
        bottomLocalizedOnly: true,
        backdropColor: Colors.transparent,
        coverSampleColor: tint,
        foregroundTextColor: scheme.onSurface,
        background: SeaowArtwork(
          coverUrl: coverUrl,
          bridge: bridge,
          borderRadius: 0.0,
          seedId: seedId,
          hue: stableHueForId(seedId).toDouble(),
          fit: BoxFit.cover,
          semanticLabel: sanitizeDisplayText(title),
        ),
      ),
    );
  }
}

/// Floating 42dp frosted circular top bar (`<`, optional Download, `···`).
class MobileDetailFloatingTopBar extends StatelessWidget {
  const MobileDetailFloatingTopBar({
    super.key,
    required this.onBack,
    required this.onMore,
    this.showDownload = false,
    this.isDownloaded = false,
    this.isDownloading = false,
    this.onToggleDownload,
    this.downloadTooltip,
  });

  final VoidCallback onBack;
  final VoidCallback onMore;
  final bool showDownload;
  final bool isDownloaded;
  final bool isDownloading;
  final VoidCallback? onToggleDownload;
  final String? downloadTooltip;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final plateColor = isDark
        ? const Color(0x9E1D1815)
        : const Color(0xD9FFF8F4);
    final rimColor = isDark
        ? Colors.white.withValues(alpha: 0.18)
        : const Color(0x26211A16);

    Widget buildCircle({
      required Key key,
      required Widget child,
      required VoidCallback? onPressed,
      String? tooltip,
    }) {
      final button = Material(
        color: plateColor,
        shape: CircleBorder(side: BorderSide(color: rimColor, width: 1.0)),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: key,
          customBorder: SeaowShapes.circleShape,
          onTap: onPressed,
          child: SizedBox(width: 42.0, height: 42.0, child: Center(child: child)),
        ),
      );
      if (tooltip != null && tooltip.isNotEmpty) {
        return Tooltip(message: tooltip, child: button);
      }
      return button;
    }

    return SafeArea(
      bottom: false,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12.0, vertical: 6.0),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: <Widget>[
            buildCircle(
              key: const ValueKey<String>('mobile_detail_back_btn'),
              onPressed: onBack,
              child: SeaowIcon(
                SeaowIcons.chevronLeft,
                size: 20.0,
                color: scheme.onSurface,
              ),
            ),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                if (showDownload) ...<Widget>[
                  buildCircle(
                    key: const ValueKey<String>('mobile_detail_download_btn'),
                    tooltip: downloadTooltip,
                    onPressed: isDownloading ? null : onToggleDownload,
                    child: isDownloading
                        ? SizedBox(
                            width: 18.0,
                            height: 18.0,
                            child: CircularProgressIndicator(
                              strokeWidth: 2.0,
                              color: scheme.primary,
                            ),
                          )
                        : SeaowIcon(
                            isDownloaded
                                ? SeaowIcons.downloadDone
                                : SeaowIcons.download,
                            size: 19.0,
                            color: isDownloaded ? null : scheme.onSurface,
                          ),
                  ),
                  const SizedBox(width: 8.0),
                ],
                buildCircle(
                  key: const ValueKey<String>('mobile_detail_more_btn'),
                  onPressed: onMore,
                  child: SeaowIcon(
                    SeaowIcons.moreHoriz,
                    size: 20.0,
                    color: scheme.onSurface,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// Centered optical triptych: `[46dp 🔀] [50dp ▶ Listen] [46dp +/✓]`.
class MobileDetailOpticalTriptych extends StatelessWidget {
  const MobileDetailOpticalTriptych({
    super.key,
    required this.strings,
    required this.saved,
    required this.canPlay,
    required this.onPlay,
    required this.onShuffle,
    required this.onToggleSave,
    this.saveTooltip,
  });

  final SeaowStrings strings;
  final bool saved;
  final bool canPlay;
  final VoidCallback onPlay;
  final VoidCallback onShuffle;
  final VoidCallback onToggleSave;
  final String? saveTooltip;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final tonalColor = scheme.surfaceContainerHigh.withValues(alpha: 0.88);
    final borderSide = BorderSide(
      color: scheme.outlineVariant.withValues(alpha: 0.55),
      width: 1.0,
    );

    Widget buildSideCircle({
      required Key key,
      required VoidCallback? onTap,
      required Widget icon,
      String? tooltip,
    }) {
      final circle = Material(
        color: tonalColor,
        shape: CircleBorder(side: borderSide),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: key,
          customBorder: SeaowShapes.circleShape,
          onTap: onTap,
          child: SizedBox(width: 46.0, height: 46.0, child: Center(child: icon)),
        ),
      );
      if (tooltip != null && tooltip.isNotEmpty) {
        return Tooltip(message: tooltip, child: circle);
      }
      return circle;
    }

    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints constraints) {
        final narrow = constraints.maxWidth < 310.0;
        final gap = narrow ? 10.0 : 14.0;
        final availableCenter = math.max(
          0.0,
          constraints.maxWidth - 92.0 - gap * 2.0,
        );
        final minBtnWidth = math.min(narrow ? 112.0 : 144.0, availableCenter);
        final horizontalPad = narrow ? 14.0 : 22.0;

        return Row(
          mainAxisAlignment: MainAxisAlignment.center,
          children: <Widget>[
            buildSideCircle(
              key: const ValueKey<String>('mobile_detail_shuffle_btn'),
              onTap: canPlay ? onShuffle : null,
              icon: SeaowIcon(
                SeaowIcons.shuffle,
                size: 19.0,
                color: canPlay
                    ? scheme.onSurface
                    : scheme.onSurfaceVariant.withValues(alpha: 0.45),
              ),
            ),
            SizedBox(width: gap),
            Flexible(
              child: ConstrainedBox(
                constraints: BoxConstraints(
                  minWidth: minBtnWidth,
                  minHeight: 50.0,
                ),
                child: FilledButton(
                  key: const ValueKey<String>('mobile_detail_play_btn'),
                  onPressed: canPlay ? onPlay : null,
                  style: FilledButton.styleFrom(
                    minimumSize: Size(minBtnWidth, 50.0),
                    backgroundColor: scheme.primary,
                    foregroundColor: scheme.onPrimary,
                    shape: SeaowShapes.pillShape,
                    padding: EdgeInsets.symmetric(
                      horizontal: horizontalPad,
                      vertical: 12.0,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      SeaowIcon(
                        SeaowIcons.play,
                        size: 19.0,
                        color: canPlay
                            ? scheme.onPrimary
                            : scheme.onSurface.withValues(alpha: 0.38),
                      ),
                      const SizedBox(width: 8.0),
                      Flexible(
                        child: Text(
                          strings.heroListenCta,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.pillButton.copyWith(
                            fontSize: 15.0,
                            fontWeight: FontWeight.w700,
                            color: canPlay
                                ? scheme.onPrimary
                                : scheme.onSurface.withValues(alpha: 0.38),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            SizedBox(width: gap),
            buildSideCircle(
              key: const ValueKey<String>('mobile_detail_save_btn'),
              tooltip: saveTooltip,
              onTap: onToggleSave,
              icon: SeaowIcon(
                saved ? SeaowIcons.check : SeaowIcons.plus,
                size: 20.0,
                color: saved ? ext.success : scheme.onSurface,
              ),
            ),
          ],
        );
      },
    );
  }
}

/// Rounded tonal action tile used inside collection and artist overflow sheets.
class MobileDetailSheetActionTile extends StatelessWidget {
  const MobileDetailSheetActionTile({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.destructive = false,
    this.iconColor,
  });

  final SeaowIconGlyph icon;
  final String label;
  final VoidCallback onTap;
  final bool destructive;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final foreground = destructive ? scheme.error : scheme.onSurface;
    final resolvedIconColor = destructive
        ? scheme.error
        : (iconColor ?? scheme.onSurface);

    return Material(
      color: scheme.surfaceContainer,
      borderRadius: SeaowShapes.lgRadius,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        borderRadius: SeaowShapes.lgRadius,
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 52.0),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 16.0,
              vertical: 12.0,
            ),
            child: Row(
              children: <Widget>[
                SeaowIcon(icon, size: 20.0, color: resolvedIconColor),
                const SizedBox(width: 14.0),
                Expanded(
                  child: Text(
                    sanitizeDisplayText(label),
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: SeaowTypography.trackTitle.copyWith(
                      color: foreground,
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
