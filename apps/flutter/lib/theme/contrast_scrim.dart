import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'seaow_colors.dart';

/// Minimum WCAG 2.1 AA contrast ratio for normal body text.
const double wcagAaBodyMin = 4.5;

/// Minimum WCAG 2.1 AA contrast ratio for large text and UI components.
const double wcagAaMutedMin = 3.0;

int _channelTo8Bit(double component) {
  return (component * 255.0).round().clamp(0, 255);
}

double _linearizeSrgbChannel(int channel8Bit) {
  final s = channel8Bit.clamp(0, 255) / 255.0;
  if (s <= 0.04045) {
    return s / 12.92;
  }
  return math.pow((s + 0.055) / 1.055, 2.4).toDouble();
}

/// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]`.
double relativeLuminance(Color color) {
  final r = _linearizeSrgbChannel(_channelTo8Bit(color.r));
  final g = _linearizeSrgbChannel(_channelTo8Bit(color.g));
  final b = _linearizeSrgbChannel(_channelTo8Bit(color.b));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/// Computes WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
double contrastRatio(Color first, Color second) {
  final l1 = relativeLuminance(first);
  final l2 = relativeLuminance(second);
  final lighter = math.max(l1, l2);
  final darker = math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

/// Returns true when [foreground] over [background] clears `>= 4.5:1`.
bool meetsWcagAaBody(Color foreground, Color background) {
  return contrastRatio(foreground, background) >= wcagAaBodyMin;
}

/// Returns true when [foreground] over [background] clears `>= 3.0:1`.
bool meetsWcagAaMuted(Color foreground, Color background) {
  return contrastRatio(foreground, background) >= wcagAaMutedMin;
}

/// Composites [foreground] with opacity [alpha] over opaque [background].
Color compositeOver(Color foreground, double alpha, Color background) {
  final a = alpha.clamp(0.0, 1.0);
  final inv = 1.0 - a;
  final r =
      (_channelTo8Bit(foreground.r) * a + _channelTo8Bit(background.r) * inv)
          .round()
          .clamp(0, 255);
  final g =
      (_channelTo8Bit(foreground.g) * a + _channelTo8Bit(background.g) * inv)
          .round()
          .clamp(0, 255);
  final b =
      (_channelTo8Bit(foreground.b) * a + _channelTo8Bit(background.b) * inv)
          .round()
          .clamp(0, 255);
  return Color.fromARGB(255, r, g, b);
}

/// Linearly blends two opaque colors by [t] in `[0.0, 1.0]`.
Color mixColor(Color a, Color b, double t) {
  return compositeOver(b, t, a);
}

/// Four-zone artwork color samples plus vibrant accent extraction.
@immutable
class CoverPaletteSamples {
  const CoverPaletteSamples({
    required this.top,
    required this.right,
    required this.bottom,
    required this.overall,
    required this.vibrant,
  });

  factory CoverPaletteSamples.solid(Color color) {
    return CoverPaletteSamples(
      top: color,
      right: color,
      bottom: color,
      overall: color,
      vibrant: color,
    );
  }

  final Color top;
  final Color right;
  final Color bottom;
  final Color overall;
  final Color vibrant;

  List<Color> get zones => <Color>[top, right, bottom, overall];
}

/// Computed foreground inks and scrim parameters for full-bleed player stages.
@immutable
class AdaptiveStagePalette {
  const AdaptiveStagePalette({
    required this.usesDarkInk,
    required this.bodyInk,
    required this.mutedInk,
    required this.scrimBase,
    required this.scrimAlpha,
    required this.minBodyContrast,
    required this.minMutedContrast,
  });

  final bool usesDarkInk;
  final Color bodyInk;
  final Color mutedInk;
  final Color scrimBase;
  final double scrimAlpha;
  final double minBodyContrast;
  final double minMutedContrast;

  Color get scrimColor => scrimBase.withValues(alpha: scrimAlpha);

  List<Color> get verticalGradientColors => <Color>[
    scrimBase.withValues(alpha: scrimAlpha.clamp(0.0, 1.0)),
    scrimBase.withValues(alpha: math.min(1.0, scrimAlpha + 0.06)),
    scrimBase.withValues(alpha: math.min(1.0, scrimAlpha + 0.14)),
  ];

  List<double> get verticalGradientStops => const <double>[0.0, 0.52, 1.0];
}

/// Computes an adaptive scrim and foreground inks clearing WCAG 2.1 AA across
/// all four artwork zones, including pure white `#FFFFFF` and pure black `#000000`.
AdaptiveStagePalette computeAdaptiveStagePalette(
  CoverPaletteSamples samples, {
  required bool isDarkTheme,
}) {
  final lTop = relativeLuminance(samples.top);
  final lRight = relativeLuminance(samples.right);
  final lBottom = relativeLuminance(samples.bottom);
  final lOverall = relativeLuminance(samples.overall);
  final weightedLum =
      0.20 * lTop + 0.40 * lRight + 0.25 * lBottom + 0.15 * lOverall;

  final usesDarkInk = isDarkTheme
      ? weightedLum >= 0.36
      : weightedLum >= 0.22;

  final baseSurface = usesDarkInk
      ? SeaowLightColors.background
      : SeaowDarkColors.background;
  final scrimBase = mixColor(baseSurface, samples.vibrant, 0.08);

  var bodyInk = usesDarkInk
      ? SeaowLightColors.onSurface
      : SeaowDarkColors.onSurface;
  var mutedInk = usesDarkInk
      ? SeaowLightColors.onSurfaceVariant
      : SeaowDarkColors.onSurfaceVariant;

  var scrimAlpha = usesDarkInk ? (isDarkTheme ? 0.16 : 0.22) : 0.28;
  const targetBody = 4.65;
  const targetMuted = 3.15;

  double minContrastFor(Color ink, double alpha) {
    var lowest = 21.0;
    for (final zone in samples.zones) {
      final composited = compositeOver(scrimBase, alpha, zone);
      final ratio = contrastRatio(ink, composited);
      if (ratio < lowest) {
        lowest = ratio;
      }
    }
    return lowest;
  }

  while (scrimAlpha < 0.88 &&
      (minContrastFor(bodyInk, scrimAlpha) < targetBody ||
          minContrastFor(mutedInk, scrimAlpha) < targetMuted)) {
    scrimAlpha = math.min(0.88, scrimAlpha + 0.04);
  }

  var minBody = minContrastFor(bodyInk, scrimAlpha);
  var minMuted = minContrastFor(mutedInk, scrimAlpha);

  if (minBody < targetBody || minMuted < targetMuted) {
    bodyInk = usesDarkInk ? const Color(0xFF100D0B) : const Color(0xFFFFF8F4);
    mutedInk = usesDarkInk ? const Color(0xFF3B2F28) : const Color(0xFFE4D8CE);
    while (scrimAlpha < 0.94 &&
        (minContrastFor(bodyInk, scrimAlpha) < wcagAaBodyMin ||
            minContrastFor(mutedInk, scrimAlpha) < wcagAaMutedMin)) {
      scrimAlpha = math.min(0.94, scrimAlpha + 0.04);
    }
    minBody = minContrastFor(bodyInk, scrimAlpha);
    minMuted = minContrastFor(mutedInk, scrimAlpha);
  }

  return AdaptiveStagePalette(
    usesDarkInk: usesDarkInk,
    bodyInk: bodyInk,
    mutedInk: mutedInk,
    scrimBase: scrimBase,
    scrimAlpha: scrimAlpha,
    minBodyContrast: minBody,
    minMutedContrast: minMuted,
  );
}

/// Localized scrim calculation for readable foreground text over bright artwork.
@immutable
class OverlayScrimResult {
  const OverlayScrimResult({
    required this.scrimBase,
    required this.scrimAlpha,
    required this.effectiveBackground,
    required this.effectiveContrast,
  });

  final Color scrimBase;
  final double scrimAlpha;
  final Color effectiveBackground;
  final double effectiveContrast;

  Color get scrimColor => scrimBase.withValues(alpha: scrimAlpha);

  List<Color> get bottomGradientColors => <Color>[
    scrimBase.withValues(alpha: 0.0),
    scrimBase.withValues(alpha: (scrimAlpha * 0.65).clamp(0.0, 1.0)),
    scrimBase.withValues(alpha: scrimAlpha),
  ];

  List<double> get bottomGradientStops => const <double>[0.0, 0.45, 1.0];
}

/// Computes the minimum localized scrim opacity needed for [foregroundText]
/// over [coverSample] to achieve at least [targetContrast] (default `4.65:1`).
OverlayScrimResult computeOverlayScrim(
  Color coverSample, {
  required Color foregroundText,
  required bool isDarkTheme,
  double targetContrast = 4.65,
}) {
  final textIsLight = relativeLuminance(foregroundText) > 0.35;
  final scrimBase = textIsLight
      ? SeaowDarkColors.background
      : (isDarkTheme
            ? SeaowLightColors.surfaceContainer
            : SeaowLightColors.background);

  var alpha = 0.0;
  var effectiveBg = coverSample;
  var ratio = contrastRatio(foregroundText, effectiveBg);

  while (ratio < targetContrast && alpha < 0.96) {
    alpha = math.min(0.96, alpha + 0.04);
    effectiveBg = compositeOver(scrimBase, alpha, coverSample);
    ratio = contrastRatio(foregroundText, effectiveBg);
  }

  return OverlayScrimResult(
    scrimBase: scrimBase,
    scrimAlpha: alpha,
    effectiveBackground: effectiveBg,
    effectiveContrast: ratio,
  );
}
