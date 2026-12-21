part of 'social_controller.dart';

/// Listen Together (`XXXX-XXXXX`) rooms and Last.fm scrobbling methods for
/// [SocialController].
extension SocialControllerTogetherLastFm on SocialController {
  // ---------------------------------------------------------------------------
  // Listen Together (XXXX-XXXXX)
  // ---------------------------------------------------------------------------

  Future<TogetherSessionState?> hostRoom({
    String? customCode,
    String? displayName,
  }) async {
    if (_isInactive) {
      return null;
    }
    _togetherBusy = true;
    _togetherError = null;
    _safeNotify();
    try {
      final rawCode = (customCode?.trim().isNotEmpty ?? false)
          ? customCode!.trim()
          : await _bridge.generateTogetherShortCode();
      if (_isInactive) {
        return null;
      }
      return await _enterTogetherRoom(
        rawCode: rawCode,
        role: TogetherRole.leader,
        displayName: displayName ?? localDeviceName,
      );
    } catch (error) {
      if (!_isInactive) {
        _togetherError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return null;
    } finally {
      _togetherBusy = false;
      _safeNotify();
    }
  }

  Future<TogetherSessionState?> joinRoom({
    required String rawCode,
    String? displayName,
  }) async {
    if (_isInactive) {
      return null;
    }
    _togetherBusy = true;
    _togetherError = null;
    _safeNotify();
    try {
      return await _enterTogetherRoom(
        rawCode: rawCode,
        role: TogetherRole.peer,
        displayName: displayName ?? localDeviceName,
      );
    } catch (error) {
      if (!_isInactive) {
        _togetherError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return null;
    } finally {
      _togetherBusy = false;
      _safeNotify();
    }
  }

  Future<TogetherSessionState?> _enterTogetherRoom({
    required String rawCode,
    required TogetherRole role,
    required String displayName,
  }) async {
    if (_isInactive) {
      return null;
    }
    final seq = ++_togetherSessionSeq;
    final derived = await _bridge.deriveTogetherShortCode(rawCode);
    if (_isInactive || seq != _togetherSessionSeq) {
      return null;
    }
    await _bridge.togetherWsStart(
      roomId: derived.roomId,
      roomKeyBase64url: derived.roomKeyBase64url,
      localSenderId: localDeviceId,
      role: role,
    );
    if (_isInactive || seq != _togetherSessionSeq) {
      if (!_bridge.isDisposed) {
        unawaited(_bridge.togetherWsStop().catchError((_) {}));
      }
      return null;
    }
    try {
      await _bridge.togetherWsSend(<String, dynamic>{
        't': 'hello',
        'name': displayName,
      });
    } catch (_) {
      if (!_bridge.isDisposed) {
        unawaited(_bridge.togetherWsStop().catchError((_) {}));
      }
      rethrow;
    }
    if (_isInactive || seq != _togetherSessionSeq) {
      if (!_bridge.isDisposed) {
        unawaited(_bridge.togetherWsStop().catchError((_) {}));
      }
      return null;
    }
    final session = TogetherSessionState(
      canonicalCode: derived.canonicalCode,
      roomId: derived.roomId,
      roomKeyBase64url: derived.roomKeyBase64url,
      relayServer: derived.relayServer,
      localSenderId: localDeviceId,
      role: role,
      connected: false,
    );
    _togetherSession = session;
    _togetherPollTimer?.cancel();
    _togetherPollTimer = Timer.periodic(togetherPollInterval, (_) {
      unawaited(pollTogetherEventsOnce());
    });
    return session;
  }

  Future<void> pollTogetherEventsOnce() async {
    if (_isInactive) {
      _togetherPollTimer?.cancel();
      _togetherPollTimer = null;
      return;
    }
    final session = _togetherSession;
    if (session == null || _togetherPollInFlight) {
      return;
    }
    _togetherPollInFlight = true;
    try {
      final events = await _bridge.togetherWsPollEvents();
      if (_isInactive || events.isEmpty) {
        return;
      }
      final latest = _togetherSession;
      if (latest == null) {
        return;
      }
      var current = latest;
      for (final ev in events) {
        final kind = ev['event']?.toString() ?? '';
        switch (kind) {
          case 'connected':
            current = current.copyWith(connected: true);
            break;
          case 'disconnected':
            current = current.copyWith(connected: false);
            break;
          case 'roomUnavailable':
            _togetherPollTimer?.cancel();
            _togetherPollTimer = null;
            _togetherSession = null;
            _togetherError = _stringsProvider().errorInvalidInviteCode;
            _safeNotify();
            return;
          case 'message':
            final rawMsg = ev['message'];
            if (rawMsg is Map) {
              final msg = Map<String, dynamic>.from(rawMsg);
              current = _applyTogetherMessage(current, msg);
              onTogetherMessage?.call(msg);
            }
            break;
        }
      }
      _togetherSession = current;
      _safeNotify();
    } catch (_) {
      // Transient polling errors do not terminate room.
    } finally {
      _togetherPollInFlight = false;
    }
  }

  TogetherSessionState _applyTogetherMessage(
    TogetherSessionState session,
    Map<String, dynamic> msg,
  ) {
    final sender = msg['from']?.toString() ?? '';
    final type = msg['t']?.toString() ?? '';
    if (sender.isEmpty || sender == localDeviceId) {
      return session;
    }
    final nextPeers = Map<String, String>.from(session.peers);
    if (type == 'hello' || type == 'here') {
      nextPeers[sender] = msg['name']?.toString() ?? sender;
    } else if (type == 'bye') {
      nextPeers.remove(sender);
    }
    return session.copyWith(peers: Map<String, String>.unmodifiable(nextPeers));
  }

  Future<void> broadcastTogetherTransport({
    required bool playing,
    required double positionSeconds,
  }) async {
    if (_isInactive || _togetherSession == null) {
      return;
    }
    await _bridge.togetherWsSend(<String, dynamic>{
      't': 'transport',
      'playing': playing,
      'position': positionSeconds,
    });
  }

  Future<void> broadcastTogetherSeek(double positionSeconds) async {
    if (_isInactive || _togetherSession == null) {
      return;
    }
    await _bridge.togetherWsSend(<String, dynamic>{
      't': 'seek',
      'position': positionSeconds,
    });
  }

  Future<void> leaveRoom() async {
    _togetherSessionSeq++;
    _togetherPollTimer?.cancel();
    _togetherPollTimer = null;
    if (_togetherSession != null) {
      if (!_bridge.isDisposed) {
        try {
          await _bridge.togetherWsSend(const <String, dynamic>{'t': 'bye'});
        } catch (_) {}
        try {
          await _bridge.togetherWsStop();
        } catch (_) {}
      }
      _togetherSession = null;
      _togetherError = null;
      _safeNotify();
    }
  }

  // ---------------------------------------------------------------------------
  // Last.fm
  // ---------------------------------------------------------------------------

  Future<void> refreshLastFmStatus() async {
    if (_isInactive) {
      return;
    }
    try {
      final status = await _bridge.lastFmStatus();
      if (_isInactive) {
        return;
      }
      _lastFmStatus = status;
      _safeNotify();
      await onLastFmStatusHydrated?.call(status);
    } catch (_) {
      // Best-effort status check.
    }
  }

  Future<bool> signInLastFm({
    required String username,
    required String password,
  }) async {
    if (_isInactive) {
      return false;
    }
    _lastFmBusy = true;
    _lastFmError = null;
    _safeNotify();
    try {
      final connectedUser = await _bridge.lastFmLogin(
        username: username.trim(),
        password: password,
      );
      if (_isInactive) {
        return false;
      }
      _lastFmStatus = LastFmStatus(
        connected: true,
        username: connectedUser,
        configured: true,
        pendingScrobbles: _lastFmStatus.pendingScrobbles,
      );
      await onLastFmAuthChanged?.call(true, connectedUser);
      return true;
    } catch (error) {
      if (!_isInactive) {
        _lastFmError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
          isLastFm: true,
        );
      }
      return false;
    } finally {
      _lastFmBusy = false;
      _safeNotify();
    }
  }

  Future<void> signOutLastFm() async {
    if (_isInactive) {
      return;
    }
    _lastFmBusy = true;
    _lastFmError = null;
    _safeNotify();
    try {
      await _bridge.lastFmLogout();
      if (!_isInactive) {
        _lastFmStatus = const LastFmStatus(connected: false, configured: true);
        await onLastFmAuthChanged?.call(false, null);
      }
    } catch (error) {
      if (!_isInactive) {
        _lastFmError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
          isLastFm: true,
        );
      }
    } finally {
      _lastFmBusy = false;
      _safeNotify();
    }
  }

  Future<void> updateNowPlaying(TrackItem track) async {
    if (_isInactive || !_lastFmStatus.connected || track.title.isEmpty) {
      return;
    }
    await _bridge
        .lastFmUpdateNowPlaying(
          LastFmTrackPayload(
            artist: track.artist,
            track: track.title,
            album: track.album,
            durationSecs: track.durationSeconds,
          ),
        )
        .catchError((_) {});
  }

  Future<void> scrobbleTrack(TrackItem track, int timestampSecs) async {
    if (_isInactive || !_lastFmStatus.connected || track.title.isEmpty) {
      return;
    }
    await _bridge
        .lastFmScrobble(
          track: LastFmTrackPayload(
            artist: track.artist,
            track: track.title,
            album: track.album,
            durationSecs: track.durationSeconds,
          ),
          timestampSecs: timestampSecs,
        )
        .catchError((_) {});
  }
}
