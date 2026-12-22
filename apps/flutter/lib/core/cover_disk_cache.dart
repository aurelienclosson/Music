import 'dart:async';
import 'dart:collection';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';

import 'cover_network_pool.dart';

export 'cover_network_pool.dart' show CoverFetchPriority;

/// Persistent on-disk + RAM LRU cache backed by [SeaowCoverNetworkPool] so
/// cold launches, tab switches, and transitions render covers imperceptibly
/// (~0–2 ms local / <150 ms network).
class SeaowCoverDiskCache {
  SeaowCoverDiskCache._();

  static const int maxEntryBytes = SeaowCoverNetworkPool.maxEntryBytes;
  static const int maxTotalBytes = 96 * 1024 * 1024; // 96 MiB disk budget
  static const int maxFileCount = 1200;
  static const int maxMemoryBytes = 24 * 1024 * 1024; // 24 MiB RAM bytes LRU
  static const int maxMemoryEntries = 600;
  static const int _evictEveryNWrites = 64;
  static const Duration _touchThrottle = Duration(hours: 6);

  static Directory? _cacheDir;
  static final LinkedHashMap<String, Uint8List> _memBytes =
      LinkedHashMap<String, Uint8List>();
  static int _memTotalBytes = 0;
  static final Set<String> _knownDiskKeys = <String>{};
  static final Map<String, DateTime> _lastTouchAt = <String, DateTime>{};
  static final Map<String, Future<Uint8List>> _inFlight =
      <String, Future<Uint8List>>{};
  static int _writesSinceEvict = 0;
  static bool _evictionInFlight = false;

  static bool get isConfigured => _cacheDir != null;
  static Directory? get cacheDirectory => _cacheDir;
  static int get memoryCacheEntryCount => _memBytes.length;

  /// Configures the on-disk cache directory (e.g. `<cacheDir>/seaow_covers`)
  /// and builds an O(1) in-memory key index of existing `.img` entries once.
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
      _knownDiskKeys.clear();
      for (final entity in dir.listSync(followLinks: false)) {
        if (entity is! File) {
          continue;
        }
        final name = entity.uri.pathSegments.isNotEmpty
            ? entity.uri.pathSegments.last
            : entity.path.split(Platform.pathSeparator).last;
        if (name.endsWith('.img') && name.length > 4) {
          _knownDiskKeys.add(name.substring(0, name.length - 4));
        }
      }
    } catch (_) {
      // Leave unconfigured if filesystem refuses directory creation.
    }
  }

  /// Clears static cache configuration and memory pools (used by unit tests).
  static void resetForTest() {
    _cacheDir = null;
    SeaowCoverNetworkPool.resetForTest();
    _memBytes.clear();
    _memTotalBytes = 0;
    _knownDiskKeys.clear();
    _lastTouchAt.clear();
    _inFlight.clear();
    _writesSinceEvict = 0;
    _evictionInFlight = false;
  }

  /// Pre-warms DNS and TLS keep-alive connections to primary cover CDNs.
  static void warmConnections() => SeaowCoverNetworkPool.warmConnections();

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

  /// O(1) lookup for encoded image bytes already hot in RAM.
  static Uint8List? getMemoryBytesSync(String url) {
    final bytes = _memBytes.remove(url);
    if (bytes != null) {
      _memBytes[url] = bytes;
    }
    return bytes;
  }

  /// O(1) check whether encoded bytes for [url] are already hot in RAM.
  static bool hasMemoryBytesSync(String url) => _memBytes.containsKey(url);

  /// O(1) zero-syscall check whether [url] is already cached in RAM or on disk.
  static bool hasCachedUrlSync(String url) {
    if (_memBytes.containsKey(url)) {
      return true;
    }
    if (!isConfigured) {
      return false;
    }
    return _knownDiskKeys.contains(keyForUrl(url));
  }

  /// Returns the first URL from [candidates] already cached locally (preferring
  /// RAM hits over disk hits), or `null` if none are cached.
  static String? bestCachedUrlForCandidates(Iterable<String> candidates) {
    String? diskFallback;
    for (final raw in candidates) {
      final url = raw.trim();
      if (url.isEmpty) {
        continue;
      }
      if (_memBytes.containsKey(url)) {
        return url;
      }
      if (diskFallback == null &&
          isConfigured &&
          _knownDiskKeys.contains(keyForUrl(url))) {
        diskFallback = url;
      }
    }
    return diskFallback;
  }

  static void _putMemoryBytes(String url, Uint8List bytes) {
    if (bytes.isEmpty || bytes.length > maxEntryBytes) {
      return;
    }
    final previous = _memBytes.remove(url);
    if (previous != null) {
      _memTotalBytes -= previous.length;
    }
    _memBytes[url] = bytes;
    _memTotalBytes += bytes.length;
    while (_memBytes.length > maxMemoryEntries ||
        _memTotalBytes > maxMemoryBytes) {
      final oldestKey = _memBytes.keys.first;
      final removed = _memBytes.remove(oldestKey);
      if (removed != null) {
        _memTotalBytes -= removed.length;
      }
    }
  }

  /// Deletes any cached RAM & disk entry for [url] (e.g. if decoding fails).
  static void invalidateUrl(String url) {
    final removed = _memBytes.remove(url);
    if (removed != null) {
      _memTotalBytes -= removed.length;
    }
    final key = keyForUrl(url);
    _knownDiskKeys.remove(key);
    _lastTouchAt.remove(key);
    final file = fileForUrl(url);
    if (file != null) {
      unawaited(file.delete().catchError((_) => file));
    }
  }

  /// Politely warms the local RAM & disk cache for upcoming covers at [priority]
  /// (`low` by default) so shelves, playlists, moods, and next tracks render
  /// with zero network wait and without starving visible on-screen covers.
  static void prefetchUrls(
    Iterable<String?> urls, {
    int maxCount = 32,
    int concurrency = 3,
    CoverFetchPriority priority = CoverFetchPriority.low,
    bool warmImageCache = false,
    int? decodeWidth,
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
      if (!warmImageCache && hasCachedUrlSync(u)) {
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
            if (warmImageCache) {
              await warmUrlIntoImageCache(
                target,
                priority: priority,
                decodeWidth: decodeWidth,
              );
            } else {
              await loadBytes(target, priority: priority);
            }
          } catch (_) {
            // Best-effort prefetch.
          }
        }
      }());
    }
  }

  /// Warms [url] into both RAM/disk cache AND Flutter's GPU [ImageCache] so
  /// the next mount paints synchronously on frame 0 (`wasSynchronouslyLoaded`).
  static Future<void> warmUrlIntoImageCache(
    String url, {
    CoverFetchPriority priority = CoverFetchPriority.low,
    int? decodeWidth,
  }) async {
    final trimmed = url.trim();
    if (trimmed.isEmpty ||
        (!trimmed.startsWith('https://') && !trimmed.startsWith('http://'))) {
      return;
    }
    final base = SeaowCachedNetworkImageProvider(trimmed, priority: priority);
    final ImageProvider<Object> provider =
        (decodeWidth != null && decodeWidth > 0)
        ? ResizeImage(base, width: decodeWidth, policy: ResizeImagePolicy.fit)
        : base;
    final completer = Completer<void>();
    final stream = provider.resolve(ImageConfiguration.empty);
    late final ImageStreamListener listener;
    listener = ImageStreamListener(
      (ImageInfo info, bool _) {
        stream.removeListener(listener);
        info.dispose();
        if (!completer.isCompleted) {
          completer.complete();
        }
      },
      onError: (Object _, StackTrace? _) {
        stream.removeListener(listener);
        if (!completer.isCompleted) {
          completer.complete();
        }
      },
    );
    stream.addListener(listener);
    await completer.future;
  }

  /// Loads image bytes from RAM first, then local disk cache; on miss,
  /// schedules a priority-ordered download via [SeaowCoverNetworkPool].
  static Future<Uint8List> loadBytes(
    String url, {
    CoverFetchPriority priority = CoverFetchPriority.high,
    HttpClient? httpClient,
  }) {
    final memHit = getMemoryBytesSync(url);
    if (memHit != null) {
      return SynchronousFuture<Uint8List>(memHit);
    }

    SeaowCoverNetworkPool.promoteIfQueued(url, priority);

    final existing = _inFlight[url];
    if (existing != null) {
      return existing;
    }

    final future = _loadBytesInternal(
      url,
      priority: priority,
      httpClient: httpClient,
    );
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
    required CoverFetchPriority priority,
    HttpClient? httpClient,
  }) async {
    final key = keyForUrl(url);
    final file = fileForUrl(url);
    if (file != null && (_knownDiskKeys.contains(key) || file.existsSync())) {
      try {
        final bytes = await file.readAsBytes();
        if (bytes.isNotEmpty && bytes.length <= maxEntryBytes) {
          _knownDiskKeys.add(key);
          _putMemoryBytes(url, bytes);
          _maybeTouchDiskEntry(key, file);
          return bytes;
        }
        _knownDiskKeys.remove(key);
        unawaited(file.delete().catchError((_) => file));
      } catch (_) {
        _knownDiskKeys.remove(key);
        // Fall through to network fetch on disk read error.
      }
    }

    final uri = Uri.tryParse(url);
    if (uri == null ||
        (uri.scheme != 'https' && uri.scheme != 'http') ||
        !uri.hasAuthority ||
        uri.host.isEmpty) {
      throw StateError('Invalid cover URL');
    }

    final bytes = await SeaowCoverNetworkPool.fetch(
      url,
      priority: priority,
      httpClient: httpClient,
    );
    _putMemoryBytes(url, bytes);
    if (file != null) {
      _knownDiskKeys.add(key);
      _lastTouchAt[key] = DateTime.now();
      unawaited(_writeAtomic(key, file, bytes));
    }
    return bytes;
  }

  static void _maybeTouchDiskEntry(String key, File file) {
    final now = DateTime.now();
    final last = _lastTouchAt[key];
    if (last != null && now.difference(last) < _touchThrottle) {
      return;
    }
    _lastTouchAt[key] = now;
    unawaited(file.setLastModified(now).catchError((_) => file));
  }

  static Future<void> _writeAtomic(
    String key,
    File target,
    Uint8List bytes,
  ) async {
    try {
      await target.parent.create(recursive: true);
      final tmp = File(
        '${target.path}.${DateTime.now().microsecondsSinceEpoch}.tmp',
      );
      await tmp.writeAsBytes(bytes, flush: false);
      await tmp.rename(target.path);
      _knownDiskKeys.add(key);
      _writesSinceEvict++;
      if (_writesSinceEvict >= _evictEveryNWrites && !_evictionInFlight) {
        _writesSinceEvict = 0;
        unawaited(_evictIfNeeded());
      }
    } catch (_) {
      // Disk caching failures are non-fatal; image bytes are already in RAM.
    }
  }

  static Future<void> _evictIfNeeded() async {
    final dir = _cacheDir;
    if (dir == null || _evictionInFlight) {
      return;
    }
    _evictionInFlight = true;
    try {
      final entries = <({File file, String key, int size, DateTime modified})>[];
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
          final name = entity.uri.pathSegments.isNotEmpty
              ? entity.uri.pathSegments.last
              : entity.path.split(Platform.pathSeparator).last;
          final key = name.endsWith('.img') && name.length > 4
              ? name.substring(0, name.length - 4)
              : name;
          totalBytes += stat.size;
          entries.add((
            file: entity,
            key: key,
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
          _knownDiskKeys.remove(item.key);
          _lastTouchAt.remove(item.key);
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

/// Disk- & RAM-cached [ImageProvider] backed by [SeaowCoverDiskCache].
///
/// Equality intentionally ignores [priority] so a `low`-priority prefetch and
/// a `high`-priority visible widget share the exact same Flutter [ImageCache]
/// entry (`wasSynchronouslyLoaded == true`).
@immutable
class SeaowCachedNetworkImageProvider
    extends ImageProvider<SeaowCachedNetworkImageProvider> {
  const SeaowCachedNetworkImageProvider(
    this.url, {
    this.scale = 1.0,
    this.priority = CoverFetchPriority.high,
    this.httpClient,
  });

  final String url;
  final double scale;
  final CoverFetchPriority priority;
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
      final Uint8List bytes =
          SeaowCoverDiskCache.getMemoryBytesSync(key.url) ??
          await SeaowCoverDiskCache.loadBytes(
            key.url,
            priority: key.priority,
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
