import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/seao_cover_image_provider.dart';
import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../core/wire_keys.dart';
import '../theme/contrast_scrim.dart';
import '../theme/seaow_shapes.dart';

/// Pure GPU-rounded artwork surface supporting HTTPS covers, RAM-decoded
/// offline references via [SeaoCoverImageProvider], injectable test
/// [ImageProvider]s, and warm tonal Espresso/Crema fallbacks.
class SeaowArtwork extends StatelessWidget {
  const SeaowArtwork({
    super.key,
    this.coverUrl,
    this.imageProvider,
    this.bridge,
    this.offlineCoverLoader,
    this.offlineLoaderKey,
    this.size,
    this.width,
    this.height,
    this.borderRadius = SeaowShapes.md,
    this.circular = false,
    this.fit = BoxFit.cover,
    this.hue,
    this.seedId,
    this.semanticLabel,
    this.overlay,
    this.showFallbackGlyph = true,
    this.fadeDuration = const Duration(milliseconds: 160),
  });

  static const Key fallbackSwatchKey = ValueKey<String>(
    'artwork_fallback_swatch',
  );

  static final RegExp _offlineHexHashPattern = RegExp(r'^[0-9a-fA-F]{16,64}$');

  final String? coverUrl;
  final ImageProvider<Object>? imageProvider;
  final SeaowCoreBridge? bridge;
  final OfflineCoverLoader? offlineCoverLoader;
  final Object? offlineLoaderKey;
  final double? size;
  final double? width;
  final double? height;
  final double borderRadius;
  final bool circular;
  final BoxFit fit;
  final double? hue;
  final String? seedId;
  final String? semanticLabel;
  final Widget? overlay;
  final bool showFallbackGlyph;
  final Duration fadeDuration;

  /// Pure provider resolver shared by rendering and unit tests.
  static ImageProvider<Object>? resolveImageProvider({
    String? coverUrl,
    ImageProvider<Object>? imageProvider,
    SeaowCoreBridge? bridge,
    OfflineCoverLoader? offlineCoverLoader,
    Object? offlineLoaderKey,
  }) {
    if (imageProvider != null) {
      return imageProvider;
    }
    final trimmed = coverUrl?.trim() ?? '';
    if (trimmed.isEmpty) {
      return null;
    }
    final isOfflineRef =
        trimmed.startsWith(WireKeys.seaoScheme) ||
        ((bridge != null || offlineCoverLoader != null) &&
            _offlineHexHashPattern.hasMatch(trimmed));
    if (isOfflineRef) {
      if (offlineCoverLoader != null) {
        return SeaoCoverImageProvider(
          coverRef: trimmed,
          loader: offlineCoverLoader,
          loaderKey: offlineLoaderKey,
        );
      }
      if (bridge != null) {
        return SeaoCoverImageProvider.fromBridge(
          bridge: bridge,
          coverRef: trimmed,
        );
      }
      return null;
    }
    final uri = Uri.tryParse(trimmed);
    if (uri != null &&
        uri.scheme == 'https' &&
        uri.hasAuthority &&
        uri.host.isNotEmpty &&
        uri.userInfo.isEmpty) {
      return NetworkImage(trimmed);
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final effectiveWidth = width ?? size;
    final effectiveHeight = height ?? size;
    final effectiveProvider = resolveImageProvider(
      coverUrl: coverUrl,
      imageProvider: imageProvider,
      bridge: bridge,
      offlineCoverLoader: offlineCoverLoader,
      offlineLoaderKey: offlineLoaderKey,
    );
    final effectiveHue =
        hue ??
        (seedId != null && seedId!.isNotEmpty
            ? stableHueForId(seedId!).toDouble()
            : 28.0);
    final double? minDim;
    if (effectiveWidth != null && effectiveHeight != null) {
      minDim = math.min(effectiveWidth, effectiveHeight);
    } else {
      minDim = effectiveWidth ?? effectiveHeight;
    }
    final shouldShowGlyph =
        showFallbackGlyph && (minDim == null || minDim >= 28.0);

    final stack = Stack(
      fit: StackFit.expand,
      children: <Widget>[
        _ArtworkFallbackSwatch(
          key: fallbackSwatchKey,
          hue: effectiveHue,
          showGlyph: shouldShowGlyph,
        ),
        if (effectiveProvider != null)
          Image(
            image: effectiveProvider,
            fit: fit,
            filterQuality: FilterQuality.medium,
            gaplessPlayback: true,
            frameBuilder:
                (
                  BuildContext context,
                  Widget child,
                  int? frame,
                  bool wasSynchronouslyLoaded,
                ) {
                  if (wasSynchronouslyLoaded || fadeDuration == Duration.zero) {
                    return child;
                  }
                  return AnimatedOpacity(
                    opacity: frame == null ? 0.0 : 1.0,
                    duration: fadeDuration,
                    curve: Curves.easeOut,
                    child: child,
                  );
                },
            errorBuilder:
                (BuildContext context, Object error, StackTrace? stackTrace) {
                  return const SizedBox.shrink();
                },
          ),
        ?overlay,
      ],
    );

    final Widget clipped;
    if (circular) {
      clipped = ClipOval(clipBehavior: Clip.antiAlias, child: stack);
    } else if (borderRadius.isFinite && borderRadius > 0.0) {
      clipped = ClipRRect(
        borderRadius: BorderRadius.circular(borderRadius),
        clipBehavior: Clip.antiAlias,
        child: stack,
      );
    } else {
      clipped = ClipRect(child: stack);
    }

    Widget result = (effectiveWidth != null || effectiveHeight != null)
        ? SizedBox(width: effectiveWidth, height: effectiveHeight, child: clipped)
        : clipped;

    final cleanLabel = sanitizeNullableDisplayText(semanticLabel)?.trim();
    if (cleanLabel != null && cleanLabel.isNotEmpty) {
      result = Semantics(
        image: true,
        label: cleanLabel,
        child: ExcludeSemantics(child: result),
      );
    }

    return result;
  }
}

class _ArtworkFallbackSwatch extends StatelessWidget {
  const _ArtworkFallbackSwatch({
    super.key,
    required this.hue,
    required this.showGlyph,
  });

  final double hue;
  final bool showGlyph;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final safeHue = hue.isFinite ? hue : 28.0;
    final normalizedHue = ((safeHue % 360.0) + 360.0) % 360.0;

    final Color topColor;
    final Color bottomColor;
    if (isDark) {
      final topTint = HSVColor.fromAHSV(1.0, normalizedHue, 0.42, 0.30).toColor();
      final botTint = HSVColor.fromAHSV(1.0, normalizedHue, 0.42, 0.18).toColor();
      topColor = mixColor(scheme.surfaceContainer, topTint, 0.55);
      bottomColor = mixColor(scheme.surfaceContainerLowest, botTint, 0.55);
    } else {
      final topTint = HSVColor.fromAHSV(1.0, normalizedHue, 0.30, 0.88).toColor();
      final botTint = HSVColor.fromAHSV(1.0, normalizedHue, 0.30, 0.78).toColor();
      topColor = mixColor(scheme.surfaceContainer, topTint, 0.45);
      bottomColor = mixColor(scheme.surfaceContainerHigh, botTint, 0.45);
    }

    return DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: <Color>[topColor, bottomColor],
        ),
      ),
      child: showGlyph
          ? Center(
              child: FractionallySizedBox(
                widthFactor: 0.38,
                heightFactor: 0.38,
                child: CustomPaint(
                  painter: _ArtworkFallbackGlyphPainter(
                    color: scheme.onSurfaceVariant.withValues(alpha: 0.30),
                  ),
                ),
              ),
            )
          : const SizedBox.shrink(),
    );
  }
}

class _ArtworkFallbackGlyphPainter extends CustomPainter {
  const _ArtworkFallbackGlyphPainter({required this.color});

  final Color color;

  static const List<double> _ratios = <double>[0.42, 0.84, 0.58];

  @override
  void paint(Canvas canvas, Size size) {
    final side = math.min(size.width, size.height);
    if (!side.isFinite || side < 8.0) {
      return;
    }
    final barW = (side * 0.18).clamp(2.0, 5.0);
    final gap = side * 0.14;
    final totalW = barW * 3.0 + gap * 2.0;
    final startX = (size.width - totalW) / 2.0;
    final centerY = size.height / 2.0;
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.fill
      ..isAntiAlias = true;
    for (var i = 0; i < _ratios.length; i++) {
      final h = math.max(barW, side * _ratios[i]);
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(startX + i * (barW + gap), centerY - h / 2.0, barW, h),
          Radius.circular(barW / 2.0),
        ),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ArtworkFallbackGlyphPainter oldDelegate) {
    return color != oldDelegate.color;
  }
}
