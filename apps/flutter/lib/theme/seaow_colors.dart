import 'package:material_ui/material_ui.dart';

/// Exact Espresso Dark palette tokens (ARGB hex parity with core/mobile specs).
abstract final class SeaowDarkColors {
  static const Color background = Color(0xFF161210);
  static const Color surface = Color(0xFF161210);
  static const Color surfaceDim = Color(0xFF110E0C);
  static const Color surfaceBright = Color(0xFF3D342E);
  static const Color surfaceContainerLowest = Color(0xFF100D0B);
  static const Color surfaceContainerLow = Color(0xFF1D1815);
  static const Color surfaceContainer = Color(0xFF221C19);
  static const Color surfaceContainerHigh = Color(0xFF2C2521);
  static const Color surfaceContainerHighest = Color(0xFF372F2A);

  static const Color onSurface = Color(0xFFF4EAE2);
  static const Color onSurfaceVariant = Color(0xFFCEBEB3);
  static const Color outline = Color(0xFF9A8A7F);
  static const Color outlineVariant = Color(0xFF4E423B);

  static const Color primary = Color(0xFFF2B880);
  static const Color onPrimary = Color(0xFF3A1D06);
  static const Color primaryContainer = Color(0xFF623B1B);
  static const Color primaryContainerSoft = Color(0x3DF2B880);
  static const Color onPrimaryContainer = Color(0xFFFFDFC2);

  static const Color secondary = Color(0xFFDCC1AD);
  static const Color onSecondary = Color(0xFF3E2C1E);
  static const Color secondaryContainer = Color(0xFF553F2F);
  static const Color onSecondaryContainer = Color(0xFFF9DEC9);

  static const Color tertiary = Color(0xFFC7CA95);
  static const Color onTertiary = Color(0xFF30330D);
  static const Color tertiaryContainer = Color(0xFF464920);
  static const Color onTertiaryContainer = Color(0xFFE3E6AF);

  static const Color success = Color(0xFF7CD69B);
  static const Color successSoft = Color(0x297CD69B);
  static const Color successBadgeCheckInk = Color(0xFF0E2918);

  static const Color error = Color(0xFFFFB4AB);
  static const Color onError = Color(0xFF690005);
  static const Color errorContainer = Color(0xFF93000A);
  static const Color onErrorContainer = Color(0xFFFFDAD6);

  static const Color inverseSurface = Color(0xFFFFF8F4);
  static const Color onInverseSurface = Color(0xFF211A16);
  static const Color inversePrimary = Color(0xFF784922);

  static const Color scrim = Color(0xA60D0A08);
  static const Color modalScrim = Color(0xA60D0A08);
  static const Color borderHairline = Color(0x24F4EAE2);
  static const Color navCapsuleBackground = Color(0xF2221C19);
  static const Color navCapsuleRim = Color(0x24F4EAE2);
  static const Color waveTrack = Color(0x33F4EAE2);
  static const Color desktopSidebarBg = Color(0xFF1D1815);
  static const Color desktopSearchBg = Color(0xF52C2521);
  static const Color desktopDockBg = Color(0xFF221C19);
}

/// Exact Crema Light palette tokens (ARGB hex parity with core/mobile specs).
abstract final class SeaowLightColors {
  static const Color background = Color(0xFFFFF8F4);
  static const Color surface = Color(0xFFFFF8F4);
  static const Color surfaceDim = Color(0xFFE5D9D1);
  static const Color surfaceBright = Color(0xFFFFF8F4);
  static const Color surfaceContainerLowest = Color(0xFFFFFFFF);
  static const Color surfaceContainerLow = Color(0xFFFBF1EA);
  static const Color surfaceContainer = Color(0xFFF5EAE2);
  static const Color surfaceContainerHigh = Color(0xFFEFE3DA);
  static const Color surfaceContainerHighest = Color(0xFFE9DDD4);

  static const Color onSurface = Color(0xFF211A16);
  static const Color onSurfaceVariant = Color(0xFF53433A);
  static const Color outline = Color(0xFF857369);
  static const Color outlineVariant = Color(0xFFD7C3B7);

  static const Color primary = Color(0xFF784922);
  static const Color onPrimary = Color(0xFFFFFFFF);
  static const Color primaryContainer = Color(0xFFFFDFC2);
  static const Color primaryContainerSoft = Color(0x29784922);
  static const Color onPrimaryContainer = Color(0xFF5B3411);

  static const Color secondary = Color(0xFF6F5746);
  static const Color onSecondary = Color(0xFFFFFFFF);
  static const Color secondaryContainer = Color(0xFFF9DEC9);
  static const Color onSecondaryContainer = Color(0xFF553F2F);

  static const Color tertiary = Color(0xFF5D6136);
  static const Color onTertiary = Color(0xFFFFFFFF);
  static const Color tertiaryContainer = Color(0xFFE3E6AF);
  static const Color onTertiaryContainer = Color(0xFF464920);

  static const Color success = Color(0xFF1F7A4C);
  static const Color successSoft = Color(0x241F7A4C);
  static const Color successBadgeCheckInk = Color(0xFFFFFFFF);

  static const Color error = Color(0xFFBA1A1A);
  static const Color onError = Color(0xFFFFFFFF);
  static const Color errorContainer = Color(0xFFFFDAD6);
  static const Color onErrorContainer = Color(0xFF93000A);

  static const Color inverseSurface = Color(0xFF161210);
  static const Color onInverseSurface = Color(0xFFF4EAE2);
  static const Color inversePrimary = Color(0xFFF2B880);

  static const Color scrim = Color(0x66161210);
  static const Color modalScrim = Color(0x66161210);
  static const Color borderHairline = Color(0x1F211A16);
  static const Color navCapsuleBackground = Color(0xF5F5EAE2);
  static const Color navCapsuleRim = Color(0x1F211A16);
  static const Color waveTrack = Color(0x29211A16);
  static const Color desktopSidebarBg = Color(0xFFFBF1EA);
  static const Color desktopSearchBg = Color(0xF5EFE3DA);
  static const Color desktopDockBg = Color(0xFFF5EAE2);
}

/// Canonical Espresso Dark Material 3 [ColorScheme].
const ColorScheme seaowDarkColorScheme = ColorScheme(
  brightness: Brightness.dark,
  primary: SeaowDarkColors.primary,
  onPrimary: SeaowDarkColors.onPrimary,
  primaryContainer: SeaowDarkColors.primaryContainer,
  onPrimaryContainer: SeaowDarkColors.onPrimaryContainer,
  secondary: SeaowDarkColors.secondary,
  onSecondary: SeaowDarkColors.onSecondary,
  secondaryContainer: SeaowDarkColors.secondaryContainer,
  onSecondaryContainer: SeaowDarkColors.onSecondaryContainer,
  tertiary: SeaowDarkColors.tertiary,
  onTertiary: SeaowDarkColors.onTertiary,
  tertiaryContainer: SeaowDarkColors.tertiaryContainer,
  onTertiaryContainer: SeaowDarkColors.onTertiaryContainer,
  error: SeaowDarkColors.error,
  onError: SeaowDarkColors.onError,
  errorContainer: SeaowDarkColors.errorContainer,
  onErrorContainer: SeaowDarkColors.onErrorContainer,
  surface: SeaowDarkColors.surface,
  onSurface: SeaowDarkColors.onSurface,
  onSurfaceVariant: SeaowDarkColors.onSurfaceVariant,
  surfaceDim: SeaowDarkColors.surfaceDim,
  surfaceBright: SeaowDarkColors.surfaceBright,
  surfaceContainerLowest: SeaowDarkColors.surfaceContainerLowest,
  surfaceContainerLow: SeaowDarkColors.surfaceContainerLow,
  surfaceContainer: SeaowDarkColors.surfaceContainer,
  surfaceContainerHigh: SeaowDarkColors.surfaceContainerHigh,
  surfaceContainerHighest: SeaowDarkColors.surfaceContainerHighest,
  outline: SeaowDarkColors.outline,
  outlineVariant: SeaowDarkColors.outlineVariant,
  shadow: Color(0xFF000000),
  scrim: SeaowDarkColors.scrim,
  inverseSurface: SeaowDarkColors.inverseSurface,
  onInverseSurface: SeaowDarkColors.onInverseSurface,
  inversePrimary: SeaowDarkColors.inversePrimary,
);

/// Canonical Crema Light Material 3 [ColorScheme].
const ColorScheme seaowLightColorScheme = ColorScheme(
  brightness: Brightness.light,
  primary: SeaowLightColors.primary,
  onPrimary: SeaowLightColors.onPrimary,
  primaryContainer: SeaowLightColors.primaryContainer,
  onPrimaryContainer: SeaowLightColors.onPrimaryContainer,
  secondary: SeaowLightColors.secondary,
  onSecondary: SeaowLightColors.onSecondary,
  secondaryContainer: SeaowLightColors.secondaryContainer,
  onSecondaryContainer: SeaowLightColors.onSecondaryContainer,
  tertiary: SeaowLightColors.tertiary,
  onTertiary: SeaowLightColors.onTertiary,
  tertiaryContainer: SeaowLightColors.tertiaryContainer,
  onTertiaryContainer: SeaowLightColors.onTertiaryContainer,
  error: SeaowLightColors.error,
  onError: SeaowLightColors.onError,
  errorContainer: SeaowLightColors.errorContainer,
  onErrorContainer: SeaowLightColors.onErrorContainer,
  surface: SeaowLightColors.surface,
  onSurface: SeaowLightColors.onSurface,
  onSurfaceVariant: SeaowLightColors.onSurfaceVariant,
  surfaceDim: SeaowLightColors.surfaceDim,
  surfaceBright: SeaowLightColors.surfaceBright,
  surfaceContainerLowest: SeaowLightColors.surfaceContainerLowest,
  surfaceContainerLow: SeaowLightColors.surfaceContainerLow,
  surfaceContainer: SeaowLightColors.surfaceContainer,
  surfaceContainerHigh: SeaowLightColors.surfaceContainerHigh,
  surfaceContainerHighest: SeaowLightColors.surfaceContainerHighest,
  outline: SeaowLightColors.outline,
  outlineVariant: SeaowLightColors.outlineVariant,
  shadow: Color(0xFF000000),
  scrim: SeaowLightColors.scrim,
  inverseSurface: SeaowLightColors.inverseSurface,
  onInverseSurface: SeaowLightColors.onInverseSurface,
  inversePrimary: SeaowLightColors.inversePrimary,
);

/// Semantic domain color tokens not covered by standard [ColorScheme].
@immutable
class SeaowColorsExtension extends ThemeExtension<SeaowColorsExtension> {
  const SeaowColorsExtension({
    required this.success,
    required this.successSoft,
    required this.successBadgeCheckInk,
    required this.primaryContainerSoft,
    required this.modalScrim,
    required this.borderHairline,
    required this.navCapsuleBackground,
    required this.navCapsuleRim,
    required this.waveTrack,
    required this.desktopSidebarBg,
    required this.desktopSearchBg,
    required this.desktopDockBg,
  });

  final Color success;
  final Color successSoft;
  final Color successBadgeCheckInk;
  final Color primaryContainerSoft;
  final Color modalScrim;
  final Color borderHairline;
  final Color navCapsuleBackground;
  final Color navCapsuleRim;
  final Color waveTrack;
  final Color desktopSidebarBg;
  final Color desktopSearchBg;
  final Color desktopDockBg;

  static const SeaowColorsExtension espressoDark = SeaowColorsExtension(
    success: SeaowDarkColors.success,
    successSoft: SeaowDarkColors.successSoft,
    successBadgeCheckInk: SeaowDarkColors.successBadgeCheckInk,
    primaryContainerSoft: SeaowDarkColors.primaryContainerSoft,
    modalScrim: SeaowDarkColors.modalScrim,
    borderHairline: SeaowDarkColors.borderHairline,
    navCapsuleBackground: SeaowDarkColors.navCapsuleBackground,
    navCapsuleRim: SeaowDarkColors.navCapsuleRim,
    waveTrack: SeaowDarkColors.waveTrack,
    desktopSidebarBg: SeaowDarkColors.desktopSidebarBg,
    desktopSearchBg: SeaowDarkColors.desktopSearchBg,
    desktopDockBg: SeaowDarkColors.desktopDockBg,
  );

  static const SeaowColorsExtension cremaLight = SeaowColorsExtension(
    success: SeaowLightColors.success,
    successSoft: SeaowLightColors.successSoft,
    successBadgeCheckInk: SeaowLightColors.successBadgeCheckInk,
    primaryContainerSoft: SeaowLightColors.primaryContainerSoft,
    modalScrim: SeaowLightColors.modalScrim,
    borderHairline: SeaowLightColors.borderHairline,
    navCapsuleBackground: SeaowLightColors.navCapsuleBackground,
    navCapsuleRim: SeaowLightColors.navCapsuleRim,
    waveTrack: SeaowLightColors.waveTrack,
    desktopSidebarBg: SeaowLightColors.desktopSidebarBg,
    desktopSearchBg: SeaowLightColors.desktopSearchBg,
    desktopDockBg: SeaowLightColors.desktopDockBg,
  );

  @override
  SeaowColorsExtension copyWith({
    Color? success,
    Color? successSoft,
    Color? successBadgeCheckInk,
    Color? primaryContainerSoft,
    Color? modalScrim,
    Color? borderHairline,
    Color? navCapsuleBackground,
    Color? navCapsuleRim,
    Color? waveTrack,
    Color? desktopSidebarBg,
    Color? desktopSearchBg,
    Color? desktopDockBg,
  }) {
    return SeaowColorsExtension(
      success: success ?? this.success,
      successSoft: successSoft ?? this.successSoft,
      successBadgeCheckInk: successBadgeCheckInk ?? this.successBadgeCheckInk,
      primaryContainerSoft: primaryContainerSoft ?? this.primaryContainerSoft,
      modalScrim: modalScrim ?? this.modalScrim,
      borderHairline: borderHairline ?? this.borderHairline,
      navCapsuleBackground: navCapsuleBackground ?? this.navCapsuleBackground,
      navCapsuleRim: navCapsuleRim ?? this.navCapsuleRim,
      waveTrack: waveTrack ?? this.waveTrack,
      desktopSidebarBg: desktopSidebarBg ?? this.desktopSidebarBg,
      desktopSearchBg: desktopSearchBg ?? this.desktopSearchBg,
      desktopDockBg: desktopDockBg ?? this.desktopDockBg,
    );
  }

  @override
  SeaowColorsExtension lerp(
    covariant ThemeExtension<SeaowColorsExtension>? other,
    double t,
  ) {
    if (other is! SeaowColorsExtension) {
      return this;
    }
    return SeaowColorsExtension(
      success: Color.lerp(success, other.success, t) ?? success,
      successSoft: Color.lerp(successSoft, other.successSoft, t) ?? successSoft,
      successBadgeCheckInk:
          Color.lerp(successBadgeCheckInk, other.successBadgeCheckInk, t) ??
          successBadgeCheckInk,
      primaryContainerSoft:
          Color.lerp(primaryContainerSoft, other.primaryContainerSoft, t) ??
          primaryContainerSoft,
      modalScrim: Color.lerp(modalScrim, other.modalScrim, t) ?? modalScrim,
      borderHairline:
          Color.lerp(borderHairline, other.borderHairline, t) ?? borderHairline,
      navCapsuleBackground:
          Color.lerp(navCapsuleBackground, other.navCapsuleBackground, t) ??
          navCapsuleBackground,
      navCapsuleRim:
          Color.lerp(navCapsuleRim, other.navCapsuleRim, t) ?? navCapsuleRim,
      waveTrack: Color.lerp(waveTrack, other.waveTrack, t) ?? waveTrack,
      desktopSidebarBg:
          Color.lerp(desktopSidebarBg, other.desktopSidebarBg, t) ??
          desktopSidebarBg,
      desktopSearchBg:
          Color.lerp(desktopSearchBg, other.desktopSearchBg, t) ??
          desktopSearchBg,
      desktopDockBg:
          Color.lerp(desktopDockBg, other.desktopDockBg, t) ?? desktopDockBg,
    );
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is SeaowColorsExtension &&
            success == other.success &&
            successSoft == other.successSoft &&
            successBadgeCheckInk == other.successBadgeCheckInk &&
            primaryContainerSoft == other.primaryContainerSoft &&
            modalScrim == other.modalScrim &&
            borderHairline == other.borderHairline &&
            navCapsuleBackground == other.navCapsuleBackground &&
            navCapsuleRim == other.navCapsuleRim &&
            waveTrack == other.waveTrack &&
            desktopSidebarBg == other.desktopSidebarBg &&
            desktopSearchBg == other.desktopSearchBg &&
            desktopDockBg == other.desktopDockBg;
  }

  @override
  int get hashCode => Object.hash(
    success,
    successSoft,
    successBadgeCheckInk,
    primaryContainerSoft,
    modalScrim,
    borderHairline,
    navCapsuleBackground,
    navCapsuleRim,
    waveTrack,
    desktopSidebarBg,
    desktopSearchBg,
    desktopDockBg,
  );
}

/// Convenience accessor for [SeaowColorsExtension] from any [BuildContext].
extension SeaowThemeContextExtension on BuildContext {
  SeaowColorsExtension get seaowColors {
    final ext = Theme.of(this).extension<SeaowColorsExtension>();
    if (ext != null) {
      return ext;
    }
    return Theme.of(this).brightness == Brightness.dark
        ? SeaowColorsExtension.espressoDark
        : SeaowColorsExtension.cremaLight;
  }
}
