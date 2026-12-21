import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../models/track.dart';
import 'seaow_core_transport.dart';
import 'wire_keys.dart';

export 'seaow_core_bridge_desktop.dart';
export 'seaow_core_bridge_social.dart';
export 'seaow_core_exception.dart';
export 'seaow_core_transport.dart';

/// Strongly typed Dart bridge over [SeaowCoreTransport] exposing all 102 Rust
/// core C-ABI operations while automatically injecting the active `lang`.
class SeaowCoreBridge {
  SeaowCoreBridge({
    required this.transport,
    SeaowLocale initialLocale = SeaowLocale.fr,
  }) : _locale = initialLocale;

  final SeaowCoreTransport transport;
  SeaowLocale _locale;

  SeaowLocale get locale => _locale;
  String get languageCode => _locale.code;
  bool get isDisposed => transport.isDisposed;
  bool get isOpen => transport.isOpen;

  void setLanguage(String? lang) {
    _locale = SeaowLocale.parse(lang);
  }

  void setLocale(SeaowLocale locale) {
    _locale = locale;
  }

  Future<String> version() => transport.version();

  Future<int> open({required String localDir, required String configDir}) {
    return transport.open(localDir: localDir, configDir: configDir);
  }

  Future<void> close() => transport.close();

  Future<void> dispose() => transport.dispose();

  /// Raw invocation helper injecting active `lang` unless explicitly provided.
  Future<dynamic> invokeRaw(
    String op, [
    Map<String, dynamic>? args,
    bool dedicatedIsolate = false,
  ]) {
    final merged = <String, dynamic>{
      'lang': _locale.code,
      ...?args,
    };
    return transport.invoke(op, merged, dedicatedIsolate);
  }

  // ---------------------------------------------------------------------------
  // Auth (5 ops)
  // ---------------------------------------------------------------------------

  Future<AuthSnapshot> authSnapshot() async {
    final data = await invokeRaw('auth_snapshot');
    return AuthSnapshot.fromJson(asJsonMap(data));
  }

  Future<AuthSnapshot> verifyAndCommitCookies({
    required String cookieHeader,
    String? accountIndex,
    String? pageId,
    int cookieScopeVersion = 1,
  }) async {
    final data = await invokeRaw('verify_and_commit_cookies', <String, dynamic>{
      'cookieHeader': cookieHeader,
      WireKeys.authUser: ?accountIndex,
      'pageId': ?pageId,
      'cookieScopeVersion': cookieScopeVersion,
    });
    return AuthSnapshot.fromJson(asJsonMap(data));
  }

  Future<AuthSnapshot> refreshSession() async {
    final data = await invokeRaw('refresh_session');
    return AuthSnapshot.fromJson(asJsonMap(data));
  }

  Future<SignOutResult> signOut() async {
    final data = await invokeRaw('sign_out');
    return SignOutResult.fromJson(asJsonMap(data));
  }

  Future<String?> offlineVaultKey() async {
    final data = await invokeRaw('offline_vault_key');
    final s = data?.toString().trim() ?? '';
    return s.isEmpty ? null : s;
  }

  // ---------------------------------------------------------------------------
  // Catalog & Mutations (20 ops)
  // ---------------------------------------------------------------------------

  Future<CatalogPage> home({String? lang}) async {
    final data = await invokeRaw('home', <String, dynamic>{
      'lang': ?lang,
    });
    return CatalogPage.fromJson(asJsonMap(data));
  }

  Future<CatalogPage> browse(String section, {String? lang}) async {
    final data = await invokeRaw('browse', <String, dynamic>{
      'section': section,
      'lang': ?lang,
    });
    return CatalogPage.fromJson(asJsonMap(data));
  }

  Future<CatalogPage> page({
    required String kind,
    required String id,
    String? lang,
  }) async {
    final data = await invokeRaw('page', <String, dynamic>{
      'kind': kind,
      'id': id,
      'lang': ?lang,
    });
    return CatalogPage.fromJson(asJsonMap(data));
  }

  Future<CatalogPage> continuePage(String token, {String? lang}) async {
    final data = await invokeRaw('continue_page', <String, dynamic>{
      'token': token,
      'lang': ?lang,
    });
    return CatalogPage.fromJson(asJsonMap(data));
  }

  Future<List<TrackItem>> library({String? lang}) async {
    final data = await invokeRaw('library', <String, dynamic>{
      'lang': ?lang,
    });
    return parseTrackList(data);
  }

  Future<CatalogPage> history({String? lang}) async {
    final data = await invokeRaw('history', <String, dynamic>{
      'lang': ?lang,
    });
    return CatalogPage.fromJson(asJsonMap(data));
  }

  Future<List<TrackItem>> playlistTracks(String id, {String? lang}) async {
    final data = await invokeRaw('playlist_tracks', <String, dynamic>{
      'id': id,
      'lang': ?lang,
    });
    return parseTrackList(data);
  }

  Future<SearchResults> search(String query, {String? lang}) async {
    final data = await invokeRaw('search', <String, dynamic>{
      'query': query,
      'lang': ?lang,
    });
    return SearchResults.fromJson(asJsonMap(data));
  }

  Future<List<String>> suggest(String query, {String? lang}) async {
    final data = await invokeRaw('suggest', <String, dynamic>{
      'query': query,
      'lang': ?lang,
    });
    if (data is! List<dynamic>) {
      return const <String>[];
    }
    return data
        .map((item) => item?.toString().trim() ?? '')
        .where((s) => s.isNotEmpty)
        .toList(growable: false);
  }

  Future<LyricsData> lyrics({
    required String id,
    String? title,
    String? artist,
    String? album,
    int? durationSecs,
    String? lang,
  }) async {
    final data = await invokeRaw('lyrics', <String, dynamic>{
      'id': id,
      'title': ?title,
      'artist': ?artist,
      'album': ?album,
      if (durationSecs != null && durationSecs > 0) 'durationSecs': durationSecs,
      'lang': ?lang,
    });
    return LyricsData.fromJson(asJsonMap(data));
  }

  Future<void> setLike({
    required String videoId,
    required String status,
  }) async {
    await invokeRaw('set_like', <String, dynamic>{
      'videoId': videoId,
      'status': status,
    });
  }

  Future<void> saveToLibrary({
    required String playlistId,
    required bool save,
  }) async {
    await invokeRaw('save_to_library', <String, dynamic>{
      'playlistId': playlistId,
      'save': save,
    });
  }

  Future<void> toggleSubscribe({
    required String channelId,
    required bool subscribe,
  }) async {
    await invokeRaw('toggle_subscribe', <String, dynamic>{
      'channelId': channelId,
      'subscribe': subscribe,
    });
  }

  Future<String> playlistCreate({
    required String title,
    String description = '',
    String privacy = 'PRIVATE',
    String? initialVideoId,
  }) async {
    final data = await invokeRaw('playlist_create', <String, dynamic>{
      'title': title,
      'description': description,
      'privacy': privacy,
      if (initialVideoId != null && initialVideoId.isNotEmpty)
        'initialVideoId': initialVideoId,
    });
    return data?.toString().trim() ?? '';
  }

  Future<void> playlistDelete(String playlistId) async {
    await invokeRaw('playlist_delete', <String, dynamic>{
      'playlistId': playlistId,
    });
  }

  Future<List<PlaylistChoice>> playlistsFor(String videoId) async {
    final data = await invokeRaw('playlists_for', <String, dynamic>{
      'videoId': videoId,
    });
    if (data is! List<dynamic>) {
      return const <PlaylistChoice>[];
    }
    return data
        .whereType<Map<dynamic, dynamic>>()
        .map((m) => PlaylistChoice.fromJson(Map<String, dynamic>.from(m)))
        .toList(growable: false);
  }

  Future<void> playlistEdit({
    required String playlistId,
    required String videoId,
    required bool add,
    bool allowDuplicate = false,
    String? setVideoId,
  }) async {
    await invokeRaw('playlist_edit', <String, dynamic>{
      'playlistId': playlistId,
      'videoId': videoId,
      'add': add,
      'allowDuplicate': allowDuplicate,
      'setVideoId': ?setVideoId,
    });
  }

  Future<void> playlistUpdate({
    required String playlistId,
    String? title,
    String? description,
  }) async {
    await invokeRaw('playlist_update', <String, dynamic>{
      'playlistId': playlistId,
      'title': ?title,
      'description': ?description,
    });
  }

  Future<int> playlistAddTracks({
    required String playlistId,
    required List<String> videoIds,
  }) async {
    final data = await invokeRaw('playlist_add_tracks', <String, dynamic>{
      'playlistId': playlistId,
      'videoIds': videoIds,
    });
    return data is num && data.isFinite ? data.toInt() : 0;
  }

  Future<void> playlistSetCover({
    required String playlistId,
    String? imageData,
    String? bytesBase64,
    String? mimeType,
  }) async {
    await invokeRaw('playlist_set_cover', <String, dynamic>{
      'playlistId': playlistId,
      'imageData': ?imageData,
      'bytesBase64': ?bytesBase64,
      'mimeType': ?mimeType,
    });
  }

  // ---------------------------------------------------------------------------
  // Streams, Video Clips & Offline (14 ops)
  // ---------------------------------------------------------------------------

  Future<void> warmResolver() async {
    await invokeRaw('warm_resolver');
  }

  Future<ResolvedAudioStream> resolveAudioStream(
    String id, {
    StreamQuality quality = StreamQuality.high,
  }) async {
    final data = await invokeRaw('resolve_audio_stream', <String, dynamic>{
      'id': id,
      'quality': quality.wireValue,
    });
    return ResolvedAudioStream.fromJson(asJsonMap(data));
  }

  Future<String?> videoClipId(String id) async {
    final data = await invokeRaw('video_clip_id', <String, dynamic>{'id': id});
    final s = data?.toString().trim() ?? '';
    return s.isEmpty ? null : s;
  }

  Future<bool> hasVideoClip(String id) async {
    final data = await invokeRaw('has_video_clip', <String, dynamic>{'id': id});
    return data == true;
  }

  Future<ResolvedVideoStream> resolveVideoStream(
    String id, {
    int? maxHeight,
  }) async {
    final data = await invokeRaw('resolve_video_stream', <String, dynamic>{
      'id': id,
      'maxHeight': ?maxHeight,
    });
    return ResolvedVideoStream.fromJson(asJsonMap(data));
  }

  Future<void> notePlaybackFailure(String id) async {
    await invokeRaw('note_playback_failure', <String, dynamic>{'id': id});
  }

  Future<void> registerPlayback(String pingUrl) async {
    await invokeRaw('register_playback', <String, dynamic>{'pingUrl': pingUrl});
  }

  Future<OfflineSnapshot> offlineSnapshot() async {
    final data = await invokeRaw('offline_snapshot');
    return OfflineSnapshot.fromJson(asJsonMap(data));
  }

  Future<OfflineTrack> downloadTrack(
    TrackItem track, {
    StreamQuality quality = StreamQuality.high,
  }) async {
    final data = await invokeRaw('download_track', <String, dynamic>{
      'track': track.toJson(),
      'quality': quality.wireValue,
    }, true);
    return OfflineTrack.fromJson(asJsonMap(data));
  }

  Future<OfflineSnapshot> downloadCollection({
    required String kind,
    required String id,
    StreamQuality quality = StreamQuality.high,
  }) async {
    final data = await invokeRaw('download_collection', <String, dynamic>{
      'kind': kind,
      'id': id,
      'quality': quality.wireValue,
    }, true);
    return OfflineSnapshot.fromJson(asJsonMap(data));
  }

  Future<void> removeOfflineTrack(String id) async {
    await invokeRaw('remove_offline_track', <String, dynamic>{'id': id});
  }

  Future<void> removeOfflineCollection(String id) async {
    await invokeRaw('remove_offline_collection', <String, dynamic>{'id': id});
  }

  Future<OfflineCoverBytes> readOfflineCover(String coverUrl) async {
    final data = await invokeRaw('read_offline_cover', <String, dynamic>{
      'coverUrl': coverUrl,
    });
    return OfflineCoverBytes.fromJson(asJsonMap(data));
  }

  Future<void> purgeOffline() async {
    await invokeRaw('purge_offline');
  }

  // ---------------------------------------------------------------------------
  // Stateless Pure Helpers (11 ops, safe with handle == 0)
  // ---------------------------------------------------------------------------

  Future<String> audioFilterChain(AudioSettings settings) async {
    final data = await invokeRaw('audio_filter_chain', <String, dynamic>{
      'settings': settings.toCoreJson(),
    });
    return data?.toString() ?? '';
  }

  Future<List<EqPreset>> eqPresets() async {
    final data = await invokeRaw('eq_presets');
    if (data is! List<dynamic>) {
      return const <EqPreset>[];
    }
    return data
        .whereType<Map<dynamic, dynamic>>()
        .map((m) => EqPreset.fromJson(Map<String, dynamic>.from(m)))
        .toList(growable: false);
  }

  Future<List<double>> eqPresetGains(EqPresetId preset) async {
    final data = await invokeRaw('eq_preset_gains', <String, dynamic>{
      'preset': preset.wireValue,
    });
    if (data is! List<dynamic>) {
      return List<double>.filled(AudioSettings.bandCount, 0.0);
    }
    return data
        .map((v) => v is num && v.isFinite ? v.toDouble() : 0.0)
        .toList(growable: false);
  }

  Future<List<EqBand>> clampEqBands(List<double> bandsDb) async {
    final data = await invokeRaw('clamp_eq_bands', <String, dynamic>{
      'bandsDb': bandsDb,
    });
    if (data is! List<dynamic>) {
      return const <EqBand>[];
    }
    return data
        .whereType<Map<dynamic, dynamic>>()
        .map((m) => EqBand.fromJson(Map<String, dynamic>.from(m)))
        .toList(growable: false);
  }

  Future<AudioSettings> sanitizeAudioSettings(AudioSettings settings) async {
    final data = await invokeRaw('sanitize_audio_settings', <String, dynamic>{
      'settings': settings.toCoreJson(),
    });
    return AudioSettings.fromJson(asJsonMap(data));
  }

  Future<LoudnessGain> calculateLoudnessGain({
    double? integratedLufs,
    double? truePeakDb,
    List<double>? bandsDb,
    bool? normalize,
  }) async {
    final data = await invokeRaw('calculate_loudness_gain', <String, dynamic>{
      'integratedLufs': ?integratedLufs,
      'truePeakDb': ?truePeakDb,
      'bandsDb': ?bandsDb,
      'normalize': ?normalize,
    });
    return LoudnessGain.fromJson(asJsonMap(data));
  }

  Future<List<CrossfadePoint>> equalPowerCrossfadeCurve({
    required int durationSeconds,
    int steps = 25,
  }) async {
    final data = await invokeRaw(
      'equal_power_crossfade_curve',
      <String, dynamic>{
        'durationSeconds': durationSeconds.clamp(1, 12),
        'steps': steps.clamp(2, 200),
      },
    );
    if (data is! List<dynamic>) {
      return const <CrossfadePoint>[];
    }
    return data
        .whereType<Map<dynamic, dynamic>>()
        .map((m) => CrossfadePoint.fromJson(Map<String, dynamic>.from(m)))
        .toList(growable: false);
  }

  Future<bool> isAllowedMediaUrl(String url, {String kind = 'any'}) async {
    final data = await invokeRaw('is_allowed_media_url', <String, dynamic>{
      'url': url,
      'kind': kind,
    });
    return data == true;
  }

  Future<NormalizedCover> normalizeCoverUrl(String url) async {
    final data = await invokeRaw('normalize_cover_url', <String, dynamic>{
      'url': url,
    });
    return NormalizedCover.fromJson(asJsonMap(data));
  }

  Future<String?> extractConnectPairCode(String raw) async {
    final data = await invokeRaw('extract_connect_pair_code', <String, dynamic>{
      'raw': raw,
    });
    final s = data?.toString().trim() ?? '';
    return s.isEmpty ? null : s;
  }

  Future<String> sanitizeDeviceName(String rawName) async {
    final data = await invokeRaw('sanitize_device_name', <String, dynamic>{
      'rawName': rawName,
    });
    return data?.toString() ?? '';
  }

  // ---------------------------------------------------------------------------
  // Shared Internal Parsing Helpers
  // ---------------------------------------------------------------------------

  Map<String, dynamic> asJsonMap(Object? raw) {
    if (raw is Map<String, dynamic>) {
      return raw;
    }
    if (raw is Map) {
      return Map<String, dynamic>.from(raw);
    }
    return const <String, dynamic>{};
  }

  List<TrackItem> parseTrackList(Object? raw) {
    if (raw is! List<dynamic>) {
      return const <TrackItem>[];
    }
    final list = <TrackItem>[];
    for (final item in raw) {
      if (item is Map<String, dynamic>) {
        list.add(TrackItem.fromJson(item));
      } else if (item is Map) {
        list.add(TrackItem.fromJson(Map<String, dynamic>.from(item)));
      }
    }
    return List<TrackItem>.unmodifiable(list);
  }

  List<Map<String, dynamic>> parseMapList(Object? raw) {
    if (raw is! List<dynamic>) {
      return const <Map<String, dynamic>>[];
    }
    final list = <Map<String, dynamic>>[];
    for (final item in raw) {
      if (item is Map<String, dynamic>) {
        list.add(item);
      } else if (item is Map) {
        list.add(Map<String, dynamic>.from(item));
      }
    }
    return List<Map<String, dynamic>>.unmodifiable(list);
  }
}
