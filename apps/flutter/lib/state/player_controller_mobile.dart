part of 'player_controller.dart';

/// Mobile-specific playback controls (Focus, conditional Video Clip, local
/// audio output routing, sleep timer) and Desktop panel view flags.
extension PlayerControllerControls on PlayerController {
  void _handleMobileSnapshot(PlayerStateSnapshot incoming) {
    if (_isInactive) {
      return;
    }
    if (_mobileAwaitingClearConfirm) {
      if (incoming.queue.isEmpty) {
        _mobileAwaitingClearConfirm = false;
      }
      return;
    }
    final previousTrack = _state.currentTrack;
    final previousTrackId = previousTrack?.id;
    final nextTrack = incoming.currentTrack;
    final awaitingConfirmation =
        _dartInitiatedMobileTrackId != null &&
        nextTrack?.id != _dartInitiatedMobileTrackId;
    if (awaitingConfirmation &&
        (_mobileSwitchInFlight ||
            (nextTrack == null && _dartSupersededMobileEmpty) ||
            (nextTrack != null &&
                _dartSupersededMobileTrackIds.contains(nextTrack.id)))) {
      return;
    }
    final trackChanged = nextTrack?.id != previousTrackId;
    if (trackChanged ||
        incoming.currentIndex != _state.currentIndex ||
        incoming.queue.length != _state.queue.length) {
      _queueMutationEpoch++;
    }

    if (trackChanged) {
      _videoClipRequestSeq++;
      if (previousTrack != null &&
          _dartInitiatedMobileTrackId != nextTrack?.id) {
        unawaited(_recordTransitionForTrack(previousTrack, naturalEnd: true));
      }
      _dartInitiatedMobileTrackId = null;
      _dartSupersededMobileTrackIds.clear();
      _dartSupersededMobileEmpty = false;
    } else if (_dartInitiatedMobileTrackId != null &&
        nextTrack?.id == _dartInitiatedMobileTrackId) {
      _dartInitiatedMobileTrackId = null;
      _dartSupersededMobileTrackIds.clear();
      _dartSupersededMobileEmpty = false;
    }

    if (!trackChanged) {
      final delta = incoming.positionSeconds - _lastPolledPosition;
      if (incoming.playing && delta > 0.0 && delta <= 5.0) {
        _listenedSeconds += delta;
      }
      _lastPolledPosition = incoming.positionSeconds;
    }

    _state = _state.copyWith(
      queue: incoming.queue,
      currentIndex: incoming.currentIndex,
      playing: incoming.playing,
      buffering: incoming.buffering,
      positionSeconds: incoming.positionSeconds,
      durationSeconds: incoming.durationSeconds > 0
          ? incoming.durationSeconds
          : (nextTrack?.durationSeconds.toDouble() ?? 0.0),
      repeatMode: incoming.repeatMode,
      shuffleMode: incoming.shuffleMode,
      focusMode: _state.focusMode,
      localOutputs: incoming.localOutputs.isNotEmpty
          ? incoming.localOutputs
          : _state.localOutputs,
      activeOutputLabel: incoming.activeOutputLabel,
      activeOutputKind: incoming.activeOutputKind,
      activeRemoteDeviceId: incoming.activeRemoteDeviceId,
      playbackError: incoming.playbackError,
      clearPlaybackError: incoming.playbackError == null,
      hasVideoClip: trackChanged
          ? (nextTrack?.hasVideoClip ?? false)
          : _state.hasVideoClip,
      videoClipModeActive: trackChanged ? false : _state.videoClipModeActive,
      videoClipState: trackChanged
          ? const VideoClipState()
          : _state.videoClipState,
    );
    _safeNotify();

    if (trackChanged && nextTrack != null) {
      _beginTrackTelemetry(nextTrack, pingUrl: null);
      _lastPolledPosition = incoming.positionSeconds;
      unawaited(_loadLyricsForTrack(nextTrack));
      unawaited(_probeMobileVideoClip(nextTrack));
    } else if (!trackChanged && nextTrack != null) {
      unawaited(_checkTrackTelemetryThresholds());
    }
  }

  void _handleMobileOutputs(List<AudioOutputDevice> outputs) {
    if (_disposed) {
      return;
    }
    final sorted = AudioOutputDevice.sortedList(outputs);
    final active = sorted.where((d) => d.active).firstOrNull;
    _state = _state.copyWith(
      localOutputs: sorted,
      activeOutputLabel: active?.name,
      activeOutputKind: active?.kind.wireValue,
    );
    _safeNotify();
  }

  /// Mobile-only Focus toggle (strictly ignored on Desktop). Keeps screen awake
  /// on Android via native `FLAG_KEEP_SCREEN_ON` and surfaces active synced lyric.
  void setFocusMode(bool enabled) {
    if (_disposed || isDesktop) {
      return;
    }
    _state = _state.copyWith(focusMode: enabled);
    _safeNotify();
    if (_mobilePlatform != null && !_isInactive) {
      unawaited(_mobilePlatform.playerSetFocusMode(enabled));
    }
  }

  Future<void> _dispatchMobileQueueLoad({
    required List<TrackItem> tracks,
    required int startIndex,
    required TrackItem target,
    required bool autoPlay,
    String? supersededTrackId,
    ShuffleMode? shuffleMode,
  }) async {
    final platform = _mobilePlatform;
    if (platform == null || _isInactive) {
      return;
    }
    final switchSeq = ++_mobileSwitchSeq;
    _mobileAwaitingClearConfirm = false;
    _mobileSwitchInFlight = true;
    _dartInitiatedMobileTrackId = target.id;
    _dartSupersededMobileTrackIds.remove(target.id);
    if (supersededTrackId == null) {
      _dartSupersededMobileEmpty = true;
    } else if (supersededTrackId != target.id) {
      _dartSupersededMobileTrackIds.add(supersededTrackId);
    }
    try {
      await platform.playerLoadQueue(
        tracks: tracks,
        startIndex: startIndex,
        autoPlay: autoPlay,
        quality: _settingsProvider().audio.quality,
        shuffleMode: shuffleMode,
      );
    } finally {
      if (switchSeq == _mobileSwitchSeq) {
        _mobileSwitchInFlight = false;
      }
    }
    if (_isInactive || switchSeq != _mobileSwitchSeq) {
      return;
    }
    _beginTrackTelemetry(target, pingUrl: null);
    unawaited(_loadLyricsForTrack(target));
    unawaited(_probeMobileVideoClip(target));
  }

  /// Mobile-only `Titre | Clip` toggle (strictly unavailable on Desktop or when
  /// [PlayerStateSnapshot.hasVideoClip] is false).
  Future<void> setVideoClipMode(bool enabled) async {
    if (_isInactive || isDesktop) {
      return;
    }
    if (!enabled) {
      _videoClipRequestSeq++;
      _state = _state.copyWith(
        videoClipModeActive: false,
        videoClipState: const VideoClipState(),
      );
      _safeNotify();
      return;
    }
    final track = _state.currentTrack;
    if (track == null || !_state.hasVideoClip) {
      return;
    }
    final seq = ++_videoClipRequestSeq;
    _state = _state.copyWith(
      videoClipModeActive: true,
      videoClipState: VideoClipState(trackId: track.id, loading: true),
    );
    _safeNotify();
    try {
      final stream = await _bridge.resolveVideoStream(track.id);
      if (_isInactive ||
          seq != _videoClipRequestSeq ||
          _state.currentTrack?.id != track.id ||
          !_state.videoClipModeActive ||
          !_state.hasVideoClip) {
        return;
      }
      _state = _state.copyWith(
        videoClipState: VideoClipState(
          trackId: track.id,
          videoId: track.id,
          stream: stream,
          loading: false,
        ),
      );
      _safeNotify();
    } catch (error) {
      if (_isInactive ||
          seq != _videoClipRequestSeq ||
          _state.currentTrack?.id != track.id ||
          !_state.videoClipModeActive ||
          !_state.hasVideoClip) {
        return;
      }
      _state = _state.copyWith(
        videoClipModeActive: false,
        videoClipState: VideoClipState(
          trackId: track.id,
          loading: false,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        ),
      );
      _safeNotify();
    }
  }

  Future<void> _applyShuffleModeChange(ShuffleMode mode) async {
    final prevMode = _state.shuffleMode;
    List<TrackItem>? syncedQueue;
    int? syncedIndex;

    if (mode == ShuffleMode.shuffle &&
        prevMode != ShuffleMode.shuffle &&
        _state.queue.length > 1 &&
        _state.currentIndex >= 0 &&
        _state.currentIndex < _state.queue.length) {
      if (_unshuffledQueue.isEmpty) {
        _unshuffledQueue = List<TrackItem>.unmodifiable(_state.queue);
      }
      final shuffled = shuffleKeepingAnchorAtZero(
        _state.queue,
        anchorIndex: _state.currentIndex,
      );
      _queueMutationEpoch++;
      _state = _state.copyWith(
        queue: shuffled,
        currentIndex: 0,
        shuffleMode: mode,
      );
      syncedQueue = shuffled;
      syncedIndex = 0;
    } else if (mode == ShuffleMode.off &&
        prevMode != ShuffleMode.off &&
        _unshuffledQueue.isNotEmpty &&
        _state.queue.length > 1 &&
        _state.currentIndex >= 0 &&
        _state.currentIndex < _state.queue.length) {
      final restored = restoreUnshuffledOrder(
        unshuffled: _unshuffledQueue,
        currentQueue: _state.queue,
        currentIndex: _state.currentIndex,
      );
      _queueMutationEpoch++;
      _state = _state.copyWith(
        queue: restored.queue,
        currentIndex: restored.currentIndex,
        shuffleMode: mode,
      );
      syncedQueue = restored.queue;
      syncedIndex = restored.currentIndex;
    } else {
      _state = _state.copyWith(shuffleMode: mode);
    }
    _safeNotify();

    if (!isDesktop && _mobilePlatform != null) {
      await _mobilePlatform.playerSetShuffle(
        enabled: mode != ShuffleMode.off,
        mode: mode,
        queue: syncedQueue,
        currentIndex: syncedIndex,
      );
    }
    if (mode == ShuffleMode.smart) {
      await _rerankUpcomingQueue();
    }
  }

  /// Desktop Sanctuary 2-tab switch (`lyrics` or `queue` ONLY).
  void setDesktopTab(DesktopPlayerTab tab) {
    if (_disposed || _state.desktopTab == tab) {
      return;
    }
    _state = _state.copyWith(desktopTab: tab);
    _safeNotify();
  }

  void setRightDockOpen(bool open) {
    if (_disposed || _state.rightDockOpen == open) {
      return;
    }
    _state = _state.copyWith(rightDockOpen: open);
    _safeNotify();
  }

  void setExpandedSanctuary(bool expanded) {
    if (_disposed || _state.expandedSanctuary == expanded) {
      return;
    }
    _state = _state.copyWith(expandedSanctuary: expanded);
    _safeNotify();
  }

  Future<void> refreshAudioOutputs() async {
    if (_disposed || isDesktop || _mobilePlatform == null) {
      return;
    }
    final outputs = await _mobilePlatform.getAudioOutputs();
    _handleMobileOutputs(outputs);
  }

  Future<bool> selectAudioOutput(String outputId) async {
    if (_disposed || isDesktop || _mobilePlatform == null) {
      return false;
    }
    return _mobilePlatform.selectAudioOutput(outputId);
  }

  Future<void> showSystemOutputSwitcher() async {
    if (_disposed || isDesktop || _mobilePlatform == null) {
      return;
    }
    await _mobilePlatform.showSystemOutputSwitcher();
  }

  /// Mobile-only countdown sleep timer (no-op on Desktop).
  Future<void> setSleepTimerMinutes(int minutes) async {
    if (_isInactive || isDesktop || minutes <= 0) {
      return;
    }
    final seq = ++_sleepTimerSeq;
    _sleepCountdownTimer?.cancel();
    _sleepCountdownTimer = null;
    _state = _state.copyWith(
      sleepTimer: SleepTimerState(
        remainingSeconds: minutes * 60,
        endOfTrack: false,
      ),
    );
    _safeNotify();
    if (_mobilePlatform != null) {
      await _mobilePlatform.playerSetSleepTimer(
        minutes: minutes,
        endOfTrack: false,
      );
    }
    if (_isInactive || seq != _sleepTimerSeq) {
      return;
    }
    _sleepCountdownTimer?.cancel();
    _sleepCountdownTimer = Timer.periodic(const Duration(seconds: 1), (_) {
      if (_isInactive || seq != _sleepTimerSeq) {
        _sleepCountdownTimer?.cancel();
        _sleepCountdownTimer = null;
        return;
      }
      final current = _state.sleepTimer.remainingSeconds;
      if (current == null || current <= 1) {
        _sleepCountdownTimer?.cancel();
        _sleepCountdownTimer = null;
        _state = _state.copyWith(sleepTimer: const SleepTimerState());
        _safeNotify();
        unawaited(pause());
        return;
      }
      _state = _state.copyWith(
        sleepTimer: SleepTimerState(
          remainingSeconds: current - 1,
          endOfTrack: false,
        ),
      );
      _safeNotify();
    });
  }

  /// Mobile-only end-of-track sleep timer (no-op on Desktop).
  Future<void> setSleepTimerEndOfTrack() async {
    if (_disposed || isDesktop) {
      return;
    }
    _sleepTimerSeq++;
    _sleepCountdownTimer?.cancel();
    _sleepCountdownTimer = null;
    _state = _state.copyWith(
      sleepTimer: const SleepTimerState(endOfTrack: true),
    );
    _safeNotify();
    if (_mobilePlatform != null) {
      await _mobilePlatform.playerSetSleepTimer(minutes: null, endOfTrack: true);
    }
  }

  void cancelSleepTimer() {
    if (_disposed) {
      return;
    }
    _sleepTimerSeq++;
    _sleepCountdownTimer?.cancel();
    _sleepCountdownTimer = null;
    if (_state.sleepTimer.isActive) {
      _state = _state.copyWith(sleepTimer: const SleepTimerState());
      _safeNotify();
      if (!isDesktop && _mobilePlatform != null) {
        unawaited(
          _mobilePlatform.playerSetSleepTimer(minutes: null, endOfTrack: false),
        );
      }
    }
  }
}
