import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/core/cover_disk_cache.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/mobile/mobile_now_playing_screen.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';

import 'mobile_test_harness.dart';

void main() {
  group('Mobile v2.4.6 User Fixes', () {
    test(
      'Mobile settings (EQ bands, preset, quality, normalize, crossfade, theme, language) persist across cold restart and reapply to native player',
      () async {
        final tmpDir = Directory.systemTemp.createTempSync(
          'seaow_v246_settings_',
        );
        addTearDown(() {
          if (tmpDir.existsSync()) {
            tmpDir.deleteSync(recursive: true);
          }
        });
        final paths = MobileStoragePaths(
          localDir: '${tmpDir.path}/local',
          configDir: '${tmpDir.path}/config',
          cacheDir: '${tmpDir.path}/cache',
        );

        Future<({AppController app, FakeMobilePlatformGateway mobile})>
        bootApp() async {
          final transport = FakeCoreTransport();
          registerRichMobileFixtures(transport);
          final mobile = FakeMobilePlatformGateway(storagePaths: paths);
          final app = AppController(
            bridge: SeaowCoreBridge(transport: transport),
            isDesktop: false,
            mobilePlatform: mobile,
          );
          await app.initialize(enableBackgroundTimers: false);
          return (app: app, mobile: mobile);
        }

        // Session 1: change theme, language, quality, normalize, crossfade, and EQ preset + custom band.
        final s1 = await bootApp();
        await s1.app.settings.setThemePreference(SeaowThemePreference.crema);
        await s1.app.settings.setLocale(SeaowLocale.en);
        await s1.app.settings.setStreamQuality(StreamQuality.normal);
        await s1.app.settings.setNormalize(false);
        await s1.app.settings.setCrossfade(enabled: true, seconds: 7);
        await s1.app.settings.applyEqPreset(EqPresetId.bass);
        expect(s1.app.settings.activeEqPreset, EqPresetId.bass);

        await s1.app.shutdown();
        s1.app.dispose();
        await s1.mobile.dispose();

        // Session 2: cold restart must restore Bass preset + all settings AND push EQ to Android native player.
        final s2 = await bootApp();
        expect(s2.app.settings.themePreference, SeaowThemePreference.crema);
        expect(s2.app.settings.locale, SeaowLocale.en);
        expect(s2.app.settings.settings.audio.quality, StreamQuality.normal);
        expect(s2.app.settings.settings.audio.normalize, isFalse);
        expect(s2.app.settings.settings.audio.crossfade, isTrue);
        expect(s2.app.settings.settings.audio.crossfadeSeconds, 7);
        expect(s2.app.settings.activeEqPreset, EqPresetId.bass);
        expect(s2.app.settings.settings.audio.bandsDb[0], closeTo(5.5, 0.01));

        final appliedOnBoot = s2.mobile.callPayloads
            .where((p) => p['method'] == 'playerApplyAudioSettings')
            .toList();
        expect(appliedOnBoot, isNotEmpty);
        final lastBootAudio = appliedOnBoot.last;
        expect(lastBootAudio['quality'], 'normal');
        expect(lastBootAudio['loudnessNormalization'], isFalse);
        expect(lastBootAudio['crossfadeEnabled'], isTrue);
        expect(lastBootAudio['crossfadeSeconds'], 7);
        expect((lastBootAudio['eqBands'] as List<dynamic>)[0], closeTo(5.5, 0.01));

        // Now customize band 2 and verify custom preset persists on Session 3.
        await s2.app.settings.setEqBand(2, -4.5);
        expect(s2.app.settings.activeEqPreset, EqPresetId.custom);

        await s2.app.shutdown();
        s2.app.dispose();
        await s2.mobile.dispose();

        final s3 = await bootApp();
        expect(s3.app.settings.activeEqPreset, EqPresetId.custom);
        expect(s3.app.settings.settings.audio.bandsDb[2], closeTo(-4.5, 0.01));

        await s3.app.shutdown();
        s3.app.dispose();
        await s3.mobile.dispose();
      },
    );

    testWidgets(
      'Focus mode stays active across periodic native playback snapshots and notifies native bridge',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness();
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        final track = makeTestTrack('vid_focus', 'Take Me', 'Ian Asher');
        h.transport.registerHandler(
          'lyrics',
          (_) => <String, dynamic>{
            'synced': true,
            'lines': <Map<String, dynamic>>[
              <String, dynamic>{'startMs': 0, 'text': 'First synced line'},
              <String, dynamic>{'startMs': 15000, 'text': 'Second synced line'},
            ],
          },
        );
        await h.app.player.loadQueue(<TrackItem>[track], startIndex: 0);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildEspressoDarkTheme(),
            home: ListenableBuilder(
              listenable: h.app.player,
              builder: (BuildContext context, Widget? _) {
                return MobileNowPlayingScreen(
                  controller: h.app,
                  onCollapse: () {},
                  onOpenDevices: () {},
                  onOpenOverflow: (_) {},
                  onOpenPlaylistPicker: (_) {},
                  onOpenArtist: (_, _, _) {},
                );
              },
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 200));

        expect(h.app.player.state.focusMode, isFalse);

        // Tap Focus in the bottom pill.
        await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_focus')));
        await tester.pump(const Duration(milliseconds: 100));

        expect(h.app.player.state.focusMode, isTrue);
        expect(
          h.mobile.callPayloads.any(
            (p) => p['method'] == 'playerSetFocusMode' && p['enabled'] == true,
          ),
          isTrue,
        );

        // Simulate periodic native position snapshots arriving from Kotlin with stale focusMode=false.
        for (var sec = 1.0; sec <= 4.0; sec += 1.0) {
          h.mobile.emitPlayerSnapshot(
            PlayerStateSnapshot(
              queue: <TrackItem>[track],
              currentIndex: 0,
              playing: true,
              positionSeconds: sec,
              durationSeconds: 195.0,
              focusMode: false,
            ),
          );
          await tester.pump(const Duration(milliseconds: 100));
        }

        // Focus MUST remain active and show synced lyric!
        expect(h.app.player.state.focusMode, isTrue);
        expect(
          find.byKey(const ValueKey<String>('mobile_np_focus_lyric')),
          findsOneWidget,
        );

        // Tap Focus again to disable explicitly.
        await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_focus')));
        await tester.pump(const Duration(milliseconds: 100));
        expect(h.app.player.state.focusMode, isFalse);
        expect(
          h.mobile.callPayloads.any(
            (p) => p['method'] == 'playerSetFocusMode' && p['enabled'] == false,
          ),
          isTrue,
        );
      },
    );

    testWidgets(
      'Expanded Now Playing has clear breathing space between Play FAB and bottom pill without compact overflow',
      (WidgetTester tester) async {
        configureMobileViewport(tester, size: const Size(412.0, 915.0));
        final h = await createMobileHarness();
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        final track = makeTestTrack('vid_gap', 'Take Me (To The Moon)', 'Ian Asher');
        await h.app.player.loadQueue(<TrackItem>[track], startIndex: 0);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildEspressoDarkTheme(),
            home: MobileNowPlayingScreen(
              controller: h.app,
              onCollapse: () {},
              onOpenDevices: () {},
              onOpenOverflow: (_) {},
              onOpenPlaylistPicker: (_) {},
              onOpenArtist: (_, _, _) {},
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 250));

        final playFabRect = tester.getRect(
          find.byKey(const ValueKey<String>('mobile_np_play_fab')),
        );
        final pillRect = tester.getRect(
          find.byKey(const ValueKey<String>('mobile_fused_pill')),
        );
        final gap = pillRect.top - playFabRect.bottom;
        expect(
          gap,
          greaterThanOrEqualTo(24.0),
          reason: 'Expected >=24dp breathing gap between Play FAB and bottom pill, got $gap',
        );
        expect(tester.takeException(), isNull);

        // Also verify compact 360x640 viewport renders cleanly with zero overflow.
        tester.view.physicalSize = const Size(360.0, 640.0);
        await tester.pump(const Duration(milliseconds: 250));
        expect(tester.takeException(), isNull);
      },
    );

    test(
      'Cold start hydrates Auth, Home, and Library from SWR startup cache before slow network completes and clears on sign-out',
      () async {
        final tmpDir = Directory.systemTemp.createTempSync('seaow_v246_swr_');
        addTearDown(() {
          if (tmpDir.existsSync()) {
            tmpDir.deleteSync(recursive: true);
          }
        });
        final paths = MobileStoragePaths(
          localDir: '${tmpDir.path}/local',
          configDir: '${tmpDir.path}/config',
          cacheDir: '${tmpDir.path}/cache',
        );

        // Session 1 populates SWR cache cleanly.
        final t1 = FakeCoreTransport();
        registerRichMobileFixtures(t1);
        t1.registerHandler(
          'auth_snapshot',
          (_) => <String, dynamic>{
            'signedIn': true,
            'accountId': 'acc_aurelien',
            'fullName': 'Aurélien Closson',
            'plan': 'premium',
            'sessionEpoch': 1,
          },
        );
        final m1 = FakeMobilePlatformGateway(storagePaths: paths);
        final app1 = AppController(
          bridge: SeaowCoreBridge(transport: t1),
          isDesktop: false,
          mobilePlatform: m1,
        );
        await app1.initialize(enableBackgroundTimers: false);
        expect(app1.catalog.homePage.shelves, isNotEmpty);
        expect(app1.library.playlists, isNotEmpty);
        await app1.shutdown();
        app1.dispose();
        await m1.dispose();

        // Session 2: simulate slow network on home + library using a Completer.
        final homeGate = Completer<Map<String, dynamic>>();
        final libGate = Completer<List<Map<String, dynamic>>>();
        final t2 = FakeCoreTransport();
        registerRichMobileFixtures(t2);
        t2.registerHandler(
          'auth_snapshot',
          (_) => <String, dynamic>{
            'signedIn': true,
            'accountId': 'acc_aurelien',
            'fullName': 'Aurélien Closson',
            'plan': 'premium',
            'sessionEpoch': 1,
          },
        );
        t2.registerHandler('home', (_) => homeGate.future);
        t2.registerHandler('library', (_) => libGate.future);
        final m2 = FakeMobilePlatformGateway(storagePaths: paths);
        final app2 = AppController(
          bridge: SeaowCoreBridge(transport: t2),
          isDesktop: false,
          mobilePlatform: m2,
        );

        // Start initialize() without awaiting slow network.
        final initFuture = app2.initialize(enableBackgroundTimers: false);
        // Pump microtasks until pre-bridge hydration completes.
        await Future<void>.delayed(const Duration(milliseconds: 20));

        // BEFORE network responds, Auth, Home, and Library MUST already be hydrated!
        expect(app2.auth.signedIn, isTrue);
        expect(app2.auth.firstName, 'Aurélien');
        expect(app2.catalog.homePage.shelves, isNotEmpty);
        expect(app2.catalog.homeLoading, isFalse);
        expect(app2.library.playlists, isNotEmpty);
        expect(app2.library.loading, isFalse);

        // Release live network responses and finish init.
        homeGate.complete(<String, dynamic>{
          'shelves': <Map<String, dynamic>>[
            <String, dynamic>{
              'title': 'Écoutés récemment',
              'entries': <Map<String, dynamic>>[
                sampleTrackJson('vid_fresh', 'Fresh Track', 'Fresh Artist'),
              ],
            },
          ],
        });
        libGate.complete(<Map<String, dynamic>>[
          sampleCollectionJson('playlist', 'PL_fresh', 'Playlist Fraîche'),
        ]);
        await initFuture;
        expect(
          app2.catalog.homePage.shelves.first.entries.first.id,
          'vid_fresh',
        );

        // Signing out must wipe cached startup snapshots completely.
        await app2.auth.signOut();
        await app2.shutdown();
        app2.dispose();
        await m2.dispose();

        final t3 = FakeCoreTransport();
        registerRichMobileFixtures(t3);
        t3.registerHandler(
          'auth_snapshot',
          (_) => <String, dynamic>{'signedIn': false},
        );
        final m3 = FakeMobilePlatformGateway(storagePaths: paths);
        final app3 = AppController(
          bridge: SeaowCoreBridge(transport: t3),
          isDesktop: false,
          mobilePlatform: m3,
        );
        await app3.initialize(enableBackgroundTimers: false);
        expect(app3.auth.signedIn, isFalse);
        expect(app3.catalog.homePage.isEmpty, isTrue);
        expect(app3.library.playlists, isEmpty);
        await app3.shutdown();
        app3.dispose();
        await m3.dispose();
      },
    );

    test(
      'SeaowCoverDiskCache persists remote covers on disk and avoids repeat HTTP fetches on cold launch',
      () async {
        final tmpDir = Directory.systemTemp.createTempSync('seaow_v246_cover_');
        addTearDown(() {
          SeaowCoverDiskCache.resetForTest();
          if (tmpDir.existsSync()) {
            tmpDir.deleteSync(recursive: true);
          }
        });

        final fakePng = Uint8List.fromList(const <int>[
          0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
          0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
        ]);
        var httpHits = 0;
        final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
        addTearDown(() => server.close(force: true));
        server.listen((HttpRequest req) {
          httpHits++;
          req.response
            ..statusCode = HttpStatus.ok
            ..headers.contentType = ContentType('image', 'png')
            ..add(fakePng);
          unawaited(req.response.close());
        });

        final url = 'http://127.0.0.1:${server.port}/cover_hd.png';
        SeaowCoverDiskCache.configure(tmpDir.path);
        final prevOverrides = HttpOverrides.current;
        HttpOverrides.global = null;
        final HttpClient realClient;
        try {
          realClient = HttpClient();
        } finally {
          HttpOverrides.global = prevOverrides;
        }
        addTearDown(() => realClient.close(force: true));

        // First fetch hits local HTTP server and writes cache file.
        final first = await SeaowCoverDiskCache.loadBytes(
          url,
          httpClient: realClient,
        );
        expect(first, equals(fakePng));
        expect(httpHits, 1);

        // Wait briefly for fire-and-forget atomic disk write.
        await Future<void>.delayed(const Duration(milliseconds: 50));
        expect(SeaowCoverDiskCache.fileForUrl(url)?.existsSync(), isTrue);

        // Cold relaunch: re-configure cache dir and load again -> MUST hit disk, 0 HTTP calls!
        SeaowCoverDiskCache.resetForTest();
        SeaowCoverDiskCache.configure(tmpDir.path);
        final second = await SeaowCoverDiskCache.loadBytes(
          url,
          httpClient: realClient,
        );
        expect(second, equals(fakePng));
        expect(httpHits, 1);
      },
    );
  });
}
