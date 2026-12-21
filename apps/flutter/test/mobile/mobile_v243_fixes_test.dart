import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/mobile/mobile_bottom_chrome.dart';
import 'package:seaow_music/mobile/mobile_browse_widgets.dart';
import 'package:seaow_music/mobile/mobile_now_playing_stage.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';

import 'mobile_test_harness.dart';

void main() {
  testWidgets(
    'Now Playing transport row places Shuffle on the left and Repeat on the right',
    (WidgetTester tester) async {
      final h = await createMobileHarness();
      addTearDown(h.app.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: Scaffold(
            body: Center(
              child: MobileNowPlayingTransportRow(
                controller: h.app,
                playerState: h.app.player.state,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final shuffleX = tester
          .getCenter(find.byKey(const ValueKey<String>('mobile_np_shuffle_btn')))
          .dx;
      final prevX = tester
          .getCenter(find.byKey(const ValueKey<String>('mobile_np_prev_btn')))
          .dx;
      final playX = tester
          .getCenter(find.byKey(const ValueKey<String>('mobile_np_play_fab')))
          .dx;
      final nextX = tester
          .getCenter(find.byKey(const ValueKey<String>('mobile_np_next_btn')))
          .dx;
      final repeatX = tester
          .getCenter(find.byKey(const ValueKey<String>('mobile_np_repeat_btn')))
          .dx;

      expect(shuffleX, lessThan(prevX));
      expect(prevX, lessThan(playX));
      expect(playX, lessThan(nextX));
      expect(nextX, lessThan(repeatX));
    },
  );

  testWidgets(
    'Library playlists support long-press reordering and persist order to disk',
    (WidgetTester tester) async {
      configureMobileViewport(tester);
      final tmpDir = Directory.systemTemp.createTempSync('seaow_pl_order_');
      addTearDown(() {
        if (tmpDir.existsSync()) {
          tmpDir.deleteSync(recursive: true);
        }
      });

      void registerThreePlaylists(FakeCoreTransport transport) {
        transport.registerHandler(
          'library',
          (_) => <Map<String, dynamic>>[
            sampleCollectionJson(
              'playlist',
              'PL_ALPHA',
              'Alpha Mix',
              subtitle: '10 titres',
            ),
            sampleCollectionJson(
              'playlist',
              'PL_BETA',
              'Beta Mix',
              subtitle: '12 titres',
            ),
            sampleCollectionJson(
              'playlist',
              'PL_GAMMA',
              'Gamma Mix',
              subtitle: '8 titres',
            ),
          ],
        );
      }

      final h = await createMobileHarness(
        initialize: false,
        configureTransport: registerThreePlaylists,
      );
      addTearDown(h.app.dispose);
      await h.app.initialize(
        localDir: tmpDir.path,
        enableBackgroundTimers: false,
      );

      expect(
        h.app.library.playlists.map((TrackItem e) => e.id).toList(),
        <String>['PL_ALPHA', 'PL_BETA', 'PL_GAMMA'],
      );

      h.app.library.setActiveTab(LibraryTab.playlists);
      await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
      await tester.pumpAndSettle();

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
      );
      await tester.pumpAndSettle();

      expect(find.byType(MobileReorderablePlaylistSlot), findsNWidgets(3));

      await h.app.library.reorderPlaylist(2, 0);
      await tester.pumpAndSettle();

      expect(
        h.app.library.playlists.map((TrackItem e) => e.id).toList(),
        <String>['PL_GAMMA', 'PL_ALPHA', 'PL_BETA'],
      );

      final persisted = File('${tmpDir.path}/playlist_order.json');
      expect(persisted.existsSync(), isTrue);
      expect(persisted.readAsStringSync(), contains('PL_GAMMA'));

      // Re-open with a fresh harness pointing to the same storage directory.
      final h2 = await createMobileHarness(
        initialize: false,
        configureTransport: registerThreePlaylists,
      );
      addTearDown(h2.app.dispose);
      await h2.app.initialize(
        localDir: tmpDir.path,
        enableBackgroundTimers: false,
      );

      expect(
        h2.app.library.playlists.map((TrackItem e) => e.id).toList(),
        <String>['PL_GAMMA', 'PL_ALPHA', 'PL_BETA'],
      );
    },
  );

  testWidgets(
    'Floating mini-player and bottom nav capsule use opaque surfaces to prevent bleed-through',
    (WidgetTester tester) async {
      final h = await createMobileHarness();
      addTearDown(h.app.dispose);

      await h.app.player.loadQueue(const <TrackItem>[
        TrackItem(
          id: 't1',
          title: 'Take Me (To The Moon)',
          artist: 'Ian Asher',
          durationSeconds: 158,
        ),
      ], startIndex: 0);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomCenter,
              child: MobileBottomChromeStack(
                activeTab: MobileNavTab.library,
                onSelectTab: (_) {},
                playerState: h.app.player.state,
                updateState: h.app.updates.state,
                showUpdateBanner: false,
                strings: h.app.strings,
                bridge: h.app.bridge,
                onExpandPlayer: () {},
                onTogglePlayPause: () {},
                onSkipNext: () {},
                onSkipPrevious: () {},
                onOpenDevices: () {},
                onUpdateAction: () {},
                onDismissUpdate: () {},
              ),
            ),
          ),
        ),
      );
      await tester.pump(const Duration(milliseconds: 300));

      final miniBox = tester.widget<DecoratedBox>(
        find
            .descendant(
              of: find.byKey(const ValueKey<String>('mobile_mini_player')),
              matching: find.byType(DecoratedBox),
            )
            .first,
      );
      final miniDeco = miniBox.decoration as BoxDecoration;
      expect(miniDeco.color?.a, equals(1.0));

      final navBox = tester.widget<DecoratedBox>(
        find
            .descendant(
              of: find.byKey(
                const ValueKey<String>('mobile_bottom_nav_capsule'),
              ),
              matching: find.byType(DecoratedBox),
            )
            .first,
      );
      final navDeco = navBox.decoration as BoxDecoration;
      expect(navDeco.color?.a, equals(1.0));
    },
  );

  test(
    'Mobile UpdateController transitions cleanly from up-to-date idle to available on recheck',
    () async {
      final h = await createMobileHarness(initialize: false);
      addTearDown(h.app.dispose);

      // Simulate launch check returning up-to-date idle state.
      h.mobile.updateState = const UpdateState(
        stage: UpdateStage.idle,
        upToDate: true,
      );
      await h.app.updates.checkForUpdates();
      expect(h.app.updates.state.stage, UpdateStage.idle);
      expect(h.app.updates.state.upToDate, isTrue);
      expect(h.app.updates.isBannerVisible, isFalse);

      // Later release becomes available on CDN; manual recheck must show banner & CTA.
      h.mobile.updateState = const UpdateState(
        stage: UpdateStage.available,
        upToDate: false,
        availableVersion: '2.4.4',
        availableVersionCode: 2040400,
      );
      await h.app.updates.checkForUpdates();
      expect(h.app.updates.state.stage, UpdateStage.available);
      expect(h.app.updates.state.availableVersion, '2.4.4');
      expect(h.app.updates.state.canStart, isTrue);
      expect(h.app.updates.isBannerVisible, isTrue);
    },
  );
}
