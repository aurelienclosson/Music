import 'package:material_ui/material_ui.dart';

import 'seaow_colors.dart';
import 'seaow_shapes.dart';
import 'seaow_typography.dart';

/// User-selectable theme preferences.
enum SeaowThemePreference {
  espresso('espresso'),
  crema('crema'),
  system('system');

  const SeaowThemePreference(this.wireValue);

  final String wireValue;
}

/// Parses a stored or remote theme key into a canonical [SeaowThemePreference].
///
/// Legacy keys are migrated transparently here inside `lib/theme/` so consumer
/// code remains free of legacy names. Any unknown key falls back safely to
/// [SeaowThemePreference.espresso].
SeaowThemePreference parseSeaowThemePreference(String? raw) {
  final normalized = raw?.trim().toLowerCase() ?? '';
  switch (normalized) {
    case 'espresso':
    case 'dark':
    case 'nocturne':
      return SeaowThemePreference.espresso;
    case 'crema':
    case 'light':
    case 'daylight':
      return SeaowThemePreference.crema;
    case 'system':
    case 'auto':
      return SeaowThemePreference.system;
    default:
      return SeaowThemePreference.espresso;
  }
}

/// Maps [SeaowThemePreference] to Flutter's [ThemeMode].
ThemeMode resolveThemeMode(SeaowThemePreference preference) {
  switch (preference) {
    case SeaowThemePreference.espresso:
      return ThemeMode.dark;
    case SeaowThemePreference.crema:
      return ThemeMode.light;
    case SeaowThemePreference.system:
      return ThemeMode.system;
  }
}

/// Resolves the active [Brightness] given [preference] and [platformBrightness].
Brightness resolveThemeBrightness(
  SeaowThemePreference preference,
  Brightness platformBrightness,
) {
  switch (preference) {
    case SeaowThemePreference.espresso:
      return Brightness.dark;
    case SeaowThemePreference.crema:
      return Brightness.light;
    case SeaowThemePreference.system:
      return platformBrightness;
  }
}

/// Resolves the concrete [ThemeData] for a given preference and platform brightness.
ThemeData resolveThemeData(
  SeaowThemePreference preference, {
  Brightness platformBrightness = Brightness.dark,
}) {
  final brightness = resolveThemeBrightness(preference, platformBrightness);
  return brightness == Brightness.light
      ? buildCremaLightTheme()
      : buildEspressoDarkTheme();
}

/// Resolves [ThemeData] directly from a raw stored theme key.
ThemeData resolveThemeDataFromKey(
  String? rawKey, {
  Brightness platformBrightness = Brightness.dark,
}) {
  return resolveThemeData(
    parseSeaowThemePreference(rawKey),
    platformBrightness: platformBrightness,
  );
}

/// Builds the canonical Espresso Dark Material 3 [ThemeData].
ThemeData buildEspressoDarkTheme() {
  return _buildTheme(
    scheme: seaowDarkColorScheme,
    extension: SeaowColorsExtension.espressoDark,
  );
}

/// Builds the canonical Crema Light Material 3 [ThemeData].
ThemeData buildCremaLightTheme() {
  return _buildTheme(
    scheme: seaowLightColorScheme,
    extension: SeaowColorsExtension.cremaLight,
  );
}

ThemeData _buildTheme({
  required ColorScheme scheme,
  required SeaowColorsExtension extension,
}) {
  final textTheme = SeaowTypography.buildTextTheme(scheme);
  return ThemeData(
    useMaterial3: true,
    brightness: scheme.brightness,
    colorScheme: scheme,
    scaffoldBackgroundColor: scheme.surface,
    canvasColor: scheme.surface,
    fontFamily: SeaowTypography.fontFamily,
    textTheme: textTheme,
    splashFactory: InkSparkle.splashFactory,
    extensions: <ThemeExtension<dynamic>>[extension],
    appBarTheme: AppBarTheme(
      backgroundColor: scheme.surface,
      foregroundColor: scheme.onSurface,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      scrolledUnderElevation: 0,
      titleTextStyle: SeaowTypography.screenTitle.copyWith(
        color: scheme.onSurface,
      ),
    ),
    cardTheme: CardThemeData(
      color: scheme.surfaceContainer,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: SeaowShapes.roundedShape(SeaowShapes.lg),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: scheme.surfaceContainerHigh,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      shape: SeaowShapes.roundedShape(SeaowShapes.xl),
      titleTextStyle: SeaowTypography.screenTitle.copyWith(
        color: scheme.onSurface,
      ),
      contentTextStyle: SeaowTypography.body.copyWith(
        color: scheme.onSurfaceVariant,
      ),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: scheme.surfaceContainer,
      surfaceTintColor: Colors.transparent,
      modalBarrierColor: extension.modalScrim,
      elevation: 0,
      shape: const RoundedRectangleBorder(
        borderRadius: SeaowShapes.sheetTopRadius,
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: scheme.primary,
        foregroundColor: scheme.onPrimary,
        minimumSize: const Size(0, SeaowTypography.primaryCtaHeight),
        shape: SeaowShapes.pillShape,
        textStyle: SeaowTypography.pillButton,
        elevation: 0,
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: scheme.onSurface,
        minimumSize: const Size(0, SeaowTypography.primaryCtaHeight),
        shape: SeaowShapes.pillShape,
        side: BorderSide(color: scheme.outlineVariant),
        textStyle: SeaowTypography.pillButton,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: scheme.primary,
        shape: SeaowShapes.pillShape,
        textStyle: SeaowTypography.pillButton,
      ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: IconButton.styleFrom(
        foregroundColor: scheme.onSurface,
        minimumSize: const Size(
          SeaowTypography.minTouchTarget,
          SeaowTypography.minTouchTarget,
        ),
        shape: SeaowShapes.circleShape,
      ),
    ),
    dividerTheme: DividerThemeData(
      color: extension.borderHairline,
      thickness: 1.0,
      space: 1.0,
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: scheme.surfaceContainerHigh,
      hintStyle: SeaowTypography.body.copyWith(color: scheme.outline),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      border: const OutlineInputBorder(
        borderRadius: SeaowShapes.fullRadius,
        borderSide: BorderSide.none,
      ),
      enabledBorder: const OutlineInputBorder(
        borderRadius: SeaowShapes.fullRadius,
        borderSide: BorderSide.none,
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: SeaowShapes.fullRadius,
        borderSide: BorderSide(color: scheme.primary, width: 1.5),
      ),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith<Color>((states) {
        if (states.contains(WidgetState.selected)) {
          return scheme.onPrimary;
        }
        return scheme.outline;
      }),
      trackColor: WidgetStateProperty.resolveWith<Color>((states) {
        if (states.contains(WidgetState.selected)) {
          return scheme.primary;
        }
        return scheme.surfaceContainerHighest;
      }),
      trackOutlineColor: WidgetStateProperty.all<Color>(Colors.transparent),
    ),
    snackBarTheme: SnackBarThemeData(
      backgroundColor: scheme.inverseSurface,
      contentTextStyle: SeaowTypography.body.copyWith(
        color: scheme.onInverseSurface,
      ),
      behavior: SnackBarBehavior.floating,
      shape: SeaowShapes.roundedShape(SeaowShapes.lg),
    ),
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest,
        borderRadius: SeaowShapes.smRadius,
      ),
      textStyle: SeaowTypography.trackSubtitle.copyWith(
        color: scheme.onSurface,
      ),
    ),
  );
}
