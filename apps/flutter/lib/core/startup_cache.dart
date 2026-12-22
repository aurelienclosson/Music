import 'dart:convert';
import 'dart:io';

import '../models/catalog.dart';
import '../models/social.dart';
import '../models/track.dart';

/// Cached Home payload hydrated synchronously on cold start before network
/// revalidation completes (Stale-While-Revalidate).
class CachedHomePayload {
  const CachedHomePayload({
    required this.homePage,
    required this.forYouNow,
    required this.lang,
  });

  final CatalogPage homePage;
  final List<TrackItem> forYouNow;
  final String lang;
}

/// Cached Library payload hydrated synchronously on cold start before network
/// revalidation completes (Stale-While-Revalidate).
class CachedLibraryPayload {
  const CachedLibraryPayload({
    required this.entries,
    required this.likedTracks,
  });

  final List<TrackItem> entries;
  final List<TrackItem> likedTracks;
}

/// Atomic local JSON cache for cold-start Stale-While-Revalidate hydration of
/// public display profile (`AuthSnapshot`), Home shelves, and Library items.
/// Never stores credentials, cookies, or secrets, and wipes all files on
/// sign-out or account switch.
class StartupCacheStore {
  StartupCacheStore(this.rootDir);

  static const int _schemaVersion = 1;
  static const int _maxCacheFileBytes = 2 * 1024 * 1024; // 2 MiB safety cap

  final String rootDir;

  String get _cacheFolder => '$rootDir${Platform.pathSeparator}startup_cache';

  static String accountKeyFor(AuthSnapshot snapshot) {
    final raw = (snapshot.accountId?.trim().isNotEmpty ?? false)
        ? snapshot.accountId!.trim()
        : (snapshot.channelId?.trim().isNotEmpty ?? false)
        ? snapshot.channelId!.trim()
        : (snapshot.handle?.trim().isNotEmpty ?? false)
        ? snapshot.handle!.trim()
        : 'default';
    var h = 0x811c9dc5;
    for (final unit in raw.codeUnits) {
      h ^= unit;
      h = (h * 0x01000193) & 0xffffffff;
    }
    return h.toRadixString(16).padLeft(8, '0');
  }

  File _file(String name) => File('$_cacheFolder${Platform.pathSeparator}$name');

  Map<String, dynamic>? _readJsonMapSync(File file) {
    try {
      if (!file.existsSync()) {
        return null;
      }
      final stat = file.statSync();
      if (stat.size <= 0 || stat.size > _maxCacheFileBytes) {
        return null;
      }
      final decoded = jsonDecode(file.readAsStringSync());
      if (decoded is! Map<dynamic, dynamic>) {
        return null;
      }
      final map = decoded.map<String, dynamic>(
        (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
      );
      if (map['v'] != _schemaVersion) {
        return null;
      }
      return map;
    } catch (_) {
      return null;
    }
  }

  void _writeJsonMapSync(File target, Map<String, dynamic> payload) {
    try {
      target.parent.createSync(recursive: true);
      final encoded = jsonEncode(<String, dynamic>{
        'v': _schemaVersion,
        ...payload,
      });
      if (encoded.length > _maxCacheFileBytes) {
        return;
      }
      final tmp = File('${target.path}.tmp');
      tmp.writeAsStringSync(encoded, flush: false);
      tmp.renameSync(target.path);
    } catch (_) {
      // Cache persistence is strictly best-effort.
    }
  }

  AuthSnapshot? readAuthSync() {
    final map = _readJsonMapSync(_file('startup_auth.json'));
    if (map == null) {
      return null;
    }
    final raw = map['auth'];
    if (raw is! Map<dynamic, dynamic>) {
      return null;
    }
    final snapshot = AuthSnapshot.fromJson(
      raw.map<String, dynamic>(
        (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
      ),
    );
    return snapshot.signedIn ? snapshot : null;
  }

  void writeAuthSync(AuthSnapshot snapshot) {
    if (!snapshot.signedIn) {
      clearAllSync();
      return;
    }
    _writeJsonMapSync(_file('startup_auth.json'), <String, dynamic>{
      'auth': snapshot.toJson(),
    });
  }

  CachedHomePayload? readHomeSync({
    required String accountKey,
    required String lang,
  }) {
    final map = _readJsonMapSync(_file('startup_home_$accountKey.json'));
    if (map == null) {
      return null;
    }
    final cachedLang = map['lang']?.toString() ?? '';
    if (cachedLang.isNotEmpty && cachedLang != lang) {
      return null;
    }
    final pageRaw = map['homePage'];
    if (pageRaw is! Map<dynamic, dynamic>) {
      return null;
    }
    final page = CatalogPage.fromJson(
      pageRaw.map<String, dynamic>(
        (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
      ),
    );
    final forYouRaw = map['forYouNow'];
    final forYou = <TrackItem>[];
    if (forYouRaw is List<dynamic>) {
      for (final item in forYouRaw) {
        if (item is Map<dynamic, dynamic>) {
          forYou.add(
            TrackItem.fromJson(
              item.map<String, dynamic>(
                (dynamic k, dynamic v) =>
                    MapEntry<String, dynamic>(k.toString(), v),
              ),
            ),
          );
        }
      }
    }
    if (page.isEmpty && forYou.isEmpty) {
      return null;
    }
    return CachedHomePayload(
      homePage: page,
      forYouNow: List<TrackItem>.unmodifiable(forYou),
      lang: cachedLang.isEmpty ? lang : cachedLang,
    );
  }

  void writeHomeSync({
    required String accountKey,
    required String lang,
    required CatalogPage homePage,
    required List<TrackItem> forYouNow,
  }) {
    if (homePage.isEmpty && forYouNow.isEmpty) {
      return;
    }
    _writeJsonMapSync(_file('startup_home_$accountKey.json'), <String, dynamic>{
      'lang': lang,
      'homePage': homePage.toJson(),
      'forYouNow': forYouNow.map((t) => t.toJson()).toList(growable: false),
    });
  }

  CachedLibraryPayload? readLibrarySync({required String accountKey}) {
    final map = _readJsonMapSync(_file('startup_library_$accountKey.json'));
    if (map == null) {
      return null;
    }
    List<TrackItem> parseItems(Object? raw) {
      final result = <TrackItem>[];
      if (raw is List<dynamic>) {
        for (final item in raw) {
          if (item is Map<dynamic, dynamic>) {
            result.add(
              TrackItem.fromJson(
                item.map<String, dynamic>(
                  (dynamic k, dynamic v) =>
                      MapEntry<String, dynamic>(k.toString(), v),
                ),
              ),
            );
          }
        }
      }
      return List<TrackItem>.unmodifiable(result);
    }

    final entries = parseItems(map['entries']);
    final liked = parseItems(map['likedTracks']);
    if (entries.isEmpty && liked.isEmpty) {
      return null;
    }
    return CachedLibraryPayload(entries: entries, likedTracks: liked);
  }

  void writeLibrarySync({
    required String accountKey,
    required List<TrackItem> entries,
    required List<TrackItem> likedTracks,
  }) {
    if (entries.isEmpty && likedTracks.isEmpty) {
      return;
    }
    _writeJsonMapSync(
      _file('startup_library_$accountKey.json'),
      <String, dynamic>{
        'entries': entries.map((e) => e.toJson()).toList(growable: false),
        'likedTracks': likedTracks
            .take(120)
            .map((t) => t.toJson())
            .toList(growable: false),
      },
    );
  }

  /// Reads a cached browse section (`explore`, `new`, `charts`, `podcasts`,
  /// `mood_chill`, `mood_focus`, `mood_night`) for instant 0ms tab/mood switch.
  CatalogPage? readBrowseSectionSync({
    required String accountKey,
    required String lang,
    required String section,
  }) {
    final safe = _safeKeyToken(section);
    final map = _readJsonMapSync(_file('browse_${accountKey}_${lang}_$safe.json'));
    if (map == null) {
      return null;
    }
    final raw = map['page'];
    if (raw is! Map<dynamic, dynamic>) {
      return null;
    }
    final page = CatalogPage.fromJson(
      raw.map<String, dynamic>(
        (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
      ),
    );
    return page.isEmpty ? null : page;
  }

  /// Persists a browse section page atomically for instant 0ms SWR hydration.
  void writeBrowseSectionSync({
    required String accountKey,
    required String lang,
    required String section,
    required CatalogPage page,
  }) {
    if (page.isEmpty) {
      return;
    }
    final safe = _safeKeyToken(section);
    _writeJsonMapSync(
      _file('browse_${accountKey}_${lang}_$safe.json'),
      <String, dynamic>{'page': page.toJson()},
    );
  }

  /// Reads a cached Playlist, Album, Podcast, or Artist detail page.
  CatalogPage? readPageDetailSync({
    required String accountKey,
    required String kind,
    required String id,
  }) {
    final safe = _safeKeyToken('${kind}_$id');
    final map = _readJsonMapSync(
      File('$_cacheFolder${Platform.pathSeparator}pages${Platform.pathSeparator}${accountKey}_$safe.json'),
    );
    if (map == null) {
      return null;
    }
    final raw = map['page'];
    if (raw is! Map<dynamic, dynamic>) {
      return null;
    }
    final page = CatalogPage.fromJson(
      raw.map<String, dynamic>(
        (dynamic k, dynamic v) => MapEntry<String, dynamic>(k.toString(), v),
      ),
    );
    return page.isEmpty ? null : page;
  }

  /// Persists a Playlist, Album, Podcast, or Artist detail page (capped at 28
  /// most-recent files so disk usage stays tiny).
  void writePageDetailSync({
    required String accountKey,
    required String kind,
    required String id,
    required CatalogPage page,
  }) {
    if (page.isEmpty) {
      return;
    }
    final safe = _safeKeyToken('${kind}_$id');
    final dir = Directory('$_cacheFolder${Platform.pathSeparator}pages');
    final target = File('${dir.path}${Platform.pathSeparator}${accountKey}_$safe.json');
    _writeJsonMapSync(target, <String, dynamic>{'page': page.toJson()});
    try {
      final files = dir
          .listSync(followLinks: false)
          .whereType<File>()
          .where((f) => f.path.endsWith('.json'))
          .toList();
      if (files.length > 28) {
        files.sort(
          (a, b) => a.lastModifiedSync().compareTo(b.lastModifiedSync()),
        );
        for (final stale in files.take(files.length - 24)) {
          stale.deleteSync();
        }
      }
    } catch (_) {
      // Best-effort LRU pruning.
    }
  }

  static String _safeKeyToken(String raw) {
    final trimmed = raw.trim();
    var h = 0x811c9dc5;
    for (final unit in trimmed.codeUnits) {
      h ^= unit;
      h = (h * 0x01000193) & 0xffffffff;
    }
    final clean = trimmed.replaceAll(RegExp(r'[^A-Za-z0-9_-]'), '_');
    final prefix = clean.length > 24 ? clean.substring(0, 24) : clean;
    return '${prefix}_${h.toRadixString(16).padLeft(8, '0')}';
  }

  /// Removes all startup snapshot files (called on sign-out or account switch).
  void clearAllSync() {
    try {
      final dir = Directory(_cacheFolder);
      if (dir.existsSync()) {
        dir.deleteSync(recursive: true);
      }
    } catch (_) {
      // Best-effort cleanup.
    }
  }
}
