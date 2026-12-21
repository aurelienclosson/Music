import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/player_controller.dart';

class _DelayedSleepMobileGateway extends FakeMobilePlatformGateway {
  Completer<void>? sleepTimerCompleter;

  @override
  Future<void> playerSetSleepTimer({
    int? minutes,
    bool endOfTrack = false,
  }) async {
    await super.playerSetSleepTimer(minutes: minutes, endOfTrack: endOfTrack);
    final pending = sleepTimerCompleter;
    if (pending != null && !pending.isCompleted && minutes != null) {
      await pending.future;
    }
  }
}

void main() {
  group('PlayerController M2A regression suite', () {
    test('clearQueue followed by loadQueue restarts live Desktop poll timer', () async {
      final transport = FakeCoreTransport();
      var pollTicks = 0;
      transport.registerHandler('resolve_audio_stream', (args) => <String, dynamic>{
        'trackId': args['id'],
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
      });
      transport.registerHandler('desktop_audio_poll_state', (_) {
        pollTicks++;
        return <String, dynamic>{
          'playing': true,
          'positionSecs': pollTicks * 1.0,
          'durationSecs': 120.0,
          'volume': 78,
          'muted': false,
          'ended': false,
        };
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: true,
        desktopPollInterval: const Duration(milliseconds: 20),
      );
      addTearDown(() async {
        player.dispose();
        await bridge.dispose();
      });

      const track = TrackItem(
        id: 't1',
        title: 'First',
        artist: 'Artist',
        durationSeconds: 120,
      );

      await player.loadQueue(<TrackItem>[track]);
      await Future<void>.delayed(const Duration(milliseconds: 55));
      expect(pollTicks, greaterThan(0));

      await player.clearQueue();
      final ticksAtClear = pollTicks;
      await Future<void>.delayed(const Duration(milliseconds: 55));
      expect(pollTicks, ticksAtClear);

      // Reloading a queue MUST restart periodic Desktop polling
      await player.loadQueue(<TrackItem>[track]);
      await Future<void>.delayed(const Duration(milliseconds: 70));
      expect(pollTicks, greaterThan(ticksAtClear));
      expect(player.state.positionSeconds, greaterThan(0.0));
    });

    test('Delayed stream resolution blocks active polling from false scrobble or double-skip', () async {
      final transport = FakeCoreTransport();
      Completer<Map<String, dynamic>>? trackBResolve;
      var pollPos = 0.0;
      var pollEnded = false;

      transport.registerHandler('resolve_audio_stream', (args) async {
        final id = args['id'] as String;
        if (id == 'tB' && trackBResolve != null) {
          return trackBResolve.future;
        }
        return <String, dynamic>{
          'trackId': id,
          'isOffline': false,
          'url': 'https://rr1.googlevideo.com/stream/$id',
        };
      });
      transport.registerHandler('desktop_audio_poll_state', (_) => <String, dynamic>{
        'playing': true,
        'positionSecs': pollPos,
        'durationSecs': 60.0,
        'volume': 78,
        'muted': false,
        'ended': pollEnded,
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final scrobbled = <String>[];
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: true,
        desktopPollInterval: const Duration(hours: 1),
        onScrobbleReady: (TrackItem track, int _) async {
          scrobbled.add(track.id);
        },
      );
      addTearDown(() async {
        player.dispose();
        await bridge.dispose();
      });

      const queue = <TrackItem>[
        TrackItem(id: 'tA', title: 'Track A', artist: 'A', durationSeconds: 60),
        TrackItem(id: 'tB', title: 'Track B', artist: 'B', durationSeconds: 60),
        TrackItem(id: 'tC', title: 'Track C', artist: 'C', durationSeconds: 60),
      ];

      await player.loadQueue(queue, startIndex: 0);
      // Accumulate 28s on Track A (just below 30s scrobble threshold)
      for (var i = 1; i <= 7; i++) {
        pollPos = i * 4.0;
        await player.pollDesktopOnce();
      }
      expect(scrobbled, isEmpty);

      // Start switching to Track B with delayed stream resolution
      trackBResolve = Completer<Map<String, dynamic>>();
      final switchFuture = player.jumpToIndex(1);
      await Future<void>.delayed(Duration.zero);
      expect(player.currentTrack?.id, 'tB');

      // Backend still reports Track A near end with ended: true during Track B resolve
      pollPos = 32.0;
      pollEnded = true;
      await player.pollDesktopOnce();
      await player.pollDesktopOnce();

      // Must NOT false-scrobble Track B or double-skip to Track C
      expect(scrobbled, isEmpty);
      expect(player.currentTrack?.id, 'tB');

      pollPos = 0.0;
      pollEnded = false;
      trackBResolve.complete(<String, dynamic>{
        'trackId': 'tB',
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/tB',
      });
      await switchFuture;
      expect(player.currentTrack?.id, 'tB');
      expect(scrobbled, isEmpty);
    });

    test('End-of-queue ended:true fires natural end handling strictly once per epoch', () async {
      final transport = FakeCoreTransport();
      var pollEnded = false;
      transport.registerHandler('resolve_audio_stream', (args) => <String, dynamic>{
        'trackId': args['id'],
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
      });
      transport.registerHandler('desktop_audio_poll_state', (_) => <String, dynamic>{
        'playing': !pollEnded,
        'positionSecs': 60.0,
        'durationSecs': 60.0,
        'volume': 78,
        'muted': false,
        'ended': pollEnded,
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

      await player.loadQueue(const <TrackItem>[
        TrackItem(id: 'last1', title: 'Only Track', artist: 'A', durationSeconds: 60),
      ]);
      pollEnded = true;

      for (var i = 0; i < 5; i++) {
        await player.pollDesktopOnce();
      }

      expect(player.state.playing, isFalse);
      expect(transport.callsFor('taste_record_signal').length, 1);
    });

    test('Mobile snapshots accumulate scrobble telemetry and record natural track advance once', () async {
      final transport = FakeCoreTransport();
      final mobile = FakeMobilePlatformGateway();
      final bridge = SeaowCoreBridge(transport: transport);
      final scrobbled = <String>[];

      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile,
        onScrobbleReady: (TrackItem track, int _) async {
          scrobbled.add(track.id);
        },
      );
      addTearDown(() async {
        player.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      const t1 = TrackItem(id: 'm1', title: 'One', artist: 'A', durationSeconds: 60);
      const t2 = TrackItem(id: 'm2', title: 'Two', artist: 'B', durationSeconds: 60);

      await player.loadQueue(<TrackItem>[t1, t2], startIndex: 0);

      // Emit 250ms-style progress steps up to 32s (> 50% of 60s)
      for (var step = 1; step <= 8; step++) {
        mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: const <TrackItem>[t1, t2],
            currentIndex: 0,
            playing: true,
            positionSeconds: step * 4.0,
            durationSeconds: 60.0,
          ),
        );
        await Future<void>.delayed(Duration.zero);
      }
      expect(scrobbled, <String>['m1']);

      // Native playback advances naturally from m1 to m2
      mobile.emitPlayerSnapshot(
        const PlayerStateSnapshot(
          queue: <TrackItem>[t1, t2],
          currentIndex: 1,
          playing: true,
          positionSeconds: 0.0,
          durationSeconds: 60.0,
        ),
      );
      await Future<void>.delayed(Duration.zero);

      final signals = transport.callsFor('taste_record_signal');
      expect(signals.length, 1);
      final payload = signals.single.args['signal'] as Map<String, dynamic>;
      expect(payload['kind'], 'completed');
      expect((payload['track'] as Map<String, dynamic>)['id'], 'm1');
    });

    test('Mobile video clip probe returning false resets videoClipModeActive and stale resolve does not clobber', () async {
      final transport = FakeCoreTransport();
      final probeCompleter = Completer<bool>();
      final resolveCompleter = Completer<Map<String, dynamic>>();

      transport.registerHandler('has_video_clip', (_) => probeCompleter.future);
      transport.registerHandler('resolve_video_stream', (_) => resolveCompleter.future);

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

      const clipTrack = TrackItem(
        id: 'race_clip',
        title: 'Clip Race',
        artist: 'A',
        durationSeconds: 180,
        hasVideoClip: true,
      );
      await player.loadQueue(<TrackItem>[clipTrack]);
      expect(player.state.hasVideoClip, isTrue);

      final toggleFuture = player.setVideoClipMode(true);
      await Future<void>.delayed(Duration.zero);
      expect(player.state.videoClipModeActive, isTrue);

      // Probe completes with false while video clip mode is active
      probeCompleter.complete(false);
      await Future<void>.delayed(Duration.zero);

      expect(player.state.hasVideoClip, isFalse);
      expect(player.state.videoClipModeActive, isFalse);
      expect(player.state.videoClipState.stream, isNull);

      // Late video stream resolution must be discarded
      resolveCompleter.complete(<String, dynamic>{
        'videoUrl': 'https://rr1.googlevideo.com/video/late',
        'userAgent': 'Test',
      });
      await toggleFuture;
      expect(player.state.videoClipModeActive, isFalse);
      expect(player.state.videoClipState.stream, isNull);
    });

    test('Mobile sleep timer handles dispose race and switch to endOfTrack without pausing or leaking timers', () async {
      final transport = FakeCoreTransport();
      final mobile = _DelayedSleepMobileGateway();
      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile,
      );

      const track = TrackItem(id: 's1', title: 'Calm', artist: 'A', durationSeconds: 200);
      await player.loadQueue(<TrackItem>[track]);

      // Race 1: switch to endOfTrack while playerSetSleepTimer(minutes: 5) is pending
      final pending1 = Completer<void>();
      mobile.sleepTimerCompleter = pending1;
      final minFuture = player.setSleepTimerMinutes(5);
      await Future<void>.delayed(Duration.zero);

      await player.setSleepTimerEndOfTrack();
      expect(player.state.sleepTimer.endOfTrack, isTrue);
      expect(player.state.playing, isTrue);

      pending1.complete();
      await minFuture;
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(player.state.sleepTimer.endOfTrack, isTrue);
      expect(player.state.playing, isTrue);

      // Race 2: dispose while playerSetSleepTimer(minutes: 2) is pending
      final pending2 = Completer<void>();
      mobile.sleepTimerCompleter = pending2;
      final minFuture2 = player.setSleepTimerMinutes(2);
      await Future<void>.delayed(Duration.zero);
      player.dispose();
      pending2.complete();
      await minFuture2;

      await mobile.dispose();
      await bridge.dispose();
    });

    test('Reranking upcoming queue preserves rich TrackItem metadata and drops stale reranks', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('resolve_audio_stream', (args) => <String, dynamic>{
        'trackId': args['id'],
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
      });
      transport.registerHandler('taste_rank_queue', (args) {
        // Return bare candidate objects (without kind/isOffline/isLiked/artistId/setVideoId)
        return <Map<String, dynamic>>[
          <String, dynamic>{'id': 'u2', 'title': 'Upcoming 2', 'artist': 'B'},
          <String, dynamic>{'id': 'u1', 'title': 'Upcoming 1', 'artist': 'A'},
        ];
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
        TrackItem(id: 'cur', title: 'Current', artist: 'Cur', durationSeconds: 180),
        TrackItem(
          id: 'u1',
          title: 'Upcoming 1',
          artist: 'A',
          artistId: 'UC_A',
          albumId: 'MPREb_A',
          setVideoId: 'SET_A',
          isLiked: true,
          isOffline: true,
          offlinePath: '/offline/u1',
          artists: <ArtistCredit>[ArtistCredit(id: 'UC_A', name: 'A')],
        ),
        TrackItem(
          id: 'u2',
          title: 'Upcoming 2',
          artist: 'B',
          artistId: 'UC_B',
          albumId: 'MPREb_B',
          setVideoId: 'SET_B',
          isLiked: false,
          isOffline: true,
          offlinePath: '/offline/u2',
          artists: <ArtistCredit>[ArtistCredit(id: 'UC_B', name: 'B')],
        ),
      ];

      await player.loadQueue(queue, startIndex: 0);
      await player.setShuffleMode(ShuffleMode.smart);

      expect(player.state.queue.map((t) => t.id).toList(), <String>['cur', 'u2', 'u1']);
      final reorderedU2 = player.state.queue[1];
      final reorderedU1 = player.state.queue[2];
      expect(reorderedU2.isOffline, isTrue);
      expect(reorderedU2.artistId, 'UC_B');
      expect(reorderedU2.setVideoId, 'SET_B');
      expect(reorderedU2.isPlayable, isTrue);
      expect(reorderedU1.isLiked, isTrue);
      expect(reorderedU1.isOffline, isTrue);
      expect(reorderedU1.artistId, 'UC_A');
      expect(reorderedU1.artists.single.id, 'UC_A');
    });
  });

  group('CatalogController M2A async race & locale regressions', () {
    test('Out-of-order loadHome and loadExplore ignore stale responses and errors', () async {
      final transport = FakeCoreTransport();
      final slowHomeFr = Completer<Map<String, dynamic>>();
      final slowExploreCharts = Completer<Map<String, dynamic>>();
      var homeCalls = 0;

      transport.registerHandler('home', (args) async {
        homeCalls++;
        if (homeCalls == 1) {
          return slowHomeFr.future;
        }
        return <String, dynamic>{
          'tracks': <Map<String, dynamic>>[
            <String, dynamic>{'id': 'en_1', 'title': 'English Home'},
          ],
          'shelves': const <Object>[],
        };
      });
      transport.registerHandler('browse', (args) async {
        if (args['section'] == 'charts') {
          return slowExploreCharts.future;
        }
        return <String, dynamic>{
          'tracks': <Map<String, dynamic>>[
            <String, dynamic>{'id': 'nr_1', 'title': 'New Release'},
          ],
          'shelves': const <Object>[],
        };
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.en),
      );
      addTearDown(() async {
        catalog.dispose();
        await bridge.dispose();
      });

      final firstHome = catalog.loadHome();
      final secondHome = catalog.loadHome();
      await secondHome;
      expect(catalog.homePage.tracks.single.id, 'en_1');

      // Late stale FR home response MUST NOT overwrite EN home
      slowHomeFr.complete(<String, dynamic>{
        'tracks': <Map<String, dynamic>>[
          <String, dynamic>{'id': 'fr_stale', 'title': 'Stale French'},
        ],
        'shelves': const <Object>[],
      });
      await firstHome;
      expect(catalog.homePage.tracks.single.id, 'en_1');
      expect(catalog.homeLoading, isFalse);

      // Slow charts failure after fast newReleases MUST NOT clobber exploreError
      final slowCharts = catalog.loadExplore(ExploreSection.charts);
      final fastReleases = catalog.loadExplore(ExploreSection.newReleases);
      await fastReleases;
      expect(catalog.exploreSection, ExploreSection.newReleases);
      expect(catalog.activeExplorePage.tracks.single.id, 'nr_1');

      slowExploreCharts.completeError(
        const SeaowCoreException(kind: SeaowCoreErrorKind.network, message: 'err'),
      );
      await slowCharts;
      expect(catalog.exploreError, isNull);
      expect(catalog.exploreLoading, isFalse);
      expect(catalog.activeExplorePage.tracks.single.id, 'nr_1');
    });

    test('Cross-navigation rollback safety, continueCollection latest merge, and FR->EN artist fallback', () async {
      final transport = FakeCoreTransport();
      final saveFail = Completer<void>();
      final subFail = Completer<void>();
      final continuePageCompleter = Completer<Map<String, dynamic>>();

      transport.registerHandler('page', (args) {
        final id = args['id'] as String;
        if (args['kind'] == 'artist') {
          return <String, dynamic>{
            'header': <String, dynamic>{'title': '', 'subscribed': id == 'art_b'},
            'tracks': const <Object>[],
            'shelves': const <Object>[],
          };
        }
        return <String, dynamic>{
          'header': <String, dynamic>{
            'title': 'Collection $id',
            'inLibrary': id == 'col_b',
          },
          'tracks': <Map<String, dynamic>>[
            <String, dynamic>{'id': 't_$id', 'title': 'Track $id'},
          ],
          'shelves': const <Object>[],
          'continuation': id == 'col_b' ? 'tok_b2' : null,
        };
      });
      transport.registerHandler('save_to_library', (args) async {
        if (args['playlistId'] == 'col_a') {
          await saveFail.future;
          throw const SeaowCoreException(
            kind: SeaowCoreErrorKind.network,
            message: 'failed',
          );
        }
        return null;
      });
      transport.registerHandler('toggle_subscribe', (args) async {
        if (args['channelId'] == 'art_a') {
          await subFail.future;
          throw const SeaowCoreException(
            kind: SeaowCoreErrorKind.network,
            message: 'failed',
          );
        }
        return null;
      });
      transport.registerHandler('continue_page', (_) => continuePageCompleter.future);

      var locale = SeaowLocale.fr;
      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(locale),
      );
      addTearDown(() async {
        catalog.dispose();
        await bridge.dispose();
      });

      // Open col_a (inLibrary: false), start save, navigate to col_b (inLibrary: true), fail col_a save
      await catalog.openCollection(id: 'col_a', kind: 'playlist');
      final toggleA = catalog.toggleSaveActiveCollection();
      await catalog.openCollection(id: 'col_b', kind: 'playlist');
      expect(catalog.activeCollection!.id, 'col_b');
      expect(catalog.activeCollection!.inLibrary, isTrue);

      saveFail.complete();
      expect(await toggleA, isFalse);
      expect(catalog.activeCollection!.id, 'col_b');
      expect(catalog.activeCollection!.inLibrary, isTrue);
      expect(catalog.activeCollection!.error, isNull);

      // continueCollection preserves concurrent inLibrary toggle on col_b
      final contFuture = catalog.continueCollection();
      await catalog.toggleSaveActiveCollection();
      expect(catalog.activeCollection!.inLibrary, isFalse);
      continuePageCompleter.complete(<String, dynamic>{
        'tracks': <Map<String, dynamic>>[
          <String, dynamic>{'id': 't_b2', 'title': 'Track B2'},
        ],
        'shelves': const <Object>[],
      });
      await contFuture;
      expect(catalog.activeCollection!.tracks.length, 2);
      expect(catalog.activeCollection!.inLibrary, isFalse);

      // Artist rollback safety + FR -> EN fallback refresh ('Artiste' -> 'Artist')
      await catalog.openArtist(id: 'art_a');
      expect(catalog.activeArtist!.name, 'Artiste');
      final subA = catalog.toggleArtistSubscribe();
      await catalog.openArtist(id: 'art_b');
      expect(catalog.activeArtist!.subscribed, isTrue);
      subFail.complete();
      expect(await subA, isFalse);
      expect(catalog.activeArtist!.id, 'art_b');
      expect(catalog.activeArtist!.subscribed, isTrue);
      expect(catalog.activeArtist!.error, isNull);

      locale = SeaowLocale.en;
      bridge.setLocale(SeaowLocale.en);
      await catalog.reloadForLanguage();
      expect(catalog.activeArtist!.name, 'Artist');
    });
  });
}
