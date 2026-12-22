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
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/auth_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/state/social_controller.dart';

class _DeferredEmitMobileGateway extends FakeMobilePlatformGateway {
  @override
  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  }) async {
    calls.add('playerLoadQueue');
  }
}

Map<String, dynamic> _resolvedStream(Map<String, dynamic> args) =>
    <String, dynamic>{
      'trackId': args['id'],
      'isOffline': false,
      'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
    };

Map<String, dynamic> _derivedRoom() => <String, dynamic>{
  'canonicalCode': 'ABCD-EFGHK',
  'relayServer': 'wss://together.seaow.com',
  'roomId': 'room_42',
  'roomKeyBase64url': 'a2V5XzMyX2J5dGVzX3Rlc3Rfb25seQ',
};

Map<String, dynamic> _signedInSnapshot() => <String, dynamic>{
  'signedIn': true,
  'fullName': 'Aurelien',
  'plan': 'premium',
  'authuser': '0',
  'sessionEpoch': 1,
};

Map<String, dynamic> _offlinePayload(List<TrackItem> tracks) =>
    <String, dynamic>{
      'tracks': tracks
          .map(
            (t) => <String, dynamic>{
              'entry': t.toJson(),
              'status': 'completed',
            },
          )
          .toList(growable: false),
      'queue': const <String>[],
    };

void main() {
  group('M2A Iteration 4 shutdown, library, and mobile regressions', () {
    testWidgets(
      'FIFO mid-flight shutdown leaves zero pending timers across play, loadQueue, Connect, Together, and Catalog search',
      (WidgetTester tester) async {
        // T4.1: player.play() resolves while shutdown() awaits connect_ws_stop
        final playGate = Completer<void>();
        final stopGate1 = Completer<void>();
        final t1 = FakeCoreTransport()
          ..registerHandler('resolve_audio_stream', _resolvedStream)
          ..registerHandler('desktop_audio_set_playing', (_) => playGate.future)
          ..registerHandler('connect_ws_stop', (_) => stopGate1.future);
        final app1 = AppController(
          bridge: SeaowCoreBridge(transport: t1),
          isDesktop: true,
          desktopAudioPollInterval: const Duration(milliseconds: 50),
        );
        await app1.player.loadQueue(const <TrackItem>[
          TrackItem(id: 'p1', title: 'P1', artist: 'A', durationSeconds: 180),
        ], autoPlay: false);
        final playFuture = app1.player.play();
        await tester.pump();
        final shut1 = app1.shutdown();
        await tester.pump();
        playGate.complete();
        await tester.pump();
        stopGate1.complete();
        await Future.wait<void>(<Future<void>>[shut1, playFuture]);

        // T4.2: player.loadQueue() switching tracks suspended on taste_record_signal
        final signalGate = Completer<void>();
        final stopGate2 = Completer<void>();
        final t2 = FakeCoreTransport()
          ..registerHandler('resolve_audio_stream', _resolvedStream)
          ..registerHandler('taste_record_signal', (_) => signalGate.future)
          ..registerHandler('connect_ws_stop', (_) => stopGate2.future);
        final app2 = AppController(
          bridge: SeaowCoreBridge(transport: t2),
          isDesktop: true,
          desktopAudioPollInterval: const Duration(milliseconds: 50),
        );
        await app2.player.loadQueue(const <TrackItem>[
          TrackItem(id: 'q1', title: 'Q1', artist: 'A', durationSeconds: 180),
        ]);
        final switchFuture = app2.player.loadQueue(const <TrackItem>[
          TrackItem(id: 'q2', title: 'Q2', artist: 'A', durationSeconds: 180),
        ]);
        await tester.pump();
        final shut2 = app2.shutdown();
        await tester.pump();
        signalGate.complete();
        await tester.pump();
        stopGate2.complete();
        await Future.wait<void>(<Future<void>>[shut2, switchFuture]);

        // T4.3: social.createPairingCode() suspended on connect_pair_create
        final pairGate = Completer<Map<String, dynamic>>();
        final stopGate3 = Completer<void>();
        final t3 = FakeCoreTransport()
          ..registerHandler('connect_pair_create', (_) => pairGate.future)
          ..registerHandler('connect_ws_stop', (_) => stopGate3.future);
        final app3 = AppController(
          bridge: SeaowCoreBridge(transport: t3),
          isDesktop: true,
        );
        final pairFuture = app3.social.createPairingCode();
        await tester.pump();
        final shut3 = app3.shutdown();
        await tester.pump();
        pairGate.complete(<String, dynamic>{
          'code': 'PAIR1234',
          'groupId': 'g1',
          'deviceId': 'local_device',
          'deviceToken': 'tok_1',
          'devices': const <Object>[],
        });
        await tester.pump();
        stopGate3.complete();
        await Future.wait<void>(<Future<void>>[shut3, pairFuture]);

        // T4.4: social.hostRoom() suspended on generate_together_short_code + B2b catalog search debounce
        final codeGate = Completer<String>();
        final stopGate4 = Completer<void>();
        final t4 = FakeCoreTransport()
          ..registerHandler('generate_together_short_code', (_) => codeGate.future)
          ..registerHandler('derive_together_short_code', (_) => _derivedRoom())
          ..registerHandler('connect_ws_stop', (_) => stopGate4.future);
        final app4 = AppController(
          bridge: SeaowCoreBridge(transport: t4),
          isDesktop: true,
        );
        app4.catalog.updateSearchQuery('daft');
        final hostFuture = app4.social.hostRoom(displayName: 'Host');
        await tester.pump();
        final shut4 = app4.shutdown();
        await tester.pump();
        codeGate.complete('ABCD-EFGHK');
        await tester.pump();
        stopGate4.complete();
        await Future.wait<void>(<Future<void>>[shut4, hostFuture]);
        app4.catalog.updateSearchQuery('after shutdown');
        expect(t4.callsFor('suggest'), isEmpty);

        // B2a clearQueue variant: clearQueue() during pending player.play() leaves zero pending timers
        final clearPlayGate = Completer<void>();
        final t5 = FakeCoreTransport()
          ..registerHandler('resolve_audio_stream', _resolvedStream)
          ..registerHandler(
            'desktop_audio_set_playing',
            (_) => clearPlayGate.future,
          );
        final app5 = AppController(
          bridge: SeaowCoreBridge(transport: t5),
          isDesktop: true,
          desktopAudioPollInterval: const Duration(milliseconds: 50),
        );
        await app5.player.loadQueue(const <TrackItem>[
          TrackItem(id: 'c1', title: 'C1', artist: 'A', durationSeconds: 180),
        ], autoPlay: false);
        final clearPlayFuture = app5.player.play();
        await tester.pump();
        await app5.player.clearQueue();
        clearPlayGate.complete();
        await clearPlayFuture;
        expect(app5.player.state.queue, isEmpty);
        expect(t5.callsFor('desktop_audio_poll_state'), isEmpty);
      },
    );

    testWidgets(
      'Zero post-shutdown bridge calls during settings.load, auth.bootstrap, desktopAudioInit, and resolveAudioStream StateError',
      (WidgetTester tester) async {
        // S1.3b: shutdown mid settings.load() (eq_presets)
        final eqGate = Completer<List<Map<String, dynamic>>>();
        final tSettings = FakeCoreTransport()
          ..registerHandler('eq_presets', (_) => eqGate.future);
        final appSettings = AppController(
          bridge: SeaowCoreBridge(transport: tSettings),
          isDesktop: true,
        );
        final loadSettingsFuture = appSettings.settings.load();
        await tester.pump();
        await appSettings.shutdown();
        final countBefore1 = tSettings.calls.length;
        eqGate.complete(const <Map<String, dynamic>>[]);
        await loadSettingsFuture;
        expect(tSettings.calls.sublist(countBefore1), isEmpty);

        // S1.5: shutdown mid auth.bootstrap() (auth_snapshot returning signedIn: true)
        final authGate = Completer<Map<String, dynamic>>();
        final tAuth = FakeCoreTransport()
          ..registerHandler('auth_snapshot', (_) => authGate.future);
        final appAuth = AppController(
          bridge: SeaowCoreBridge(transport: tAuth),
          isDesktop: true,
        );
        final bootFuture = appAuth.auth.bootstrap();
        await tester.pump();
        await appAuth.shutdown();
        final countBefore2 = tAuth.calls.length;
        authGate.complete(_signedInSnapshot());
        await bootFuture;
        await tester.pump();
        expect(tAuth.calls.sublist(countBefore2), isEmpty);

        // S2.4: shutdown mid _startDesktopTrack() (desktop_audio_init)
        final initGate = Completer<void>();
        final tInit = FakeCoreTransport()
          ..registerHandler('desktop_audio_init', (_) => initGate.future)
          ..registerHandler('resolve_audio_stream', _resolvedStream);
        final appInit = AppController(
          bridge: SeaowCoreBridge(transport: tInit),
          isDesktop: true,
          desktopAudioPollInterval: const Duration(milliseconds: 50),
        );
        final load1 = appInit.player.loadQueue(const <TrackItem>[
          TrackItem(id: 's24', title: 'S24', artist: 'A', durationSeconds: 180),
        ]);
        await tester.pump();
        await appInit.shutdown();
        final countBefore3 = tInit.calls.length;
        initGate.complete();
        await load1;
        expect(tInit.calls.sublist(countBefore3), isEmpty);

        // S2.2: resolve_audio_stream fails with StateError on shutdown dispose
        final resolveGate = Completer<Map<String, dynamic>>();
        final tResolve = FakeCoreTransport()
          ..registerHandler('resolve_audio_stream', (_) => resolveGate.future);
        final appResolve = AppController(
          bridge: SeaowCoreBridge(transport: tResolve),
          isDesktop: true,
          desktopAudioPollInterval: const Duration(milliseconds: 50),
        );
        final load2 = appResolve.player.loadQueue(const <TrackItem>[
          TrackItem(id: 's22', title: 'S22', artist: 'A', durationSeconds: 180),
        ]);
        await tester.pump();
        await appResolve.shutdown();
        final countBefore4 = tResolve.calls.length;
        resolveGate.completeError(StateError('Bridge disposed'));
        await load2;
        expect(tResolve.calls.sublist(countBefore4), isEmpty);
      },
    );

    test('Failed Together hello closes unused WS and AuthController.cancelSignIn invalidates concurrent desktop login', () async {
      final transport = FakeCoreTransport()
        ..registerHandler('derive_together_short_code', (_) => _derivedRoom())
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
        localDeviceId: 'd1',
        localDeviceName: 'PC',
        localPlatform: ConnectPlatform.linux,
      );
      addTearDown(() async {
        social.dispose();
        await bridge.dispose();
      });

      expect(await social.hostRoom(displayName: 'Host'), isNull);
      await Future<void>.delayed(Duration.zero);
      expect(social.togetherSession, isNull);
      expect(transport.callsFor('together_ws_stop').length, 1);

      final loginGate = Completer<Map<String, dynamic>>();
      final authTransport = FakeCoreTransport()
        ..registerHandler('desktop_google_auth_start', (_) => loginGate.future);
      final authBridge = SeaowCoreBridge(transport: authTransport);
      final auth = AuthController(
        bridge: authBridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: true,
      );
      addTearDown(() async {
        auth.dispose();
        await authBridge.dispose();
      });

      final signInFuture = auth.signInWithGoogle();
      await Future<void>.delayed(Duration.zero);
      await auth.cancelSignIn();
      loginGate.complete(_signedInSnapshot());
      expect(await signInFuture, isFalse);
      expect(auth.signedIn, isFalse);
      expect(auth.busy, isFalse);
    });

    test('LibraryController orthogonal epochs allow concurrent refreshAll during downloads/picker and isolate all mutators across clearSessionData', () async {
      // ADV1: Signed-in refreshAll while loadPlaylistsForTrack, downloadTrack, and downloadCollection are in flight
      const dlTrack = TrackItem(id: 'dl_t1', title: 'Track 1', artist: 'A');
      const colTrack = TrackItem(id: 'dl_c1', title: 'Col Track', artist: 'A');
      final pickerGate = Completer<List<Map<String, dynamic>>>();
      final dlTrackGate = Completer<void>();
      final dlColGate = Completer<Map<String, dynamic>>();
      var trackDownloaded = false;

      final t1 = FakeCoreTransport()
        ..registerHandler('playlists_for', (_) => pickerGate.future)
        ..registerHandler('download_track', (_) async {
          await dlTrackGate.future;
          trackDownloaded = true;
          return null;
        })
        ..registerHandler('download_collection', (_) => dlColGate.future)
        ..registerHandler('offline_snapshot', (_) {
          return _offlinePayload(
            trackDownloaded ? const <TrackItem>[dlTrack] : const <TrackItem>[],
          );
        });
      final bridge1 = SeaowCoreBridge(transport: t1);
      final lib1 = LibraryController(
        bridge: bridge1,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() async {
        lib1.dispose();
        await bridge1.dispose();
      });

      final pickerFuture = lib1.loadPlaylistsForTrack(dlTrack.id);
      final dlTrackFuture = lib1.downloadTrack(dlTrack);
      final dlColFuture = lib1.downloadCollection(kind: 'album', id: 'alb1');
      await Future<void>.delayed(Duration.zero);

      await lib1.refreshAll();

      pickerGate.complete(<Map<String, dynamic>>[
        <String, dynamic>{'id': 'PL1', 'title': 'Mix 1', 'contains': true},
      ]);
      dlTrackGate.complete();
      await Future<void>.delayed(Duration.zero);
      dlColGate.complete(_offlinePayload(const <TrackItem>[dlTrack, colTrack]));

      await pickerFuture;
      expect(await dlTrackFuture, isTrue);
      expect(await dlColFuture, isTrue);
      expect(lib1.pickerLoading, isFalse);
      expect(lib1.pickerChoices.length, 1);
      expect(lib1.isDownloaded(dlTrack.id), isTrue);
      expect(lib1.isDownloaded(colTrack.id), isTrue);
      expect(lib1.downloadingIds, isEmpty);

      // ADV2 & ADV3: createPlaylist, failing toggleLike rollback, removeOfflineTrack across clearSessionData
      // + Session 1 stale downloadTrack finally must NOT strip Session 2 active _downloadingIds
      final createGate = Completer<String>();
      final likeGate = Completer<void>();
      final removeGate = Completer<void>();
      final dlS1Gate = Completer<void>();
      final dlS2Gate = Completer<void>();
      var dlCalls = 0;

      const likedSeed = TrackItem(id: 'like_seed', title: 'Liked', artist: 'A');
      const sameTrack = TrackItem(id: 'same_t', title: 'Same', artist: 'A');
      final t2 = FakeCoreTransport()
        ..registerHandler('playlist_tracks', (_) => <Map<String, dynamic>>[likedSeed.toJson()])
        ..registerHandler('offline_snapshot', (_) => _offlinePayload(const <TrackItem>[sameTrack]))
        ..registerHandler('playlist_create', (_) => createGate.future)
        ..registerHandler('set_like', (_) => likeGate.future)
        ..registerHandler('remove_offline_track', (_) => removeGate.future)
        ..registerHandler('download_track', (_) {
          dlCalls++;
          return dlCalls == 1 ? dlS1Gate.future : dlS2Gate.future;
        });
      final bridge2 = SeaowCoreBridge(transport: t2);
      final lib2 = LibraryController(
        bridge: bridge2,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() async {
        lib2.dispose();
        await bridge2.dispose();
      });

      await lib2.refreshAll();
      expect(lib2.isLiked(likedSeed.id), isTrue);

      final createFuture = lib2.createPlaylist(title: 'Secret Mix');
      final unlikeFuture = lib2.toggleLike(likedSeed);
      final removeFuture = lib2.removeOfflineTrack(sameTrack.id);
      final dlS1Future = lib2.downloadTrack(sameTrack);
      await Future<void>.delayed(Duration.zero);

      lib2.clearSessionData();

      // Session 2 begins downloading sameTrack before Session 1's stale download completes
      final dlS2Future = lib2.downloadTrack(sameTrack);
      await Future<void>.delayed(Duration.zero);
      expect(lib2.isDownloading(sameTrack.id), isTrue);

      createGate.complete('PL_SECRET');
      likeGate.completeError(
        const SeaowCoreException(kind: SeaowCoreErrorKind.network, message: 'err'),
      );
      removeGate.complete();
      dlS1Gate.complete();
      await Future.wait<void>(<Future<void>>[
        createFuture,
        unlikeFuture,
        removeFuture,
        dlS1Future,
      ]);

      expect(lib2.libraryEntries, isEmpty);
      expect(lib2.likedIds, isEmpty);
      expect(lib2.likedTracks, isEmpty);
      expect(lib2.offlineSnapshot.tracks, isEmpty);
      expect(lib2.errorMessage, isNull);
      expect(lib2.isDownloading(sameTrack.id), isTrue);

      dlS2Gate.complete();
      expect(await dlS2Future, isTrue);
      expect(lib2.isDownloading(sameTrack.id), isFalse);
      expect(lib2.isDownloaded(sameTrack.id), isTrue);
    });

    test('Mobile post-MethodChannel buffered EventChannel tick for superseded track emits zero bogus completed signals and preserves subsequent native transitions', () async {
      final transport = FakeCoreTransport();
      final mobile = _DeferredEmitMobileGateway();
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
        TrackItem(id: 'mC', title: 'Track C', artist: 'C', durationSeconds: 180),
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

      // playerLoadQueue returns synchronously, then buffered mA tick arrives before mB confirmation
      await player.skipNext();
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

      List<String> recordedSignals() => transport.callsFor('taste_record_signal').map((c) {
        final sig = c.args['signal'] as Map<String, dynamic>;
        return '${sig['kind']}:${(sig['track'] as Map<String, dynamic>)['id']}';
      }).toList();

      expect(player.currentTrack?.id, 'mB');
      expect(recordedSignals(), <String>['fastSkip:mA']);

      // Real mB confirmation arrives, then later native auto-advance mB -> mC
      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: queue,
          currentIndex: 1,
          playing: true,
          positionSeconds: 1.0,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);
      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: queue,
          currentIndex: 2,
          playing: true,
          positionSeconds: 0.25,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);
      expect(player.currentTrack?.id, 'mC');
      expect(recordedSignals(), <String>['fastSkip:mA', 'completed:mB']);

      // 2-track wrap: after confirming wB, later native wrap wB -> wA emits completed:wB
      final transport2 = FakeCoreTransport();
      final mobile2 = _DeferredEmitMobileGateway();
      final bridge2 = SeaowCoreBridge(transport: transport2);
      final player2 = PlayerController(
        bridge: bridge2,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile2,
      );
      addTearDown(() async {
        player2.dispose();
        await mobile2.dispose();
        await bridge2.dispose();
      });

      const twoTrack = <TrackItem>[
        TrackItem(id: 'wA', title: 'Wrap A', artist: 'A', durationSeconds: 180),
        TrackItem(id: 'wB', title: 'Wrap B', artist: 'B', durationSeconds: 180),
      ];
      await player2.loadQueue(twoTrack, startIndex: 0);
      mobile2.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: twoTrack,
          currentIndex: 0,
          playing: true,
          positionSeconds: 2.0,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);

      await player2.skipNext();
      // Stale buffered wA tick ignored
      mobile2.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: twoTrack,
          currentIndex: 0,
          playing: true,
          positionSeconds: 2.25,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);
      // Confirm wB
      mobile2.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: twoTrack,
          currentIndex: 1,
          playing: true,
          positionSeconds: 1.0,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);
      // Native wrap wB -> wA after confirmation must emit completed:wB
      mobile2.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: twoTrack,
          currentIndex: 0,
          playing: true,
          positionSeconds: 0.25,
          durationSeconds: 180.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);

      final wrapSignals = transport2.callsFor('taste_record_signal').map((c) {
        final sig = c.args['signal'] as Map<String, dynamic>;
        return '${sig['kind']}:${(sig['track'] as Map<String, dynamic>)['id']}';
      }).toList();
      expect(player2.currentTrack?.id, 'wA');
      expect(wrapSignals, <String>['fastSkip:wA', 'completed:wB']);
    });
  });
}
