import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import '../core/wire_keys.dart';
import '../l10n/seaow_strings.dart';
import '../theme/seaow_theme.dart';
import 'json_parsers.dart';

export '../theme/seaow_theme.dart'
    show SeaowThemePreference, parseSeaowThemePreference;

/// Release channel determining update feed and brand emblem color accents.
enum SeaowAppChannel {
  release('release'),
  beta('beta'),
  nightly('nightly');

  const SeaowAppChannel(this.wireValue);

  final String wireValue;
}

/// Compile-time channel slug passed via `--dart-define=SEAOW_CHANNEL=...`.
const String kSeaowChannel = String.fromEnvironment(
  'SEAOW_CHANNEL',
  defaultValue: 'release',
);

/// Parses a raw channel string into a canonical [SeaowAppChannel].
SeaowAppChannel parseSeaowAppChannel(String? raw) {
  switch (raw?.trim().toLowerCase()) {
    case 'beta':
    case 'ptb':
      return SeaowAppChannel.beta;
    case 'nightly':
    case 'canary':
      return SeaowAppChannel.nightly;
    default:
      return SeaowAppChannel.release;
  }
}

/// Active application channel resolved from [kSeaowChannel].
SeaowAppChannel activeSeaowChannel() => parseSeaowAppChannel(kSeaowChannel);

/// Audio stream quality presets.
enum StreamQuality {
  low('low'),
  normal('normal'),
  high('high');

  const StreamQuality(this.wireValue);

  final String wireValue;

  static StreamQuality parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'low':
        return StreamQuality.low;
      case 'normal':
        return StreamQuality.normal;
      default:
        return StreamQuality.high;
    }
  }
}

/// Canonical 10-band equalizer preset identifiers.
enum EqPresetId {
  flat('flat'),
  bass('bass'),
  treble('treble'),
  vocal('vocal'),
  custom('custom');

  const EqPresetId(this.wireValue);

  final String wireValue;

  static EqPresetId parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'bass':
        return EqPresetId.bass;
      case 'treble':
        return EqPresetId.treble;
      case 'vocal':
        return EqPresetId.vocal;
      case 'custom':
        return EqPresetId.custom;
      default:
        return EqPresetId.flat;
    }
  }
}

/// UI spacing density mode.
enum UiDensity {
  comfortable('comfortable'),
  compact('compact');

  const UiDensity(this.wireValue);

  final String wireValue;

  static UiDensity parse(String? raw) {
    return raw?.trim().toLowerCase() == 'compact'
        ? UiDensity.compact
        : UiDensity.comfortable;
  }
}

/// 10-band equalizer, loudness balancing, crossfade, and quality configuration.
@immutable
class AudioSettings {
  AudioSettings({
    List<double>? bandsDb,
    this.crossfade = false,
    int crossfadeSeconds = 4,
    this.quality = StreamQuality.high,
    this.normalize = true,
  }) : bandsDb = _normalizeBands(bandsDb),
       crossfadeSeconds = crossfadeSeconds.clamp(1, 12);

  factory AudioSettings.fromJson(Map<String, dynamic> json) {
    final rawBands =
        json['bandsDb'] ??
        json['bands_db'] ??
        json['bands'] ??
        json['eqBands'] ??
        json['eq_bands'];
    final parsedBands = List<double>.filled(bandCount, 0.0);
    if (rawBands is List<dynamic>) {
      for (var i = 0; i < bandCount && i < rawBands.length; i++) {
        parsedBands[i] = parseDouble(
          rawBands[i],
          fallback: 0.0,
          min: -12.0,
          max: 12.0,
        );
      }
    }
    final crossfadeRaw = json['crossfade'] ?? json['crossfadeEnabled'];
    final normalizeRaw = json['normalize'] ?? json['loudnessNormalization'];
    final crossfadeSecsRaw =
        json['crossfadeSeconds'] ?? json['crossfade_seconds'];

    return AudioSettings(
      bandsDb: parsedBands,
      crossfade: parseBool(crossfadeRaw),
      crossfadeSeconds: parseRoundedInt(
        crossfadeSecsRaw,
        fallback: 4,
        min: 1,
        max: 12,
      ),
      quality: StreamQuality.parse(json['quality']?.toString()),
      normalize: parseBool(normalizeRaw, fallback: true),
    );
  }

  static const int bandCount = 10;
  static const List<int> bandFrequenciesHz = <int>[
    31,
    62,
    125,
    250,
    500,
    1000,
    2000,
    4000,
    8000,
    16000,
  ];

  final List<double> bandsDb;
  final bool crossfade;
  final int crossfadeSeconds;
  final StreamQuality quality;
  final bool normalize;

  static List<double> _normalizeBands(List<double>? input) {
    final result = List<double>.filled(bandCount, 0.0);
    if (input != null) {
      for (var i = 0; i < bandCount && i < input.length; i++) {
        final v = input[i];
        result[i] = v.isFinite ? v.clamp(-12.0, 12.0) : 0.0;
      }
    }
    return List<double>.unmodifiable(result);
  }

  AudioSettings copyWith({
    List<double>? bandsDb,
    bool? crossfade,
    int? crossfadeSeconds,
    StreamQuality? quality,
    bool? normalize,
  }) {
    return AudioSettings(
      bandsDb: bandsDb ?? this.bandsDb,
      crossfade: crossfade ?? this.crossfade,
      crossfadeSeconds: crossfadeSeconds ?? this.crossfadeSeconds,
      quality: quality ?? this.quality,
      normalize: normalize ?? this.normalize,
    );
  }

  /// Canonical JSON for core DSP ops (`bandsDb`).
  Map<String, dynamic> toCoreJson() => <String, dynamic>{
    'bandsDb': bandsDb,
    'crossfade': crossfade,
    'crossfadeSeconds': crossfadeSeconds,
    'quality': quality.wireValue,
    'normalize': normalize,
  };

  /// Canonical JSON for Desktop persisted settings (`bands`).
  Map<String, dynamic> toDesktopJson() => <String, dynamic>{
    'bands': bandsDb,
    'crossfade': crossfade,
    'crossfadeSeconds': crossfadeSeconds,
    'quality': quality.wireValue,
    'normalize': normalize,
  };

  /// Canonical JSON for Android native player audio settings method channel.
  Map<String, dynamic> toMobileChannelJson() => <String, dynamic>{
    'quality': quality.wireValue,
    'eqBands': bandsDb,
    'loudnessNormalization': normalize,
    'crossfadeEnabled': crossfade,
    'crossfadeSeconds': crossfadeSeconds,
  };

  Map<String, dynamic> toJson() => toCoreJson();

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is AudioSettings &&
            listEquals(bandsDb, other.bandsDb) &&
            crossfade == other.crossfade &&
            crossfadeSeconds == other.crossfadeSeconds &&
            quality == other.quality &&
            normalize == other.normalize;
  }

  @override
  int get hashCode => Object.hash(
    Object.hashAll(bandsDb),
    crossfade,
    crossfadeSeconds,
    quality,
    normalize,
  );
}

/// Equalizer preset descriptor returned by `eq_presets`.
@immutable
class EqPreset {
  const EqPreset({
    required this.id,
    required this.name,
    required this.gainsDb,
  });

  factory EqPreset.fromJson(Map<String, dynamic> json) {
    final raw = parseList(json['gainsDb']);
    final gains = raw
        .map((v) => parseDouble(v, fallback: 0.0, min: -12.0, max: 12.0))
        .toList(growable: false);
    return EqPreset(
      id: EqPresetId.parse(json['id']?.toString()),
      name: sanitizeDisplayText(parseString(json['name'])).trim(),
      gainsDb: List<double>.unmodifiable(gains),
    );
  }

  final EqPresetId id;
  final String name;
  final List<double> gainsDb;
}

/// Single clamped equalizer band returned by `clamp_eq_bands`.
@immutable
class EqBand {
  const EqBand({
    required this.index,
    required this.centerHz,
    required this.gainDb,
    required this.millibels,
  });

  factory EqBand.fromJson(Map<String, dynamic> json) {
    return EqBand(
      index: parseInt(json['index']),
      centerHz: parseInt(json['centerHz']),
      gainDb: parseDouble(json['gainDb'], fallback: 0.0),
      millibels: parseInt(json['millibels']),
    );
  }

  final int index;
  final int centerHz;
  final double gainDb;
  final int millibels;
}

/// Volume normalization gain response from `calculate_loudness_gain`.
@immutable
class LoudnessGain {
  const LoudnessGain({
    required this.targetLevel,
    required this.truePeakCeilingDb,
    required this.gainDb,
    required this.linearGain,
    required this.limiterActive,
  });

  factory LoudnessGain.fromJson(Map<String, dynamic> json) {
    return LoudnessGain(
      targetLevel: parseDouble(json['targetLufs'], fallback: -14.0),
      truePeakCeilingDb: parseDouble(json['truePeakCeilingDb'], fallback: -1.0),
      gainDb: parseDouble(json['gainDb'], fallback: 0.0),
      linearGain: parseDouble(json['linearGain'], fallback: 1.0),
      limiterActive: parseBool(json['limiterActive']),
    );
  }

  final double targetLevel;
  final double truePeakCeilingDb;
  final double gainDb;
  final double linearGain;
  final bool limiterActive;
}

/// Sample point on the equal-power crossfade curve.
@immutable
class CrossfadePoint {
  const CrossfadePoint({
    required this.progress,
    required this.elapsedSeconds,
    required this.fadeOutGain,
    required this.fadeInGain,
  });

  factory CrossfadePoint.fromJson(Map<String, dynamic> json) {
    return CrossfadePoint(
      progress: parseDouble(json['progress'], fallback: 0.0),
      elapsedSeconds: parseDouble(json['elapsedSeconds'], fallback: 0.0),
      fadeOutGain: parseDouble(json['fadeOutGain'], fallback: 1.0),
      fadeInGain: parseDouble(json['fadeInGain'], fallback: 0.0),
    );
  }

  final double progress;
  final double elapsedSeconds;
  final double fadeOutGain;
  final double fadeInGain;
}

/// Normalized cover URL and hash returned by `normalize_cover_url`.
@immutable
class NormalizedCover {
  const NormalizedCover({required this.fetchUrl, required this.hash});

  factory NormalizedCover.fromJson(Map<String, dynamic> json) {
    return NormalizedCover(
      fetchUrl: (json['fetchUrl']?.toString() ?? '').trim(),
      hash: (json['hash']?.toString() ?? '').trim(),
    );
  }

  final String fetchUrl;
  final String hash;
}

/// Discord activity card display preferences.
@immutable
class DiscordCardPreferences {
  const DiscordCardPreferences({
    this.showTitle = true,
    this.showArtist = true,
    this.showAlbum = true,
    this.showTimestamps = true,
    this.showCover = true,
    this.showPaused = false,
    this.showListenButton = true,
  });

  factory DiscordCardPreferences.fromJson(Map<String, dynamic> json) {
    bool readBool(String key, bool fallback) {
      final value = json[key];
      return value is bool ? value : fallback;
    }

    return DiscordCardPreferences(
      showTitle: readBool('showTitle', true),
      showArtist: readBool('showArtist', true),
      showAlbum: readBool('showAlbum', true),
      showTimestamps: readBool('showTimestamps', true),
      showCover: readBool('showCover', true),
      showPaused: readBool('showPaused', false),
      showListenButton: readBool('showListenButton', true),
    );
  }

  final bool showTitle;
  final bool showArtist;
  final bool showAlbum;
  final bool showTimestamps;
  final bool showCover;
  final bool showPaused;
  final bool showListenButton;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'showTitle': showTitle,
    'showArtist': showArtist,
    'showAlbum': showAlbum,
    'showTimestamps': showTimestamps,
    'showCover': showCover,
    'showPaused': showPaused,
    'showListenButton': showListenButton,
  };

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is DiscordCardPreferences &&
            showTitle == other.showTitle &&
            showArtist == other.showArtist &&
            showAlbum == other.showAlbum &&
            showTimestamps == other.showTimestamps &&
            showCover == other.showCover &&
            showPaused == other.showPaused &&
            showListenButton == other.showListenButton;
  }

  @override
  int get hashCode => Object.hash(
    showTitle,
    showArtist,
    showAlbum,
    showTimestamps,
    showCover,
    showPaused,
    showListenButton,
  );
}

/// Complete application preferences shared by Desktop and Mobile.
@immutable
class AppSettings {
  AppSettings({
    this.themePreference = SeaowThemePreference.espresso,
    this.density = UiDensity.comfortable,
    this.locale = SeaowLocale.fr,
    int sidebarWidth = 244,
    int volume = 78,
    this.muted = false,
    AudioSettings? audio,
    this.discordPresence = true,
    this.discordCard = const DiscordCardPreferences(),
    this.lastfmScrobbling = false,
    this.lastfmUsername = '',
    this.closeToTray = false,
    this.launchAtStartup = false,
    int offlineStorageLimitMib = 4096,
    SeaowAppChannel? updateChannel,
  }) : sidebarWidth = sidebarWidth.clamp(68, 360),
       volume = volume.clamp(0, 100),
       audio = audio ?? AudioSettings(),
       offlineStorageLimitMib = offlineStorageLimitMib.clamp(256, 65536),
       updateChannel = updateChannel ?? activeSeaowChannel();

  factory AppSettings.fromJson(Map<String, dynamic> json) {
    final audioMap = parseMap(json['audio']);
    final audio = audioMap != null
        ? AudioSettings.fromJson(audioMap)
        : AudioSettings();

    final cardMap = parseMap(json['discordCard']);
    final discordCard = cardMap != null
        ? DiscordCardPreferences.fromJson(cardMap)
        : const DiscordCardPreferences();

    final keepInTrayRaw =
        json[WireKeys.keepInTray] ??
        json[WireKeys.closeToTray] ??
        json[WireKeys.closeToTraySnake];

    final normalizedThemeKey = WireKeys.normalizeStoredThemeKey(
      json['themeMode']?.toString(),
    );

    final rawChannel = json['updateChannel']?.toString();
    final updateChannel = (rawChannel != null && rawChannel.trim().isNotEmpty)
        ? parseSeaowAppChannel(rawChannel)
        : activeSeaowChannel();

    return AppSettings(
      themePreference: parseSeaowThemePreference(normalizedThemeKey),
      density: UiDensity.parse(json['density']?.toString()),
      locale: SeaowLocale.parse(json['language']?.toString()),
      sidebarWidth: parseRoundedInt(
        json['sidebarWidth'],
        fallback: 244,
        min: 68,
        max: 360,
      ),
      volume: parseRoundedInt(json['volume'], fallback: 78, min: 0, max: 100),
      muted: parseBool(json['muted']),
      audio: audio,
      discordPresence: parseBool(json['discordPresence'], fallback: true),
      discordCard: discordCard,
      lastfmScrobbling: parseBool(json['lastfmScrobbling']),
      lastfmUsername: sanitizeDisplayText(
        parseString(json['lastfmUsername']),
      ).trim(),
      closeToTray: parseBool(keepInTrayRaw),
      launchAtStartup: parseBool(json['launchAtStartup']),
      offlineStorageLimitMib: parseRoundedInt(
        json['offlineStorageLimitMib'],
        fallback: 4096,
        min: 256,
        max: 65536,
      ),
      updateChannel: updateChannel,
    );
  }

  final SeaowThemePreference themePreference;
  final UiDensity density;
  final SeaowLocale locale;
  final int sidebarWidth;
  final int volume;
  final bool muted;
  final AudioSettings audio;
  final bool discordPresence;
  final DiscordCardPreferences discordCard;
  final bool lastfmScrobbling;
  final String lastfmUsername;

  /// Defaults strictly to `false` so clicking Close quits cleanly by default.
  final bool closeToTray;
  final bool launchAtStartup;
  final int offlineStorageLimitMib;
  final SeaowAppChannel updateChannel;

  String get languageCode => locale.code;

  AppSettings copyWith({
    SeaowThemePreference? themePreference,
    UiDensity? density,
    SeaowLocale? locale,
    int? sidebarWidth,
    int? volume,
    bool? muted,
    AudioSettings? audio,
    bool? discordPresence,
    DiscordCardPreferences? discordCard,
    bool? lastfmScrobbling,
    String? lastfmUsername,
    bool? closeToTray,
    bool? launchAtStartup,
    int? offlineStorageLimitMib,
    SeaowAppChannel? updateChannel,
  }) {
    return AppSettings(
      themePreference: themePreference ?? this.themePreference,
      density: density ?? this.density,
      locale: locale ?? this.locale,
      sidebarWidth: sidebarWidth ?? this.sidebarWidth,
      volume: volume ?? this.volume,
      muted: muted ?? this.muted,
      audio: audio ?? this.audio,
      discordPresence: discordPresence ?? this.discordPresence,
      discordCard: discordCard ?? this.discordCard,
      lastfmScrobbling: lastfmScrobbling ?? this.lastfmScrobbling,
      lastfmUsername: lastfmUsername ?? this.lastfmUsername,
      closeToTray: closeToTray ?? this.closeToTray,
      launchAtStartup: launchAtStartup ?? this.launchAtStartup,
      offlineStorageLimitMib:
          offlineStorageLimitMib ?? this.offlineStorageLimitMib,
      updateChannel: updateChannel ?? this.updateChannel,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'themeMode': themePreference.wireValue,
    'density': density.wireValue,
    'language': locale.code,
    'sidebarWidth': sidebarWidth,
    'volume': volume,
    'muted': muted,
    'audio': audio.toDesktopJson(),
    'discordPresence': discordPresence,
    'discordCard': discordCard.toJson(),
    'lastfmScrobbling': lastfmScrobbling,
    'lastfmUsername': lastfmUsername,
    WireKeys.keepInTray: closeToTray,
    'launchAtStartup': launchAtStartup,
    'offlineStorageLimitMib': offlineStorageLimitMib,
    'updateChannel': updateChannel.wireValue,
  };

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is AppSettings &&
            themePreference == other.themePreference &&
            density == other.density &&
            locale == other.locale &&
            sidebarWidth == other.sidebarWidth &&
            volume == other.volume &&
            muted == other.muted &&
            audio == other.audio &&
            discordPresence == other.discordPresence &&
            discordCard == other.discordCard &&
            lastfmScrobbling == other.lastfmScrobbling &&
            lastfmUsername == other.lastfmUsername &&
            closeToTray == other.closeToTray &&
            launchAtStartup == other.launchAtStartup &&
            offlineStorageLimitMib == other.offlineStorageLimitMib &&
            updateChannel == other.updateChannel;
  }

  @override
  int get hashCode => Object.hash(
    themePreference,
    density,
    locale,
    sidebarWidth,
    volume,
    muted,
    audio,
    discordPresence,
    discordCard,
    lastfmScrobbling,
    lastfmUsername,
    closeToTray,
    launchAtStartup,
    offlineStorageLimitMib,
    updateChannel,
  );
}
