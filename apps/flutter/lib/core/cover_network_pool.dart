import 'dart:async';
import 'dart:collection';
import 'dart:io';

import 'package:flutter/foundation.dart';

/// Scheduling priority for remote cover artwork fetches so visible on-screen
/// imagery ALWAYS preempts offscreen shelf tails and background prefetching.
enum CoverFetchPriority {
  /// Currently visible above-the-fold artwork (Hero, visible cards, Now Playing).
  high,

  /// Mounted offscreen shelf tail items that will soon enter the viewport.
  normal,

  /// Speculative background disk/RAM prefetching for upcoming screens/queues.
  low,
}

class _QueuedCoverFetch {
  _QueuedCoverFetch({
    required this.url,
    required this.priority,
    required this.completer,
    this.httpClient,
  });

  final String url;
  CoverFetchPriority priority;
  final Completer<Uint8List> completer;
  final HttpClient? httpClient;
  bool started = false;
}

/// Priority-scheduled keep-alive HTTP pool with NAT-safe idle timeout,
/// DNS/TLS pre-warming, and automatic fresh-socket retry for cover artwork.
class SeaowCoverNetworkPool {
  SeaowCoverNetworkPool._();

  static const int maxEntryBytes = 8 * 1024 * 1024;
  static const Duration _firstAttemptTimeout = Duration(milliseconds: 4500);
  static const Duration _retryAttemptTimeout = Duration(seconds: 6);
  static const int _maxTotalConcurrent = 16;
  static const int _maxHighConcurrent = 14;
  static const int _maxNormalConcurrent = 6;
  static const int _maxLowConcurrent = 3;

  static HttpClient? _sharedClient;
  static final Map<String, _QueuedCoverFetch> _queuedByUrl =
      <String, _QueuedCoverFetch>{};
  static final Queue<_QueuedCoverFetch> _highQueue = Queue<_QueuedCoverFetch>();
  static final Queue<_QueuedCoverFetch> _normalQueue =
      Queue<_QueuedCoverFetch>();
  static final Queue<_QueuedCoverFetch> _lowQueue = Queue<_QueuedCoverFetch>();
  static int _activeHigh = 0;
  static int _activeNormal = 0;
  static int _activeLow = 0;
  static bool _connectionsWarmed = false;

  static void resetForTest() {
    _sharedClient?.close(force: true);
    _sharedClient = null;
    _queuedByUrl.clear();
    _highQueue.clear();
    _normalQueue.clear();
    _lowQueue.clear();
    _activeHigh = 0;
    _activeNormal = 0;
    _activeLow = 0;
    _connectionsWarmed = false;
  }

  static HttpClient _httpClient() {
    final existing = _sharedClient;
    if (existing != null) {
      return existing;
    }
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 4)
      ..idleTimeout = const Duration(seconds: 8)
      ..maxConnectionsPerHost = 16
      ..autoUncompress = false;
    _sharedClient = client;
    return client;
  }

  /// Pre-warms DNS and TLS keep-alive connections to primary cover CDNs
  /// (`lh3.googleusercontent.com`, `i.ytimg.com`) in the background on launch.
  static void warmConnections() {
    if (_connectionsWarmed) {
      return;
    }
    _connectionsWarmed = true;
    const hosts = <String>[
      'https://lh3.googleusercontent.com/',
      'https://i.ytimg.com/',
    ];
    for (final endpoint in hosts) {
      unawaited(() async {
        try {
          final uri = Uri.parse(endpoint);
          final client = _httpClient();
          final req = await client
              .headUrl(uri)
              .timeout(const Duration(seconds: 2));
          req.persistentConnection = true;
          final res = await req.close().timeout(const Duration(seconds: 2));
          await res.drain<List<int>>(<int>[]).timeout(
            const Duration(seconds: 2),
          );
        } catch (_) {
          // Best-effort connection warmup; never surface network errors.
        }
      }());
    }
  }

  /// Promotes an already-queued URL if a higher-priority consumer requests it.
  static void promoteIfQueued(String url, CoverFetchPriority priority) {
    final queued = _queuedByUrl[url];
    if (queued != null &&
        !queued.started &&
        priority.index < queued.priority.index) {
      _queueFor(queued.priority).remove(queued);
      queued.priority = priority;
      _queueFor(priority).addFirst(queued);
      _pumpQueue();
    }
  }

  /// Enqueues [url] onto the priority network lane and returns its bytes.
  static Future<Uint8List> fetch(
    String url, {
    required CoverFetchPriority priority,
    HttpClient? httpClient,
  }) {
    final completer = Completer<Uint8List>();
    final task = _QueuedCoverFetch(
      url: url,
      priority: priority,
      completer: completer,
      httpClient: httpClient,
    );
    _queuedByUrl[url] = task;
    _queueFor(priority).addLast(task);
    _pumpQueue();
    return completer.future;
  }

  static Queue<_QueuedCoverFetch> _queueFor(CoverFetchPriority priority) {
    return switch (priority) {
      CoverFetchPriority.high => _highQueue,
      CoverFetchPriority.normal => _normalQueue,
      CoverFetchPriority.low => _lowQueue,
    };
  }

  static int get _activeTotal => _activeHigh + _activeNormal + _activeLow;

  static void _pumpQueue() {
    while (_activeTotal < _maxTotalConcurrent) {
      _QueuedCoverFetch? next;
      if (_highQueue.isNotEmpty && _activeHigh < _maxHighConcurrent) {
        next = _highQueue.removeFirst();
        _activeHigh++;
      } else if (_highQueue.isEmpty &&
          _activeHigh < 8 &&
          _normalQueue.isNotEmpty &&
          _activeNormal < _maxNormalConcurrent) {
        next = _normalQueue.removeFirst();
        _activeNormal++;
      } else if (_highQueue.isEmpty &&
          _activeHigh == 0 &&
          _normalQueue.isEmpty &&
          _lowQueue.isNotEmpty &&
          _activeLow < _maxLowConcurrent) {
        next = _lowQueue.removeFirst();
        _activeLow++;
      } else {
        break;
      }
      final lane = next.priority;
      next.started = true;
      unawaited(_executeTask(next, lane));
    }
  }

  static Future<void> _executeTask(
    _QueuedCoverFetch task,
    CoverFetchPriority lane,
  ) async {
    try {
      final bytes = await _fetchWithStaleSocketRetry(
        Uri.parse(task.url),
        httpClient: task.httpClient,
      );
      if (!task.completer.isCompleted) {
        task.completer.complete(bytes);
      }
    } catch (error, stackTrace) {
      if (!task.completer.isCompleted) {
        task.completer.completeError(error, stackTrace);
      }
    } finally {
      if (identical(_queuedByUrl[task.url], task)) {
        _queuedByUrl.remove(task.url);
      }
      switch (lane) {
        case CoverFetchPriority.high:
          _activeHigh = (_activeHigh - 1).clamp(0, _maxTotalConcurrent);
        case CoverFetchPriority.normal:
          _activeNormal = (_activeNormal - 1).clamp(0, _maxTotalConcurrent);
        case CoverFetchPriority.low:
          _activeLow = (_activeLow - 1).clamp(0, _maxTotalConcurrent);
      }
      _pumpQueue();
    }
  }

  static Future<Uint8List> _fetchWithStaleSocketRetry(
    Uri uri, {
    HttpClient? httpClient,
  }) async {
    final client = httpClient ?? _httpClient();
    try {
      return await _fetchOnce(
        client,
        uri,
        persistentConnection: true,
        timeout: _firstAttemptTimeout,
      );
    } catch (firstError) {
      if (!_isRetryableNetworkError(firstError)) {
        rethrow;
      }
      // Recover immediately from half-open carrier NAT keep-alive sockets or
      // transient CDN blips by retrying once on a fresh non-persistent socket.
      return _fetchOnce(
        client,
        uri,
        persistentConnection: false,
        timeout: _retryAttemptTimeout,
      );
    }
  }

  static bool _isRetryableNetworkError(Object error) {
    if (error is TimeoutException ||
        error is SocketException ||
        error is HandshakeException) {
      return true;
    }
    if (error is HttpException) {
      final msg = error.message;
      if (msg.contains('Connection closed') ||
          msg.contains('HTTP 5') ||
          msg.contains('HTTP 429')) {
        return true;
      }
    }
    return false;
  }

  static Future<Uint8List> _fetchOnce(
    HttpClient client,
    Uri uri, {
    required bool persistentConnection,
    required Duration timeout,
  }) async {
    final request = await client.getUrl(uri).timeout(timeout);
    request.persistentConnection = persistentConnection;
    final response = await request.close().timeout(timeout);
    if (response.statusCode != HttpStatus.ok) {
      await response.drain<List<int>>(<int>[]).timeout(timeout);
      throw HttpException('Cover HTTP ${response.statusCode}', uri: uri);
    }
    final bytes = await consolidateHttpClientResponseBytes(
      response,
    ).timeout(timeout);
    if (bytes.isEmpty || bytes.length > maxEntryBytes) {
      throw StateError('Cover payload empty or oversized (${bytes.length} B)');
    }
    return bytes;
  }
}
