import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/platform_channels.dart';
import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../models/track.dart';
import 'player_helpers.dart';
import 'queue_shuffle.dart';

part 'player_controller_engine.dart';
part 'player_controller_mobile.dart';

/// Unified playback controller dispatching to native Media3 on Mobile and
/// Rust audio/media/Discord operations on Desktop.
class PlayerController extends ChangeNotifier {
  PlayerController({
    required this._bridge,
    required this._stringsProvider,
    required this._settingsProvider,
    required this.isDesktop,
    this._mobilePlatform,
    this.onNowPlayingChanged,
    this.onScrobbleReady,
    this.onVolumeChanged,
    this.desktopPollInterval = const Duration(milliseconds: 250),
  }) {
    if (!isDesktop && _mobilePlatform != null) {
      _mobilePlayerSub = _mobilePlatform.playerEvents.listen(
        _handleMobileSnapshot,
        onError: (Object _, StackTrace _) {},
      );
      _mobileOutputsSub = _mobilePlatform.audioOutputEvents.listen(
        _handleMobileOutputs,
        onError: (Object _, StackTrace _) {},
      );
    }
  }

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final AppSettings Function() _settingsProvider;
  final bool isDesktop;
  final MobilePlatformGateway? _mobilePlatform;
  final Duration desktopPollInterval;

  Future<void> Function(TrackItem track)? onNowPlayingChanged;
  Future<void> Function(TrackItem track, int startedAtUnix)? onScrobbleReady;
  Future<void> Function(int volume, bool muted)? onVolumeChanged;

  PlayerStateSnapshot _state = const PlayerStateSnapshot();
  List<TrackItem> _unshuffledQueue = const <TrackItem>[];
  StreamSubscription<PlayerStateSnapshot>? _mobilePlayerSub;
  StreamSubscription<List<AudioOutputDevice>>? _mobileOutputsSub;

  Timer? _desktopPollTimer;
  Timer? _sleepCountdownTimer;
  bool _pollInFlight = false;
  bool _loadingDesktopTrack = false;
  int _playbackEpoch = 0;
  int _handledEndForEpoch = -1;
  int _queueMutationEpoch = 0;
  int _sleepTimerSeq = 0;
  int _videoClipRequestSeq = 0;
  String? _dartInitiatedMobileTrackId;
  final Set<String> _dartSupersededMobileTrackIds = <String>{};
  bool _dartSupersededMobileEmpty = false;
  bool _mobileAwaitingClearConfirm = false;
  bool _mobileSwitchInFlight = false;
  int _mobileSwitchSeq = 0;
  bool _desktopAudioInitialized = false;

  String? _activePingUrl;
  bool _registeredPlayback = false;
  bool _scrobbledCurrentTrack = false;
  int _trackStartedAtUnix = 0;
  double _listenedSeconds = 0.0;
  double _lastPolledPosition = 0.0;
  int _consecutiveFastSkips = 0;
  final List<String> _recentTrackIds = <String>[];
  bool _shutdownLocked = false;
  bool _disposed = false;

  PlayerStateSnapshot get state => _state;
  TrackItem? get currentTrack => _state.currentTrack;
  int get consecutiveFastSkips => _consecutiveFastSkips;
  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Cancels and clears all periodic timers owned by [PlayerController].
  void stopPolling({bool lockShutdown = false}) {
    if (lockShutdown) {
      _shutdownLocked = true;
      unawaited(_mobilePlayerSub?.cancel());
      _mobilePlayerSub = null;
      unawaited(_mobileOutputsSub?.cancel());
      _mobileOutputsSub = null;
    }
    _playbackEpoch++;
    _loadingDesktopTrack = false;
    _desktopPollTimer?.cancel();
    _desktopPollTimer = null;
    _sleepTimerSeq++;
    _sleepCountdownTimer?.cancel();
    _sleepCountdownTimer = null;
  }

  /// Applies persisted Desktop volume and mute state into the player.
  void syncPersistedVolume({required int volume, required bool muted}) {
    if (_disposed) {
      return;
    }
    final clamped = volume.clamp(0, 100);
    _state = _state.copyWith(volume: clamped, muted: muted);
    _safeNotify();
    if (isDesktop && _desktopAudioInitialized && !_isInactive) {
      unawaited(
        _bridge
            .desktopAudioSetVolume(volume: clamped, muted: muted)
            .catchError((_) {}),
      );
    }
  }

  void _resetTelemetryCounters() {
    _activePingUrl = null;
    _registeredPlayback = false;
    _scrobbledCurrentTrack = false;
    _listenedSeconds = 0.0;
    _lastPolledPosition = 0.0;
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  /// Loads a queue of tracks starting at [startIndex] and optionally starts playback.
  /// When [shuffle] is `true` activates shuffle and randomizes all tracks; when
  /// `false` disables shuffle for sequential order; when `null` preserves the
  /// current [ShuffleMode] (keeping `tracks[startIndex]` active at index 0 and
  /// shuffling all remaining tracks when shuffle is already on).
  Future<void> loadQueue(
    List<TrackItem> tracks, {
    int startIndex = 0,
    bool autoPlay = true,
    bool? shuffle,
  }) async {
    if (_isInactive) {
      return;
    }
    if (tracks.isEmpty) {
      await clearQueue();
      return;
    }
    final clamped = startIndex.clamp(0, tracks.length - 1);
    final previous = _state.currentTrack;
    if (previous != null) {
      await _recordTransitionForTrack(previous, naturalEnd: false);
      if (_isInactive) {
        return;
      }
    }

    final previousMode = _state.shuffleMode;
    final effectiveMode = shuffle == true
        ? ShuffleMode.shuffle
        : shuffle == false
        ? ShuffleMode.off
        : previousMode;
    _unshuffledQueue = List<TrackItem>.unmodifiable(tracks);

    final List<TrackItem> effectiveQueue;
    final int effectiveIndex;
    if (effectiveMode == ShuffleMode.shuffle && tracks.length > 1) {
      effectiveQueue = shuffle == true
          ? shuffleAllTracks(tracks)
          : shuffleKeepingAnchorAtZero(tracks, anchorIndex: clamped);
      effectiveIndex = 0;
    } else {
      effectiveQueue = _unshuffledQueue;
      effectiveIndex = clamped;
    }

    final supersededTrackId = _state.currentTrack?.id ?? previous?.id;
    final target = effectiveQueue[effectiveIndex];
    _queueMutationEpoch++;
    _videoClipRequestSeq++;
    _resetTelemetryCounters();
    _state = _state.copyWith(
      queue: effectiveQueue,
      currentIndex: effectiveIndex,
      shuffleMode: effectiveMode,
      playing: autoPlay,
      buffering: autoPlay,
      positionSeconds: 0.0,
      durationSeconds: target.durationSeconds.toDouble(),
      hasVideoClip: !isDesktop && target.hasVideoClip,
      videoClipModeActive: false,
      videoClipState: const VideoClipState(),
      clearPlaybackError: true,
    );
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _dispatchMobileQueueLoad(
        tracks: effectiveQueue,
        startIndex: effectiveIndex,
        target: target,
        autoPlay: autoPlay,
        supersededTrackId: supersededTrackId,
        shuffleMode: effectiveMode,
      );
    } else if (isDesktop) {
      await _startDesktopTrack(target, autoPlay: autoPlay, useCrossfade: false);
    }
  }

  Future<void> play() async {
    if (_isInactive || !_state.hasTrack) {
      return;
    }
    _handledEndForEpoch = -1;
    _state = _state.copyWith(playing: true, clearPlaybackError: true);
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerPlay();
      return;
    } else if (isDesktop) {
      final epoch = _playbackEpoch;
      try {
        await _bridge.desktopAudioSetPlaying(true);
        if (_isInactive || epoch != _playbackEpoch) {
          return;
        }
        _ensureDesktopPolling();
        await _syncDesktopPresence();
      } catch (error) {
        if (!_isInactive && epoch == _playbackEpoch) {
          _handlePlaybackError(error);
        }
      }
    }
  }

  Future<void> pause() async {
    if (_isInactive) {
      return;
    }
    _state = _state.copyWith(playing: false);
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerPause();
      return;
    } else if (isDesktop) {
      try {
        await _bridge.desktopAudioSetPlaying(false);
        if (_isInactive) {
          return;
        }
        await _syncDesktopPresence();
      } catch (_) {
        // Pausing should never leave UI stuck in playing state.
      }
    }
  }

  Future<void> togglePlayPause() {
    return _state.playing ? pause() : play();
  }

  Future<void> seek(double positionSeconds) async {
    if (_isInactive || !_state.hasTrack) {
      return;
    }
    final maxDur = _state.durationSeconds;
    final clamped = maxDur > 0.0
        ? positionSeconds.clamp(0.0, maxDur)
        : positionSeconds.clamp(0.0, 864000.0);
    _handledEndForEpoch = -1;
    _state = _state.copyWith(positionSeconds: clamped);
    _lastPolledPosition = clamped;
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerSeek(clamped);
      return;
    } else if (isDesktop) {
      try {
        await _bridge.desktopAudioSeek(clamped);
        if (_isInactive) {
          return;
        }
        await _syncDesktopPresence();
      } catch (_) {
        // Seek failure is non-fatal.
      }
    }
  }

  /// Advances to the next track respecting repeat mode and crossfade settings.
  Future<void> skipNext({bool userInitiated = true}) async {
    if (_isInactive || _state.queue.isEmpty) {
      return;
    }
    final previous = _state.currentTrack;
    final naturalEnd = !userInitiated;

    if (naturalEnd && !isDesktop && _state.sleepTimer.endOfTrack) {
      cancelSleepTimer();
      await pause();
      return;
    }

    if (naturalEnd && _state.repeatMode == RepeatMode.one && previous != null) {
      await _recordTransitionForTrack(previous, naturalEnd: true);
      if (_isInactive || _state.queue.isEmpty) {
        return;
      }
      _handledEndForEpoch = -1;
      await seek(0.0);
      if (_isInactive || _state.queue.isEmpty) {
        return;
      }
      _beginTrackTelemetry(previous, pingUrl: _activePingUrl);
      await play();
      return;
    }

    if (previous != null) {
      await _recordTransitionForTrack(previous, naturalEnd: naturalEnd);
      if (_isInactive || _state.queue.isEmpty) {
        return;
      }
    }

    var nextIndex = _state.currentIndex + 1;
    List<TrackItem>? reshuffledQueue;
    if (nextIndex >= _state.queue.length) {
      if (_state.repeatMode == RepeatMode.all || userInitiated) {
        if (_state.shuffleMode == ShuffleMode.shuffle &&
            _state.queue.length > 1) {
          reshuffledQueue = shuffleAllTracks(
            _state.queue,
            avoidFirstId: previous?.id,
          );
        }
        nextIndex = 0;
      } else {
        await pause();
        return;
      }
    }

    final shouldCrossfade =
        isDesktop && _state.playing && _settingsProvider().audio.crossfade;
    await _switchToQueueIndex(
      nextIndex,
      autoPlay: true,
      useCrossfade: shouldCrossfade,
      updatedQueue: reshuffledQueue,
    );
  }

  /// Rewinds to `0:00` if past `3.5s` (recording a replay signal); otherwise
  /// navigates to the previous track in the queue.
  Future<void> skipPrevious() async {
    if (_isInactive || _state.queue.isEmpty) {
      return;
    }
    final current = _state.currentTrack;
    if (_state.positionSeconds > 3.5 && current != null) {
      await _recordTransitionForTrack(
        current,
        naturalEnd: false,
        isReplay: true,
      );
      if (_isInactive || _state.queue.isEmpty) {
        return;
      }
      _listenedSeconds = 0.0;
      _lastPolledPosition = 0.0;
      await seek(0.0);
      return;
    }

    if (current != null) {
      await _recordTransitionForTrack(current, naturalEnd: false);
      if (_isInactive || _state.queue.isEmpty) {
        return;
      }
    }
    final prevIndex = _state.currentIndex <= 0
        ? _state.queue.length - 1
        : _state.currentIndex - 1;
    await _switchToQueueIndex(prevIndex, autoPlay: true, useCrossfade: false);
  }

  Future<void> jumpToIndex(int index) async {
    if (_isInactive || index < 0 || index >= _state.queue.length) {
      return;
    }
    final previous = _state.currentTrack;
    if (previous != null && index != _state.currentIndex) {
      await _recordTransitionForTrack(previous, naturalEnd: false);
      if (_isInactive || index < 0 || index >= _state.queue.length) {
        return;
      }
    }
    await _switchToQueueIndex(index, autoPlay: true, useCrossfade: false);
  }

  Future<void> _switchToQueueIndex(
    int index, {
    required bool autoPlay,
    required bool useCrossfade,
    List<TrackItem>? updatedQueue,
  }) async {
    final activeQueue = updatedQueue ?? _state.queue;
    if (_isInactive || index < 0 || index >= activeQueue.length) {
      return;
    }
    final supersededTrackId = _state.currentTrack?.id;
    final target = activeQueue[index];
    _queueMutationEpoch++;
    _videoClipRequestSeq++;
    _resetTelemetryCounters();
    _state = _state.copyWith(
      queue: activeQueue,
      currentIndex: index,
      playing: autoPlay,
      buffering: autoPlay,
      positionSeconds: 0.0,
      durationSeconds: target.durationSeconds.toDouble(),
      hasVideoClip: !isDesktop && target.hasVideoClip,
      videoClipModeActive: false,
      videoClipState: const VideoClipState(),
      clearPlaybackError: true,
    );
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _dispatchMobileQueueLoad(
        tracks: activeQueue,
        startIndex: index,
        target: target,
        autoPlay: autoPlay,
        supersededTrackId: supersededTrackId,
      );
    } else if (isDesktop) {
      await _startDesktopTrack(
        target,
        autoPlay: autoPlay,
        useCrossfade: useCrossfade,
      );
    }
  }

  void playNext(TrackItem track) {
    if (_disposed) {
      return;
    }
    _queueMutationEpoch++;
    final updated = insertPlayNext(_state.queue, _state.currentIndex, track);
    final nextIndex = _state.currentIndex < 0 ? 0 : _state.currentIndex;
    _state = _state.copyWith(queue: updated, currentIndex: nextIndex);
    _safeNotify();
  }

  void addToQueue(TrackItem track) {
    if (_disposed) {
      return;
    }
    _queueMutationEpoch++;
    final updated = appendToQueue(_state.queue, track);
    final nextIndex = _state.currentIndex < 0 ? 0 : _state.currentIndex;
    _state = _state.copyWith(queue: updated, currentIndex: nextIndex);
    _safeNotify();
  }

  void removeFromQueue(int index) {
    if (_disposed) {
      return;
    }
    _queueMutationEpoch++;
    final updated = removeQueueItem(_state.queue, _state.currentIndex, index);
    _state = _state.copyWith(
      queue: updated.queue,
      currentIndex: updated.currentIndex,
    );
    _safeNotify();
  }

  void reorderQueue(int oldIndex, int newIndex) {
    if (_disposed) {
      return;
    }
    _queueMutationEpoch++;
    final updated = moveQueueItem(
      _state.queue,
      _state.currentIndex,
      oldIndex,
      newIndex,
    );
    _state = _state.copyWith(
      queue: updated.queue,
      currentIndex: updated.currentIndex,
    );
    _safeNotify();
  }

  Future<void> clearQueue() async {
    if (_disposed) {
      return;
    }
    _desktopPollTimer?.cancel();
    _desktopPollTimer = null;
    _playbackEpoch++;
    _queueMutationEpoch++;
    _videoClipRequestSeq++;
    _mobileSwitchSeq++;
    _mobileSwitchInFlight = false;
    _dartInitiatedMobileTrackId = null;
    _dartSupersededMobileTrackIds.clear();
    _dartSupersededMobileEmpty = false;
    _loadingDesktopTrack = false;
    _handledEndForEpoch = -1;
    _unshuffledQueue = const <TrackItem>[];
    _resetTelemetryCounters();
    final hadFocus = _state.focusMode;
    _state = _state.copyWith(
      queue: const <TrackItem>[],
      currentIndex: -1,
      playing: false,
      buffering: false,
      positionSeconds: 0.0,
      durationSeconds: 0.0,
      focusMode: false,
      hasVideoClip: false,
      videoClipModeActive: false,
      videoClipState: const VideoClipState(),
      lyrics: const LyricsState(),
      clearPlaybackError: true,
    );
    _safeNotify();
    if (isDesktop && !_shutdownLocked && !_bridge.isDisposed) {
      try {
        await _bridge.desktopAudioStop();
        if (_isInactive) {
          return;
        }
        await _bridge.desktopMediaStop();
        if (_isInactive) {
          return;
        }
        await _bridge.desktopDiscordDisconnect();
      } catch (_) {
        // Ignore teardown failures on headless/stubbed runtimes.
      }
    } else if (!isDesktop && _mobilePlatform != null && !_isInactive) {
      _mobileAwaitingClearConfirm = true;
      try {
        if (hadFocus) {
          await _mobilePlatform.playerSetFocusMode(false);
        }
        await _mobilePlatform.playerLoadQueue(
          tracks: const <TrackItem>[],
          startIndex: 0,
          autoPlay: false,
          quality: _settingsProvider().audio.quality,
        );
      } catch (_) {
        // Ignore teardown failures on headless/stubbed mobile gateways.
      }
    }
  }

  Future<void> cycleRepeatMode() => setRepeatMode(_state.repeatMode.next);

  Future<void> setRepeatMode(RepeatMode mode) async {
    if (_disposed) {
      return;
    }
    _state = _state.copyWith(repeatMode: mode);
    _safeNotify();
    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerSetRepeat(mode);
    }
  }

  Future<void> setShuffleMode(ShuffleMode mode) async {
    if (_disposed) {
      return;
    }
    await _applyShuffleModeChange(mode);
  }

  Future<void> toggleShuffle() {
    final next = _state.shuffleMode == ShuffleMode.off
        ? ShuffleMode.shuffle
        : ShuffleMode.off;
    return setShuffleMode(next);
  }

  Future<void> setVolume(int volume) async {
    if (_isInactive) {
      return;
    }
    final clamped = volume.clamp(0, 100);
    final nextMuted = clamped == 0;
    _state = _state.copyWith(volume: clamped, muted: nextMuted);
    _safeNotify();
    if (isDesktop) {
      try {
        await onVolumeChanged?.call(clamped, nextMuted);
      } catch (_) {}
      if (_isInactive) {
        return;
      }
      try {
        await _bridge.desktopAudioSetVolume(volume: clamped, muted: nextMuted);
      } catch (_) {
        // Ignore when audio backend is uninitialized.
      }
    }
  }

  Future<void> toggleMute() async {
    if (_isInactive) {
      return;
    }
    final nextMuted = !_state.muted;
    _state = _state.copyWith(muted: nextMuted);
    _safeNotify();
    if (isDesktop) {
      try {
        await onVolumeChanged?.call(_state.volume, nextMuted);
      } catch (_) {}
      if (_isInactive) {
        return;
      }
      try {
        await _bridge.desktopAudioSetVolume(
          volume: _state.volume,
          muted: nextMuted,
        );
      } catch (_) {
        // Ignore when audio backend is uninitialized.
      }
    }
  }

  Future<void> applyAudioSettings(AudioSettings audio) async {
    if (_isInactive) {
      return;
    }
    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerApplyAudioSettings(audio);
      return;
    } else if (isDesktop) {
      try {
        await _bridge.desktopAudioApplySettings(audio);
      } catch (_) {
        // Non-fatal if Desktop audio backend is not yet initialized.
      }
    }
  }

  Future<void> stopAndClear() async {
    cancelSleepTimer();
    _consecutiveFastSkips = 0;
    _recentTrackIds.clear();
    await clearQueue();
  }

  @override
  void dispose() {
    _disposed = true;
    stopPolling(lockShutdown: true);
    unawaited(_mobilePlayerSub?.cancel());
    unawaited(_mobileOutputsSub?.cancel());
    super.dispose();
  }
}
