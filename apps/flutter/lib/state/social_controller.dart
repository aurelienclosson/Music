import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/player_state.dart';
import '../models/social.dart';
import '../models/track.dart';

part 'social_together_lastfm.dart';

/// Manages multi-device Connect pairing/WS sync, Listen Together rooms, and
/// Last.fm scrobbling.
class SocialController extends ChangeNotifier {
  SocialController({
    required this._bridge,
    required this._stringsProvider,
    required this.localDeviceId,
    required this.localDeviceName,
    required this.localPlatform,
    this.connectPollInterval = const Duration(milliseconds: 650),
    this.togetherPollInterval = const Duration(milliseconds: 500),
    this.onRemoteConnectCommand,
    this.onTogetherMessage,
    this.onLastFmAuthChanged,
    this.onLastFmStatusHydrated,
  });

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final String localDeviceId;
  final String localDeviceName;
  final ConnectPlatform localPlatform;
  final Duration connectPollInterval;
  final Duration togetherPollInterval;

  void Function(Map<String, dynamic> frame)? onRemoteConnectCommand;
  void Function(Map<String, dynamic> message)? onTogetherMessage;
  Future<void> Function(bool connected, String? username)? onLastFmAuthChanged;
  Future<void> Function(LastFmStatus status)? onLastFmStatusHydrated;

  // Connect state
  ConnectCredentials? _connectCreds;
  ConnectPairCreateResult? _activePairCode;
  List<ConnectDevice> _remoteDevices = const <ConnectDevice>[];
  String? _activeConnectDeviceId;
  bool _connectConnected = false;
  bool _connectBusy = false;
  String? _connectError;
  DateTime? _lastStatePublish;
  Timer? _connectPollTimer;
  bool _connectPollInFlight = false;
  int _connectSessionSeq = 0;

  // Listen Together state
  TogetherSessionState? _togetherSession;
  bool _togetherBusy = false;
  String? _togetherError;
  Timer? _togetherPollTimer;
  bool _togetherPollInFlight = false;
  int _togetherSessionSeq = 0;

  // Last.fm state
  LastFmStatus _lastFmStatus = const LastFmStatus();
  bool _lastFmBusy = false;
  String? _lastFmError;

  bool _shutdownLocked = false;
  bool _disposed = false;

  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  ConnectCredentials? get connectCreds => _connectCreds;
  ConnectPairCreateResult? get activePairCode => _activePairCode;

  /// Paired remote devices with the local device filtered out.
  List<ConnectDevice> get remoteDevices => _remoteDevices;
  String? get activeConnectDeviceId => _activeConnectDeviceId;
  bool get connectConnected => _connectConnected;
  bool get connectBusy => _connectBusy;
  String? get connectError => _connectError;

  TogetherSessionState? get togetherSession => _togetherSession;
  bool get togetherBusy => _togetherBusy;
  String? get togetherError => _togetherError;

  LastFmStatus get lastFmStatus => _lastFmStatus;
  bool get lastFmBusy => _lastFmBusy;
  String? get lastFmError => _lastFmError;

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  // ---------------------------------------------------------------------------
  // Multi-Device Connect
  // ---------------------------------------------------------------------------

  Future<ConnectPairCreateResult?> createPairingCode() async {
    if (_isInactive) {
      return null;
    }
    _connectBusy = true;
    _connectError = null;
    _safeNotify();
    try {
      final result = await _bridge.connectPairCreate(
        deviceId: localDeviceId,
        deviceName: localDeviceName,
        kind: localPlatform,
      );
      if (_isInactive) {
        return null;
      }
      _activePairCode = result;
      if (result.deviceToken != null && result.deviceToken!.isNotEmpty) {
        _connectCreds = ConnectCredentials(
          groupId: result.groupId,
          deviceId: result.deviceId,
          deviceToken: result.deviceToken!,
          deviceName: localDeviceName,
        );
      }
      _applyDevices(result.devices, activeDeviceId: result.activeDeviceId);
      if (_connectCreds != null) {
        await startConnectSession();
      }
      return result;
    } catch (error) {
      if (!_isInactive) {
        _connectError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return null;
    } finally {
      _connectBusy = false;
      _safeNotify();
    }
  }

  Future<bool> claimPairingCode(String rawInput) async {
    if (_isInactive) {
      return false;
    }
    _connectBusy = true;
    _connectError = null;
    _safeNotify();
    try {
      final code = await _bridge.extractConnectPairCode(rawInput);
      if (_isInactive) {
        return false;
      }
      if (code == null || code.isEmpty) {
        _connectError = _stringsProvider().errorInvalidPairCode;
        return false;
      }
      final result = await _bridge.connectPairClaim(
        code: code,
        deviceId: localDeviceId,
        deviceName: localDeviceName,
        kind: localPlatform,
      );
      if (_isInactive) {
        return false;
      }
      _connectCreds = result.toCredentials(deviceName: localDeviceName);
      _applyDevices(result.devices, activeDeviceId: result.activeDeviceId);
      await startConnectSession();
      return true;
    } catch (error) {
      if (!_isInactive) {
        _connectError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return false;
    } finally {
      _connectBusy = false;
      _safeNotify();
    }
  }

  /// Claims a pairing deeplink (`seaow://connect/pair?code=...`).
  Future<bool> handleDeeplink(String uri) async {
    if (!uri.trim().startsWith(ProtocolConstants.connectDeeplinkPrefix)) {
      return false;
    }
    return claimPairingCode(uri);
  }

  Future<void> refreshDevices() async {
    final creds = _connectCreds;
    if (_isInactive || creds == null) {
      return;
    }
    try {
      final response = await _bridge.connectDevices(creds);
      if (!_isInactive) {
        _applyDevices(
          response.devices,
          activeDeviceId: response.activeDeviceId,
        );
        _safeNotify();
      }
    } catch (error) {
      if (!_isInactive) {
        _connectError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
    }
  }

  Future<bool> unlinkDevice(String targetDeviceId) async {
    final creds = _connectCreds;
    if (_isInactive || creds == null || targetDeviceId.isEmpty) {
      return false;
    }
    try {
      final response = await _bridge.connectUnlinkDevice(
        creds: creds,
        targetDeviceId: targetDeviceId,
      );
      if (!_isInactive) {
        _applyDevices(
          response.devices,
          activeDeviceId: response.activeDeviceId,
        );
        _safeNotify();
      }
      return true;
    } catch (error) {
      if (!_isInactive) {
        _connectError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  /// Cancels and clears all periodic Connect and Listen Together timers.
  void stopAllPolling({bool lockShutdown = false}) {
    if (lockShutdown) {
      _shutdownLocked = true;
    }
    _connectSessionSeq++;
    _togetherSessionSeq++;
    _connectPollTimer?.cancel();
    _connectPollTimer = null;
    _togetherPollTimer?.cancel();
    _togetherPollTimer = null;
  }

  Future<void> startConnectSession([ConnectCredentials? credentials]) async {
    if (credentials != null) {
      _connectCreds = credentials;
    }
    final creds = _connectCreds;
    if (_isInactive || creds == null) {
      return;
    }
    final seq = ++_connectSessionSeq;
    await _bridge.connectWsStart(creds);
    if (_isInactive || seq != _connectSessionSeq) {
      return;
    }
    _connectPollTimer?.cancel();
    _connectPollTimer = Timer.periodic(connectPollInterval, (_) {
      unawaited(pollConnectEventsOnce());
    });
  }

  Future<void> pollConnectEventsOnce() async {
    if (_isInactive) {
      _connectPollTimer?.cancel();
      _connectPollTimer = null;
      return;
    }
    if (_connectPollInFlight) {
      return;
    }
    _connectPollInFlight = true;
    try {
      final events = await _bridge.connectWsPollEvents();
      if (_isInactive || events.isEmpty) {
        return;
      }
      for (final ev in events) {
        final kind = ev['event']?.toString() ?? '';
        switch (kind) {
          case 'connected':
            _connectConnected = true;
            _connectError = null;
            break;
          case 'disconnected':
            _connectConnected = false;
            break;
          case 'authRejected':
            _connectConnected = false;
            _connectCreds = null;
            _remoteDevices = const <ConnectDevice>[];
            _connectPollTimer?.cancel();
            _connectPollTimer = null;
            break;
          case 'frame':
            final frame = ev['frame'];
            if (frame is Map) {
              _handleConnectFrame(Map<String, dynamic>.from(frame));
            }
            break;
        }
      }
      _safeNotify();
    } catch (_) {
      // Transient polling errors do not crash the poller.
    } finally {
      _connectPollInFlight = false;
    }
  }

  void _handleConnectFrame(Map<String, dynamic> frame) {
    final type = frame['type']?.toString() ?? '';
    if (type == 'devices_updated' || type == 'welcome') {
      final rawDevices = frame['devices'];
      if (rawDevices is List<dynamic>) {
        final parsed = rawDevices
            .whereType<Map<dynamic, dynamic>>()
            .map((m) => ConnectDevice.fromJson(Map<String, dynamic>.from(m)))
            .toList(growable: false);
        _applyDevices(
          parsed,
          activeDeviceId: frame['activeDeviceId']?.toString(),
        );
      }
    } else if (type == 'command') {
      onRemoteConnectCommand?.call(frame);
    }
  }

  Future<void> publishLocalState(
    ConnectPlaybackSnapshot playback, {
    bool claimActive = false,
  }) async {
    if (_isInactive || _connectCreds == null) {
      return;
    }
    final now = DateTime.now();
    if (!claimActive &&
        _lastStatePublish != null &&
        now.difference(_lastStatePublish!) < const Duration(milliseconds: 1500)) {
      return;
    }
    _lastStatePublish = now;
    await _bridge.connectWsSend(<String, dynamic>{
      'type': 'state',
      'playback': playback.toJson(),
      'deviceName': localDeviceName,
      'claimActive': claimActive,
    });
  }

  Future<void> sendRemoteCommand({
    required String targetDeviceId,
    required String command,
    Map<String, dynamic>? payload,
  }) async {
    if (_isInactive || _connectCreds == null) {
      return;
    }
    await _bridge.connectWsSend(<String, dynamic>{
      'type': 'command',
      'targetDeviceId': targetDeviceId,
      'command': command,
      'payload': ?payload,
    });
  }

  Future<void> transferToRemoteDevice(
    String targetDeviceId, {
    List<TrackItem>? tracks,
    int index = 0,
    double positionSeconds = 0.0,
    bool playing = true,
    RepeatMode? repeat,
  }) {
    if (tracks == null || tracks.isEmpty) {
      return sendRemoteCommand(
        targetDeviceId: targetDeviceId,
        command: 'activate',
      );
    }
    final clampedIndex = index.clamp(0, tracks.length - 1);
    final safePos = positionSeconds.isFinite && positionSeconds >= 0.0
        ? positionSeconds
        : 0.0;
    return sendRemoteCommand(
      targetDeviceId: targetDeviceId,
      command: 'transfer',
      payload: <String, dynamic>{
        'tracks': tracks
            .map(
              (t) => <String, dynamic>{
                'id': t.id,
                'title': t.title,
                'artist': t.artist,
                'album': t.album,
                if (t.cover != null) 'cover': t.cover,
                'duration': t.durationSeconds,
                'hue': t.hue,
              },
            )
            .toList(growable: false),
        'index': clampedIndex,
        'position': safePos,
        'playing': playing,
        if (repeat != null) 'repeat': repeat.wireValue,
      },
    );
  }

  Future<void> stopConnectSession() async {
    _connectSessionSeq++;
    _connectPollTimer?.cancel();
    _connectPollTimer = null;
    _connectConnected = false;
    if (!_bridge.isDisposed) {
      try {
        await _bridge.connectWsStop();
      } catch (_) {
        // Ignore stop error if not started.
      }
    }
    _safeNotify();
  }

  void _applyDevices(List<ConnectDevice> all, {String? activeDeviceId}) {
    _remoteDevices = List<ConnectDevice>.unmodifiable(
      all.where((d) => d.deviceId != localDeviceId),
    );
    _activeConnectDeviceId = activeDeviceId;
  }

  Future<void> clearSessionData() async {
    await stopConnectSession();
    await leaveRoom();
    _connectCreds = null;
    _activePairCode = null;
    _remoteDevices = const <ConnectDevice>[];
    _activeConnectDeviceId = null;
    _connectError = null;
    _togetherError = null;
    _lastFmError = null;
    _safeNotify();
  }

  @override
  void dispose() {
    _disposed = true;
    stopAllPolling(lockShutdown: true);
    if (!_bridge.isDisposed) {
      unawaited(_bridge.connectWsStop().catchError((_) {}));
      unawaited(_bridge.togetherWsStop().catchError((_) {}));
    }
    super.dispose();
  }
}
