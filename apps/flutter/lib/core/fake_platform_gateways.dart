import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/track.dart';
import '../models/update_state.dart';
import 'platform_channels.dart';

/// Hermetic test double for [MobilePlatformGateway].
class FakeMobilePlatformGateway implements MobilePlatformGateway {
  FakeMobilePlatformGateway({
    MobileStoragePaths? storagePaths,
    this.appInfo = const MobileAppInfo(
      version: '2.4.5',
      versionCode: 2040500,
      distribution: 'direct',
      deviceName: 'Pixel Test',
    ),
    this.signInResult = const MobileSignInResult(ok: true),
    this.initialOutputs = const <AudioOutputDevice>[
      AudioOutputDevice(
        id: 'speaker',
        name: 'Speaker',
        kind: AudioOutputKind.speaker,
        active: true,
      ),
    ],
  }) : _ownedTempDir = storagePaths == null
           ? Directory.systemTemp.createTempSync('seaow_fake_mobile_')
           : null,
       storagePaths =
           storagePaths ??
           const MobileStoragePaths(localDir: '', configDir: '', cacheDir: '');

  final Directory? _ownedTempDir;
  final MobileStoragePaths storagePaths;
  final MobileAppInfo appInfo;
  MobileSignInResult signInResult;
  List<AudioOutputDevice> initialOutputs;
  PlayerStateSnapshot? lastSnapshot;
  UpdateState updateState = const UpdateState();

  MobileStoragePaths get _effectiveStoragePaths {
    if (_ownedTempDir == null) {
      return storagePaths;
    }
    final root = _ownedTempDir.path;
    return MobileStoragePaths(
      localDir: '$root${Platform.pathSeparator}local',
      configDir: '$root${Platform.pathSeparator}config',
      cacheDir: '$root${Platform.pathSeparator}cache',
    );
  }

  final List<String> calls = <String>[];
  final List<Map<String, dynamic>> callPayloads = <Map<String, dynamic>>[];

  final StreamController<PlayerStateSnapshot> _playerController =
      StreamController<PlayerStateSnapshot>.broadcast();
  final StreamController<UpdateState> _updateController =
      StreamController<UpdateState>.broadcast();
  final StreamController<List<AudioOutputDevice>> _outputsController =
      StreamController<List<AudioOutputDevice>>.broadcast();
  final StreamController<String> _deeplinkController =
      StreamController<String>.broadcast();

  void emitPlayerSnapshot(PlayerStateSnapshot snapshot) {
    lastSnapshot = snapshot;
    if (!_playerController.isClosed) {
      _playerController.add(snapshot);
    }
  }

  void emitUpdateState(UpdateState state) {
    updateState = state;
    if (!_updateController.isClosed) {
      _updateController.add(state);
    }
  }

  void emitAudioOutputs(List<AudioOutputDevice> outputs) {
    initialOutputs = AudioOutputDevice.sortedList(outputs);
    if (!_outputsController.isClosed) {
      _outputsController.add(initialOutputs);
    }
  }

  void emitDeeplink(String uri) {
    if (!_deeplinkController.isClosed) {
      _deeplinkController.add(uri);
    }
  }

  Future<void> dispose() async {
    await _playerController.close();
    await _updateController.close();
    await _outputsController.close();
    await _deeplinkController.close();
    if (_ownedTempDir != null) {
      try {
        if (_ownedTempDir.existsSync()) {
          _ownedTempDir.deleteSync(recursive: true);
        }
      } catch (_) {}
    }
  }

  void _record(String method, [Map<String, dynamic>? payload]) {
    calls.add(method);
    callPayloads.add(<String, dynamic>{'method': method, ...?payload});
  }

  @override
  Stream<PlayerStateSnapshot> get playerEvents => _playerController.stream;

  @override
  Stream<UpdateState> get updateEvents => _updateController.stream;

  @override
  Stream<List<AudioOutputDevice>> get audioOutputEvents =>
      _outputsController.stream;

  @override
  Stream<String> get deeplinkEvents => _deeplinkController.stream;

  @override
  Future<MobileStoragePaths> getStoragePaths() async {
    _record('getStoragePaths');
    return _effectiveStoragePaths;
  }

  @override
  Future<MobileAppInfo> getAppInfo() async {
    _record('getAppInfo');
    return appInfo;
  }

  @override
  Future<bool> shareTrack({
    required String videoId,
    required String title,
    required String artist,
  }) async {
    _record('shareTrack', <String, dynamic>{
      'videoId': videoId,
      'title': title,
      'artist': artist,
    });
    return true;
  }

  @override
  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  }) async {
    _record('playerLoadQueue', <String, dynamic>{
      'count': tracks.length,
      'startIndex': startIndex,
      'autoPlay': autoPlay,
      'quality': quality.wireValue,
      if (shuffleMode != null) 'shuffleMode': shuffleMode.wireValue,
    });
    final clamped = tracks.isEmpty ? -1 : startIndex.clamp(0, tracks.length - 1);
    final current = clamped >= 0 ? tracks[clamped] : null;
    final prev = lastSnapshot;
    emitPlayerSnapshot(
      PlayerStateSnapshot(
        queue: tracks,
        currentIndex: clamped,
        playing: autoPlay && current != null,
        durationSeconds: (current?.durationSeconds ?? 0).toDouble(),
        repeatMode: prev?.repeatMode ?? RepeatMode.off,
        shuffleMode: shuffleMode ?? prev?.shuffleMode ?? ShuffleMode.off,
        focusMode: prev?.focusMode ?? false,
        localOutputs: initialOutputs,
        hasVideoClip: current?.hasVideoClip ?? false,
      ),
    );
  }

  @override
  Future<void> playerPlay() async {
    _record('playerPlay');
    if (lastSnapshot != null) {
      emitPlayerSnapshot(lastSnapshot!.copyWith(playing: true));
    }
  }

  @override
  Future<void> playerPause() async {
    _record('playerPause');
    if (lastSnapshot != null) {
      emitPlayerSnapshot(lastSnapshot!.copyWith(playing: false));
    }
  }

  @override
  Future<void> playerSeek(double positionSeconds) async {
    _record('playerSeek', <String, dynamic>{'positionSeconds': positionSeconds});
    if (lastSnapshot != null) {
      emitPlayerSnapshot(
        lastSnapshot!.copyWith(positionSeconds: positionSeconds),
      );
    }
  }

  @override
  Future<void> playerSkipNext() async {
    _record('playerSkipNext');
  }

  @override
  Future<void> playerSkipPrevious() async {
    _record('playerSkipPrevious');
  }

  @override
  Future<void> playerSetRepeat(RepeatMode mode) async {
    _record('playerSetRepeat', <String, dynamic>{'mode': mode.wireValue});
  }

  @override
  Future<void> playerSetShuffle({
    required bool enabled,
    ShuffleMode? mode,
    List<TrackItem>? queue,
    int? currentIndex,
  }) async {
    _record('playerSetShuffle', <String, dynamic>{
      'enabled': enabled,
      if (mode != null) 'mode': mode.wireValue,
      if (queue != null) 'queueLength': queue.length,
      'currentIndex': ?currentIndex,
    });
    if (lastSnapshot != null) {
      final effectiveMode =
          mode ?? (enabled ? ShuffleMode.shuffle : ShuffleMode.off);
      emitPlayerSnapshot(
        lastSnapshot!.copyWith(
          shuffleMode: effectiveMode,
          queue: queue,
          currentIndex: currentIndex,
        ),
      );
    }
  }

  @override
  Future<void> playerSetFocusMode(bool enabled) async {
    _record('playerSetFocusMode', <String, dynamic>{'enabled': enabled});
    if (lastSnapshot != null) {
      emitPlayerSnapshot(lastSnapshot!.copyWith(focusMode: enabled));
    }
  }

  @override
  Future<void> playerApplyAudioSettings(AudioSettings settings) async {
    _record('playerApplyAudioSettings', settings.toMobileChannelJson());
  }

  @override
  Future<PlayerStateSnapshot?> playerGetSnapshot() async {
    _record('playerGetSnapshot');
    return lastSnapshot;
  }

  @override
  Future<void> playerSetSleepTimer({int? minutes, bool endOfTrack = false}) async {
    _record('playerSetSleepTimer', <String, dynamic>{
      'minutes': minutes,
      'endOfTrack': endOfTrack,
    });
  }

  @override
  Future<List<AudioOutputDevice>> getAudioOutputs() async {
    _record('getAudioOutputs');
    return AudioOutputDevice.sortedList(initialOutputs);
  }

  @override
  Future<bool> selectAudioOutput(String outputId) async {
    _record('selectAudioOutput', <String, dynamic>{'outputId': outputId});
    initialOutputs = AudioOutputDevice.sortedList(
      initialOutputs.map(
        (d) => AudioOutputDevice(
          id: d.id,
          name: d.name,
          kind: d.kind,
          active: d.id == outputId,
        ),
      ),
    );
    emitAudioOutputs(initialOutputs);
    return true;
  }

  @override
  Future<void> showSystemOutputSwitcher() async {
    _record('showSystemOutputSwitcher');
  }

  @override
  Future<MobileSignInResult> startGoogleSignIn({
    required bool darkTheme,
    required String lang,
    bool switchAccount = false,
  }) async {
    _record('startGoogleSignIn', <String, dynamic>{
      'darkTheme': darkTheme,
      'lang': lang,
      'switchAccount': switchAccount,
    });
    return signInResult;
  }

  String? lastUpdateCheckChannel;

  @override
  Future<UpdateState?> updateCheck({String? channel}) async {
    lastUpdateCheckChannel = channel;
    _record('updateCheck', channel != null ? <String, dynamic>{'channel': channel} : null);
    return updateState;
  }

  @override
  Future<void> updateStart() async {
    _record('updateStart');
  }

  @override
  Future<void> updateRetryConfirmation() async {
    _record('updateRetryConfirmation');
  }

  @override
  Future<void> updateDismiss() async {
    _record('updateDismiss');
    if (updateState.stage == UpdateStage.completed ||
        updateState.stage == UpdateStage.error ||
        updateState.stage == UpdateStage.cancelled) {
      updateState = const UpdateState();
      emitUpdateState(updateState);
    }
  }

  @override
  Future<UpdateState?> updateGetState() async {
    _record('updateGetState');
    return updateState;
  }
}

/// Hermetic test double for [DesktopWindowGateway].
class FakeDesktopWindowGateway implements DesktopWindowGateway {
  FakeDesktopWindowGateway({
    this.nativeHandle = 0,
    this.trayAvailable = true,
  });

  int nativeHandle;
  bool trayAvailable;
  bool maximized = false;
  bool miniMode = false;
  bool alwaysOnTop = false;
  bool trayEnabled = false;
  bool visible = true;
  bool forceQuitCalled = false;
  final List<String> calls = <String>[];

  @override
  VoidCallback? onCloseRequested;
  @override
  VoidCallback? onTrayOpen;
  @override
  VoidCallback? onTrayQuit;
  @override
  ValueChanged<bool>? onMaximizeChanged;

  void simulateCloseRequest() => onCloseRequested?.call();
  void simulateTrayOpen() => onTrayOpen?.call();
  void simulateTrayQuit() => onTrayQuit?.call();

  @override
  Future<int> getNativeHandle() async {
    calls.add('getNativeHandle');
    return nativeHandle;
  }

  @override
  Future<void> startDrag() async => calls.add('startDrag');

  @override
  Future<void> minimize() async => calls.add('minimize');

  @override
  Future<void> toggleMaximize() async {
    calls.add('toggleMaximize');
    maximized = !maximized;
    onMaximizeChanged?.call(maximized);
  }

  @override
  Future<bool> isMaximized() async {
    calls.add('isMaximized');
    return maximized;
  }

  @override
  Future<void> closeWindow() async {
    calls.add('closeWindow');
    visible = false;
  }

  @override
  Future<void> forceQuit() async {
    calls.add('forceQuit');
    forceQuitCalled = true;
    visible = false;
  }

  @override
  Future<void> setMiniMode({
    required bool enabled,
    required bool alwaysOnTop,
  }) async {
    calls.add('setMiniMode:$enabled:$alwaysOnTop');
    if (enabled && maximized) {
      maximized = false;
      onMaximizeChanged?.call(false);
    }
    miniMode = enabled;
    this.alwaysOnTop = enabled && alwaysOnTop;
  }

  @override
  Future<void> setAlwaysOnTop({required bool enabled}) async {
    calls.add('setAlwaysOnTop:$enabled');
    alwaysOnTop = enabled;
  }

  @override
  Future<void> showAndFocus() async {
    calls.add('showAndFocus');
    visible = true;
  }

  @override
  Future<bool> setTrayEnabled({
    required bool enabled,
    required String openLabel,
    required String quitLabel,
  }) async {
    calls.add('setTrayEnabled:$enabled');
    if (enabled && !trayAvailable) {
      trayEnabled = false;
      return false;
    }
    trayEnabled = enabled;
    return trayEnabled;
  }

  @override
  void dispose() {
    calls.add('dispose');
  }
}
