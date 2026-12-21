import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/theme/contrast_scrim.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_shapes.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/theme/seaow_typography.dart';

void main() {
  group('Theme tokens, shapes, typography, and WCAG contrast', () {
    test('Espresso Dark uses M3 and exact verified ARGB tokens', () {
      final theme = buildEspressoDarkTheme();
      final scheme = theme.colorScheme;
      final ext = theme.extension<SeaowColorsExtension>()!;

      expect(theme.useMaterial3, isTrue);
      expect(theme.brightness, Brightness.dark);
      expect(theme.scaffoldBackgroundColor.toARGB32(), 0xFF161210);
      expect(scheme.surface.toARGB32(), 0xFF161210);
      expect(scheme.surfaceContainer.toARGB32(), 0xFF221C19);
      expect(scheme.primary.toARGB32(), 0xFFF2B880);
      expect(scheme.onPrimary.toARGB32(), 0xFF3A1D06);
      expect(scheme.onSurface.toARGB32(), 0xFFF4EAE2);
      expect(ext.success.toARGB32(), 0xFF7CD69B);
      expect(ext.successBadgeCheckInk.toARGB32(), 0xFF0E2918);
      expect(theme.textTheme.bodyLarge?.fontFamily, SeaowTypography.fontFamily);
    });

    test('Crema Light uses M3 and exact verified ARGB tokens', () {
      final theme = buildCremaLightTheme();
      final scheme = theme.colorScheme;
      final ext = theme.extension<SeaowColorsExtension>()!;

      expect(theme.useMaterial3, isTrue);
      expect(theme.brightness, Brightness.light);
      expect(theme.scaffoldBackgroundColor.toARGB32(), 0xFFFFF8F4);
      expect(scheme.surface.toARGB32(), 0xFFFFF8F4);
      expect(scheme.surfaceContainer.toARGB32(), 0xFFF5EAE2);
      expect(scheme.primary.toARGB32(), 0xFF784922);
      expect(scheme.onPrimary.toARGB32(), 0xFFFFFFFF);
      expect(scheme.onSurface.toARGB32(), 0xFF211A16);
      expect(ext.success.toARGB32(), 0xFF1F7A4C);
      expect(ext.successBadgeCheckInk.toARGB32(), 0xFFFFFFFF);
      expect(theme.textTheme.bodyLarge?.fontFamily, SeaowTypography.fontFamily);
    });

    test('System theme resolves dynamically to platform brightness', () {
      final dark = resolveThemeData(
        SeaowThemePreference.system,
        platformBrightness: Brightness.dark,
      );
      final light = resolveThemeData(
        SeaowThemePreference.system,
        platformBrightness: Brightness.light,
      );

      expect(dark.colorScheme.surface.toARGB32(), 0xFF161210);
      expect(light.colorScheme.surface.toARGB32(), 0xFFFFF8F4);
      expect(resolveThemeMode(SeaowThemePreference.system), ThemeMode.system);
      expect(resolveThemeMode(SeaowThemePreference.espresso), ThemeMode.dark);
      expect(resolveThemeMode(SeaowThemePreference.crema), ThemeMode.light);
    });

    test('Unknown stored theme key falls back safely to Espresso Dark', () {
      for (final raw in <String?>['neon_legacy', 'unknown', '', null, '   ']) {
        final pref = parseSeaowThemePreference(raw);
        expect(pref, SeaowThemePreference.espresso);
        final resolved = resolveThemeDataFromKey(
          raw,
          platformBrightness: Brightness.light,
        );
        expect(resolved.colorScheme.surface.toARGB32(), 0xFF161210);
      }
      expect(
        parseSeaowThemePreference('crema'),
        SeaowThemePreference.crema,
      );
      expect(
        parseSeaowThemePreference('system'),
        SeaowThemePreference.system,
      );
    });

    test('Canonical M3 radii, optical nudge, fused pill, and font family guard', () {
      expect(SeaowShapes.xs, 4.0);
      expect(SeaowShapes.sm, 8.0);
      expect(SeaowShapes.md, 12.0);
      expect(SeaowShapes.lg, 16.0);
      expect(SeaowShapes.dock, 22.0);
      expect(SeaowShapes.miniPlayer, 24.0);
      expect(SeaowShapes.xl, 28.0);
      expect(SeaowShapes.circleShape, isA<CircleBorder>());

      expect(SeaowTypography.opticalPlayGlyphOffsetFactor, 0.0625);
      expect(SeaowTypography.opticalPlayGlyphOffset(32.0), closeTo(2.0, 1e-6));
      expect(SeaowTypography.isAllowedFontFamily('GoogleSans'), isTrue);
      expect(SeaowTypography.isAllowedFontFamily('Google Sans'), isTrue);
      expect(SeaowTypography.isAllowedFontFamily('Google Sans Tight'), isFalse);
      expect(
        SeaowTypography.isAllowedFontFamily('Google Sans Condensed'),
        isFalse,
      );
      expect(SeaowTypography.isAllowedFontFamily(null), isFalse);

      final lyricsFocus = SeaowTypography.computeFusedPillCapsule(
        activeSideTab: FusedPillTab.lyrics,
        focusActive: true,
      );
      expect(lyricsFocus.fused, isTrue);
      expect(lyricsFocus.startFraction, closeTo(0.0, 1e-6));
      expect(lyricsFocus.widthFraction, closeTo(2.0 / 3.0, 1e-6));

      final queueFocus = SeaowTypography.computeFusedPillCapsule(
        activeSideTab: FusedPillTab.queue,
        focusActive: true,
      );
      expect(queueFocus.fused, isTrue);
      expect(queueFocus.startFraction, closeTo(1.0 / 3.0, 1e-6));
      expect(queueFocus.widthFraction, closeTo(2.0 / 3.0, 1e-6));

      final idle = SeaowTypography.computeFusedPillCapsule(
        activeSideTab: null,
        focusActive: false,
      );
      expect(idle.visible, isFalse);
    });

    test('All Espresso Dark and Crema Light semantic pairs clear WCAG AA', () {
      final pairs = <(String, Color, Color)>[
        ('dark onSurface/surface', SeaowDarkColors.onSurface, SeaowDarkColors.surface),
        (
          'dark onSurfaceVariant/surface',
          SeaowDarkColors.onSurfaceVariant,
          SeaowDarkColors.surface,
        ),
        (
          'dark onSurface/surfaceContainer',
          SeaowDarkColors.onSurface,
          SeaowDarkColors.surfaceContainer,
        ),
        (
          'dark onSurface/surfaceContainerHigh',
          SeaowDarkColors.onSurface,
          SeaowDarkColors.surfaceContainerHigh,
        ),
        ('dark onPrimary/primary', SeaowDarkColors.onPrimary, SeaowDarkColors.primary),
        (
          'dark primary/surface',
          SeaowDarkColors.primary,
          SeaowDarkColors.surface,
        ),
        (
          'dark onPrimaryContainer/primaryContainer',
          SeaowDarkColors.onPrimaryContainer,
          SeaowDarkColors.primaryContainer,
        ),
        (
          'dark onSecondary/secondary',
          SeaowDarkColors.onSecondary,
          SeaowDarkColors.secondary,
        ),
        (
          'dark onSecondaryContainer/secondaryContainer',
          SeaowDarkColors.onSecondaryContainer,
          SeaowDarkColors.secondaryContainer,
        ),
        (
          'dark onTertiary/tertiary',
          SeaowDarkColors.onTertiary,
          SeaowDarkColors.tertiary,
        ),
        (
          'dark onTertiaryContainer/tertiaryContainer',
          SeaowDarkColors.onTertiaryContainer,
          SeaowDarkColors.tertiaryContainer,
        ),
        (
          'dark successCheck/success',
          SeaowDarkColors.successBadgeCheckInk,
          SeaowDarkColors.success,
        ),
        ('dark onError/error', SeaowDarkColors.onError, SeaowDarkColors.error),
        (
          'dark onErrorContainer/errorContainer',
          SeaowDarkColors.onErrorContainer,
          SeaowDarkColors.errorContainer,
        ),
        (
          'dark onInverseSurface/inverseSurface',
          SeaowDarkColors.onInverseSurface,
          SeaowDarkColors.inverseSurface,
        ),
        ('light onSurface/surface', SeaowLightColors.onSurface, SeaowLightColors.surface),
        (
          'light onSurfaceVariant/surface',
          SeaowLightColors.onSurfaceVariant,
          SeaowLightColors.surface,
        ),
        (
          'light onSurface/surfaceContainer',
          SeaowLightColors.onSurface,
          SeaowLightColors.surfaceContainer,
        ),
        ('light onPrimary/primary', SeaowLightColors.onPrimary, SeaowLightColors.primary),
        (
          'light onPrimaryContainer/primaryContainer',
          SeaowLightColors.onPrimaryContainer,
          SeaowLightColors.primaryContainer,
        ),
        (
          'light onSecondary/secondary',
          SeaowLightColors.onSecondary,
          SeaowLightColors.secondary,
        ),
        (
          'light onSecondaryContainer/secondaryContainer',
          SeaowLightColors.onSecondaryContainer,
          SeaowLightColors.secondaryContainer,
        ),
        (
          'light successCheck/success',
          SeaowLightColors.successBadgeCheckInk,
          SeaowLightColors.success,
        ),
        ('light onError/error', SeaowLightColors.onError, SeaowLightColors.error),
        (
          'light onInverseSurface/inverseSurface',
          SeaowLightColors.onInverseSurface,
          SeaowLightColors.inverseSurface,
        ),
      ];

      for (final (label, fg, bg) in pairs) {
        final ratio = contrastRatio(fg, bg);
        expect(
          ratio,
          greaterThanOrEqualTo(wcagAaBodyMin),
          reason: '$label contrast was ${ratio.toStringAsFixed(2)}',
        );
      }
    });

    test('Adaptive scrim guarantees >= 4.5:1 over pure white and extreme covers', () {
      const pureWhite = Color(0xFFFFFFFF);
      const pureBlack = Color(0xFF000000);
      const silver = Color(0xFFCDD0D4);
      const midGrey = Color(0xFF7F7F7F);
      const neonGold = Color(0xFFFFEA00);

      final overlayDarkTextOnWhite = computeOverlayScrim(
        pureWhite,
        foregroundText: SeaowDarkColors.onSurface,
        isDarkTheme: true,
      );
      expect(
        overlayDarkTextOnWhite.effectiveContrast,
        greaterThanOrEqualTo(wcagAaBodyMin),
      );

      final samplesList = <CoverPaletteSamples>[
        CoverPaletteSamples.solid(pureWhite),
        CoverPaletteSamples.solid(pureBlack),
        CoverPaletteSamples.solid(silver),
        CoverPaletteSamples.solid(midGrey),
        CoverPaletteSamples.solid(neonGold),
        const CoverPaletteSamples(
          top: pureWhite,
          right: pureBlack,
          bottom: silver,
          overall: midGrey,
          vibrant: neonGold,
        ),
      ];

      for (final isDark in <bool>[true, false]) {
        for (final samples in samplesList) {
          final palette = computeAdaptiveStagePalette(
            samples,
            isDarkTheme: isDark,
          );
          expect(palette.minBodyContrast, greaterThanOrEqualTo(wcagAaBodyMin));
          expect(palette.minMutedContrast, greaterThanOrEqualTo(wcagAaMutedMin));
        }
      }
    });

    test('AdaptiveStagePalette.verticalGradientColors clears WCAG AA at EVERY stop across hostile split & mid-tone covers', () {
      const pureWhite = Color(0xFFFFFFFF);
      const pureBlack = Color(0xFF000000);
      const midGrey = Color(0xFF808080);
      const thresholdGrey = Color(0xFF828282);
      const pureMagenta = Color(0xFFFF00FF);
      const pureYellow = Color(0xFFFFFF00);
      const pureCyan = Color(0xFF00FFFF);

      final hostileCovers = <(String, CoverPaletteSamples)>[
        ('pure_white', CoverPaletteSamples.solid(pureWhite)),
        ('pure_black', CoverPaletteSamples.solid(pureBlack)),
        ('mid_grey_808080', CoverPaletteSamples.solid(midGrey)),
        ('threshold_lum', CoverPaletteSamples.solid(thresholdGrey)),
        ('pure_magenta', CoverPaletteSamples.solid(pureMagenta)),
        ('pure_yellow', CoverPaletteSamples.solid(pureYellow)),
        ('pure_cyan', CoverPaletteSamples.solid(pureCyan)),
        (
          'split_top_white_rest_black',
          const CoverPaletteSamples(
            top: pureWhite,
            right: pureBlack,
            bottom: pureBlack,
            overall: pureBlack,
            vibrant: pureWhite,
          ),
        ),
        (
          'split_top_black_rest_white',
          const CoverPaletteSamples(
            top: pureBlack,
            right: pureWhite,
            bottom: pureWhite,
            overall: pureWhite,
            vibrant: pureBlack,
          ),
        ),
        (
          'split_bw_checker',
          const CoverPaletteSamples(
            top: pureWhite,
            right: pureBlack,
            bottom: pureWhite,
            overall: pureBlack,
            vibrant: pureMagenta,
          ),
        ),
      ];

      for (final isDark in <bool>[true, false]) {
        for (final (label, samples) in hostileCovers) {
          final palette = computeAdaptiveStagePalette(
            samples,
            isDarkTheme: isDark,
          );
          for (var stopIdx = 0; stopIdx < palette.verticalGradientColors.length; stopIdx++) {
            final stopColor = palette.verticalGradientColors[stopIdx];
            expect(stopColor.a, greaterThanOrEqualTo(palette.scrimAlpha - 1e-6));
            for (final zone in samples.zones) {
              final composited = compositeOver(stopColor, stopColor.a, zone);
              final bodyRatio = contrastRatio(palette.bodyInk, composited);
              final mutedRatio = contrastRatio(palette.mutedInk, composited);
              expect(
                bodyRatio,
                greaterThanOrEqualTo(wcagAaBodyMin),
                reason: '$label (dark=$isDark stop=$stopIdx) body=${bodyRatio.toStringAsFixed(2)}',
              );
              expect(
                mutedRatio,
                greaterThanOrEqualTo(wcagAaMutedMin),
                reason: '$label (dark=$isDark stop=$stopIdx) muted=${mutedRatio.toStringAsFixed(2)}',
              );
            }
          }
        }
      }
    });
  });
}
