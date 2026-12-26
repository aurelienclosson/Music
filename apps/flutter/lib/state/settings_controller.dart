import 'dart:convert';
import 'dart:io';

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
    this.onUpdateChannelChanged,
  }) : _settings = initialSettings ?? AppSettings() {
    _bridge.setLocale(_settings.locale);
  }

  final SeaowCoreBridge _bridge;
  final bool isDesktop;

  Future<void> Function(SeaowLocale locale)? onLanguageChanged;
  Future<void> Function(AudioSettings audio)? onAudioSettingsChanged;
  Future<void> Function()? onRecommendationsReset;
  Future<void> Function(SeaowAppChannel channel)? onUpdateChannelChanged;

  AppSettings _settings;
  String? _mobileStorageDir;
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
  SeaowAppChannel get updateChannel => _settings.updateChannel;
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

  File _mobileSettingsFile(String dir) =>
      File('$dir${Platform.pathSeparator}mobile_settings.json');

  EqPresetId _detectActiveEqPreset(List<double> bandsDb) {
    bool matchesGains(List<double> candidate) {
      if (candidate.length != bandsDb.length) {
        return false;
      }
      for (var i = 0; i < bandsDb.length; i++) {
        if ((bandsDb[i] - candidate[i]).abs() > 0.05) {
          return false;
        }
      }
      return true;
    }

    for (final preset in _eqPresets) {
      if (preset.id != EqPresetId.custom && matchesGains(preset.gainsDb)) {
        return preset.id;
      }
    }
    final isFlat = bandsDb.every((double g) => g.abs() <= 0.05);
    return isFlat ? EqPresetId.flat : EqPresetId.custom;
  }

  /// Synchronously hydrates Mobile persisted settings from `mobile_settings.json`
  /// before the core bridge opens so theme, language, and EQ apply on frame 1.
  void hydrateMobileSettingsSync(String dir) {
    final clean = dir.trim();
    if (_disposed || isDesktop || clean.isEmpty) {
      return;
    }
    _mobileStorageDir = clean;
    try {
      final file = _mobileSettingsFile(clean);
      if (!file.existsSync()) {
        return;
      }
      final raw = file.readAsStringSync();
      final decoded = jsonDecode(raw);
      if (decoded is Map<dynamic, dynamic>) {
        final map = decoded.map<String, dynamic>(
          (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
        );
        _settings = AppSettings.fromJson(map);
        _bridge.setLocale(_settings.locale);
        _activeEqPreset = _detectActiveEqPreset(_settings.audio.bandsDb);
        _safeNotify();
      }
    } catch (_) {
      // Keep safe defaults if file is missing or malformed.
    }
  }

  /// Loads persisted settings (Desktop via core, Mobile via `mobile_settings.json`)
  /// and equalizer presets from the core.
  Future<void> load({String? mobileStorageDir}) async {
    if (_isInactive) {
      return;
    }
    if (mobileStorageDir != null && mobileStorageDir.trim().isNotEmpty) {
      _mobileStorageDir = mobileStorageDir.trim();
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
    } else if (_mobileStorageDir != null && _mobileStorageDir!.isNotEmpty) {
      try {
        final file = _mobileSettingsFile(_mobileStorageDir!);
        if (file.existsSync()) {
          final raw = file.readAsStringSync();
          final decoded = jsonDecode(raw);
          if (decoded is Map<dynamic, dynamic> && !_isInactive) {
            final map = decoded.map<String, dynamic>(
              (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
            );
            _settings = AppSettings.fromJson(map);
            _bridge.setLocale(_settings.locale);
          }
        }
      } catch (_) {
        // Keep safe defaults when mobile settings file is absent or corrupt.
      }
    }
    if (_isInactive) {
      return;
    }
    _activeEqPreset = _detectActiveEqPreset(_settings.audio.bandsDb);
    _loaded = true;
    _safeNotify();
  }

  Future<void> _persistSettings() async {
    if (_isInactive) {
      return;
    }
    if (isDesktop) {
      try {
        await _bridge.desktopSettingsSave(_settings);
      } catch (_) {
        // Saving errors are non-fatal for in-memory UI updates.
      }
      return;
    }
    final dir = _mobileStorageDir;
    if (dir == null || dir.isEmpty) {
      return;
    }
    try {
      final target = _mobileSettingsFile(dir);
      target.parent.createSync(recursive: true);
      final tmp = File('${target.path}.tmp');
      tmp.writeAsStringSync(jsonEncode(_settings.toJson()), flush: true);
      tmp.renameSync(target.path);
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
    await _persistSettings();
  }

  Future<void> setThemeFromKey(String? rawKey) {
    return setThemePreference(parseSeaowThemePreference(rawKey));
  }

  /// Persists the preferred release channel (`release` / `beta` / `nightly`)
  /// and notifies the updater to check the selected feed immediately.
  Future<void> setUpdateChannel(SeaowAppChannel channel) async {
    if (_disposed || _settings.updateChannel == channel) {
      return;
    }
    _settings = _settings.copyWith(updateChannel: channel);
    _safeNotify();
    await _persistSettings();
    if (_isInactive) {
      return;
    }
    await onUpdateChannelChanged?.call(channel);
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
    await _persistSettings();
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
    await _persistSettings();
  }

  Future<void> setSidebarWidth(int width) async {
    final clamped = width.clamp(68, 360);
    if (_disposed || _settings.sidebarWidth == clamped) {
      return;
    }
    _settings = _settings.copyWith(sidebarWidth: clamped);
    _safeNotify();
    await _persistSettings();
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
    await _persistSettings();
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
    await _persistSettings();
  }

  Future<void> setCloseToTray(bool enabled) async {
    if (_disposed || _settings.closeToTray == enabled) {
      return;
    }
    _settings = _settings.copyWith(closeToTray: enabled);
    _safeNotify();
    await _persistSettings();
  }

  Future<void> setLaunchAtStartup(bool enabled) async {
    if (_disposed || _settings.launchAtStartup == enabled) {
      return;
    }
    _settings = _settings.copyWith(launchAtStartup: enabled);
    _safeNotify();
    await _persistSettings();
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
    await _persistSettings();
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
    await _persistSettings();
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
