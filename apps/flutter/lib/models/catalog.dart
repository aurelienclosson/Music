import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import 'json_parsers.dart';
import 'track.dart';

/// Collection or artist page header matching Rust `catalog::model::Header`.
@immutable
class CollectionHeader {
  const CollectionHeader({
    this.title = '',
    this.subtitle = '',
    this.description = '',
    this.cover,
    this.artist = '',
    this.artistId,
    this.stats = '',
    this.order,
    this.audioPlaylistId,
    this.inLibrary,
    this.subscribed,
  });

  factory CollectionHeader.fromJson(Map<String, dynamic> json) {
    String? nonEmptyString(Object? value) {
      final s = value?.toString().trim() ?? '';
      return s.isEmpty ? null : s;
    }

    return CollectionHeader(
      title: sanitizeDisplayText(json['title']?.toString() ?? '').trim(),
      subtitle: sanitizeDisplayText(json['subtitle']?.toString() ?? '').trim(),
      description: sanitizeCollectionDescription(
        json['description']?.toString(),
      ),
      cover: nonEmptyString(json['cover']),
      artist: sanitizeDisplayText(json['artist']?.toString() ?? '').trim(),
      artistId: nonEmptyString(json['artistId']),
      stats: sanitizeDisplayText(json['stats']?.toString() ?? '').trim(),
      order: nonEmptyString(json['order']),
      audioPlaylistId: nonEmptyString(json['audioPlaylistId']),
      inLibrary: json['inLibrary'] is bool ? json['inLibrary'] as bool : null,
      subscribed:
          json['subscribed'] is bool ? json['subscribed'] as bool : null,
    );
  }

  final String title;
  final String subtitle;
  final String description;
  final String? cover;
  final String artist;
  final String? artistId;
  final String stats;
  final String? order;
  final String? audioPlaylistId;
  final bool? inLibrary;
  final bool? subscribed;

  CollectionHeader copyWith({
    String? title,
    String? subtitle,
    String? description,
    String? cover,
    String? artist,
    String? artistId,
    String? stats,
    String? order,
    String? audioPlaylistId,
    bool? inLibrary,
    bool? subscribed,
  }) {
    return CollectionHeader(
      title: title ?? this.title,
      subtitle: subtitle ?? this.subtitle,
      description: description ?? this.description,
      cover: cover ?? this.cover,
      artist: artist ?? this.artist,
      artistId: artistId ?? this.artistId,
      stats: stats ?? this.stats,
      order: order ?? this.order,
      audioPlaylistId: audioPlaylistId ?? this.audioPlaylistId,
      inLibrary: inLibrary ?? this.inLibrary,
      subscribed: subscribed ?? this.subscribed,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'title': title,
    if (subtitle.isNotEmpty) 'subtitle': subtitle,
    if (description.isNotEmpty) 'description': description,
    if (cover != null) 'cover': cover,
    if (artist.isNotEmpty) 'artist': artist,
    if (artistId != null) 'artistId': artistId,
    if (stats.isNotEmpty) 'stats': stats,
    if (order != null) 'order': order,
    if (audioPlaylistId != null) 'audioPlaylistId': audioPlaylistId,
    if (inLibrary != null) 'inLibrary': inLibrary,
    if (subscribed != null) 'subscribed': subscribed,
  };
}

/// Horizontal or grid catalog shelf matching Rust `catalog::model::Shelf`.
@immutable
class CatalogShelf {
  const CatalogShelf({
    required this.title,
    this.entries = const <TrackItem>[],
  });

  factory CatalogShelf.fromJson(Map<String, dynamic> json) {
    final rawEntries = json['entries'] ?? json['items'];
    final entries = _parseEntryList(rawEntries);
    return CatalogShelf(
      title: sanitizeDisplayText(json['title']?.toString() ?? '').trim(),
      entries: entries,
    );
  }

  final String title;
  final List<TrackItem> entries;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'title': title,
    'entries': entries.map((e) => e.toJson()).toList(growable: false),
  };
}

/// Full catalog page returned by `home`, `browse`, `page`, `continue_page`, `history`.
@immutable
class CatalogPage {
  const CatalogPage({
    this.header,
    this.tracks = const <TrackItem>[],
    this.shelves = const <CatalogShelf>[],
    this.continuation,
    this.songsPlaylistId,
  });

  factory CatalogPage.fromJson(Map<String, dynamic> json) {
    final headerMap = parseMap(json['header']);
    final header = headerMap != null
        ? CollectionHeader.fromJson(headerMap)
        : null;

    final shelves = <CatalogShelf>[];
    for (final item in parseList(json['shelves'])) {
      final map = parseMap(item);
      if (map != null) {
        shelves.add(CatalogShelf.fromJson(map));
      }
    }

    return CatalogPage(
      header: header,
      tracks: _parseEntryList(json['tracks']),
      shelves: List<CatalogShelf>.unmodifiable(shelves),
      continuation: parseNullableString(json['continuation']),
      songsPlaylistId: parseNullableString(json['songsPlaylistId']),
    );
  }

  final CollectionHeader? header;
  final List<TrackItem> tracks;
  final List<CatalogShelf> shelves;
  final String? continuation;
  final String? songsPlaylistId;

  bool get isEmpty => header == null && tracks.isEmpty && shelves.isEmpty;

  CatalogPage copyWith({
    CollectionHeader? header,
    List<TrackItem>? tracks,
    List<CatalogShelf>? shelves,
    String? continuation,
    bool clearContinuation = false,
    String? songsPlaylistId,
  }) {
    return CatalogPage(
      header: header ?? this.header,
      tracks: tracks ?? this.tracks,
      shelves: shelves ?? this.shelves,
      continuation: clearContinuation
          ? null
          : (continuation ?? this.continuation),
      songsPlaylistId: songsPlaylistId ?? this.songsPlaylistId,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    if (header != null) 'header': header!.toJson(),
    'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
    'shelves': shelves.map((s) => s.toJson()).toList(growable: false),
    if (continuation != null) 'continuation': continuation,
    if (songsPlaylistId != null) 'songsPlaylistId': songsPlaylistId,
  };
}

/// Active collection detail view state with safe seed title/cover preservation.
@immutable
class CollectionDetailState {
  const CollectionDetailState({
    required this.id,
    required this.kind,
    required this.title,
    this.subtitle = '',
    this.description = '',
    this.artist = '',
    this.artistId,
    this.cover,
    this.stats = '',
    this.audioPlaylistId,
    this.inLibrary = false,
    this.tracks = const <TrackItem>[],
    this.shelves = const <CatalogShelf>[],
    this.continuation,
    this.loading = false,
    this.loadingMore = false,
    this.error,
    this.openToken = 0,
  });

  final String id;
  final String kind;
  final String title;
  final String subtitle;
  final String description;
  final String artist;
  final String? artistId;
  final String? cover;
  final String stats;
  final String? audioPlaylistId;
  final bool inLibrary;
  final List<TrackItem> tracks;
  final List<CatalogShelf> shelves;
  final String? continuation;
  final bool loading;
  final bool loadingMore;
  final String? error;
  final int openToken;

  CollectionDetailState copyWith({
    String? id,
    String? kind,
    String? title,
    String? subtitle,
    String? description,
    String? artist,
    String? artistId,
    String? cover,
    String? stats,
    String? audioPlaylistId,
    bool? inLibrary,
    List<TrackItem>? tracks,
    List<CatalogShelf>? shelves,
    String? continuation,
    bool clearContinuation = false,
    bool? loading,
    bool? loadingMore,
    String? error,
    bool clearError = false,
    int? openToken,
  }) {
    return CollectionDetailState(
      id: id ?? this.id,
      kind: kind ?? this.kind,
      title: title ?? this.title,
      subtitle: subtitle ?? this.subtitle,
      description: description ?? this.description,
      artist: artist ?? this.artist,
      artistId: artistId ?? this.artistId,
      cover: cover ?? this.cover,
      stats: stats ?? this.stats,
      audioPlaylistId: audioPlaylistId ?? this.audioPlaylistId,
      inLibrary: inLibrary ?? this.inLibrary,
      tracks: tracks ?? this.tracks,
      shelves: shelves ?? this.shelves,
      continuation: clearContinuation
          ? null
          : (continuation ?? this.continuation),
      loading: loading ?? this.loading,
      loadingMore: loadingMore ?? this.loadingMore,
      error: clearError ? null : (error ?? this.error),
      openToken: openToken ?? this.openToken,
    );
  }
}

/// Active artist profile state.
@immutable
class ArtistDetailState {
  const ArtistDetailState({
    required this.id,
    required this.name,
    this.subtitle = '',
    this.description = '',
    this.cover,
    this.subscribed = false,
    this.songsPlaylistId,
    this.tracks = const <TrackItem>[],
    this.shelves = const <CatalogShelf>[],
    this.loading = false,
    this.error,
    this.openToken = 0,
  });

  final String id;
  final String name;
  final String subtitle;
  final String description;
  final String? cover;
  final bool subscribed;
  final String? songsPlaylistId;
  final List<TrackItem> tracks;
  final List<CatalogShelf> shelves;
  final bool loading;
  final String? error;
  final int openToken;

  ArtistDetailState copyWith({
    String? name,
    String? subtitle,
    String? description,
    String? cover,
    bool? subscribed,
    String? songsPlaylistId,
    List<TrackItem>? tracks,
    List<CatalogShelf>? shelves,
    bool? loading,
    String? error,
    bool clearError = false,
    int? openToken,
  }) {
    return ArtistDetailState(
      id: id,
      name: name ?? this.name,
      subtitle: subtitle ?? this.subtitle,
      description: description ?? this.description,
      cover: cover ?? this.cover,
      subscribed: subscribed ?? this.subscribed,
      songsPlaylistId: songsPlaylistId ?? this.songsPlaylistId,
      tracks: tracks ?? this.tracks,
      shelves: shelves ?? this.shelves,
      loading: loading ?? this.loading,
      error: clearError ? null : (error ?? this.error),
      openToken: openToken ?? this.openToken,
    );
  }
}

/// Search response returned by `search` and `taste_rerank_search`.
@immutable
class SearchResults {
  const SearchResults({this.top, this.entries = const <TrackItem>[]});

  factory SearchResults.fromJson(Map<String, dynamic> json) {
    final topMap = parseMap(json['top']);
    return SearchResults(
      top: topMap != null ? TrackItem.fromJson(topMap) : null,
      entries: _parseEntryList(json['entries']),
    );
  }

  final TrackItem? top;
  final List<TrackItem> entries;

  bool get isEmpty => top == null && entries.isEmpty;

  Map<String, dynamic> toJson() => <String, dynamic>{
    if (top != null) 'top': top!.toJson(),
    'entries': entries.map((e) => e.toJson()).toList(growable: false),
  };
}

/// Downloaded offline track entry matching Rust `OfflineTrackSnapshot`.
@immutable
class OfflineTrack {
  const OfflineTrack({
    required this.entry,
    this.sizeBytes = 0,
    this.downloadedAt = 0,
    this.hasLyrics = false,
    this.coverHash,
    this.mimeType,
  });

  factory OfflineTrack.fromJson(Map<String, dynamic> json) {
    final entryMap = parseMap(json['entry']);
    final entry = TrackItem.fromJson(entryMap ?? json);
    return OfflineTrack(
      entry: entry.copyWith(isOffline: true),
      sizeBytes: parseInt(json['sizeBytes'], fallback: 0, min: 0),
      downloadedAt: parseInt(json['downloadedAt'], fallback: 0, min: 0),
      hasLyrics: parseBool(json['hasLyrics']),
      coverHash: json['coverHash']?.toString(),
      mimeType: json['mimeType']?.toString(),
    );
  }

  final TrackItem entry;
  final int sizeBytes;
  final int downloadedAt;
  final bool hasLyrics;
  final String? coverHash;
  final String? mimeType;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'entry': entry.toJson(),
    'sizeBytes': sizeBytes,
    'downloadedAt': downloadedAt,
    'hasLyrics': hasLyrics,
    if (coverHash != null) 'coverHash': coverHash,
    if (mimeType != null) 'mimeType': mimeType,
  };
}

/// Downloaded offline collection matching Rust `OfflineCollectionSnapshot`.
@immutable
class OfflineCollection {
  const OfflineCollection({
    required this.id,
    required this.kind,
    required this.title,
    this.subtitle = '',
    this.artist = '',
    this.artistId,
    this.description = '',
    this.cover,
    this.coverHash,
    this.trackIds = const <String>[],
    this.downloadedCount = 0,
    this.totalCount = 0,
    this.downloadedAt = 0,
    this.sourceComplete = false,
    this.lastSyncedAt,
  });

  factory OfflineCollection.fromJson(Map<String, dynamic> json) {
    final rawTrackIds = json['trackIds'];
    final ids = <String>[];
    if (rawTrackIds is List<dynamic>) {
      for (final item in rawTrackIds) {
        final s = item?.toString().trim() ?? '';
        if (s.isNotEmpty) {
          ids.add(s);
        }
      }
    }
    return OfflineCollection(
      id: (json['id']?.toString() ?? '').trim(),
      kind: (json['kind']?.toString() ?? 'playlist').trim(),
      title: sanitizeDisplayText(json['title']?.toString() ?? '').trim(),
      subtitle: sanitizeDisplayText(json['subtitle']?.toString() ?? '').trim(),
      artist: sanitizeDisplayText(json['artist']?.toString() ?? '').trim(),
      artistId: json['artistId']?.toString(),
      description: sanitizeDisplayText(
        json['description']?.toString() ?? '',
      ).trim(),
      cover: json['cover']?.toString(),
      coverHash: json['coverHash']?.toString(),
      trackIds: List<String>.unmodifiable(ids),
      downloadedCount: parseInt(json['downloadedCount'], fallback: 0, min: 0),
      totalCount: parseInt(json['totalCount'], fallback: 0, min: 0),
      downloadedAt: parseInt(json['downloadedAt'], fallback: 0, min: 0),
      sourceComplete: parseBool(json['sourceComplete']),
      lastSyncedAt: parseNullableInt(json['lastSyncedAt']),
    );
  }

  final String id;
  final String kind;
  final String title;
  final String subtitle;
  final String artist;
  final String? artistId;
  final String description;
  final String? cover;
  final String? coverHash;
  final List<String> trackIds;
  final int downloadedCount;
  final int totalCount;
  final int downloadedAt;
  final bool sourceComplete;
  final int? lastSyncedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'kind': kind,
    'title': title,
    'subtitle': subtitle,
    'artist': artist,
    if (artistId != null) 'artistId': artistId,
    'description': description,
    if (cover != null) 'cover': cover,
    if (coverHash != null) 'coverHash': coverHash,
    'trackIds': trackIds,
    'downloadedCount': downloadedCount,
    'totalCount': totalCount,
    'downloadedAt': downloadedAt,
    'sourceComplete': sourceComplete,
    if (lastSyncedAt != null) 'lastSyncedAt': lastSyncedAt,
  };
}

/// Complete offline downloads snapshot returned by `offline_snapshot`.
@immutable
class OfflineSnapshot {
  const OfflineSnapshot({
    this.generation = 0,
    this.revision = 0,
    this.tracks = const <OfflineTrack>[],
    this.collections = const <OfflineCollection>[],
    this.queue = const <String>[],
    this.progress = const <String, int>{},
    this.totalBytes = 0,
    this.unavailableTrackIds = const <String>[],
  });

  factory OfflineSnapshot.fromJson(Map<String, dynamic> json) {
    final tracks = <OfflineTrack>[];
    for (final item in parseList(json['tracks'])) {
      final map = parseMap(item);
      if (map != null) {
        tracks.add(OfflineTrack.fromJson(map));
      }
    }

    final collections = <OfflineCollection>[];
    for (final item in parseList(json['collections'])) {
      final map = parseMap(item);
      if (map != null) {
        collections.add(OfflineCollection.fromJson(map));
      }
    }

    final queue = <String>[];
    for (final id in parseList(json['queue'])) {
      final s = id?.toString().trim() ?? '';
      if (s.isNotEmpty) {
        queue.add(s);
      }
    }

    final progress = <String, int>{};
    final rawProgress = json['progress'];
    if (rawProgress is Map) {
      rawProgress.forEach((Object? key, Object? value) {
        final pct = parseNullableInt(value);
        if (key != null && pct != null) {
          progress[key.toString()] = pct.clamp(0, 100);
        }
      });
    }

    final unavailable = <String>[];
    for (final id in parseList(json['unavailableTrackIds'])) {
      final s = id?.toString().trim() ?? '';
      if (s.isNotEmpty) {
        unavailable.add(s);
      }
    }

    return OfflineSnapshot(
      generation: parseInt(json['generation']),
      revision: parseInt(json['revision']),
      tracks: List<OfflineTrack>.unmodifiable(tracks),
      collections: List<OfflineCollection>.unmodifiable(collections),
      queue: List<String>.unmodifiable(queue),
      progress: Map<String, int>.unmodifiable(progress),
      totalBytes: parseInt(json['totalBytes'], fallback: 0, min: 0),
      unavailableTrackIds: List<String>.unmodifiable(unavailable),
    );
  }

  final int generation;
  final int revision;
  final List<OfflineTrack> tracks;
  final List<OfflineCollection> collections;
  final List<String> queue;
  final Map<String, int> progress;
  final int totalBytes;
  final List<String> unavailableTrackIds;

  Set<String> get downloadedTrackIds =>
      tracks.map((t) => t.entry.id).toSet();

  Map<String, dynamic> toJson() => <String, dynamic>{
    'generation': generation,
    'revision': revision,
    'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
    'collections': collections.map((c) => c.toJson()).toList(growable: false),
    'queue': queue,
    'progress': progress,
    'totalBytes': totalBytes,
    if (unavailableTrackIds.isNotEmpty)
      'unavailableTrackIds': unavailableTrackIds,
  };
}

/// Base64 offline cover image payload returned by `read_offline_cover`.
@immutable
class OfflineCoverBytes {
  const OfflineCoverBytes({required this.bytesBase64, required this.mimeType});

  factory OfflineCoverBytes.fromJson(Map<String, dynamic> json) {
    return OfflineCoverBytes(
      bytesBase64: (json['bytesBase64']?.toString() ?? '').trim(),
      mimeType: (json['mimeType']?.toString() ?? 'image/jpeg').trim(),
    );
  }

  final String bytesBase64;
  final String mimeType;

  /// Decodes base64 bytes strictly in memory; returns `null` if empty or invalid.
  Uint8List? tryDecodeBytes() {
    if (bytesBase64.isEmpty) {
      return null;
    }
    try {
      final decoded = base64Decode(bytesBase64);
      if (decoded.isEmpty) {
        return null;
      }
      return decoded;
    } on FormatException {
      return null;
    }
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'bytesBase64': bytesBase64,
    'mimeType': mimeType,
  };
}

List<TrackItem> _parseEntryList(Object? raw) {
  final list = <TrackItem>[];
  for (final item in parseList(raw)) {
    final map = parseMap(item);
    if (map != null) {
      list.add(TrackItem.fromJson(map));
    }
  }
  return List<TrackItem>.unmodifiable(list);
}
