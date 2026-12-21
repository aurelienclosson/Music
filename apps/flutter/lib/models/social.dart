import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import '../core/wire_keys.dart';
import 'json_parsers.dart';
import 'player_state.dart';
import 'track.dart';

/// Account subscription tier reported by `auth_snapshot`.
enum SubscriptionPlan {
  premium('premium'),
  free('free'),
  unknown('unknown');

  const SubscriptionPlan(this.wireValue);

  final String wireValue;

  static SubscriptionPlan parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'premium':
        return SubscriptionPlan.premium;
      case 'free':
        return SubscriptionPlan.free;
      default:
        return SubscriptionPlan.unknown;
    }
  }
}

/// Authenticated user snapshot returned by `auth_snapshot`.
@immutable
class AuthSnapshot {
  const AuthSnapshot({
    this.signedIn = false,
    this.accountId,
    this.fullName = '',
    this.handle,
    this.avatarUrl,
    this.channelId,
    this.plan = SubscriptionPlan.unknown,
    this.accountIndex = '0',
    this.pageId,
    this.sessionEpoch = 0,
  });

  factory AuthSnapshot.fromJson(Map<String, dynamic> json) {
    String? nonEmpty(Object? raw) {
      final s = raw?.toString().trim() ?? '';
      return s.isEmpty ? null : s;
    }

    return AuthSnapshot(
      signedIn: json['signedIn'] == true,
      accountId: nonEmpty(json['accountId']),
      fullName: sanitizeDisplayText(json['fullName']?.toString() ?? '').trim(),
      handle: sanitizeNullableDisplayText(nonEmpty(json['handle'])),
      avatarUrl: nonEmpty(json['avatarUrl']),
      channelId: nonEmpty(json['channelId']),
      plan: SubscriptionPlan.parse(json['plan']?.toString()),
      accountIndex: nonEmpty(json[WireKeys.authUser]) ?? '0',
      pageId: nonEmpty(json['pageId']),
      sessionEpoch: parseInt(json['sessionEpoch']),
    );
  }

  final bool signedIn;
  final String? accountId;
  final String fullName;
  final String? handle;
  final String? avatarUrl;
  final String? channelId;
  final SubscriptionPlan plan;
  final String accountIndex;
  final String? pageId;
  final int sessionEpoch;

  String get firstName => extractFirstName(fullName);

  String get initials => computeInitials(fullName.isNotEmpty ? fullName : handle);

  Map<String, dynamic> toJson() => <String, dynamic>{
    'signedIn': signedIn,
    if (accountId != null) 'accountId': accountId,
    'fullName': fullName,
    if (handle != null) 'handle': handle,
    if (avatarUrl != null) 'avatarUrl': avatarUrl,
    if (channelId != null) 'channelId': channelId,
    'plan': plan.wireValue,
    WireKeys.authUser: accountIndex,
    if (pageId != null) 'pageId': pageId,
    'sessionEpoch': sessionEpoch,
  };
}

/// Sign-out result returned by `sign_out`.
@immutable
class SignOutResult {
  const SignOutResult({
    this.previousAccountId,
    this.sessionEpoch = 0,
    this.purgeOfflineDownloads = true,
    this.haltPlayback = true,
  });

  factory SignOutResult.fromJson(Map<String, dynamic> json) {
    return SignOutResult(
      previousAccountId: json['previousAccountId']?.toString(),
      sessionEpoch: parseInt(json['sessionEpoch']),
      purgeOfflineDownloads: json['purgeOfflineVault'] != false,
      haltPlayback: json['haltPlayback'] != false,
    );
  }

  final String? previousAccountId;
  final int sessionEpoch;
  final bool purgeOfflineDownloads;
  final bool haltPlayback;
}

/// Platform kinds for multi-device remote pairing.
enum ConnectPlatform {
  android('android'),
  windows('windows'),
  linux('linux'),
  macos('macos'),
  web('web');

  const ConnectPlatform(this.wireValue);

  final String wireValue;

  static ConnectPlatform parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'android':
        return ConnectPlatform.android;
      case 'windows':
        return ConnectPlatform.windows;
      case 'linux':
        return ConnectPlatform.linux;
      case 'macos':
        return ConnectPlatform.macos;
      default:
        return ConnectPlatform.web;
    }
  }
}

/// Stored credentials for a paired device group.
@immutable
class ConnectCredentials {
  const ConnectCredentials({
    required this.groupId,
    required this.deviceId,
    required this.deviceToken,
    this.deviceName,
  });

  factory ConnectCredentials.fromJson(Map<String, dynamic> json) {
    return ConnectCredentials(
      groupId: (json['groupId']?.toString() ?? '').trim(),
      deviceId: (json['deviceId']?.toString() ?? '').trim(),
      deviceToken: (json['deviceToken']?.toString() ?? '').trim(),
      deviceName: sanitizeNullableDisplayText(json['deviceName']?.toString()),
    );
  }

  final String groupId;
  final String deviceId;
  final String deviceToken;
  final String? deviceName;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'groupId': groupId,
    'deviceId': deviceId,
    'deviceToken': deviceToken,
    if (deviceName != null) 'deviceName': deviceName,
  };
}

/// Remote playback snapshot published over multi-device sync.
@immutable
class ConnectPlaybackSnapshot {
  const ConnectPlaybackSnapshot({
    this.trackId,
    this.title = '',
    this.artist = '',
    this.album = '',
    this.cover,
    this.hue = 0,
    this.playing = false,
    this.positionSeconds = 0.0,
    this.durationSeconds = 0.0,
    this.volume = 100,
    this.shuffleMode = ShuffleMode.off,
    this.repeatMode = RepeatMode.off,
    this.outputName = '',
    this.queue = const <TrackItem>[],
    this.queueIndex = 0,
    this.priorityCount = 0,
    this.updatedAt = 0,
  });

  factory ConnectPlaybackSnapshot.fromJson(Map<String, dynamic> json) {
    final queue = <TrackItem>[];
    for (final item in parseList(json['queue'])) {
      final map = parseMap(item);
      if (map != null) {
        queue.add(TrackItem.fromJson(map));
      }
    }
    return ConnectPlaybackSnapshot(
      trackId: json['trackId']?.toString(),
      title: sanitizeDisplayText(parseString(json['title'])).trim(),
      artist: sanitizeDisplayText(parseString(json['artist'])).trim(),
      album: sanitizeDisplayText(parseString(json['album'])).trim(),
      cover: json['cover']?.toString(),
      hue: parseInt(json['hue']),
      playing: parseBool(json['playing']),
      positionSeconds: parseDouble(json['position'], fallback: 0.0, min: 0.0),
      durationSeconds: parseDouble(json['duration'], fallback: 0.0, min: 0.0),
      volume: parseRoundedInt(json['volume'], fallback: 100, min: 0, max: 100),
      shuffleMode: ShuffleMode.parse(json['shuffleMode']?.toString()),
      repeatMode: RepeatMode.parse(
        (json['repeat'] ?? json['repeatMode'])?.toString(),
      ),
      outputName: sanitizeDisplayText(parseString(json['outputName'])).trim(),
      queue: List<TrackItem>.unmodifiable(queue),
      queueIndex: parseInt(json['queueIndex'], fallback: 0, min: 0),
      priorityCount: parseInt(json['priorityCount'], fallback: 0, min: 0),
      updatedAt: parseInt(json['updatedAt']),
    );
  }

  final String? trackId;
  final String title;
  final String artist;
  final String album;
  final String? cover;
  final int hue;
  final bool playing;
  final double positionSeconds;
  final double durationSeconds;
  final int volume;
  final ShuffleMode shuffleMode;
  final RepeatMode repeatMode;
  final String outputName;
  final List<TrackItem> queue;
  final int queueIndex;
  final int priorityCount;
  final int updatedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    if (trackId != null) 'trackId': trackId,
    'title': title,
    'artist': artist,
    'album': album,
    if (cover != null) 'cover': cover,
    'hue': hue,
    'playing': playing,
    'position': positionSeconds,
    'duration': durationSeconds,
    'volume': volume,
    'shuffleMode': shuffleMode.wireValue,
    'repeat': repeatMode.wireValue,
    'outputName': outputName,
    'queue': queue
        .map(
          (t) => <String, dynamic>{
            'id': t.id,
            'title': t.title,
            'artist': t.artist,
            'album': t.album,
            if (t.cover != null) 'cover': t.cover,
            'duration': t.durationSeconds,
            'hue': t.hue,
          },
        )
        .toList(growable: false),
    'queueIndex': queueIndex,
    'priorityCount': priorityCount,
    'updatedAt': updatedAt,
  };
}

/// Paired remote device descriptor returned by `connect_devices`.
@immutable
class ConnectDevice {
  const ConnectDevice({
    required this.deviceId,
    required this.deviceName,
    required this.platform,
    this.online = false,
    this.createdAt,
    this.lastSeenAt,
    this.playback,
  });

  factory ConnectDevice.fromJson(Map<String, dynamic> json) {
    final playbackMap = parseMap(json['playback']);
    return ConnectDevice(
      deviceId: parseString(json['deviceId']).trim(),
      deviceName: sanitizeDisplayText(parseString(json['deviceName'])).trim(),
      platform: ConnectPlatform.parse(json['platform']?.toString()),
      online: parseBool(json['online']),
      createdAt: parseNullableInt(json['createdAt']),
      lastSeenAt: parseNullableInt(json['lastSeenAt']),
      playback: playbackMap != null
          ? ConnectPlaybackSnapshot.fromJson(playbackMap)
          : null,
    );
  }

  final String deviceId;
  final String deviceName;
  final ConnectPlatform platform;
  final bool online;
  final int? createdAt;
  final int? lastSeenAt;
  final ConnectPlaybackSnapshot? playback;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'deviceId': deviceId,
    'deviceName': deviceName,
    'platform': platform.wireValue,
    'online': online,
    if (createdAt != null) 'createdAt': createdAt,
    if (lastSeenAt != null) 'lastSeenAt': lastSeenAt,
    if (playback != null) 'playback': playback!.toJson(),
  };
}

/// Result of creating a 6-character + QR pairing code.
@immutable
class ConnectPairCreateResult {
  const ConnectPairCreateResult({
    required this.groupId,
    required this.deviceId,
    this.deviceToken,
    required this.code,
    required this.qrUri,
    required this.expiresAt,
    this.activeDeviceId,
    this.devices = const <ConnectDevice>[],
    this.serverTime = 0,
  });

  factory ConnectPairCreateResult.fromJson(Map<String, dynamic> json) {
    return ConnectPairCreateResult(
      groupId: parseString(json['groupId']).trim(),
      deviceId: parseString(json['deviceId']).trim(),
      deviceToken: json['deviceToken']?.toString(),
      code: parseString(json['code']).trim(),
      qrUri: parseString(json['qrUri']).trim(),
      expiresAt: parseInt(json['expiresAt']),
      activeDeviceId: json['activeDeviceId']?.toString(),
      devices: _parseDevices(json['devices']),
      serverTime: parseInt(json['serverTime']),
    );
  }

  final String groupId;
  final String deviceId;
  final String? deviceToken;
  final String code;
  final String qrUri;
  final int expiresAt;
  final String? activeDeviceId;
  final List<ConnectDevice> devices;
  final int serverTime;
}

/// Result of claiming an existing 6-character pairing code.
@immutable
class ConnectPairClaimResult {
  const ConnectPairClaimResult({
    required this.groupId,
    required this.deviceId,
    required this.deviceToken,
    this.activeDeviceId,
    this.devices = const <ConnectDevice>[],
    this.serverTime = 0,
  });

  factory ConnectPairClaimResult.fromJson(Map<String, dynamic> json) {
    return ConnectPairClaimResult(
      groupId: parseString(json['groupId']).trim(),
      deviceId: parseString(json['deviceId']).trim(),
      deviceToken: parseString(json['deviceToken']).trim(),
      activeDeviceId: json['activeDeviceId']?.toString(),
      devices: _parseDevices(json['devices']),
      serverTime: parseInt(json['serverTime']),
    );
  }

  final String groupId;
  final String deviceId;
  final String deviceToken;
  final String? activeDeviceId;
  final List<ConnectDevice> devices;
  final int serverTime;

  ConnectCredentials toCredentials({String? deviceName}) {
    return ConnectCredentials(
      groupId: groupId,
      deviceId: deviceId,
      deviceToken: deviceToken,
      deviceName: deviceName,
    );
  }
}

/// Paired device list response returned by `connect_devices` & `connect_unlink_device`.
@immutable
class ConnectDevicesState {
  const ConnectDevicesState({
    this.activeDeviceId,
    this.devices = const <ConnectDevice>[],
    this.serverTime = 0,
  });

  factory ConnectDevicesState.fromJson(Map<String, dynamic> json) {
    return ConnectDevicesState(
      activeDeviceId: json['activeDeviceId']?.toString(),
      devices: _parseDevices(json['devices']),
      serverTime: parseInt(json['serverTime']),
    );
  }

  final String? activeDeviceId;
  final List<ConnectDevice> devices;
  final int serverTime;
}

/// Listen Together participant role.
enum TogetherRole {
  leader('leader'),
  peer('peer');

  const TogetherRole(this.wireValue);

  final String wireValue;
}

/// Derived Listen Together room parameters returned by `derive_together_short_code`.
@immutable
class TogetherDerivedRoom {
  const TogetherDerivedRoom({
    required this.canonicalCode,
    required this.relayServer,
    required this.roomId,
    required this.roomKeyBase64url,
  });

  factory TogetherDerivedRoom.fromJson(Map<String, dynamic> json) {
    return TogetherDerivedRoom(
      canonicalCode: (json['canonicalCode']?.toString() ?? '').trim(),
      relayServer: (json['relayServer']?.toString() ?? '').trim(),
      roomId: (json['roomId']?.toString() ?? '').trim(),
      roomKeyBase64url: (json['roomKeyBase64url']?.toString() ?? '').trim(),
    );
  }

  final String canonicalCode;
  final String relayServer;
  final String roomId;
  final String roomKeyBase64url;
}

/// Active Listen Together room state.
@immutable
class TogetherSessionState {
  const TogetherSessionState({
    required this.canonicalCode,
    required this.roomId,
    required this.roomKeyBase64url,
    required this.relayServer,
    required this.localSenderId,
    required this.role,
    this.connected = false,
    this.peers = const <String, String>{},
  });

  final String canonicalCode;
  final String roomId;
  final String roomKeyBase64url;
  final String relayServer;
  final String localSenderId;
  final TogetherRole role;
  final bool connected;
  final Map<String, String> peers;

  int get participantCount => peers.length + 1;

  TogetherSessionState copyWith({
    bool? connected,
    Map<String, String>? peers,
  }) {
    return TogetherSessionState(
      canonicalCode: canonicalCode,
      roomId: roomId,
      roomKeyBase64url: roomKeyBase64url,
      relayServer: relayServer,
      localSenderId: localSenderId,
      role: role,
      connected: connected ?? this.connected,
      peers: peers ?? this.peers,
    );
  }
}

/// Last.fm scrobbling status returned by `lastfm_status`.
@immutable
class LastFmStatus {
  const LastFmStatus({
    this.connected = false,
    this.username,
    this.configured = true,
    this.pendingScrobbles = 0,
  });

  factory LastFmStatus.fromJson(Map<String, dynamic> json) {
    final userRaw = sanitizeNullableDisplayText(
      json['username']?.toString(),
    )?.trim();
    return LastFmStatus(
      connected: parseBool(json['connected']),
      username: userRaw == null || userRaw.isEmpty ? null : userRaw,
      configured: json['configured'] != false,
      pendingScrobbles: parseInt(json['pendingScrobbles'], fallback: 0, min: 0),
    );
  }

  final bool connected;
  final String? username;
  final bool configured;
  final int pendingScrobbles;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'connected': connected,
    if (username != null) 'username': username,
    'configured': configured,
    'pendingScrobbles': pendingScrobbles,
  };
}

/// Track payload for Last.fm now-playing and scrobble calls.
@immutable
class LastFmTrackPayload {
  const LastFmTrackPayload({
    required this.artist,
    required this.track,
    this.album,
    this.durationSecs,
  });

  final String artist;
  final String track;
  final String? album;
  final int? durationSecs;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'artist': artist,
    'track': track,
    if (album != null && album!.isNotEmpty) 'album': album,
    if (durationSecs != null && durationSecs! > 0) 'durationSecs': durationSecs,
  };
}

/// Listening feedback signal kinds sent to recommendation ranking.
enum ListeningSignalKind {
  completed('completed'),
  replayed('replayed'),
  liked('liked'),
  manualSearchPick('manualSearchPick'),
  fastSkip('fastSkip'),
  lateSkip('lateSkip');

  const ListeningSignalKind(this.wireValue);

  final String wireValue;
}

/// Listening feedback event serialized for `taste_record_signal`.
@immutable
class ListeningSignalPayload {
  const ListeningSignalPayload({
    required this.kind,
    required this.track,
    required this.hourOfDay,
    this.listenedSecs,
    this.timestampSecs,
  });

  final ListeningSignalKind kind;
  final TrackItem track;
  final int hourOfDay;
  final int? listenedSecs;
  final int? timestampSecs;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'kind': kind.wireValue,
    'track': track.toRecommendationCandidateJson(),
    'context': <String, dynamic>{'hourOfDay': hourOfDay.clamp(0, 23)},
    if (listenedSecs != null) 'listenedSecs': listenedSecs,
    if (timestampSecs != null) 'timestampSecs': timestampSecs,
  };
}

List<ConnectDevice> _parseDevices(Object? raw) {
  final devices = <ConnectDevice>[];
  for (final item in parseList(raw)) {
    final map = parseMap(item);
    if (map != null) {
      devices.add(ConnectDevice.fromJson(map));
    }
  }
  return List<ConnectDevice>.unmodifiable(devices);
}
