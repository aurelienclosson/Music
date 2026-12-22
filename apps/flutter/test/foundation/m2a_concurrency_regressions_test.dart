import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/auth_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/state/social_controller.dart';
import 'package:seaow_music/state/update_controller.dart';

Map<String, dynamic> _signedInAuth() => <String, dynamic>{
  'signedIn': true,
  'fullName': 'Aurelien',
  'plan': 'premium',
  'authuser': '0',
  'sessionEpoch': 1,
};

Map<String, dynamic> _connectedLastFm() => <String, dynamic>{
  'connected': true,
  'username': 'aurelien_lfm',
  'configured': true,
  'pendingScrobbles': 0,
};

Map<String, dynamic> _resolvedAudio(Map<String, dynamic> args) =>
    <String, dynamic>{
      'trackId': args['id'],
      'isOffline': false,
      'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
    };

class _AsyncLoadMobileGateway extends FakeMobilePlatformGateway {
  Completer<void>? loadQueueGate;

  @override
  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  }) async {
    final gate = loadQueueGate;
    if (gate != null) {
      await gate.future;
    }
  }
}

class _DelayedDesktopWindowGateway extends FakeDesktopWindowGateway {
  Completer<int>? nativeHandleGate;

  @override
  Future<int> getNativeHandle() async {
    final gate = nativeHandleGate;
    return gate != null ? gate.future : super.getNativeHandle();
  }
}

void main() {
  group('M2A Iteration 3 concurrency, hydration, and shutdown regressions', () {
    test('Mobile cold start hydrates Last.fm scrobbling while Desktop respects explicit pause toggle', () async {
      // 1. Mobile cold start with persisted Last.fm session in core
      final mobileTransport = FakeCoreTransport()
        ..registerHandler('auth_snapshot', (_) => _signedInAuth())
        ..registerHandler('lastfm_status', (_) => _connectedLastFm());
      final mobile = FakeMobilePlatformGateway();
      final mobileBridge = SeaowCoreBridge(transport: mobileTransport);
      final mobileApp = AppController(
        bridge: mobileBridge,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        mobileApp.dispose();
        await mobile.dispose();
        await mobileBridge.dispose();
      });

      await mobileApp.initialize(
        localDir: '/tmp/l_mob',
        configDir: '/tmp/c_mob',
        enableBackgroundTimers: false,
      );
      expect(mobileApp.social.lastFmStatus.connected, isTrue);
      expect(mobileApp.settings.settings.lastfmScrobbling, isTrue);
      expect(mobileApp.settings.settings.lastfmUsername, 'aurelien_lfm');

      const track = TrackItem(
        id: 'lfm1',
        title: 'Espresso Dawn',
        artist: 'Roasters',
        durationSeconds: 60,
      );
      await mobileApp.player.loadQueue(const <TrackItem>[track]);
      for (var step = 1; step <= 9; step++) {
        mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: const <TrackItem>[track],
            currentIndex: 0,
            playing: true,
            positionSeconds: step * 4.0,
            durationSeconds: 60.0,
          ),
        );
        await Future<void>.delayed(Duration.zero);
      }
      expect(mobileTransport.callsFor('lastfm_update_now_playing').length, 1);
      expect(mobileTransport.callsFor('lastfm_scrobble').length, 1);

      // 2. Desktop explicitly paused stays paused; 3. Desktop v2.3.0 upgrade enables scrobbling
      for (final scenario in <(AppSettings, bool)>[
        (AppSettings(lastfmScrobbling: false, lastfmUsername: 'aurelien_lfm'), false),
        (AppSettings(), true),
      ]) {
        final transport = FakeCoreTransport()
          ..registerHandler('auth_snapshot', (_) => _signedInAuth())
          ..registerHandler('lastfm_status', (_) => _connectedLastFm())
          ..registerHandler('desktop_settings_load', (_) => scenario.$1.toJson());
        final bridge = SeaowCoreBridge(transport: transport);
        final app = AppController(bridge: bridge, isDesktop: true);
        addTearDown(() async {
          app.dispose();
          await bridge.dispose();
        });
        await app.initialize(
          localDir: '/tmp/l_desk',
          configDir: '/tmp/c_desk',
          enableBackgroundTimers: false,
        );
        expect(app.social.lastFmStatus.connected, isTrue);
        expect(app.settings.settings.lastfmScrobbling, scenario.$2);
        expect(app.settings.settings.lastfmUsername, 'aurelien_lfm');
      }
    });

    test('Concurrent _rerankUpcomingQueue + jumpToIndex preserves currentTrack and clearQueue during await throws zero RangeError', () async {
      final rerankGate = Completer<List<Map<String, dynamic>>>();
      var rankCalls = 0;
      Completer<void>? signalGate;

      final transport = FakeCoreTransport()
        ..registerHandler('resolve_audio_stream', _resolvedAudio)
        ..registerHandler('taste_rank_queue', (_) {
          rankCalls++;
          return rankCalls == 1 ? rerankGate.future : const <Map<String, dynamic>>[];
        })
        ..registerHandler('taste_record_signal', (_) async {
          final gate = signalGate;
          if (gate != null) {
            await gate.future;
          }
          return null;
        });

      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: true,
        desktopPollInterval: const Duration(hours: 1),
      );
      addTearDown(() async {
        player.dispose();
        await bridge.dispose();
      });

      const queue = <TrackItem>[
        TrackItem(id: 't0', title: 'Track 0', artist: 'A', durationSeconds: 180),
        TrackItem(id: 't1', title: 'Track 1', artist: 'A', durationSeconds: 180),
        TrackItem(id: 't2', title: 'Track 2', artist: 'A', durationSeconds: 180),
        TrackItem(id: 't3', title: 'Track 3', artist: 'A', durationSeconds: 180),
      ];
      await player.loadQueue(queue, startIndex: 0);

      final shuffleFuture = player.setShuffleMode(ShuffleMode.smart);
      await Future<void>.delayed(Duration.zero);

      await player.jumpToIndex(2);
      expect(player.currentTrack?.id, 't2');
      expect(player.state.currentIndex, 2);

      // Stale rerank returns reordered [t3, t1, t2] — must be discarded
      rerankGate.complete(<Map<String, dynamic>>[
        queue[3].toJson(),
        queue[1].toJson(),
        queue[2].toJson(),
      ]);
      await shuffleFuture;
      expect(player.currentTrack?.id, 't2');
      expect(player.state.currentIndex, 2);
      expect(
        player.state.queue.map((t) => t.id).toList(),
        <String>['t0', 't1', 't2', 't3'],
      );

      // Verify clearQueue during skipNext / skipPrevious / jumpToIndex await throws zero RangeError
      await player.setShuffleMode(ShuffleMode.off);
      for (final action in <String>['next', 'prev', 'jump']) {
        await player.loadQueue(queue, startIndex: 1);
        final gate = Completer<void>();
        signalGate = gate;
        final Future<void> opFuture = switch (action) {
          'next' => player.skipNext(),
          'prev' => player.skipPrevious(),
          _ => player.jumpToIndex(2),
        };
        await Future<void>.delayed(Duration.zero);
        await player.clearQueue();
        gate.complete();
        signalGate = null;
        await opFuture;
        expect(player.state.queue, isEmpty);
        expect(player.currentTrack, isNull);
      }
    });

    test('AuthController.signOut during pending _backgroundRefresh prevents session resurrection', () async {
      final refreshGate = Completer<Map<String, dynamic>>();
      var signedOutCount = 0;

      final transport = FakeCoreTransport()
        ..registerHandler('auth_snapshot', (_) => _signedInAuth())
        ..registerHandler('refresh_session', (_) => refreshGate.future);
      final bridge = SeaowCoreBridge(transport: transport);
      final auth = AuthController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: true,
        onSignedOut: () async => signedOutCount++,
      );
      addTearDown(() async {
        auth.dispose();
        await bridge.dispose();
      });

      await auth.bootstrap();
      expect(auth.signedIn, isTrue);

      await auth.signOut();
      expect(auth.signedIn, isFalse);
      expect(signedOutCount, 1);

      refreshGate.complete(_signedInAuth());
      await Future<void>.delayed(Duration.zero);
      await Future<void>.delayed(Duration.zero);

      expect(auth.signedIn, isFalse);
      expect(transport.callsFor('warm_resolver'), isEmpty);
      expect(signedOutCount, 1);
    });

    test('Mobile async playerLoadQueue ignores stale 250ms native tick and emits zero bogus completed signals', () async {
      final transport = FakeCoreTransport();
      final mobile = _AsyncLoadMobileGateway();
      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        player.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      const queue = <TrackItem>[
        TrackItem(id: 'mA', title: 'Track A', artist: 'A', durationSeconds: 180),
        TrackItem(id: 'mB', title: 'Track B', artist: 'B', durationSeconds: 180),
      ];
      await player.loadQueue(queue, startIndex: 0);
      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: queue,
          currentIndex: 0,
          playing: true,
          positionSeconds: 2.0,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);

      final loadGate = Completer<void>();
      mobile.loadQueueGate = loadGate;
      final skipFuture = player.skipNext();
      await Future<void>.delayed(Duration.zero);

      // Stale 250ms tick from track A arrives while playerLoadQueue(mB) is in flight
      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: queue,
          currentIndex: 0,
          playing: true,
          positionSeconds: 2.25,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);
      expect(player.currentTrack?.id, 'mB');

      loadGate.complete();
      mobile.loadQueueGate = null;
      await skipFuture;

      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: queue,
          currentIndex: 1,
          playing: true,
          positionSeconds: 0.25,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);

      final recordedSignals = transport.callsFor('taste_record_signal').map((c) {
        final sig = c.args['signal'] as Map<String, dynamic>;
        return '${sig['kind']}:${(sig['track'] as Map<String, dynamic>)['id']}';
      }).toList();

      expect(player.currentTrack?.id, 'mB');
      expect(recordedSignals, <String>['fastSkip:mA']);
    });

    test('Mobile rapid setVideoClipMode(true -> false -> true) ignores stale error from call #1', () async {
      final call1Gate = Completer<Map<String, dynamic>>();
      var resolveCallCount = 0;

      final transport = FakeCoreTransport()
        ..registerHandler('has_video_clip', (_) => true)
        ..registerHandler('resolve_video_stream', (_) {
          resolveCallCount++;
          return resolveCallCount == 1
              ? call1Gate.future
              : <String, dynamic>{
                  'videoUrl': 'https://rr1.googlevideo.com/v2_live',
                  'userAgent': 'TestAgent',
                };
        });
      final mobile = FakeMobilePlatformGateway();
      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        player.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      await player.loadQueue(const <TrackItem>[
        TrackItem(id: 'clip_rapid', title: 'Clip', artist: 'A', durationSeconds: 180, hasVideoClip: true),
      ]);

      final call1 = player.setVideoClipMode(true);
      await Future<void>.delayed(Duration.zero);
      await player.setVideoClipMode(false);
      await player.setVideoClipMode(true);

      call1Gate.completeError(
        const SeaowCoreException(
          kind: SeaowCoreErrorKind.network,
          message: 'offline',
          op: 'resolve_video_stream',
        ),
      );
      await call1;

      expect(player.state.videoClipModeActive, isTrue);
      expect(player.state.videoClipState.stream?.videoUrl, 'https://rr1.googlevideo.com/v2_live');
      expect(player.state.videoClipState.error, isNull);
    });

    test('LibraryController.refreshAll and downloadTrack in-flight across clearSessionData do not repopulate state', () async {
      final libraryGate = Completer<List<Map<String, dynamic>>>();
      final downloadGate = Completer<void>();

      final transport = FakeCoreTransport()
        ..registerHandler('library', (_) => libraryGate.future)
        ..registerHandler('playlist_tracks', (_) => <Map<String, dynamic>>[
          const TrackItem(id: 'liked1', title: 'Liked 1', artist: 'A').toJson(),
        ])
        ..registerHandler('download_track', (_) => downloadGate.future)
        ..registerHandler('offline_snapshot', (_) => <String, dynamic>{
          'tracks': <Map<String, dynamic>>[
            <String, dynamic>{
              'entry': const TrackItem(id: 'dl1', title: 'DL 1', artist: 'A').toJson(),
              'status': 'completed',
            },
          ],
          'queue': <String>[],
        });

      final bridge = SeaowCoreBridge(transport: transport);
      final library = LibraryController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() async {
        library.dispose();
        await bridge.dispose();
      });

      final refreshFuture = library.refreshAll();
      final dlFuture = library.downloadTrack(
        const TrackItem(id: 'dl1', title: 'DL 1', artist: 'A'),
      );
      await Future<void>.delayed(Duration.zero);

      library.clearSessionData();
      expect(library.loading, isFalse);

      libraryGate.complete(<Map<String, dynamic>>[
        const TrackItem(kind: CatalogItemKind.playlist, id: 'PL_PRIV', title: 'Private').toJson(),
      ]);
      downloadGate.complete();
      await refreshFuture;
      await dlFuture;

      expect(library.libraryEntries, isEmpty);
      expect(library.likedTracks, isEmpty);
      expect(library.offlineSnapshot.tracks, isEmpty);
      expect(library.downloadingIds, isEmpty);
      expect(library.loading, isFalse);
    });

    testWidgets('AppController.shutdown during pending initialize and pending player.loadQueue leaves zero pending timers', (WidgetTester tester) async {
      final transport1 = FakeCoreTransport();
      final window1 = _DelayedDesktopWindowGateway()..nativeHandleGate = Completer<int>();
      final app1 = AppController(
        bridge: SeaowCoreBridge(transport: transport1),
        isDesktop: true,
        desktopWindow: window1,
        wakeupPollInterval: const Duration(milliseconds: 50),
      );

      final initFuture = app1.initialize(localDir: '/tmp/l_init', configDir: '/tmp/c_init');
      await tester.pump();
      await app1.shutdown();
      window1.nativeHandleGate!.complete(0);
      await initFuture;
      expect(app1.initialized, isFalse);
      expect(transport1.callsFor('desktop_settings_load'), isEmpty);
      expect(transport1.callsFor('auth_snapshot'), isEmpty);

      final loadGate = Completer<void>();
      final transport2 = FakeCoreTransport()
        ..registerHandler('resolve_audio_stream', _resolvedAudio)
        ..registerHandler('desktop_audio_load_resolved', (_) => loadGate.future);
      final bridge2 = SeaowCoreBridge(transport: transport2);
      final app2 = AppController(
        bridge: bridge2,
        isDesktop: true,
        desktopAudioPollInterval: const Duration(milliseconds: 50),
      );

      final loadFuture = app2.player.loadQueue(const <TrackItem>[
        TrackItem(id: 't_race', title: 'Race', artist: 'A', durationSeconds: 180),
      ]);
      await tester.pump();
      await app2.shutdown();
      loadGate.complete();
      await loadFuture;
      expect(bridge2.isDisposed, isTrue);
    });

    test('Polish guards: failed Together hello leaves session null, null mobilePlatform update check stays idle, non-finite progress is 0', () async {
      final transport = FakeCoreTransport()
        ..registerHandler('derive_together_short_code', (_) => <String, dynamic>{
          'canonicalCode': 'ABCD-EFGHK',
          'relayServer': 'wss://together.seaow.com',
          'roomId': 'room_fail',
          'roomKeyBase64url': 'a2V5XzMyX2J5dGVzX3Rlc3Rfb25seQ',
        })
        ..registerError(
          'together_ws_send',
          const SeaowCoreException(
            kind: SeaowCoreErrorKind.network,
            message: 'send failed',
            op: 'together_ws_send',
          ),
        );

      final bridge = SeaowCoreBridge(transport: transport);
      final social = SocialController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        localDeviceId: 'dev_1',
        localDeviceName: 'Phone',
        localPlatform: ConnectPlatform.android,
      );
      final updates = UpdateController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: false,
      );
      addTearDown(() async {
        social.dispose();
        updates.dispose();
        await bridge.dispose();
      });

      expect(await social.hostRoom(displayName: 'Host'), isNull);
      expect(social.togetherSession, isNull);

      await updates.checkForUpdates();
      expect(updates.state.stage, UpdateStage.idle);
      expect(updates.state.checking, isFalse);

      expect(const PlayerStateSnapshot(positionSeconds: double.nan, durationSeconds: 100.0).progressFraction, 0.0);
      expect(const PlayerStateSnapshot(positionSeconds: double.infinity, durationSeconds: 100.0).progressFraction, 0.0);
    });
  });
}
