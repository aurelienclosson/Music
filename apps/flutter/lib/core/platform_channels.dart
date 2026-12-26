import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../models/json_parsers.dart';
import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../models/update_state.dart';
import 'protocol_constants.dart';

/// Storage directories returned by Android native host.
@immutable
class MobileStoragePaths {
  const MobileStoragePaths({
    required this.localDir,
    required this.configDir,
    required this.cacheDir,
  });

  factory MobileStoragePaths.fromJson(Map<String, dynamic> json) {
    return MobileStoragePaths(
      localDir: (json['localDir']?.toString() ?? '').trim(),
      configDir: (json['configDir']?.toString() ?? '').trim(),
      cacheDir: (json['cacheDir']?.toString() ?? '').trim(),
    );
  }

  final String localDir;
  final String configDir;
  final String cacheDir;
}

/// Application build metadata returned by Android native host.
@immutable
class MobileAppInfo {
  const MobileAppInfo({
    this.version = '2.4.10',
    this.versionCode = 2041000,
    this.distribution = 'direct',
    this.deviceName = '',
  });

  factory MobileAppInfo.fromJson(Map<String, dynamic> json) {
    return MobileAppInfo(
      version: (json['version']?.toString() ?? '2.4.10').trim(),
      versionCode: parseInt(json['versionCode'], fallback: 2041000),
      distribution: (json['distribution']?.toString() ?? 'direct')
          .trim()
          .toLowerCase(),
      deviceName: (json['deviceName']?.toString() ?? '').trim(),
    );
  }

  final String version;
  final int versionCode;
  final String distribution;
  final String deviceName;
}

/// Result of Android ephemeral Google Sign-In flow.
@immutable
class MobileSignInResult {
  const MobileSignInResult({
    required this.ok,
    this.cancelled = false,
    this.error,
  });

  factory MobileSignInResult.fromJson(Map<String, dynamic> json) {
    final errRaw = json['error']?.toString().trim();
    return MobileSignInResult(
      ok: json['ok'] == true,
      cancelled: json['cancelled'] == true,
      error: errRaw == null || errRaw.isEmpty ? null : errRaw,
    );
  }

  final bool ok;
  final bool cancelled;
  final String? error;
}

/// Abstract Android host gateway covering MethodChannel + 4 EventChannels.
abstract class MobilePlatformGateway {
  Stream<PlayerStateSnapshot> get playerEvents;
  Stream<UpdateState> get updateEvents;
  Stream<List<AudioOutputDevice>> get audioOutputEvents;
  Stream<String> get deeplinkEvents;

  Future<MobileStoragePaths> getStoragePaths();
  Future<MobileAppInfo> getAppInfo();
  Future<bool> shareTrack({
    required String videoId,
    required String title,
    required String artist,
  });

  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  });
  Future<void> playerPlay();
  Future<void> playerPause();
  Future<void> playerSeek(double positionSeconds);
  Future<void> playerSkipNext();
  Future<void> playerSkipPrevious();
  Future<void> playerSetRepeat(RepeatMode mode);
  Future<void> playerSetShuffle({
    required bool enabled,
    ShuffleMode? mode,
    List<TrackItem>? queue,
    int? currentIndex,
  });
  Future<void> playerSetFocusMode(bool enabled);
  Future<void> playerApplyAudioSettings(AudioSettings settings);
  Future<PlayerStateSnapshot?> playerGetSnapshot();
  Future<void> playerSetSleepTimer({int? minutes, bool endOfTrack = false});

  Future<List<AudioOutputDevice>> getAudioOutputs();
  Future<bool> selectAudioOutput(String outputId);
  Future<void> showSystemOutputSwitcher();

  Future<MobileSignInResult> startGoogleSignIn({
    required bool darkTheme,
    required String lang,
    bool switchAccount = false,
  });

  Future<UpdateState?> updateCheck({String? channel});
  Future<void> updateStart();
  Future<void> updateRetryConfirmation();
  Future<void> updateDismiss();
  Future<UpdateState?> updateGetState();
}

/// Real Android `MethodChannel` / `EventChannel` implementation.
class MethodChannelMobilePlatform implements MobilePlatformGateway {
  MethodChannelMobilePlatform({
    MethodChannel? methodChannel,
    EventChannel? playerEventsChannel,
    EventChannel? updateEventsChannel,
    EventChannel? audioOutputEventsChannel,
    EventChannel? deeplinkEventsChannel,
  }) : _channel =
           methodChannel ??
           const MethodChannel(ProtocolConstants.androidPlatformChannel),
       _playerEventsChannel =
           playerEventsChannel ??
           const EventChannel(ProtocolConstants.androidPlayerEventsChannel),
       _updateEventsChannel =
           updateEventsChannel ??
           const EventChannel(ProtocolConstants.androidUpdateEventsChannel),
       _audioOutputEventsChannel =
           audioOutputEventsChannel ??
           const EventChannel(
             ProtocolConstants.androidAudioOutputEventsChannel,
           ),
       _deeplinkEventsChannel =
           deeplinkEventsChannel ??
           const EventChannel(ProtocolConstants.androidDeeplinkEventsChannel);

  final MethodChannel _channel;
  final EventChannel _playerEventsChannel;
  final EventChannel _updateEventsChannel;
  final EventChannel _audioOutputEventsChannel;
  final EventChannel _deeplinkEventsChannel;

  @override
  Stream<PlayerStateSnapshot> get playerEvents =>
      _playerEventsChannel.receiveBroadcastStream().map((Object? event) {
        return PlayerStateSnapshot.fromNativeJson(_decodeMapPayload(event));
      });

  @override
  Stream<UpdateState> get updateEvents =>
      _updateEventsChannel.receiveBroadcastStream().map((Object? event) {
        return UpdateState.fromJson(_decodeMapPayload(event));
      });

  @override
  Stream<List<AudioOutputDevice>> get audioOutputEvents =>
      _audioOutputEventsChannel.receiveBroadcastStream().map((Object? event) {
        return _decodeAudioOutputs(event);
      });

  @override
  Stream<String> get deeplinkEvents =>
      _deeplinkEventsChannel.receiveBroadcastStream().map((Object? event) {
        if (event is String) {
          return event.trim();
        }
        final map = _decodeMapPayload(event);
        return (map['uri']?.toString() ?? '').trim();
      });

  Future<T?> _safeInvoke<T>(String method, [Object? arguments]) async {
    try {
      return await _channel.invokeMethod<T>(method, arguments);
    } on MissingPluginException {
      return null;
    }
  }

  @override
  Future<MobileStoragePaths> getStoragePaths() async {
    final raw = await _safeInvoke<Object?>('getStoragePaths');
    return MobileStoragePaths.fromJson(_decodeMapPayload(raw));
  }

  @override
  Future<MobileAppInfo> getAppInfo() async {
    final raw = await _safeInvoke<Object?>('getAppInfo');
    return MobileAppInfo.fromJson(_decodeMapPayload(raw));
  }

  @override
  Future<bool> shareTrack({
    required String videoId,
    required String title,
    required String artist,
  }) async {
    try {
      final result = await _channel.invokeMethod<Object?>(
        'shareTrack',
        <String, dynamic>{
          'videoId': videoId,
          'title': title,
          'artist': artist,
        },
      );
      return result != false;
    } on MissingPluginException {
      return false;
    }
  }

  @override
  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  }) async {
    await _safeInvoke<void>('playerLoadQueue', <String, dynamic>{
      'tracks': tracks
          .map((track) => track.toMobilePlayerJson())
          .toList(growable: false),
      'startIndex': startIndex,
      'autoPlay': autoPlay,
      'quality': quality.wireValue,
      if (shuffleMode != null) 'shuffleMode': shuffleMode.wireValue,
    });
  }

  @override
  Future<void> playerPlay() => _safeInvoke<void>('playerPlay');

  @override
  Future<void> playerPause() => _safeInvoke<void>('playerPause');

  @override
  Future<void> playerSeek(double positionSeconds) => _safeInvoke<void>(
    'playerSeek',
    <String, dynamic>{'positionSeconds': positionSeconds},
  );

  @override
  Future<void> playerSkipNext() => _safeInvoke<void>('playerSkipNext');

  @override
  Future<void> playerSkipPrevious() => _safeInvoke<void>('playerSkipPrevious');

  @override
  Future<void> playerSetRepeat(RepeatMode mode) => _safeInvoke<void>(
    'playerSetRepeat',
    <String, dynamic>{'mode': mode.wireValue},
  );

  @override
  Future<void> playerSetShuffle({
    required bool enabled,
    ShuffleMode? mode,
    List<TrackItem>? queue,
    int? currentIndex,
  }) {
    return _safeInvoke<void>('playerSetShuffle', <String, dynamic>{
      'enabled': enabled,
      if (mode != null) 'mode': mode.wireValue,
      if (queue != null)
        'queue': queue
            .map((TrackItem t) => t.toMobilePlayerJson())
            .toList(growable: false),
      'currentIndex': ?currentIndex,
    });
  }

  @override
  Future<void> playerSetFocusMode(bool enabled) => _safeInvoke<void>(
    'playerSetFocusMode',
    <String, dynamic>{'enabled': enabled},
  );

  @override
  Future<void> playerApplyAudioSettings(AudioSettings settings) {
    return _safeInvoke<void>(
      'playerApplyAudioSettings',
      settings.toMobileChannelJson(),
    );
  }

  @override
  Future<PlayerStateSnapshot?> playerGetSnapshot() async {
    final raw = await _safeInvoke<Object?>('playerGetSnapshot');
    final map = _decodeMapPayload(raw);
    return map.isEmpty ? null : PlayerStateSnapshot.fromNativeJson(map);
  }

  @override
  Future<void> playerSetSleepTimer({int? minutes, bool endOfTrack = false}) {
    return _safeInvoke<void>('playerSetSleepTimer', <String, dynamic>{
      'minutes': minutes,
      'endOfTrack': endOfTrack,
    });
  }

  @override
  Future<List<AudioOutputDevice>> getAudioOutputs() async {
    final raw = await _safeInvoke<Object?>('getAudioOutputs');
    return _decodeAudioOutputs(raw);
  }

  @override
  Future<bool> selectAudioOutput(String outputId) async {
    final res = await _safeInvoke<bool>('selectAudioOutput', <String, dynamic>{
      'outputId': outputId,
    });
    return res == true;
  }

  @override
  Future<void> showSystemOutputSwitcher() =>
      _safeInvoke<void>('showSystemOutputSwitcher');

  @override
  Future<MobileSignInResult> startGoogleSignIn({
    required bool darkTheme,
    required String lang,
    bool switchAccount = false,
  }) async {
    final raw = await _safeInvoke<Object?>(
      'startGoogleSignIn',
      <String, dynamic>{
        'darkTheme': darkTheme,
        'lang': lang,
        'switchAccount': switchAccount,
      },
    );
    return MobileSignInResult.fromJson(_decodeMapPayload(raw));
  }

  @override
  Future<UpdateState?> updateCheck({String? channel}) async {
    final args = channel != null && channel.trim().isNotEmpty
        ? <String, dynamic>{'channel': channel.trim()}
        : null;
    final raw = await _safeInvoke<Object?>('updateCheck', args);
    final map = _decodeMapPayload(raw);
    return map.isEmpty ? null : UpdateState.fromJson(map);
  }

  @override
  Future<void> updateStart() => _safeInvoke<void>('updateStart');

  @override
  Future<void> updateRetryConfirmation() =>
      _safeInvoke<void>('updateRetryConfirmation');

  @override
  Future<void> updateDismiss() => _safeInvoke<void>('updateDismiss');

  @override
  Future<UpdateState?> updateGetState() async {
    final raw = await _safeInvoke<Object?>('updateGetState');
    final map = _decodeMapPayload(raw);
    return map.isEmpty ? null : UpdateState.fromJson(map);
  }
}

/// Abstract Desktop runner gateway (`com.seaow.music/desktop_window`).
abstract class DesktopWindowGateway {
  VoidCallback? onCloseRequested;
  VoidCallback? onTrayOpen;
  VoidCallback? onTrayQuit;
  ValueChanged<bool>? onMaximizeChanged;

  Future<int> getNativeHandle();
  Future<void> startDrag();
  Future<void> minimize();
  Future<void> toggleMaximize();
  Future<bool> isMaximized();
  Future<void> closeWindow();
  Future<void> forceQuit();
  Future<void> setMiniMode({required bool enabled, required bool alwaysOnTop});
  Future<void> setAlwaysOnTop({required bool enabled});
  Future<void> showAndFocus();
  Future<bool> setTrayEnabled({
    required bool enabled,
    required String openLabel,
    required String quitLabel,
  });

  void dispose();
}

/// Real Desktop `MethodChannel("com.seaow.music/desktop_window")` gateway.
class MethodChannelDesktopWindow implements DesktopWindowGateway {
  MethodChannelDesktopWindow({MethodChannel? channel})
    : _channel =
          channel ??
          const MethodChannel(ProtocolConstants.desktopWindowChannel) {
    _channel.setMethodCallHandler(_handleNativeCall);
  }

  final MethodChannel _channel;

  @override
  VoidCallback? onCloseRequested;
  @override
  VoidCallback? onTrayOpen;
  @override
  VoidCallback? onTrayQuit;
  @override
  ValueChanged<bool>? onMaximizeChanged;

  Future<dynamic> _handleNativeCall(MethodCall call) async {
    switch (call.method) {
      case 'onCloseRequested':
        onCloseRequested?.call();
        return null;
      case 'onTrayOpen':
        onTrayOpen?.call();
        return null;
      case 'onTrayQuit':
        onTrayQuit?.call();
        return null;
      case 'onMaximizeChanged':
        final args = _decodeMapPayload(call.arguments);
        onMaximizeChanged?.call(args['maximized'] == true);
        return null;
      default:
        return null;
    }
  }

  Future<T?> _safeInvoke<T>(String method, [Object? arguments]) async {
    try {
      return await _channel.invokeMethod<T>(method, arguments);
    } on MissingPluginException {
      return null;
    }
  }

  @override
  Future<int> getNativeHandle() async {
    final handle = await _safeInvoke<int>('getNativeHandle');
    return handle ?? 0;
  }

  @override
  Future<void> startDrag() => _safeInvoke<void>('startDrag');

  @override
  Future<void> minimize() => _safeInvoke<void>('minimize');

  @override
  Future<void> toggleMaximize() => _safeInvoke<void>('toggleMaximize');

  @override
  Future<bool> isMaximized() async {
    final res = await _safeInvoke<bool>('isMaximized');
    return res == true;
  }

  @override
  Future<void> closeWindow() => _safeInvoke<void>('closeWindow');

  @override
  Future<void> forceQuit() => _safeInvoke<void>('forceQuit');

  @override
  Future<void> setMiniMode({required bool enabled, required bool alwaysOnTop}) {
    return _safeInvoke<void>('setMiniMode', <String, dynamic>{
      'enabled': enabled,
      'alwaysOnTop': alwaysOnTop,
    });
  }

  @override
  Future<void> setAlwaysOnTop({required bool enabled}) {
    return _safeInvoke<void>('setAlwaysOnTop', <String, dynamic>{
      'enabled': enabled,
    });
  }

  @override
  Future<void> showAndFocus() => _safeInvoke<void>('showAndFocus');

  @override
  Future<bool> setTrayEnabled({
    required bool enabled,
    required String openLabel,
    required String quitLabel,
  }) async {
    final res = await _safeInvoke<bool>('setTrayEnabled', <String, dynamic>{
      'enabled': enabled,
      'openLabel': openLabel,
      'quitLabel': quitLabel,
    });
    return res == true;
  }

  @override
  void dispose() {
    _channel.setMethodCallHandler(null);
  }
}

Map<String, dynamic> _decodeMapPayload(Object? raw) {
  if (raw == null) {
    return const <String, dynamic>{};
  }
  if (raw is Map<String, dynamic>) {
    return raw;
  }
  if (raw is Map) {
    return Map<String, dynamic>.from(raw);
  }
  if (raw is String && raw.trim().isNotEmpty) {
    try {
      final decoded = jsonDecode(raw);
      if (decoded is Map<String, dynamic>) {
        return decoded;
      }
      if (decoded is Map) {
        return Map<String, dynamic>.from(decoded);
      }
    } catch (_) {
      return const <String, dynamic>{};
    }
  }
  return const <String, dynamic>{};
}

List<AudioOutputDevice> _decodeAudioOutputs(Object? raw) {
  Object? listObj = raw;
  if (raw is String && raw.trim().isNotEmpty) {
    try {
      listObj = jsonDecode(raw);
    } catch (_) {
      return const <AudioOutputDevice>[];
    }
  }
  if (listObj is Map) {
    listObj = listObj['outputs'];
  }
  if (listObj is! List<dynamic>) {
    return const <AudioOutputDevice>[];
  }
  final devices = <AudioOutputDevice>[];
  for (final item in listObj) {
    if (item is Map<String, dynamic>) {
      devices.add(AudioOutputDevice.fromJson(item));
    } else if (item is Map) {
      devices.add(AudioOutputDevice.fromJson(Map<String, dynamic>.from(item)));
    }
  }
  return AudioOutputDevice.sortedList(devices);
}
