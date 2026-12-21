import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import 'json_parsers.dart';

/// Canonical catalog entry kinds matching Rust `catalog::model::Kind`.
enum CatalogItemKind {
  track('track'),
  episode('episode'),
  album('album'),
  playlist('playlist'),
  artist('artist'),
  profile('profile'),
  podcast('podcast'),
  other('other');

  const CatalogItemKind(this.wireValue);

  final String wireValue;

  static CatalogItemKind parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'track':
        return CatalogItemKind.track;
      case 'episode':
        return CatalogItemKind.episode;
      case 'album':
        return CatalogItemKind.album;
      case 'playlist':
        return CatalogItemKind.playlist;
      case 'artist':
        return CatalogItemKind.artist;
      case 'profile':
        return CatalogItemKind.profile;
      case 'podcast':
        return CatalogItemKind.podcast;
      default:
        return CatalogItemKind.other;
    }
  }
}

/// Artist credit attached to a track or collection entry.
@immutable
class ArtistCredit {
  const ArtistCredit({required this.id, required this.name});

  factory ArtistCredit.fromJson(Map<String, dynamic> json) {
    return ArtistCredit(
      id: (json['id']?.toString() ?? '').trim(),
      name: sanitizeDisplayText(json['name']?.toString() ?? '').trim(),
    );
  }

  final String id;
  final String name;

  Map<String, dynamic> toJson() => <String, dynamic>{'id': id, 'name': name};

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is ArtistCredit && id == other.id && name == other.name;
  }

  @override
  int get hashCode => Object.hash(id, name);
}

/// Unified domain model for tracks, episodes, and catalog entries.
@immutable
class TrackItem {
  const TrackItem({
    this.kind = CatalogItemKind.track,
    required this.id,
    required this.title,
    this.subtitle = '',
    this.artist = '',
    this.artistId,
    this.artists = const <ArtistCredit>[],
    this.album = '',
    this.albumId,
    this.cover,
    this.durationSeconds = 0,
    this.explicit = false,
    this.hasVideoClip = false,
    this.setVideoId,
    this.isLiked = false,
    this.isOffline = false,
    this.offlinePath,
  });

  factory TrackItem.fromJson(Map<String, dynamic> json) {
    final parsedArtists = <ArtistCredit>[];
    for (final item in parseList(json['artists'])) {
      final map = parseMap(item);
      if (map != null) {
        parsedArtists.add(ArtistCredit.fromJson(map));
      }
    }
    final durationRaw =
        json['duration'] ?? json['durationSeconds'] ?? json['durationSecs'];
    final duration = parseRoundedInt(
      durationRaw,
      fallback: 0,
      min: 0,
      max: 864000,
    );
    final rawKind = json['kind'];
    final kind = rawKind == null
        ? CatalogItemKind.track
        : CatalogItemKind.parse(rawKind.toString());

    return TrackItem(
      kind: kind,
      id: parseString(json['id']).trim(),
      title: sanitizeDisplayText(parseString(json['title'])).trim(),
      subtitle: sanitizeDisplayText(parseString(json['subtitle'])).trim(),
      artist: sanitizeDisplayText(parseString(json['artist'])).trim(),
      artistId: parseNullableString(json['artistId']),
      artists: List<ArtistCredit>.unmodifiable(parsedArtists),
      album: sanitizeDisplayText(parseString(json['album'])).trim(),
      albumId: parseNullableString(json['albumId']),
      cover: parseNullableString(json['cover'] ?? json['coverUrl']),
      durationSeconds: duration,
      explicit: parseBool(json['explicit']),
      hasVideoClip: parseBool(json['hasVideoClip']),
      setVideoId: parseNullableString(json['setVideoId']),
      isLiked: parseBool(json['isLiked']),
      isOffline: parseBool(json['isOffline']),
      offlinePath: parseNullableString(json['offlinePath']),
    );
  }

  final CatalogItemKind kind;
  final String id;
  final String title;
  final String subtitle;
  final String artist;
  final String? artistId;
  final List<ArtistCredit> artists;
  final String album;
  final String? albumId;
  final String? cover;
  final int durationSeconds;
  final bool explicit;
  final bool hasVideoClip;
  final String? setVideoId;
  final bool isLiked;
  final bool isOffline;
  final String? offlinePath;

  bool get isPlayable =>
      kind == CatalogItemKind.track || kind == CatalogItemKind.episode;

  /// Synthesizes a single-element artist list when Rust omits `artists` for
  /// single-artist entries.
  List<ArtistCredit> get effectiveArtists {
    if (artists.isNotEmpty) {
      return artists;
    }
    if (artist.isNotEmpty) {
      return <ArtistCredit>[ArtistCredit(id: artistId ?? '', name: artist)];
    }
    return const <ArtistCredit>[];
  }

  int get hue => stableHueForId(id.isEmpty ? title : id);

  Map<String, dynamic> toJson() {
    return <String, dynamic>{
      'kind': kind.wireValue,
      'id': id,
      'title': title,
      if (subtitle.isNotEmpty) 'subtitle': subtitle,
      if (cover != null) 'cover': cover,
      if (artist.isNotEmpty) 'artist': artist,
      if (artistId != null) 'artistId': artistId,
      if (artists.isNotEmpty)
        'artists': artists.map((a) => a.toJson()).toList(growable: false),
      if (album.isNotEmpty) 'album': album,
      if (albumId != null) 'albumId': albumId,
      if (durationSeconds > 0) 'duration': durationSeconds,
      if (explicit) 'explicit': true,
      if (hasVideoClip) 'hasVideoClip': true,
      if (setVideoId != null) 'setVideoId': setVideoId,
    };
  }

  /// Canonical JSON payload for `taste_*` ranking/signal operations.
  Map<String, dynamic> toRecommendationCandidateJson() {
    return <String, dynamic>{
      'id': id,
      'title': title,
      'artist': artist,
      'album': album,
      'durationSecs': durationSeconds,
      if (cover != null) 'coverUrl': cover,
      'hasVideoClip': hasVideoClip,
    };
  }

  /// Canonical JSON payload for Android native player queue handoff.
  Map<String, dynamic> toMobilePlayerJson() {
    return <String, dynamic>{
      'id': id,
      'title': title,
      'artist': artist,
      'album': album,
      if (cover != null) 'cover': cover,
      'durationSeconds': durationSeconds,
      'hue': hue,
      if (artistId != null) 'artistId': artistId,
      if (albumId != null) 'albumId': albumId,
      if (setVideoId != null) 'setVideoId': setVideoId,
      'isLiked': isLiked,
      'hasVideoClip': hasVideoClip,
      if (offlinePath != null) 'offlinePath': offlinePath,
    };
  }

  TrackItem copyWith({
    CatalogItemKind? kind,
    String? id,
    String? title,
    String? subtitle,
    String? artist,
    String? artistId,
    List<ArtistCredit>? artists,
    String? album,
    String? albumId,
    String? cover,
    int? durationSeconds,
    bool? explicit,
    bool? hasVideoClip,
    String? setVideoId,
    bool? isLiked,
    bool? isOffline,
    String? offlinePath,
  }) {
    return TrackItem(
      kind: kind ?? this.kind,
      id: id ?? this.id,
      title: title ?? this.title,
      subtitle: subtitle ?? this.subtitle,
      artist: artist ?? this.artist,
      artistId: artistId ?? this.artistId,
      artists: artists ?? this.artists,
      album: album ?? this.album,
      albumId: albumId ?? this.albumId,
      cover: cover ?? this.cover,
      durationSeconds: durationSeconds ?? this.durationSeconds,
      explicit: explicit ?? this.explicit,
      hasVideoClip: hasVideoClip ?? this.hasVideoClip,
      setVideoId: setVideoId ?? this.setVideoId,
      isLiked: isLiked ?? this.isLiked,
      isOffline: isOffline ?? this.isOffline,
      offlinePath: offlinePath ?? this.offlinePath,
    );
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is TrackItem &&
            kind == other.kind &&
            id == other.id &&
            title == other.title &&
            subtitle == other.subtitle &&
            artist == other.artist &&
            artistId == other.artistId &&
            listEquals(artists, other.artists) &&
            album == other.album &&
            albumId == other.albumId &&
            cover == other.cover &&
            durationSeconds == other.durationSeconds &&
            explicit == other.explicit &&
            hasVideoClip == other.hasVideoClip &&
            setVideoId == other.setVideoId &&
            isLiked == other.isLiked &&
            isOffline == other.isOffline &&
            offlinePath == other.offlinePath;
  }

  @override
  int get hashCode => Object.hash(
    kind,
    id,
    title,
    subtitle,
    artist,
    artistId,
    Object.hashAll(artists),
    album,
    albumId,
    cover,
    durationSeconds,
    explicit,
    hasVideoClip,
    setVideoId,
    isLiked,
    isOffline,
    offlinePath,
  );
}

/// Single lyric line with optional millisecond start timestamp.
@immutable
class LyricLine {
  const LyricLine({required this.text, this.startMs});

  factory LyricLine.fromJson(Map<String, dynamic> json) {
    return LyricLine(
      text: sanitizeDisplayText(parseString(json['text'])),
      startMs: parseNullableRoundedInt(json['startMs']),
    );
  }

  final String text;
  final int? startMs;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'text': text,
    if (startMs != null) 'startMs': startMs,
  };

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is LyricLine && text == other.text && startMs == other.startMs;
  }

  @override
  int get hashCode => Object.hash(text, startMs);
}

/// Lyrics payload returned by the core `lyrics` operation.
@immutable
class LyricsData {
  const LyricsData({
    this.lines = const <LyricLine>[],
    this.synced = false,
    this.source,
  });

  factory LyricsData.fromJson(Map<String, dynamic> json) {
    final lines = <LyricLine>[];
    for (final item in parseList(json['lines'])) {
      final map = parseMap(item);
      if (map != null) {
        lines.add(LyricLine.fromJson(map));
      }
    }
    final sourceRaw = sanitizeNullableDisplayText(
      json['source']?.toString(),
    )?.trim();
    return LyricsData(
      lines: List<LyricLine>.unmodifiable(lines),
      synced: parseBool(json['synced']),
      source: sourceRaw == null || sourceRaw.isEmpty ? null : sourceRaw,
    );
  }

  final List<LyricLine> lines;
  final bool synced;
  final String? source;

  bool get isEmpty => lines.isEmpty;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'lines': lines.map((line) => line.toJson()).toList(growable: false),
    'synced': synced,
    if (source != null) 'source': source,
  };
}

/// Playlist membership choice returned by `playlists_for`.
@immutable
class PlaylistChoice {
  const PlaylistChoice({
    required this.id,
    required this.title,
    required this.contains,
  });

  factory PlaylistChoice.fromJson(Map<String, dynamic> json) {
    return PlaylistChoice(
      id: (json['id']?.toString() ?? '').trim(),
      title: sanitizeDisplayText(json['title']?.toString() ?? '').trim(),
      contains: json['contains'] == true,
    );
  }

  final String id;
  final String title;
  final bool contains;

  PlaylistChoice copyWith({String? id, String? title, bool? contains}) {
    return PlaylistChoice(
      id: id ?? this.id,
      title: title ?? this.title,
      contains: contains ?? this.contains,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'title': title,
    'contains': contains,
  };
}

/// Resolved audio stream metadata returned by `resolve_audio_stream`.
@immutable
class ResolvedAudioStream {
  const ResolvedAudioStream({
    required this.trackId,
    this.isOffline = false,
    this.offlinePackagePath,
    this.mimeType,
    this.totalBytes,
    this.chunkSize,
    this.url,
    this.userAgent,
    this.expiresAt,
    this.pingUrl,
  });

  factory ResolvedAudioStream.fromJson(Map<String, dynamic> json) {
    return ResolvedAudioStream(
      trackId: parseString(json['trackId']).trim(),
      isOffline: parseBool(json['isOffline']),
      offlinePackagePath: json['offlineSeaoPath']?.toString(),
      mimeType: json['mimeType']?.toString(),
      totalBytes: parseNullableInt(json['totalBytes']),
      chunkSize: parseNullableInt(json['chunkSize']),
      url: json['url']?.toString(),
      userAgent: json['userAgent']?.toString(),
      expiresAt: parseNullableInt(json['expiresAt']),
      pingUrl: json['pingUrl']?.toString(),
    );
  }

  final String trackId;
  final bool isOffline;
  final String? offlinePackagePath;
  final String? mimeType;
  final int? totalBytes;
  final int? chunkSize;
  final String? url;
  final String? userAgent;
  final int? expiresAt;
  final String? pingUrl;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'trackId': trackId,
    'isOffline': isOffline,
    if (offlinePackagePath != null) 'offlineSeaoPath': offlinePackagePath,
    if (mimeType != null) 'mimeType': mimeType,
    if (totalBytes != null) 'totalBytes': totalBytes,
    if (chunkSize != null) 'chunkSize': chunkSize,
    if (url != null) 'url': url,
    if (userAgent != null) 'userAgent': userAgent,
    if (expiresAt != null) 'expiresAt': expiresAt,
    if (pingUrl != null) 'pingUrl': pingUrl,
  };
}

/// Resolved muted video clip stream returned by `resolve_video_stream`.
@immutable
class ResolvedVideoStream {
  const ResolvedVideoStream({
    required this.videoUrl,
    this.audioUrl,
    required this.userAgent,
    this.pingUrl,
  });

  factory ResolvedVideoStream.fromJson(Map<String, dynamic> json) {
    return ResolvedVideoStream(
      videoUrl: (json['videoUrl']?.toString() ?? '').trim(),
      audioUrl: json['audioUrl']?.toString(),
      userAgent: (json['userAgent']?.toString() ?? '').trim(),
      pingUrl: json['pingUrl']?.toString(),
    );
  }

  final String videoUrl;
  final String? audioUrl;
  final String userAgent;
  final String? pingUrl;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'videoUrl': videoUrl,
    if (audioUrl != null) 'audioUrl': audioUrl,
    'userAgent': userAgent,
    if (pingUrl != null) 'pingUrl': pingUrl,
  };
}
