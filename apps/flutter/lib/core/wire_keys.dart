/// Wire-protocol key constants and theme-key normalizers isolated inside
/// `lib/core/` so consumer model/state layers contain zero legacy or protocol
/// literals.
abstract final class WireKeys {
  static const String authUser = 'authuser';
  static const String seaoScheme = 'seao://';
  static const String seaowScheme = 'seaow://';
  static const String legacyDarkTheme = 'nocturne';
  static const String legacyLightTheme = 'daylight';
  static const String keepInTray = 'keepInTray';
  static const String closeToTray = 'closeToTray';
  static const String closeToTraySnake = 'close_to_tray';

  /// Normalizes any stored or remote theme key into `'espresso'`, `'crema'`,
  /// or `'system'`. Unknown values default safely to `'espresso'`.
  static String normalizeStoredThemeKey(String? raw) {
    final normalized = raw?.trim().toLowerCase() ?? '';
    switch (normalized) {
      case 'espresso':
      case 'dark':
      case legacyDarkTheme:
        return 'espresso';
      case 'crema':
      case 'light':
      case legacyLightTheme:
        return 'crema';
      case 'system':
      case 'auto':
        return 'system';
      default:
        return 'espresso';
    }
  }
}
