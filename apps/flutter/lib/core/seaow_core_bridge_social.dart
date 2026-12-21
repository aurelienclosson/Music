import '../models/catalog.dart';
import '../models/social.dart';
import '../models/track.dart';
import 'seaow_core_bridge.dart';

/// Connect, Listen Together, Last.fm, and TasteEngine operations (25 ops).
extension SeaowCoreBridgeSocial on SeaowCoreBridge {
  // ---------------------------------------------------------------------------
  // Connect (8 ops)
  // ---------------------------------------------------------------------------

  Future<ConnectPairCreateResult> connectPairCreate({
    required String deviceId,
    required String deviceName,
    required ConnectPlatform kind,
  }) async {
    final data = await invokeRaw('connect_pair_create', <String, dynamic>{
      'deviceId': deviceId,
      'deviceName': deviceName,
      'kind': kind.wireValue,
    });
    return ConnectPairCreateResult.fromJson(asJsonMap(data));
  }

  Future<ConnectPairClaimResult> connectPairClaim({
    required String code,
    required String deviceId,
    required String deviceName,
    required ConnectPlatform kind,
  }) async {
    final data = await invokeRaw('connect_pair_claim', <String, dynamic>{
      'code': code,
      'deviceId': deviceId,
      'deviceName': deviceName,
      'kind': kind.wireValue,
    });
    return ConnectPairClaimResult.fromJson(asJsonMap(data));
  }

  Future<ConnectDevicesState> connectDevices(ConnectCredentials creds) async {
    final data = await invokeRaw('connect_devices', <String, dynamic>{
      'creds': creds.toJson(),
    });
    return ConnectDevicesState.fromJson(asJsonMap(data));
  }

  Future<ConnectDevicesState> connectUnlinkDevice({
    required ConnectCredentials creds,
    required String targetDeviceId,
  }) async {
    final data = await invokeRaw('connect_unlink_device', <String, dynamic>{
      'creds': creds.toJson(),
      'targetDeviceId': targetDeviceId,
    });
    return ConnectDevicesState.fromJson(asJsonMap(data));
  }

  Future<void> connectWsStart(ConnectCredentials creds) async {
    await invokeRaw('connect_ws_start', <String, dynamic>{
      'creds': creds.toJson(),
    });
  }

  Future<void> connectWsSend(Map<String, dynamic> frame) async {
    await invokeRaw('connect_ws_send', <String, dynamic>{'frame': frame});
  }

  Future<List<Map<String, dynamic>>> connectWsPollEvents() async {
    final data = await invokeRaw('connect_ws_poll_events');
    return parseMapList(data);
  }

  Future<void> connectWsStop() async {
    await invokeRaw('connect_ws_stop');
  }

  // ---------------------------------------------------------------------------
  // Listen Together (6 ops)
  // ---------------------------------------------------------------------------

  Future<String> generateTogetherShortCode() async {
    final data = await invokeRaw('generate_together_short_code');
    return data?.toString().trim() ?? '';
  }

  Future<TogetherDerivedRoom> deriveTogetherShortCode(String rawCode) async {
    final data = await invokeRaw('derive_together_short_code', <String, dynamic>{
      'rawCode': rawCode,
    });
    return TogetherDerivedRoom.fromJson(asJsonMap(data));
  }

  Future<void> togetherWsStart({
    required String roomId,
    required String roomKeyBase64url,
    required String localSenderId,
    required TogetherRole role,
    String? relayOverride,
    bool allowLocalhost = false,
  }) async {
    await invokeRaw('together_ws_start', <String, dynamic>{
      'roomSession': <String, dynamic>{
        'roomId': roomId,
        'roomKeyBase64url': roomKeyBase64url,
        'localSenderId': localSenderId,
        'role': role.wireValue,
        if (relayOverride != null && relayOverride.isNotEmpty)
          'relayOverride': relayOverride,
        'allowLocalhost': allowLocalhost,
      },
    });
  }

  Future<void> togetherWsSend(Map<String, dynamic> payload) async {
    await invokeRaw('together_ws_send', <String, dynamic>{'payload': payload});
  }

  Future<List<Map<String, dynamic>>> togetherWsPollEvents() async {
    final data = await invokeRaw('together_ws_poll_events');
    return parseMapList(data);
  }

  Future<void> togetherWsStop() async {
    await invokeRaw('together_ws_stop');
  }

  // ---------------------------------------------------------------------------
  // Last.fm (5 ops)
  // ---------------------------------------------------------------------------

  Future<String> lastFmLogin({
    required String username,
    required String password,
  }) async {
    final data = await invokeRaw('lastfm_login', <String, dynamic>{
      'username': username,
      'password': password,
    });
    return data?.toString().trim() ?? username;
  }

  Future<void> lastFmLogout() async {
    await invokeRaw('lastfm_logout');
  }

  Future<LastFmStatus> lastFmStatus() async {
    final data = await invokeRaw('lastfm_status');
    return LastFmStatus.fromJson(asJsonMap(data));
  }

  Future<void> lastFmUpdateNowPlaying(LastFmTrackPayload track) async {
    await invokeRaw('lastfm_update_now_playing', <String, dynamic>{
      'track': track.toJson(),
    });
  }

  Future<void> lastFmScrobble({
    required LastFmTrackPayload track,
    required int timestampSecs,
  }) async {
    await invokeRaw('lastfm_scrobble', <String, dynamic>{
      'track': track.toJson(),
      'timestampSecs': timestampSecs,
    });
  }

  // ---------------------------------------------------------------------------
  // TasteEngine (6 ops)
  // ---------------------------------------------------------------------------

  Future<void> tasteRecordSignal(ListeningSignalPayload signal) async {
    await invokeRaw('taste_record_signal', <String, dynamic>{
      'signal': signal.toJson(),
    });
  }

  Future<List<TrackItem>> tasteRankQueue({
    required List<TrackItem> candidates,
    String? currentTrackId,
    List<String> recentIds = const <String>[],
    int? hourOfDay,
  }) async {
    final data = await invokeRaw('taste_rank_queue', <String, dynamic>{
      'candidates': candidates
          .map((t) => t.toRecommendationCandidateJson())
          .toList(growable: false),
      'currentTrackId': ?currentTrackId,
      if (recentIds.isNotEmpty) 'recentIds': recentIds,
      'hourOfDay': (hourOfDay ?? DateTime.now().hour).clamp(0, 23),
    });
    return parseTrackList(data);
  }

  Future<SearchResults> tasteRerankSearch(
    SearchResults results, {
    int? hourOfDay,
  }) async {
    final data = await invokeRaw('taste_rerank_search', <String, dynamic>{
      'results': results.toJson(),
      'hourOfDay': (hourOfDay ?? DateTime.now().hour).clamp(0, 23),
    });
    return SearchResults.fromJson(asJsonMap(data));
  }

  Future<List<TrackItem>> tasteForYouNow({
    int limit = 12,
    int? hourOfDay,
  }) async {
    final data = await invokeRaw('taste_for_you_now', <String, dynamic>{
      'limit': limit,
      'hourOfDay': (hourOfDay ?? DateTime.now().hour).clamp(0, 23),
    });
    return parseTrackList(data);
  }

  Future<TrackItem?> tastePickNext({
    required List<TrackItem> candidates,
    String? currentTrackId,
    List<String> recentIds = const <String>[],
    int? hourOfDay,
  }) async {
    final data = await invokeRaw('taste_pick_next', <String, dynamic>{
      'candidates': candidates
          .map((t) => t.toRecommendationCandidateJson())
          .toList(growable: false),
      'currentTrackId': ?currentTrackId,
      if (recentIds.isNotEmpty) 'recentIds': recentIds,
      'hourOfDay': (hourOfDay ?? DateTime.now().hour).clamp(0, 23),
    });
    if (data == null) {
      return null;
    }
    final map = asJsonMap(data);
    if (map.isEmpty) {
      return null;
    }
    return TrackItem.fromJson(map);
  }

  Future<void> tasteReset() async {
    await invokeRaw('taste_reset');
  }
}
