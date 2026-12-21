part of 'player_controller.dart';

/// Desktop audio resolution, 250ms live polling ticker, OS media command
/// handling, listening telemetry (8s ping, scrobble, fast-skip pivot), and
/// lyrics/clip background probes.
extension PlayerControllerEngine on PlayerController {
  /// Polls Desktop audio state and OS media transport commands (SMTC/MPRIS2).
  Future<void> pollDesktopOnce() => _pollDesktopTick();

  Future<void> _startDesktopTrack(
    TrackItem track, {
    required bool autoPlay,
    required bool useCrossfade,
  }) async {
    if (_isInactive) {
      return;
    }
    final epoch = ++_playbackEpoch;
    _loadingDesktopTrack = true;
    _handledEndForEpoch = -1;
    _resetTelemetryCounters();
    final audio = _settingsProvider().audio;

    try {
      if (!_desktopAudioInitialized) {
        await _bridge.desktopAudioInit(audio: audio);
        if (_isInactive || epoch != _playbackEpoch) {
          return;
        }
        _desktopAudioInitialized = true;
        await _bridge
            .desktopAudioSetVolume(volume: _state.volume, muted: _state.muted)
            .catchError((_) {});
        if (_isInactive || epoch != _playbackEpoch) {
          return;
        }
      }
      final resolved = await _resolveWithSingleRetry(
        track.id,
        audio.quality,
        epoch: epoch,
      );
      if (_isInactive || epoch != _playbackEpoch) {
        return;
      }

      final durationSecs = track.durationSeconds.toDouble();
      if (useCrossfade) {
        await _bridge.desktopAudioCrossfadeTo(
          source: resolved,
          durationSecs: durationSecs,
          crossfadeSeconds: audio.crossfadeSeconds,
        );
      } else {
        await _bridge.desktopAudioLoadResolved(
          source: resolved,
          durationSecs: durationSecs,
          autoPlay: autoPlay,
        );
      }
      if (_isInactive || epoch != _playbackEpoch) {
        return;
      }

      _state = _state.copyWith(
        playing: autoPlay,
        buffering: false,
        positionSeconds: 0.0,
        durationSeconds: durationSecs,
        clearPlaybackError: true,
      );
      _beginTrackTelemetry(track, pingUrl: resolved.pingUrl);
      _safeNotify();

      _ensureDesktopPolling();
      unawaited(_loadLyricsForTrack(track));
      await _syncDesktopPresence();
    } catch (error) {
      if (!_isInactive && epoch == _playbackEpoch) {
        _handlePlaybackError(error);
      }
    } finally {
      if (epoch == _playbackEpoch) {
        _loadingDesktopTrack = false;
      }
    }
  }

  Future<ResolvedAudioStream> _resolveWithSingleRetry(
    String trackId,
    StreamQuality quality, {
    required int epoch,
  }) async {
    try {
      return await _bridge.resolveAudioStream(trackId, quality: quality);
    } catch (_) {
      if (_isInactive || epoch != _playbackEpoch) {
        rethrow;
      }
      await _bridge.notePlaybackFailure(trackId).catchError((_) {});
      if (_isInactive || epoch != _playbackEpoch) {
        throw StateError('Playback interrupted');
      }
      return _bridge.resolveAudioStream(trackId, quality: quality);
    }
  }

  void _ensureDesktopPolling() {
    if (_isInactive || !isDesktop || (_desktopPollTimer?.isActive ?? false)) {
      return;
    }
    _desktopPollTimer = Timer.periodic(desktopPollInterval, (_) {
      unawaited(_pollDesktopTick());
    });
  }

  Future<void> _pollDesktopTick() async {
    if (_isInactive) {
      _desktopPollTimer?.cancel();
      _desktopPollTimer = null;
      return;
    }
    if (!isDesktop || _pollInFlight || _loadingDesktopTrack) {
      return;
    }
    final pollEpoch = _playbackEpoch;
    _pollInFlight = true;
    try {
      final poll = await _bridge.desktopAudioPollState();
      if (_isInactive || _loadingDesktopTrack || pollEpoch != _playbackEpoch) {
        return;
      }

      final delta = poll.positionSeconds - _lastPolledPosition;
      if (poll.playing && delta > 0.0 && delta <= 5.0) {
        _listenedSeconds += delta;
      }
      _lastPolledPosition = poll.positionSeconds;

      final nextDuration = poll.durationSeconds > 0.0
          ? poll.durationSeconds
          : _state.durationSeconds;

      _state = _state.copyWith(
        playing: poll.playing,
        buffering: poll.buffering,
        positionSeconds: poll.positionSeconds,
        durationSeconds: nextDuration,
        volume: poll.volume,
        muted: poll.muted,
        playbackError: poll.playbackError,
        clearPlaybackError: poll.playbackError == null,
      );
      _safeNotify();

      await _checkTrackTelemetryThresholds();
      if (_isInactive || _loadingDesktopTrack || pollEpoch != _playbackEpoch) {
        return;
      }

      if (poll.ended && _state.hasTrack && _handledEndForEpoch != pollEpoch) {
        _handledEndForEpoch = pollEpoch;
        await skipNext(userInitiated: false);
      }

      if (_isInactive) {
        return;
      }
      final mediaCommands = await _bridge
          .desktopMediaPollCommands()
          .catchError((_) => const <Map<String, dynamic>>[]);
      for (final cmd in mediaCommands) {
        if (_isInactive) {
          break;
        }
        await _handleDesktopMediaCommand(cmd);
      }
    } catch (_) {
      // Transient polling errors do not kill the poll loop.
    } finally {
      _pollInFlight = false;
    }
  }

  Future<void> _handleDesktopMediaCommand(Map<String, dynamic> cmd) async {
    final name = (cmd['command'] ?? cmd['type'] ?? '').toString().toLowerCase();
    switch (name) {
      case 'play':
        await play();
        break;
      case 'pause':
        await pause();
        break;
      case 'toggle':
        await togglePlayPause();
        break;
      case 'next':
        await skipNext(userInitiated: true);
        break;
      case 'previous':
      case 'prev':
        await skipPrevious();
        break;
      case 'stop':
        await pause();
        break;
      case 'seek':
        final rawPos = cmd['positionSecs'] ?? cmd['positionSeconds'];
        if (rawPos is num && rawPos.isFinite) {
          await seek(rawPos.toDouble());
        }
        break;
    }
  }

  void _beginTrackTelemetry(TrackItem track, {required String? pingUrl}) {
    _activePingUrl = pingUrl;
    _registeredPlayback = false;
    _scrobbledCurrentTrack = false;
    _trackStartedAtUnix = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    _listenedSeconds = 0.0;
    _lastPolledPosition = 0.0;
    _recentTrackIds.remove(track.id);
    _recentTrackIds.insert(0, track.id);
    if (_recentTrackIds.length > 20) {
      _recentTrackIds.removeRange(20, _recentTrackIds.length);
    }
    unawaited(onNowPlayingChanged?.call(track));
  }

  Future<void> _checkTrackTelemetryThresholds() async {
    final track = _state.currentTrack;
    if (track == null || _isInactive) {
      return;
    }
    if (!_registeredPlayback &&
        _listenedSeconds >= 8.0 &&
        _activePingUrl != null &&
        _activePingUrl!.isNotEmpty) {
      _registeredPlayback = true;
      await _bridge.registerPlayback(_activePingUrl!).catchError((_) {});
      if (_isInactive) {
        return;
      }
    }
    if (!_scrobbledCurrentTrack &&
        shouldScrobbleTrack(
          listenedSeconds: _listenedSeconds,
          durationSeconds: _state.durationSeconds,
        )) {
      _scrobbledCurrentTrack = true;
      await onScrobbleReady?.call(track, _trackStartedAtUnix);
    }
  }

  Future<void> _recordTransitionForTrack(
    TrackItem track, {
    required bool naturalEnd,
    bool isReplay = false,
  }) async {
    if (_isInactive) {
      return;
    }
    final effectiveListened = _listenedSeconds > 0.0
        ? _listenedSeconds
        : _state.positionSeconds;
    final kind = classifyTrackTransition(
      listenedSeconds: effectiveListened,
      durationSeconds: _state.durationSeconds > 0.0
          ? _state.durationSeconds
          : track.durationSeconds.toDouble(),
      naturalEnd: naturalEnd,
      isReplay: isReplay,
    );
    if (kind == null) {
      return;
    }

    if (kind == ListeningSignalKind.fastSkip) {
      _consecutiveFastSkips++;
    } else if (kind == ListeningSignalKind.completed ||
        kind == ListeningSignalKind.lateSkip) {
      _consecutiveFastSkips = 0;
    }

    await _bridge
        .tasteRecordSignal(
          ListeningSignalPayload(
            kind: kind,
            track: track,
            hourOfDay: DateTime.now().hour,
            listenedSecs: effectiveListened.round(),
            timestampSecs: DateTime.now().millisecondsSinceEpoch ~/ 1000,
          ),
        )
        .catchError((_) {});
    if (_isInactive) {
      return;
    }

    if (_consecutiveFastSkips >= 2 || _state.shuffleMode == ShuffleMode.smart) {
      await _rerankUpcomingQueue();
    }
  }

  Future<void> _rerankUpcomingQueue() async {
    if (_isInactive || _state.currentIndex < 0) {
      return;
    }
    final startIndex = _state.currentIndex;
    final split = startIndex + 1;
    if (split >= _state.queue.length - 1) {
      return;
    }
    final queueEpoch = _queueMutationEpoch;
    final head = _state.queue.sublist(0, split);
    final upcoming = _state.queue.sublist(split);
    final buckets = <String, List<TrackItem>>{};
    for (final item in upcoming) {
      if (item.id.isNotEmpty) {
        buckets.putIfAbsent(item.id, () => <TrackItem>[]).add(item);
      }
    }
    try {
      final ranked = await _bridge.tasteRankQueue(
        candidates: upcoming,
        currentTrackId: _state.currentTrack?.id,
        recentIds: _recentTrackIds,
        hourOfDay: DateTime.now().hour,
      );
      if (_disposed ||
          ranked.isEmpty ||
          queueEpoch != _queueMutationEpoch ||
          _state.currentIndex != startIndex ||
          _state.currentIndex + 1 != split) {
        return;
      }
      final preserved = ranked
          .map((TrackItem candidate) {
            final bucket = buckets[candidate.id];
            if (bucket != null && bucket.isNotEmpty) {
              return bucket.removeAt(0);
            }
            return candidate;
          })
          .toList(growable: false);
      _state = _state.copyWith(
        queue: List<TrackItem>.unmodifiable(<TrackItem>[...head, ...preserved]),
      );
      _safeNotify();
    } catch (_) {
      // Queue reranking is best-effort.
    }
  }

  Future<void> _loadLyricsForTrack(TrackItem track) async {
    if (_isInactive || track.id.isEmpty) {
      return;
    }
    _state = _state.copyWith(
      lyrics: LyricsState(trackId: track.id, loading: true),
    );
    _safeNotify();
    try {
      final data = await _bridge.lyrics(
        id: track.id,
        title: track.title,
        artist: track.artist,
        album: track.album,
        durationSecs: track.durationSeconds,
      );
      if (_isInactive || _state.currentTrack?.id != track.id) {
        return;
      }
      _state = _state.copyWith(
        lyrics: LyricsState(trackId: track.id, data: data, loading: false),
      );
    } catch (_) {
      if (_isInactive || _state.currentTrack?.id != track.id) {
        return;
      }
      _state = _state.copyWith(
        lyrics: LyricsState(trackId: track.id, loading: false),
      );
    } finally {
      _safeNotify();
    }
  }

  Future<void> _probeMobileVideoClip(TrackItem track) async {
    if (_isInactive || isDesktop || track.id.isEmpty) {
      return;
    }
    try {
      final available = await _bridge.hasVideoClip(track.id);
      if (_isInactive || _state.currentTrack?.id != track.id) {
        return;
      }
      if (!available) {
        _videoClipRequestSeq++;
      }
      if (_state.hasVideoClip != available ||
          (!available && _state.videoClipModeActive)) {
        _state = _state.copyWith(
          hasVideoClip: available,
          videoClipModeActive: available ? _state.videoClipModeActive : false,
          videoClipState: available
              ? _state.videoClipState
              : const VideoClipState(),
        );
        _safeNotify();
      }
    } catch (_) {
      // Leave seed flag untouched on probe error.
    }
  }

  Future<void> _syncDesktopPresence() async {
    if (_isInactive || !isDesktop) {
      return;
    }
    final track = _state.currentTrack;
    if (track == null) {
      return;
    }
    final settings = _settingsProvider();
    await _bridge
        .desktopMediaPublish(
          title: track.title,
          artist: track.artist,
          album: track.album,
          coverUrl: track.cover,
          positionSecs: _state.positionSeconds,
          durationSecs: _state.durationSeconds,
          playing: _state.playing,
        )
        .catchError((_) {});
    if (_isInactive) {
      return;
    }

    if (settings.discordPresence) {
      await _bridge
          .desktopDiscordSync(
            enabled: true,
            card: settings.discordCard,
            trackId: track.id,
            title: track.title,
            artist: track.artist,
            album: track.album,
            coverUrl: track.cover,
            positionSecs: _state.positionSeconds,
            durationSecs: _state.durationSeconds,
            paused: !_state.playing,
          )
          .catchError((_) {});
    }
  }

  void _handlePlaybackError(Object error) {
    _state = _state.copyWith(
      playing: false,
      buffering: false,
      playbackError: ProtocolConstants.mapErrorToConsumerMessage(
        error,
        _stringsProvider(),
      ),
    );
    _safeNotify();
  }
}
