import 'dart:async';
import 'dart:math' as math;

import 'seaow_core_exception.dart';
import 'seaow_core_transport.dart';

/// Recorded invocation entry on [FakeCoreTransport].
class RecordedCoreCall {
  const RecordedCoreCall({
    required this.op,
    required this.args,
    required this.dedicatedIsolate,
    required this.timestamp,
  });

  final String op;
  final Map<String, dynamic> args;
  final bool dedicatedIsolate;
  final DateTime timestamp;
}

typedef FakeCoreHandler = FutureOr<dynamic> Function(Map<String, dynamic> args);

/// Deterministic in-memory [SeaowCoreTransport] for hermetic unit/widget tests.
class FakeCoreTransport implements SeaowCoreTransport {
  FakeCoreTransport({this.coreVersion = '2.4.0'}) {
    _registerDefaults();
  }

  final String coreVersion;
  final Map<String, FakeCoreHandler> _handlers = <String, FakeCoreHandler>{};
  final List<RecordedCoreCall> calls = <RecordedCoreCall>[];

  int _handle = 0;
  bool _disposed = false;
  int closeCount = 0;
  int disposeCount = 0;

  @override
  bool get isDisposed => _disposed;

  @override
  bool get isOpen => _handle != 0 && !_disposed;

  void registerHandler(String op, FakeCoreHandler handler) {
    _handlers[op] = handler;
  }

  void registerError(String op, SeaowCoreException exception) {
    _handlers[op] = (_) => throw exception;
  }

  void clearCalls() => calls.clear();

  List<RecordedCoreCall> callsFor(String op) {
    return calls.where((call) => call.op == op).toList(growable: false);
  }

  @override
  Future<String> version() async {
    _checkNotDisposed();
    return coreVersion;
  }

  @override
  Future<int> open({
    required String localDir,
    required String configDir,
  }) async {
    _checkNotDisposed();
    _handle = 1;
    return _handle;
  }

  @override
  Future<dynamic> invoke(
    String op, [
    Map<String, dynamic>? args,
    bool dedicatedIsolate = false,
  ]) async {
    _checkNotDisposed();
    final copy = Map<String, dynamic>.from(args ?? const <String, dynamic>{});
    calls.add(
      RecordedCoreCall(
        op: op,
        args: copy,
        dedicatedIsolate: dedicatedIsolate,
        timestamp: DateTime.now(),
      ),
    );
    final handler = _handlers[op];
    if (handler != null) {
      return await handler(copy);
    }
    return null;
  }

  @override
  Future<void> close() async {
    _checkNotDisposed();
    if (_handle != 0) {
      _handle = 0;
      closeCount++;
    }
  }

  @override
  Future<void> dispose() async {
    if (_disposed) {
      return;
    }
    _disposed = true;
    if (_handle != 0) {
      _handle = 0;
      closeCount++;
    }
    disposeCount++;
  }

  void _checkNotDisposed() {
    if (_disposed) {
      throw StateError('SeaowCoreTransport has been disposed.');
    }
  }

  void _registerDefaults() {
    _handlers['auth_snapshot'] = (_) => <String, dynamic>{
      'signedIn': false,
      'fullName': '',
      'plan': 'unknown',
      'authuser': '0',
      'sessionEpoch': 0,
    };
    _handlers['refresh_session'] = (args) {
      final snapshotHandler = _handlers['auth_snapshot'];
      if (snapshotHandler != null) {
        return snapshotHandler(args);
      }
      return <String, dynamic>{
        'signedIn': false,
        'fullName': '',
        'plan': 'unknown',
        'authuser': '0',
        'sessionEpoch': 0,
      };
    };
    _handlers['sign_out'] = (_) => <String, dynamic>{
      'sessionEpoch': 1,
      'purgeOfflineVault': true,
      'haltPlayback': true,
    };
    _handlers['home'] = (_) => <String, dynamic>{
      'tracks': const <Object>[],
      'shelves': const <Object>[],
    };
    _handlers['browse'] = (_) => <String, dynamic>{
      'tracks': const <Object>[],
      'shelves': const <Object>[],
    };
    _handlers['library'] = (_) => const <Object>[];
    _handlers['playlist_tracks'] = (_) => const <Object>[];
    _handlers['offline_snapshot'] = (_) => <String, dynamic>{
      'generation': 1,
      'revision': 0,
      'tracks': const <Object>[],
      'collections': const <Object>[],
      'queue': const <Object>[],
      'progress': const <String, int>{},
      'totalBytes': 0,
    };
    _handlers['lastfm_status'] = (_) => <String, dynamic>{
      'connected': false,
      'configured': true,
      'pendingScrobbles': 0,
    };
    _handlers['eq_presets'] = (_) => const <Map<String, dynamic>>[
      <String, dynamic>{
        'id': 'flat',
        'name': 'Flat',
        'gainsDb': <double>[0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      },
      <String, dynamic>{
        'id': 'bass',
        'name': 'Bass',
        'gainsDb': <double>[5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5],
      },
      <String, dynamic>{
        'id': 'treble',
        'name': 'Treble',
        'gainsDb': <double>[-1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 4.5, 5.0, 4.5],
      },
      <String, dynamic>{
        'id': 'vocal',
        'name': 'Vocal',
        'gainsDb': <double>[-2.0, -1.5, -0.5, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0, -0.5],
      },
    ];
    _handlers['eq_preset_gains'] = (args) {
      final preset = args['preset']?.toString().toLowerCase() ?? 'flat';
      switch (preset) {
        case 'bass':
          return <double>[5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5];
        case 'treble':
          return <double>[-1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 4.5, 5.0, 4.5];
        case 'vocal':
          return <double>[-2.0, -1.5, -0.5, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0, -0.5];
        default:
          return List<double>.filled(10, 0.0);
      }
    };
    _handlers['clamp_eq_bands'] = (args) {
      const freqs = <int>[31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
      final raw = (args['bandsDb'] as List<dynamic>?) ?? const <dynamic>[];
      return List<Map<String, dynamic>>.generate(10, (i) {
        final item = i < raw.length ? raw[i] : 0.0;
        final v = item is num && item.isFinite ? item.toDouble() : 0.0;
        final clamped = v.clamp(-12.0, 12.0);
        return <String, dynamic>{
          'index': i,
          'centerHz': freqs[i],
          'gainDb': clamped,
          'millibels': (clamped * 100).round(),
        };
      });
    };
    _handlers['equal_power_crossfade_curve'] = (args) {
      final rawDuration = args['durationSeconds'];
      final duration = (rawDuration is int
              ? rawDuration
              : (rawDuration is num && rawDuration.isFinite
                    ? rawDuration.round()
                    : 4))
          .clamp(1, 12)
          .toDouble();
      final rawSteps = args['steps'];
      final steps = (rawSteps is num && rawSteps.isFinite
              ? rawSteps.toInt()
              : 25)
          .clamp(2, 200);
      return List<Map<String, dynamic>>.generate(steps, (i) {
        final p = i / (steps - 1);
        final angle = p * (math.pi / 2.0);
        return <String, dynamic>{
          'progress': p,
          'elapsedSeconds': duration * p,
          'fadeOutGain': math.cos(angle),
          'fadeInGain': math.sin(angle),
        };
      });
    };
    _handlers['extract_connect_pair_code'] = (args) {
      final raw = (args['raw']?.toString() ?? '').toUpperCase();
      final match = RegExp(r'[A-Z0-9]{6}').firstMatch(raw);
      return match?.group(0);
    };
    _handlers['sanitize_device_name'] = (args) {
      final raw = (args['rawName']?.toString() ?? '').trim();
      final clean = raw.replaceAll(RegExp(r'[\x00-\x1F\x7F]'), '');
      return clean.length > 64 ? clean.substring(0, 64) : clean;
    };
    _handlers['generate_together_short_code'] = (_) => 'ABCD-EFGHK';
    _handlers['desktop_settings_load'] = (_) => <String, dynamic>{
      'themeMode': 'espresso',
      'density': 'comfortable',
      'language': 'fr',
      'sidebarWidth': 244,
      'volume': 78,
      'muted': false,
      'discordPresence': true,
      'lastfmScrobbling': false,
      'lastfmUsername': '',
      'keepInTray': false,
      'launchAtStartup': false,
      'offlineStorageLimitMib': 4096,
      'audio': <String, dynamic>{
        'bands': List<double>.filled(10, 0.0),
        'crossfade': false,
        'crossfadeSeconds': 4,
        'quality': 'high',
        'normalize': true,
      },
    };
    _handlers['desktop_audio_poll_state'] = (_) => <String, dynamic>{
      'playing': false,
      'positionSecs': 0.0,
      'durationSecs': 0.0,
      'volume': 78,
      'muted': false,
      'ended': false,
      'crossfading': false,
    };
    _handlers['desktop_media_poll_commands'] = (_) => const <Object>[];
    _handlers['desktop_instance_acquire'] = (_) => <String, dynamic>{
      'acquired': true,
    };
    _handlers['desktop_instance_poll_wakeup'] = (_) => false;
    _handlers['desktop_update_status'] = (_) => <String, dynamic>{
      'stage': 'idle',
      'percent': 0,
      'gotBytes': 0,
      'totalBytes': 0,
      'canCancel': false,
      'checking': false,
      'upToDate': false,
    };
    _handlers['connect_ws_poll_events'] = (_) => const <Object>[];
    _handlers['together_ws_poll_events'] = (_) => const <Object>[];
    _handlers['taste_for_you_now'] = (_) => const <Object>[];
    _handlers['taste_rank_queue'] = (args) =>
        (args['candidates'] as List<dynamic>?) ?? const <Object>[];
    _handlers['taste_rerank_search'] = (args) =>
        args['results'] ?? const <String, dynamic>{'entries': <Object>[]};
    _handlers['has_video_clip'] = (_) => false;
  }
}
