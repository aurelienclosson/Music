import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

/// Side tab options on Mobile's liquid-fusing 3-tab Now Playing pill.
enum FusedPillTab { lyrics, queue }

/// Normalized geometry of the sliding capsule highlight on the 3-tab pill.
@immutable
class FusedPillGeometry {
  const FusedPillGeometry({
    required this.visible,
    required this.fused,
    required this.startFraction,
    required this.widthFraction,
  });

  final bool visible;
  final bool fused;
  final double startFraction;
  final double widthFraction;

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is FusedPillGeometry &&
            visible == other.visible &&
            fused == other.fused &&
            (startFraction - other.startFraction).abs() < 1e-6 &&
            (widthFraction - other.widthFraction).abs() < 1e-6;
  }

  @override
  int get hashCode => Object.hash(visible, fused, startFraction, widthFraction);
}

/// Global typography tokens, font-family validation, and optical alignment constants.
abstract final class SeaowTypography {
  /// Static Google Sans family declared in pubspec.yaml (weights 400..700).
  static const String fontFamily = 'GoogleSans';

  static const double minTouchTarget = 40.0;
  static const double primaryCtaHeight = 48.0;
  static const double fusedPillHeight = 58.0;

  /// Horizontal optical nudge factor for right-pointing Play triangles.
  static const double opticalPlayGlyphOffsetFactor = 0.0625;

  static double opticalPlayGlyphOffset(double iconSize) {
    return math.max(0.0, iconSize) * opticalPlayGlyphOffsetFactor;
  }

  /// Validates that a font family uses the standard bundled static face.
  static bool isAllowedFontFamily(String? familyName) {
    if (familyName == null) {
      return false;
    }
    final normalized = familyName.trim().toLowerCase();
    if (normalized.isEmpty) {
      return false;
    }
    if (normalized.contains('tight') || normalized.contains('condensed')) {
      return false;
    }
    return normalized == 'googlesans' || normalized == 'google sans';
  }

  /// Computes the active pill capsule span across [Paroles | Focus | File].
  static FusedPillGeometry computeFusedPillCapsule({
    FusedPillTab? activeSideTab,
    required bool focusActive,
  }) {
    const third = 1.0 / 3.0;
    const twoThirds = 2.0 / 3.0;
    if (activeSideTab == FusedPillTab.lyrics && focusActive) {
      return const FusedPillGeometry(
        visible: true,
        fused: true,
        startFraction: 0.0,
        widthFraction: twoThirds,
      );
    }
    if (activeSideTab == FusedPillTab.queue && focusActive) {
      return const FusedPillGeometry(
        visible: true,
        fused: true,
        startFraction: third,
        widthFraction: twoThirds,
      );
    }
    if (activeSideTab == FusedPillTab.lyrics) {
      return const FusedPillGeometry(
        visible: true,
        fused: false,
        startFraction: 0.0,
        widthFraction: third,
      );
    }
    if (focusActive) {
      return const FusedPillGeometry(
        visible: true,
        fused: false,
        startFraction: third,
        widthFraction: third,
      );
    }
    if (activeSideTab == FusedPillTab.queue) {
      return const FusedPillGeometry(
        visible: true,
        fused: false,
        startFraction: twoThirds,
        widthFraction: third,
      );
    }
    return const FusedPillGeometry(
      visible: false,
      fused: false,
      startFraction: 0.0,
      widthFraction: 0.0,
    );
  }

  static const TextStyle heroTitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 28.0,
    height: 32.0 / 28.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.70,
  );

  static const TextStyle nowPlayingTitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 26.0,
    height: 30.0 / 26.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.65,
  );

  static const TextStyle screenTitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 22.0,
    height: 27.0 / 22.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.44,
  );

  static const TextStyle sectionTitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 18.0,
    height: 23.0 / 18.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.27,
  );

  static const TextStyle trackTitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 15.0,
    height: 20.0 / 15.0,
    fontWeight: FontWeight.w600,
    letterSpacing: -0.15,
  );

  static const TextStyle body = TextStyle(
    fontFamily: fontFamily,
    fontSize: 14.0,
    height: 20.0 / 14.0,
    fontWeight: FontWeight.w400,
    letterSpacing: 0.0,
  );

  static const TextStyle trackSubtitle = TextStyle(
    fontFamily: fontFamily,
    fontSize: 13.0,
    height: 17.0 / 13.0,
    fontWeight: FontWeight.w400,
    letterSpacing: 0.0,
  );

  static const TextStyle pillButton = TextStyle(
    fontFamily: fontFamily,
    fontSize: 14.0,
    height: 16.0 / 14.0,
    fontWeight: FontWeight.w600,
    letterSpacing: -0.07,
  );

  static const TextStyle sectionEyebrow = TextStyle(
    fontFamily: fontFamily,
    fontSize: 11.0,
    height: 14.0 / 11.0,
    fontWeight: FontWeight.w700,
    letterSpacing: 0.88,
  );

  static const TextStyle pillTabLabel = TextStyle(
    fontFamily: fontFamily,
    fontSize: 10.0,
    height: 11.0 / 10.0,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.0,
  );

  static const TextStyle timestamp = TextStyle(
    fontFamily: fontFamily,
    fontSize: 11.0,
    height: 14.0 / 11.0,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.11,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle lyricsActiveMobile = TextStyle(
    fontFamily: fontFamily,
    fontSize: 24.0,
    height: 32.0 / 24.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.36,
  );

  static const TextStyle lyricsInactiveMobile = TextStyle(
    fontFamily: fontFamily,
    fontSize: 19.0,
    height: 26.0 / 19.0,
    fontWeight: FontWeight.w600,
    letterSpacing: -0.19,
  );

  static const TextStyle lyricsActiveDesktop = TextStyle(
    fontFamily: fontFamily,
    fontSize: 27.0,
    height: 35.0 / 27.0,
    fontWeight: FontWeight.w700,
    letterSpacing: -0.40,
  );

  static const TextStyle lyricsInactiveDesktop = TextStyle(
    fontFamily: fontFamily,
    fontSize: 20.0,
    height: 28.0 / 20.0,
    fontWeight: FontWeight.w600,
    letterSpacing: -0.20,
  );

  /// Builds the full Material [TextTheme] bound to [scheme] and [fontFamily].
  static TextTheme buildTextTheme(ColorScheme scheme) {
    final ink = scheme.onSurface;
    final secondary = scheme.onSurfaceVariant;
    return TextTheme(
      displaySmall: heroTitle.copyWith(color: ink),
      headlineMedium: nowPlayingTitle.copyWith(color: ink),
      headlineSmall: screenTitle.copyWith(color: ink),
      titleLarge: screenTitle.copyWith(color: ink),
      titleMedium: sectionTitle.copyWith(color: ink),
      titleSmall: trackTitle.copyWith(color: ink),
      bodyLarge: body.copyWith(color: ink),
      bodyMedium: trackSubtitle.copyWith(color: secondary),
      bodySmall: timestamp.copyWith(color: secondary),
      labelLarge: pillButton.copyWith(color: ink),
      labelMedium: sectionEyebrow.copyWith(color: secondary),
      labelSmall: pillTabLabel.copyWith(color: secondary),
    );
  }
}
