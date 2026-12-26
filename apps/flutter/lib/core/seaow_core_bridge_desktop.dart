import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../models/track.dart';
import '../models/update_state.dart';
import 'seaow_core_bridge.dart';

/// Desktop-confined storage paths returned by `desktop_storage_paths`.
class DesktopStoragePaths {
  const DesktopStoragePaths({
    required this.channel,
    required this.localDir,
    required this.configDir,
    this.cacheDir = '',
    this.offlineDir = '',
    this.logsDir = '',
    this.binDir = '',
  });

  factory DesktopStoragePaths.fromJson(Map<String, dynamic> json) {
    return DesktopStoragePaths(
      channel: (json['channel']?.toString() ?? 'Music').trim(),
      localDir: (json['localDir'] ?? json['local_dir'] ?? '').toString().trim(),
      configDir:
          (json['configDir'] ?? json['config_dir'] ?? '').toString().trim(),
      cacheDir: (json['cacheDir'] ?? json['cache_dir'] ?? '').toString().trim(),
      offlineDir:
          (json['offlineDir'] ?? json['offline_dir'] ?? '').toString().trim(),
      logsDir: (json['logsDir'] ?? json['logs_dir'] ?? '').toString().trim(),
      binDir: (json['binDir'] ?? json['bin_dir'] ?? '').toString().trim(),
    );
  }

  final String channel;
  final String localDir;
  final String configDir;
  final String cacheDir;
  final String offlineDir;
  final String logsDir;
  final String binDir;
}

/// All 27 Desktop-only Rust C-ABI operations (`#[cfg(windows/linux)]`).
extension SeaowCoreBridgeDesktop on SeaowCoreBridge {
  // ---------------------------------------------------------------------------
  // Desktop Audio (9 ops)
  // ---------------------------------------------------------------------------

  Future<Map<String, dynamic>> desktopAudioInit({
    String? confinedBinDir,
    AudioSettings? audio,
    bool? simulated,
  }) async {
    final data = await invokeRaw('desktop_audio_init', <String, dynamic>{
      'confinedBinDir': ?confinedBinDir,
      if (audio != null) 'audio': audio.toDesktopJson(),
      'simulated': ?simulated,
    });
    return asJsonMap(data);
  }

  Future<void> desktopAudioLoadResolved({
    required ResolvedAudioStream source,
    required double durationSecs,
    bool autoPlay = true,
  }) async {
    await invokeRaw('desktop_audio_load_resolved', <String, dynamic>{
      'source': source.toJson(),
      'durationSecs': durationSecs,
      'autoPlay': autoPlay,
    });
  }

  Future<void> desktopAudioCrossfadeTo({
    required ResolvedAudioStream source,
    required double durationSecs,
    int? crossfadeSeconds,
  }) async {
    await invokeRaw('desktop_audio_crossfade_to', <String, dynamic>{
      'source': source.toJson(),
      'durationSecs': durationSecs,
      'crossfadeSeconds': ?crossfadeSeconds,
    });
  }

  Future<void> desktopAudioSetPlaying(bool playing) async {
    await invokeRaw('desktop_audio_set_playing', <String, dynamic>{
      'playing': playing,
    });
  }

  Future<void> desktopAudioSeek(double positionSecs) async {
    await invokeRaw('desktop_audio_seek', <String, dynamic>{
      'positionSecs': positionSecs,
    });
  }

  Future<void> desktopAudioSetVolume({
    required int volume,
    bool muted = false,
  }) async {
    await invokeRaw('desktop_audio_set_volume', <String, dynamic>{
      'volume': volume.clamp(0, 100),
      'muted': muted,
    });
  }

  Future<Map<String, dynamic>> desktopAudioApplySettings(
    AudioSettings settings,
  ) async {
    final data = await invokeRaw(
      'desktop_audio_apply_settings',
      <String, dynamic>{
        'settings': settings.toCoreJson(),
        ...settings.toDesktopJson(),
      },
    );
    return asJsonMap(data);
  }

  Future<void> desktopAudioStop() async {
    await invokeRaw('desktop_audio_stop');
  }

  Future<DesktopAudioPollSnapshot> desktopAudioPollState() async {
    final data = await invokeRaw('desktop_audio_poll_state');
    return DesktopAudioPollSnapshot.fromJson(asJsonMap(data));
  }

  // ---------------------------------------------------------------------------
  // Desktop Auth (2 ops)
  // ---------------------------------------------------------------------------

  Future<AuthSnapshot> desktopGoogleAuthStart() async {
    final data = await invokeRaw(
      'desktop_google_auth_start',
      const <String, dynamic>{},
      true,
    );
    final map = asJsonMap(data);
    final snapshotRaw = map['snapshot'];
    if (snapshotRaw is Map) {
      return AuthSnapshot.fromJson(Map<String, dynamic>.from(snapshotRaw));
    }
    return AuthSnapshot.fromJson(map);
  }

  Future<void> desktopGoogleAuthCancel() async {
    await invokeRaw('desktop_google_auth_cancel');
  }

  // ---------------------------------------------------------------------------
  // Desktop Platform & Services (13 ops)
  // ---------------------------------------------------------------------------

  Future<DesktopStoragePaths> desktopStoragePaths({String? channel}) async {
    final data = await invokeRaw('desktop_storage_paths', <String, dynamic>{
      if (channel != null && channel.isNotEmpty) 'channel': channel,
    });
    return DesktopStoragePaths.fromJson(asJsonMap(data));
  }

  Future<AppSettings> desktopSettingsLoad({String? configDir}) async {
    final data = await invokeRaw('desktop_settings_load', <String, dynamic>{
      if (configDir != null && configDir.isNotEmpty) 'configDir': configDir,
    });
    return AppSettings.fromJson(asJsonMap(data));
  }

  Future<void> desktopSettingsSave(
    AppSettings settings, {
    String? configDir,
  }) async {
    await invokeRaw('desktop_settings_save', <String, dynamic>{
      'settings': settings.toJson(),
      if (configDir != null && configDir.isNotEmpty) 'configDir': configDir,
    });
  }

  Future<bool> desktopInstanceAcquire({String? localDir}) async {
    final data = await invokeRaw('desktop_instance_acquire', <String, dynamic>{
      if (localDir != null && localDir.isNotEmpty) 'localDir': localDir,
    });
    if (data is bool) {
      return data;
    }
    final map = asJsonMap(data);
    if (map.containsKey('acquired')) {
      return map['acquired'] == true;
    }
    if (map.containsKey('isPrimary')) {
      return map['isPrimary'] == true;
    }
    return true;
  }

  Future<bool> desktopInstancePollWakeup({String? localDir}) async {
    final data = await invokeRaw(
      'desktop_instance_poll_wakeup',
      <String, dynamic>{
        if (localDir != null && localDir.isNotEmpty) 'localDir': localDir,
      },
    );
    if (data is bool) {
      return data;
    }
    final map = asJsonMap(data);
    return map['wakeup'] == true;
  }

  Future<void> desktopInstanceRelease() async {
    await invokeRaw('desktop_instance_release');
  }

  Future<void> desktopMediaBindHwnd(int hwnd) async {
    await invokeRaw('desktop_media_bind_hwnd', <String, dynamic>{'hwnd': hwnd});
  }

  Future<void> desktopMediaPublish({
    required String title,
    required String artist,
    required String album,
    String? coverUrl,
    required double positionSecs,
    required double durationSecs,
    required bool playing,
  }) async {
    await invokeRaw('desktop_media_publish', <String, dynamic>{
      'title': title,
      'artist': artist,
      'album': album,
      if (coverUrl != null && coverUrl.isNotEmpty) 'coverUrl': coverUrl,
      'positionSecs': positionSecs,
      'durationSecs': durationSecs,
      'playing': playing,
    });
  }

  Future<List<Map<String, dynamic>>> desktopMediaPollCommands() async {
    final data = await invokeRaw('desktop_media_poll_commands');
    if (data is! List<dynamic>) {
      return const <Map<String, dynamic>>[];
    }
    final commands = <Map<String, dynamic>>[];
    for (final item in data) {
      if (item is String) {
        commands.add(<String, dynamic>{'command': item});
      } else if (item is Map<String, dynamic>) {
        commands.add(item);
      } else if (item is Map) {
        commands.add(Map<String, dynamic>.from(item));
      }
    }
    return List<Map<String, dynamic>>.unmodifiable(commands);
  }

  Future<void> desktopMediaStop() async {
    await invokeRaw('desktop_media_stop');
  }

  Future<void> desktopDiscordSync({
    required bool enabled,
    required DiscordCardPreferences card,
    String? trackId,
    required String title,
    required String artist,
    String? album,
    String? coverUrl,
    required double positionSecs,
    required double durationSecs,
    required bool paused,
  }) async {
    await invokeRaw('desktop_discord_sync', <String, dynamic>{
      'enabled': enabled,
      'card': card.toJson(),
      'trackId': ?trackId,
      'title': title,
      'artist': artist,
      'album': ?album,
      if (coverUrl != null && coverUrl.isNotEmpty) 'coverUrl': coverUrl,
      'positionSecs': positionSecs,
      'durationSecs': durationSecs,
      'paused': paused,
    });
  }

  Future<void> desktopDiscordDisconnect() async {
    await invokeRaw('desktop_discord_disconnect');
  }

  Future<void> desktopAutostartSync(bool enabled) async {
    await invokeRaw('desktop_autostart_sync', <String, dynamic>{
      'enabled': enabled,
    });
  }

  // ---------------------------------------------------------------------------
  // Desktop Updater (3 ops)
  // ---------------------------------------------------------------------------

  Future<UpdateState> desktopUpdateCheckAndStage({
    String? currentVersion,
    String? channel,
    String? installedChannel,
  }) async {
    final data = await invokeRaw(
      'desktop_update_check_and_stage',
      <String, dynamic>{
        'currentVersion': ?currentVersion,
        'channel': ?channel,
        'installedChannel': ?installedChannel,
      },
      true,
    );
    return UpdateState.fromJson(asJsonMap(data));
  }

  Future<UpdateState> desktopUpdateStatus() async {
    final data = await invokeRaw('desktop_update_status');
    return UpdateState.fromJson(asJsonMap(data));
  }

  Future<bool> desktopUpdateInstallAndRestart() async {
    final data = await invokeRaw('desktop_update_install_and_restart');
    if (data is bool) {
      return data;
    }
    final map = asJsonMap(data);
    return map['launched'] == true;
  }
}
