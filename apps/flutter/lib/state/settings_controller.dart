import 'package:flutter/foundation.dart';

import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/settings.dart';

/// Manages application preferences, live Espresso/Crema theme switching,
/// instant FR/EN localization switching, 10-band EQ/DSP, and Desktop options.
class SettingsController extends ChangeNotifier {
  SettingsController({
    required this._bridge,
    required this.isDesktop,
    AppSettings? initialSettings,
    this.onLanguageChanged,
    this.onAudioSettingsChanged,
    this.onRecommendationsReset,
  }) : _settings = initialSettings ?? AppSettings() {
    _bridge.setLocale(_settings.locale);
  }

  final SeaowCoreBridge _bridge;
  final bool isDesktop;

  Future<void> Function(SeaowLocale locale)? onLanguageChanged;
  Future<void> Function(AudioSettings audio)? onAudioSettingsChanged;
  Future<void> Function()? onRecommendationsReset;

  AppSettings _settings;
  List<EqPreset> _eqPresets = const <EqPreset>[];
  EqPresetId _activeEqPreset = EqPresetId.flat;
  bool _recommendationsResetDone = false;
  bool _loaded = false;
  bool _shutdownLocked = false;
  bool _disposed = false;

  AppSettings get settings => _settings;
  SeaowLocale get locale => _settings.locale;
  SeaowStrings get strings => SeaowStrings.of(_settings.locale);
  SeaowThemePreference get themePreference => _settings.themePreference;
  List<EqPreset> get eqPresets => _eqPresets;
  EqPresetId get activeEqPreset => _activeEqPreset;
  bool get recommendationsResetDone => _recommendationsResetDone;
  bool get loaded => _loaded;
  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Permanently blocks further async bridge calls during application shutdown.
  void lockShutdown() {
    _shutdownLocked = true;
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  /// Loads Desktop persisted settings and equalizer presets from the core.
  Future<void> load() async {
    if (_isInactive) {
      return;
    }
    try {
      _eqPresets = await _bridge.eqPresets();
    } catch (_) {
      _eqPresets = const <EqPreset>[];
    }
    if (_isInactive) {
      return;
    }

    if (isDesktop) {
      try {
        final loadedSettings = await _bridge.desktopSettingsLoad();
        if (!_isInactive) {
          _settings = loadedSettings;
          _bridge.setLocale(_settings.locale);
        }
      } catch (_) {
        // Keep safe defaults (`closeToTray: false`, Espresso Dark, French).
      }
    }
    if (_isInactive) {
      return;
    }
    _loaded = true;
    _safeNotify();
  }

  Future<void> _persistIfDesktop() async {
    if (!isDesktop || _isInactive) {
      return;
    }
    try {
      await _bridge.desktopSettingsSave(_settings);
    } catch (_) {
      // Saving errors are non-fatal for in-memory UI updates.
    }
  }

  Future<void> setThemePreference(SeaowThemePreference preference) async {
    if (_disposed || _settings.themePreference == preference) {
      return;
    }
    _settings = _settings.copyWith(themePreference: preference);
    _safeNotify();
    await _persistIfDesktop();
  }

  Future<void> setThemeFromKey(String? rawKey) {
    return setThemePreference(parseSeaowThemePreference(rawKey));
  }

  /// Switches FR <-> EN instantaneously, updates core `lang`, persists, and
  /// triggers catalog/library language reload without restart.
  Future<void> setLocale(SeaowLocale locale) async {
    if (_disposed || _settings.locale == locale) {
      return;
    }
    _settings = _settings.copyWith(locale: locale);
    _bridge.setLocale(locale);
    _safeNotify();
    await _persistIfDesktop();
    if (_isInactive) {
      return;
    }
    await onLanguageChanged?.call(locale);
  }

  Future<void> setLanguageCode(String? rawCode) {
    return setLocale(SeaowLocale.parse(rawCode));
  }

  Future<void> setDensity(UiDensity density) async {
    if (_disposed || _settings.density == density) {
      return;
    }
    _settings = _settings.copyWith(density: density);
    _safeNotify();
    await _persistIfDesktop();
  }

  Future<void> setSidebarWidth(int width) async {
    final clamped = width.clamp(68, 360);
    if (_disposed || _settings.sidebarWidth == clamped) {
      return;
    }
    _settings = _settings.copyWith(sidebarWidth: clamped);
    _safeNotify();
    await _persistIfDesktop();
  }

  Future<void> setStreamQuality(StreamQuality quality) async {
    if (_disposed || _settings.audio.quality == quality) {
      return;
    }
    final nextAudio = _settings.audio.copyWith(quality: quality);
    await _updateAudio(nextAudio);
  }

  Future<void> setNormalize(bool enabled) async {
    if (_disposed || _settings.audio.normalize == enabled) {
      return;
    }
    final nextAudio = _settings.audio.copyWith(normalize: enabled);
    await _updateAudio(nextAudio);
  }

  Future<void> setCrossfade({bool? enabled, int? seconds}) async {
    if (_disposed) {
      return;
    }
    final nextAudio = _settings.audio.copyWith(
      crossfade: enabled ?? _settings.audio.crossfade,
      crossfadeSeconds: (seconds ?? _settings.audio.crossfadeSeconds).clamp(
        1,
        12,
      ),
    );
    await _updateAudio(nextAudio);
  }

  Future<void> setEqBand(int index, double gainDb) async {
    if (_disposed || index < 0 || index >= AudioSettings.bandCount) {
      return;
    }
    final nextBands = List<double>.from(_settings.audio.bandsDb);
    nextBands[index] = gainDb.clamp(-12.0, 12.0);
    _activeEqPreset = EqPresetId.custom;
    await _updateAudio(_settings.audio.copyWith(bandsDb: nextBands));
  }

  Future<void> applyEqPreset(EqPresetId preset) async {
    if (_isInactive || preset == EqPresetId.custom) {
      return;
    }
    final List<double> gains;
    try {
      gains = await _bridge.eqPresetGains(preset);
    } catch (_) {
      return;
    }
    if (_isInactive) {
      return;
    }
    _activeEqPreset = preset;
    await _updateAudio(_settings.audio.copyWith(bandsDb: gains));
  }

  Future<void> resetEq() => applyEqPreset(EqPresetId.flat);

  Future<void> _updateAudio(AudioSettings nextAudio) async {
    _settings = _settings.copyWith(audio: nextAudio);
    _safeNotify();
    await _persistIfDesktop();
    if (_isInactive) {
      return;
    }
    await onAudioSettingsChanged?.call(nextAudio);
  }

  Future<void> setVolumeAndMute({int? volume, bool? muted}) async {
    if (_disposed) {
      return;
    }
    _settings = _settings.copyWith(
      volume: volume?.clamp(0, 100) ?? _settings.volume,
      muted: muted ?? _settings.muted,
    );
    _safeNotify();
    await _persistIfDesktop();
  }

  Future<void> setCloseToTray(bool enabled) async {
    if (_disposed || _settings.closeToTray == enabled) {
      return;
    }
    _settings = _settings.copyWith(closeToTray: enabled);
    _safeNotify();
    await _persistIfDesktop();
  }

  Future<void> setLaunchAtStartup(bool enabled) async {
    if (_disposed || _settings.launchAtStartup == enabled) {
      return;
    }
    _settings = _settings.copyWith(launchAtStartup: enabled);
    _safeNotify();
    await _persistIfDesktop();
    if (isDesktop && !_isInactive) {
      try {
        await _bridge.desktopAutostartSync(enabled);
      } catch (_) {
        // Non-fatal on unsupported platforms.
      }
    }
  }

  Future<void> setDiscordPresence(bool enabled) async {
    if (_disposed || _settings.discordPresence == enabled) {
      return;
    }
    _settings = _settings.copyWith(discordPresence: enabled);
    _safeNotify();
    await _persistIfDesktop();
    if (isDesktop && !enabled && !_isInactive) {
      try {
        await _bridge.desktopDiscordDisconnect();
      } catch (_) {
        // Non-fatal if Discord IPC is unavailable.
      }
    }
  }

  Future<void> setLastFmScrobbling(
    bool enabled, {
    String? username,
    bool clearUsername = false,
  }) async {
    if (_disposed) {
      return;
    }
    _settings = _settings.copyWith(
      lastfmScrobbling: enabled,
      lastfmUsername: clearUsername
          ? ''
          : (username ?? _settings.lastfmUsername),
    );
    _safeNotify();
    await _persistIfDesktop();
  }

  /// Resets recommendation signals and confirms via [recommendationsResetDone].
  Future<bool> resetRecommendations() async {
    if (_isInactive) {
      return false;
    }
    try {
      await _bridge.tasteReset();
      if (_isInactive) {
        return true;
      }
      _recommendationsResetDone = true;
      _safeNotify();
      await onRecommendationsReset?.call();
      return true;
    } catch (_) {
      return false;
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _shutdownLocked = true;
    super.dispose();
  }
}
