part of 'library_controller.dart';

/// Offline download management and strict 2-step purge operations for
/// [LibraryController], isolated by [_sessionEpoch] across sign-outs.
extension LibraryControllerOffline on LibraryController {
  Future<bool> downloadTrack(TrackItem track) async {
    if (_isInactive || track.id.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    _downloadingIds.add(track.id);
    _safeNotify();
    try {
      await _bridge.downloadTrack(track, quality: _qualityProvider());
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      final snapshot = await _bridge.offlineSnapshot();
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      _offlineMutationSeq++;
      _offlineSnapshot = snapshot;
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return false;
    } finally {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _downloadingIds.remove(track.id);
        _safeNotify();
      }
    }
  }

  Future<bool> downloadCollection({
    required String kind,
    required String id,
  }) async {
    if (_isInactive || id.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    _downloadingIds.add(id);
    _safeNotify();
    try {
      final snapshot = await _bridge.downloadCollection(
        kind: kind,
        id: id,
        quality: _qualityProvider(),
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      _offlineMutationSeq++;
      _offlineSnapshot = snapshot;
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return false;
    } finally {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _downloadingIds.remove(id);
        _safeNotify();
      }
    }
  }

  Future<bool> removeOfflineTrack(String id) async {
    if (_isInactive || id.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.removeOfflineTrack(id);
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      final snapshot = await _bridge.offlineSnapshot();
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      _offlineMutationSeq++;
      _offlineSnapshot = snapshot;
      _safeNotify();
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  Future<bool> removeOfflineCollection(String id) async {
    if (_isInactive || id.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.removeOfflineCollection(id);
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      final snapshot = await _bridge.offlineSnapshot();
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      _offlineMutationSeq++;
      _offlineSnapshot = snapshot;
      _safeNotify();
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  /// Step 1 of 2-step offline purge: arms confirmation UI without purging.
  void requestPurgeDownloads() {
    if (_disposed) {
      return;
    }
    _confirmPurgePending = true;
    _safeNotify();
  }

  /// Cancels an armed 2-step offline purge without modifying downloads.
  void cancelPurgeDownloads() {
    if (_confirmPurgePending) {
      _confirmPurgePending = false;
      _safeNotify();
    }
  }

  /// Step 2 of 2-step offline purge: executes `purge_offline` ONLY when armed.
  Future<bool> confirmPurgeDownloads() async {
    if (_isInactive || !_confirmPurgePending) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    _confirmPurgePending = false;
    _safeNotify();
    try {
      await _bridge.purgeOffline();
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      _offlineMutationSeq++;
      _offlineSnapshot = const OfflineSnapshot();
      _safeNotify();
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }
}
