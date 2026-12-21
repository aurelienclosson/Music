import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/contrast_scrim.dart';
import '../theme/seaow_colors.dart';

/// Smooth GPU alpha dissolve direction applied to full-bleed stage artwork.
enum ScrimDissolveDirection { none, bottom, right, bottomAndRight }

/// Resolved adaptive contrast tokens and scrim parameters for a stage surface.
@immutable
class AdaptiveScrimMetrics {
  const AdaptiveScrimMetrics({
    required this.stagePalette,
    required this.overlayScrim,
    required this.bodyInk,
    required this.mutedInk,
    required this.scrimBase,
    required this.scrimAlpha,
    required this.effectiveContrast,
  });

  final AdaptiveStagePalette stagePalette;
  final OverlayScrimResult? overlayScrim;
  final Color bodyInk;
  final Color mutedInk;
  final Color scrimBase;
  final double scrimAlpha;
  final double effectiveContrast;

  Color get scrimColor => scrimBase.withValues(alpha: scrimAlpha);
}

typedef AdaptiveScrimChildBuilder =
    Widget Function(BuildContext context, AdaptiveScrimMetrics metrics);

/// Full-bleed artwork stage wrapper applying adaptive contrast scrims and
/// optional multi-stop alpha dissolves so foreground text remains legible
/// (`>= 4.5:1`) even over pure `#FFFFFF` covers.
class AdaptiveContrastScrim extends StatelessWidget {
  const AdaptiveContrastScrim({
    super.key,
    required this.background,
    this.child,
    this.builder,
    this.paletteSamples,
    this.coverSampleColor,
    this.foregroundTextColor,
    this.targetContrast = 4.65,
    this.dissolve = ScrimDissolveDirection.bottom,
    this.includeTopVeil = false,
    this.bottomLocalizedOnly = false,
    this.backdropColor,
    this.borderRadius,
  });

  static const Key scrimOverlayKey = ValueKey<String>(
    'adaptive_contrast_scrim_overlay',
  );
  static const Key dissolveMaskKey = ValueKey<String>(
    'adaptive_contrast_dissolve_mask',
  );
  static const Key topVeilKey = ValueKey<String>('adaptive_contrast_top_veil');

  final Widget background;
  final Widget? child;
  final AdaptiveScrimChildBuilder? builder;
  final CoverPaletteSamples? paletteSamples;
  final Color? coverSampleColor;
  final Color? foregroundTextColor;
  final double targetContrast;
  final ScrimDissolveDirection dissolve;
  final bool includeTopVeil;
  final bool bottomLocalizedOnly;
  final Color? backdropColor;
  final BorderRadius? borderRadius;

  /// Pure deterministic contrast resolver shared by widget build and tests.
  static AdaptiveScrimMetrics resolveMetrics({
    required bool isDarkTheme,
    CoverPaletteSamples? paletteSamples,
    Color? coverSampleColor,
    Color? foregroundTextColor,
    double targetContrast = 4.65,
  }) {
    final samples =
        paletteSamples ??
        (coverSampleColor != null
            ? CoverPaletteSamples.solid(coverSampleColor)
            : CoverPaletteSamples.solid(
                isDarkTheme
                    ? SeaowDarkColors.surface
                    : SeaowLightColors.surface,
              ));

    final stagePalette = computeAdaptiveStagePalette(
      samples,
      isDarkTheme: isDarkTheme,
    );

    if (foregroundTextColor != null) {
      Color worstZone = samples.overall;
      var lowestRawContrast = 22.0;
      for (final zone in samples.zones) {
        final raw = contrastRatio(foregroundTextColor, zone);
        if (raw < lowestRawContrast) {
          lowestRawContrast = raw;
          worstZone = zone;
        }
      }
      final overlay = computeOverlayScrim(
        worstZone,
        foregroundText: foregroundTextColor,
        isDarkTheme: isDarkTheme,
        targetContrast: targetContrast,
      );
      return AdaptiveScrimMetrics(
        stagePalette: stagePalette,
        overlayScrim: overlay,
        bodyInk: foregroundTextColor,
        mutedInk: foregroundTextColor.withValues(alpha: 0.84),
        scrimBase: overlay.scrimBase,
        scrimAlpha: overlay.scrimAlpha,
        effectiveContrast: overlay.effectiveContrast,
      );
    }

    return AdaptiveScrimMetrics(
      stagePalette: stagePalette,
      overlayScrim: null,
      bodyInk: stagePalette.bodyInk,
      mutedInk: stagePalette.mutedInk,
      scrimBase: stagePalette.scrimBase,
      scrimAlpha: stagePalette.scrimAlpha,
      effectiveContrast: stagePalette.minBodyContrast,
    );
  }

  Widget _applyDissolve(Widget layer) {
    if (dissolve == ScrimDissolveDirection.none) {
      return layer;
    }

    Widget wrapHorizontal(Widget target, {Key? key}) {
      return ShaderMask(
        key: key,
        blendMode: BlendMode.dstIn,
        shaderCallback: (Rect bounds) {
          return const LinearGradient(
            begin: Alignment.centerLeft,
            end: Alignment.centerRight,
            colors: <Color>[
              Color(0xFF000000),
              Color(0xFF000000),
              Color(0x8F000000),
              Color(0x29000000),
              Color(0x00000000),
            ],
            stops: <double>[0.0, 0.48, 0.74, 0.90, 1.0],
          ).createShader(bounds);
        },
        child: target,
      );
    }

    Widget wrapVertical(Widget target, {Key? key}) {
      return ShaderMask(
        key: key,
        blendMode: BlendMode.dstIn,
        shaderCallback: (Rect bounds) {
          return const LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: <Color>[
              Color(0xFF000000),
              Color(0xFF000000),
              Color(0x8F000000),
              Color(0x29000000),
              Color(0x00000000),
            ],
            stops: <double>[0.0, 0.46, 0.72, 0.90, 1.0],
          ).createShader(bounds);
        },
        child: target,
      );
    }

    switch (dissolve) {
      case ScrimDissolveDirection.bottom:
        return wrapVertical(layer, key: dissolveMaskKey);
      case ScrimDissolveDirection.right:
        return wrapHorizontal(layer, key: dissolveMaskKey);
      case ScrimDissolveDirection.bottomAndRight:
        return wrapVertical(wrapHorizontal(layer), key: dissolveMaskKey);
      case ScrimDissolveDirection.none:
        return layer;
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final metrics = resolveMetrics(
      isDarkTheme: isDark,
      paletteSamples: paletteSamples,
      coverSampleColor: coverSampleColor,
      foregroundTextColor: foregroundTextColor,
      targetContrast: targetContrast,
    );

    final effectiveBackdrop = backdropColor ?? scheme.surface;
    final base = metrics.scrimBase;
    final a = metrics.scrimAlpha.clamp(0.0, 1.0);

    final List<Color> scrimColors;
    final List<double> scrimStops;
    if (bottomLocalizedOnly) {
      scrimColors = <Color>[
        base.withValues(alpha: (a * 0.12).clamp(0.0, 1.0)),
        base.withValues(alpha: (a * 0.34).clamp(0.0, 1.0)),
        base.withValues(alpha: (a * 0.72).clamp(0.0, 1.0)),
        base.withValues(alpha: (a * 0.94).clamp(0.0, 1.0)),
        base.withValues(alpha: a),
      ];
      scrimStops = const <double>[0.0, 0.28, 0.56, 0.80, 1.0];
    } else {
      scrimColors = <Color>[
        base.withValues(alpha: a),
        base.withValues(alpha: math.min(1.0, a + 0.03)),
        base.withValues(alpha: math.min(1.0, a + 0.06)),
        base.withValues(alpha: math.min(1.0, a + 0.10)),
        base.withValues(alpha: math.min(1.0, a + 0.14)),
      ];
      scrimStops = const <double>[0.0, 0.26, 0.52, 0.78, 1.0];
    }

    final foreground = builder != null
        ? builder!(context, metrics)
        : (child ?? const SizedBox.shrink());

    final stack = Stack(
      fit: StackFit.expand,
      children: <Widget>[
        ColoredBox(color: effectiveBackdrop),
        _applyDissolve(background),
        if (includeTopVeil)
          Positioned(
            top: 0.0,
            left: 0.0,
            right: 0.0,
            height: 120.0,
            child: IgnorePointer(
              child: DecoratedBox(
                key: topVeilKey,
                decoration: BoxDecoration(
                  gradient: LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: <Color>[
                      base.withValues(alpha: math.max(0.42, a)),
                      base.withValues(alpha: (a * 0.25).clamp(0.0, 1.0)),
                      base.withValues(alpha: 0.0),
                    ],
                    stops: const <double>[0.0, 0.55, 1.0],
                  ),
                ),
              ),
            ),
          ),
        IgnorePointer(
          child: DecoratedBox(
            key: scrimOverlayKey,
            decoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                colors: scrimColors,
                stops: scrimStops,
              ),
            ),
          ),
        ),
        foreground,
      ],
    );

    if (borderRadius != null) {
      return ClipRRect(
        borderRadius: borderRadius!,
        clipBehavior: Clip.antiAlias,
        child: stack,
      );
    }
    return stack;
  }
}
