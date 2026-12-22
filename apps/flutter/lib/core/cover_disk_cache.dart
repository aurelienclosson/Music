import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';

/// Persistent on-disk LRU cache and keep-alive HTTP client for remote HTTPS
/// cover artwork so cold launches render covers from local flash in ~1-2 ms
/// instead of re-downloading dozens of images over the network.
class SeaowCoverDiskCache {
  SeaowCoverDiskCache._();

  static const int maxEntryBytes = 8 * 1024 * 1024; // 8 MiB single image cap
  static const int maxTotalBytes = 64 * 1024 * 1024; // 64 MiB disk budget
  static const int maxFileCount = 600;
  static const int _evictEveryNWrites = 48;

  static Directory? _cacheDir;
  static HttpClient? _sharedClient;
  static final Map<String, Future<Uint8List>> _inFlight =
      <String, Future<Uint8List>>{};
  static int _writesSinceEvict = 0;
  static bool _evictionInFlight = false;

  static bool get isConfigured => _cacheDir != null;
  static Directory? get cacheDirectory => _cacheDir;

  /// Configures the on-disk cache directory (e.g. `<cacheDir>/seaow_covers`).
  static void configure(String directoryPath) {
    final trimmed = directoryPath.trim();
    if (trimmed.isEmpty) {
      return;
    }
    try {
      final dir = Directory(trimmed);
      if (!dir.existsSync()) {
        dir.createSync(recursive: true);
      }
      _cacheDir = dir;
    } catch (_) {
      // Leave unconfigured if filesystem refuses directory creation.
    }
  }

  /// Clears static cache configuration (used by hermetic unit tests).
  static void resetForTest() {
    _cacheDir = null;
    _inFlight.clear();
    _writesSinceEvict = 0;
    _evictionInFlight = false;
  }

  static HttpClient _httpClient() {
    final existing = _sharedClient;
    if (existing != null) {
      return existing;
    }
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 8)
      ..idleTimeout = const Duration(seconds: 15)
      ..maxConnectionsPerHost = 8
      ..autoUncompress = false;
    _sharedClient = client;
    return client;
  }

  /// Deterministic 64-bit dual FNV-1a hex key safe for all filesystems.
  static String keyForUrl(String url) {
    var h1 = 0x811c9dc5;
    var h2 = 0x9e3779b9;
    final units = url.codeUnits;
    for (var i = 0; i < units.length; i++) {
      final c = units[i];
      h1 ^= c;
      h1 = (h1 * 0x01000193) & 0xffffffff;
      h2 ^= c ^ (i & 0xff);
      h2 = (h2 * 0x01000193) & 0xffffffff;
    }
    return '${h1.toRadixString(16).padLeft(8, '0')}'
        '${h2.toRadixString(16).padLeft(8, '0')}';
  }

  /// Returns the expected cache file path for [url], or `null` if unconfigured.
  static File? fileForUrl(String url) {
    final dir = _cacheDir;
    if (dir == null) {
      return null;
    }
    return File('${dir.path}${Platform.pathSeparator}${keyForUrl(url)}.img');
  }

  /// Deletes any cached file for [url] (e.g. if codec decoding fails).
  static void invalidateUrl(String url) {
    final file = fileForUrl(url);
    if (file != null) {
      unawaited(file.delete().catchError((_) => file));
    }
  }

  /// Politely warms the local disk cache for upcoming covers in small batches
  /// so shelves, playlists, and next tracks render with zero network wait.
  static void prefetchUrls(
    Iterable<String?> urls, {
    int maxCount = 24,
    int concurrency = 3,
  }) {
    if (!isConfigured || maxCount <= 0) {
      return;
    }
    final queue = <String>[];
    final seen = <String>{};
    for (final raw in urls) {
      if (queue.length >= maxCount) {
        break;
      }
      final u = raw?.trim() ?? '';
      if (u.isEmpty ||
          (!u.startsWith('https://') && !u.startsWith('http://')) ||
          !seen.add(u)) {
        continue;
      }
      final existing = fileForUrl(u);
      if (existing != null && existing.existsSync()) {
        continue;
      }
      queue.add(u);
    }
    if (queue.isEmpty) {
      return;
    }
    var cursor = 0;
    final workers = concurrency.clamp(1, queue.length);
    for (var i = 0; i < workers; i++) {
      unawaited(() async {
        while (cursor < queue.length && isConfigured) {
          final target = queue[cursor++];
          try {
            await loadBytes(target);
          } catch (_) {
            // Best-effort prefetch.
          }
        }
      }());
    }
  }

  /// Loads image bytes from local disk cache first; on miss, downloads via the
  /// pooled keep-alive [HttpClient], persists atomically, and deduplicates
  /// concurrent loads for the same [url].
  static Future<Uint8List> loadBytes(
    String url, {
    HttpClient? httpClient,
  }) {
    final existing = _inFlight[url];
    if (existing != null) {
      return existing;
    }
    final future = _loadBytesInternal(url, httpClient: httpClient);
    _inFlight[url] = future;
    future.whenComplete(() {
      if (identical(_inFlight[url], future)) {
        _inFlight.remove(url);
      }
    });
    return future;
  }

  static Future<Uint8List> _loadBytesInternal(
    String url, {
    HttpClient? httpClient,
  }) async {
    final file = fileForUrl(url);
    if (file != null) {
      try {
        if (await file.exists()) {
          final bytes = await file.readAsBytes();
          if (bytes.isNotEmpty && bytes.length <= maxEntryBytes) {
            unawaited(
              file.setLastModified(DateTime.now()).catchError((_) => file),
            );
            return bytes;
          }
          unawaited(file.delete().catchError((_) => file));
        }
      } catch (_) {
        // Fall through to network fetch on read error.
      }
    }

    final uri = Uri.tryParse(url);
    if (uri == null ||
        (uri.scheme != 'https' && uri.scheme != 'http') ||
        !uri.hasAuthority ||
        uri.host.isEmpty) {
      throw StateError('Invalid cover URL');
    }

    final client = httpClient ?? _httpClient();
    final request = await client.getUrl(uri);
    final response = await request.close();
    if (response.statusCode != HttpStatus.ok) {
      await response.drain<List<int>>(<int>[]);
      throw HttpException(
        'Cover HTTP ${response.statusCode}',
        uri: uri,
      );
    }

    final bytes = await consolidateHttpClientResponseBytes(response);
    if (bytes.isEmpty || bytes.length > maxEntryBytes) {
      throw StateError('Cover payload empty or oversized (${bytes.length} B)');
    }

    if (file != null) {
      unawaited(_writeAtomic(file, bytes));
    }
    return bytes;
  }

  static Future<void> _writeAtomic(File target, Uint8List bytes) async {
    try {
      await target.parent.create(recursive: true);
      final tmp = File(
        '${target.path}.${DateTime.now().microsecondsSinceEpoch}.tmp',
      );
      await tmp.writeAsBytes(bytes, flush: false);
      await tmp.rename(target.path);
      _writesSinceEvict++;
      if (_writesSinceEvict >= _evictEveryNWrites && !_evictionInFlight) {
        _writesSinceEvict = 0;
        unawaited(_evictIfNeeded());
      }
    } catch (_) {
      // Disk caching failures are non-fatal; image bytes are already decoded.
    }
  }

  static Future<void> _evictIfNeeded() async {
    final dir = _cacheDir;
    if (dir == null || _evictionInFlight) {
      return;
    }
    _evictionInFlight = true;
    try {
      final entries = <({File file, int size, DateTime modified})>[];
      var totalBytes = 0;
      await for (final entity in dir.list(followLinks: false)) {
        if (entity is! File) {
          continue;
        }
        if (entity.path.endsWith('.tmp')) {
          unawaited(entity.delete().catchError((_) => entity));
          continue;
        }
        try {
          final stat = await entity.stat();
          totalBytes += stat.size;
          entries.add((
            file: entity,
            size: stat.size,
            modified: stat.modified,
          ));
        } catch (_) {}
      }
      if (totalBytes <= maxTotalBytes && entries.length <= maxFileCount) {
        return;
      }
      entries.sort((a, b) => a.modified.compareTo(b.modified));
      final targetBytes = (maxTotalBytes * 0.80).round();
      final targetCount = (maxFileCount * 0.85).round();
      var remainingBytes = totalBytes;
      var remainingCount = entries.length;
      for (final item in entries) {
        if (remainingBytes <= targetBytes && remainingCount <= targetCount) {
          break;
        }
        try {
          await item.file.delete();
          remainingBytes -= item.size;
          remainingCount--;
        } catch (_) {}
      }
    } catch (_) {
      // Best-effort LRU eviction.
    } finally {
      _evictionInFlight = false;
    }
  }
}

/// Disk-cached [ImageProvider] backed by [SeaowCoverDiskCache].
@immutable
class SeaowCachedNetworkImageProvider
    extends ImageProvider<SeaowCachedNetworkImageProvider> {
  const SeaowCachedNetworkImageProvider(
    this.url, {
    this.scale = 1.0,
    this.httpClient,
  });

  final String url;
  final double scale;
  final HttpClient? httpClient;

  @override
  Future<SeaowCachedNetworkImageProvider> obtainKey(
    ImageConfiguration configuration,
  ) {
    return SynchronousFuture<SeaowCachedNetworkImageProvider>(this);
  }

  @override
  ImageStreamCompleter loadImage(
    SeaowCachedNetworkImageProvider key,
    ImageDecoderCallback decode,
  ) {
    return MultiFrameImageStreamCompleter(
      codec: _loadAsync(key, decode),
      scale: key.scale,
      debugLabel: 'SeaowCachedNetworkImageProvider(${key.url})',
      informationCollector: () => <DiagnosticsNode>[
        DiagnosticsProperty<ImageProvider>('Image provider', this),
        DiagnosticsProperty<SeaowCachedNetworkImageProvider>('Image key', key),
      ],
    );
  }

  Future<ui.Codec> _loadAsync(
    SeaowCachedNetworkImageProvider key,
    ImageDecoderCallback decode,
  ) async {
    try {
      final bytes = await SeaowCoverDiskCache.loadBytes(
        key.url,
        httpClient: key.httpClient,
      );
      if (bytes.isEmpty) {
        throw StateError('Empty cover image bytes for ${key.url}');
      }
      final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
      // Ownership of [buffer] transfers to [decode] (`instantiateImageCodecWithSize`
      // disposes it internally in its own `finally` block).
      return await decode(buffer);
    } catch (_) {
      SeaowCoverDiskCache.invalidateUrl(key.url);
      scheduleMicrotask(() {
        PaintingBinding.instance.imageCache.evict(key);
      });
      rethrow;
    }
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is SeaowCachedNetworkImageProvider &&
            other.url == url &&
            other.scale == scale;
  }

  @override
  int get hashCode => Object.hash(url, scale);

  @override
  String toString() => 'SeaowCachedNetworkImageProvider("$url", scale: $scale)';
}
