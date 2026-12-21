import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_qa_harness.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/player_controller.dart';

import 'desktop_golden_fixtures.dart';

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('Desktop Raw-ID Guards, Server Device Filter & Polish Verifications', () {
    testWidgets(
      'Raw PLCsHQTaZQCjA is guarded universally across Sidebar, Hero, Cards & stale Detail switches',
      (WidgetTester tester) async {
        final rawPlaylist = <String, dynamic>{
          'kind': 'playlist',
          'id': 'PLCsHQTaZQCjA',
          'title': 'PLCsHQTaZQCjA',
          'subtitle': '12 titres',
          'cover': 'seao://qa_cover_wave',
        };
        final harness = await createDesktopTestHarness(
          configureTransport: (transport) {
            transport.registerHandler('library', (_) {
              return <Map<String, dynamic>>[rawPlaylist];
            });
            transport.registerHandler('home', (_) {
              return <String, dynamic>{
                'tracks': qaSeedTracks()
                    .map((t) => t.toJson())
                    .toList(growable: false),
                'shelves': <Map<String, dynamic>>[
                  <String, dynamic>{
                    'title': 'Sélection',
                    'entries': <Map<String, dynamic>>[rawPlaylist],
                  },
                ],
              };
            });
            transport.registerHandler('page', (_) {
              return <String, dynamic>{
                'header': <String, dynamic>{
                  'title': 'PLCsHQTaZQCjA',
                  'subtitle': '12 titres',
                  'cover': 'seao://qa_cover_wave',
                },
                'tracks': qaSeedTracks()
                    .take(1)
                    .map((t) => t.toJson())
                    .toList(growable: false),
                'shelves': const <Object>[],
              };
            });
          },
        );
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);

        expect(find.textContaining('PLCsHQTaZQCjA'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_nav_library')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.textContaining('PLCsHQTaZQCjA'), findsNothing);

        await harness.controller.catalog.openCollection(
          id: 'PL_old_alpha',
          kind: 'playlist',
          seedTitle: 'Ancienne Playlist',
        );
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.collection,
            targetId: 'PLCsHQTaZQCjA',
            targetKind: 'playlist',
            seedTitle: 'Nouvelle Playlist',
          ),
        );
        expect(find.text('Ancienne Playlist'), findsNothing);
        expect(find.text('Nouvelle Playlist'), findsOneWidget);
        expect(find.textContaining('PLCsHQTaZQCjA'), findsNothing);
      },
    );

    testWidgets(
      'Server-assigned local deviceId is excluded across Account, Popover, Sidebar, PlayerBar & Sanctuary',
      (WidgetTester tester) async {
        var activeDev = 'srv_pc_99';
        final harness = await createDesktopTestHarness(
          configureTransport: (transport) {
            List<Map<String, dynamic>> devicesPayload() =>
                <Map<String, dynamic>>[
                  <String, dynamic>{
                    'deviceId': 'srv_pc_99',
                    'deviceName': 'Cet ordinateur',
                    'platform': 'linux',
                    'online': true,
                  },
                  <String, dynamic>{
                    'deviceId': 'dev_pixel_9',
                    'deviceName': 'Pixel 9 Pro',
                    'platform': 'android',
                    'online': true,
                  },
                ];
            transport.registerHandler('connect_pair_create', (_) {
              return <String, dynamic>{
                'groupId': 'grp_srv',
                'deviceId': 'srv_pc_99',
                'deviceToken': 'tok_srv',
                'code': 'Z8K4M2',
                'qrUri': 'seaow://connect/pair?code=Z8K4M2&group=grp_srv',
                'expiresAt': 1900000000,
                'activeDeviceId': activeDev,
                'devices': devicesPayload(),
              };
            });
            transport.registerHandler('connect_devices', (_) {
              return <String, dynamic>{
                'activeDeviceId': activeDev,
                'devices': devicesPayload(),
              };
            });
          },
        );
        addTearDown(harness.dispose);
        await harness.controller.social.createPairingCode();

        await pumpDesktopShell(
          tester,
          harness: harness,
          initialSettingsTab: DesktopSettingsTab.account,
        );
        expect(find.text('Cet ordinateur'), findsNothing);
        expect(find.text('Pixel 9 Pro'), findsOneWidget);

        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await pumpBoundedFrames(tester, ticks: 2);
        final navDevices = find.byKey(
          const ValueKey<String>('desktop_nav_devices'),
        );
        expect(
          find.descendant(of: navDevices, matching: find.text('1')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey<String>('desktop_player_output_pill')),
          findsNothing,
        );

        await tester.tap(navDevices);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.text('Cet ordinateur'), findsNothing);
        expect(find.text('Pixel 9 Pro'), findsOneWidget);

        activeDev = 'dev_pixel_9';
        await harness.controller.social.refreshDevices();
        await pumpBoundedFrames(tester, ticks: 2);
        expect(
          find.byKey(const ValueKey<String>('desktop_player_output_pill')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Polish checks: cold-start sidebarWidth hydration, update stages, Sanctuary backdrop, mute-from-0 restore, Last.fm clear, Podcasts reload & positionSecs seek',
      (WidgetTester tester) async {
        var updatePayload = <String, dynamic>{
          'stage': 'downloading',
          'percent': 64,
        };
        final harness = await createDesktopTestHarness(
          autoInitialize: false,
          configureTransport: (transport) {
            transport.registerHandler('desktop_settings_load', (_) {
              return AppSettings(
                themePreference: SeaowThemePreference.espresso,
                locale: SeaowLocale.fr,
                sidebarWidth: 280,
                volume: 0,
              ).toJson();
            });
            transport.registerHandler('desktop_update_status', (_) {
              return updatePayload;
            });
            transport.registerHandler('lastfm_login', (_) {
              throw Exception('lastfm_invalid');
            });
          },
        );
        addTearDown(harness.dispose);

        await pumpDesktopShell(tester, harness: harness);
        await harness.controller.initialize(
          localDir: '/tmp/test_cold_local',
          configDir: '/tmp/test_cold_config',
          enableBackgroundTimers: false,
        );
        await harness.controller.player.loadQueue(
          qaSeedTracks(),
          startIndex: 0,
          autoPlay: true,
        );
        await harness.controller.player.setVolume(0);
        await pumpBoundedFrames(tester, ticks: 2);

        expect(
          tester
              .getSize(find.byKey(const ValueKey<String>('desktop_sidebar')))
              .width,
          280.0,
        );

        expect(harness.controller.player.state.volume, 0);
        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_player_mute_btn')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.controller.player.state.volume, 50);

        await harness.controller.player.seek(145.0);
        await harness.controller.player.pollDesktopOnce();
        expect(
          harness.controller.player.state.positionSeconds,
          closeTo(145.0, 0.5),
        );

        await harness.controller.catalog.setHomeMood(HomeMood.podcasts);
        await harness.controller.catalog.loadExplore(ExploreSection.charts);
        final browseBefore = harness.transport.callsFor('browse').length;
        await tester.tap(find.text('Podcasts').last);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(
          harness.transport.callsFor('browse').length,
          greaterThan(browseBefore),
        );

        await harness.controller.social.createPairingCode();
        await harness.controller.social.refreshDevices();
        harness.controller.player.setExpandedSanctuary(true);
        await pumpBoundedFrames(tester, ticks: 2);
        await tester.tap(find.text('Pixel 9 Pro'));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(
          find.byKey(const ValueKey<String>('desktop_devices_popover')),
          findsOneWidget,
        );
        await tester.tapAt(const Offset(100.0, 400.0));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(
          find.byKey(const ValueKey<String>('desktop_devices_popover')),
          findsNothing,
        );
        await harness.controller.player.setVolume(0);
        await pumpBoundedFrames(tester, ticks: 1);
        expect(harness.controller.player.state.volume, 0);
        await tester.tap(find.byTooltip('Réactiver le son'));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.controller.player.state.volume, 50);
        harness.controller.player.setExpandedSanctuary(false);
        await pumpBoundedFrames(tester, ticks: 2);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_settings_btn')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_settings_tab_application')),
        );
        await pumpBoundedFrames(tester, ticks: 1);
        expect(find.text('APPLICATION'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_settings_tab_account')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        final strings = harness.controller.strings;
        final userField = find.widgetWithText(
          TextField,
          strings.lastFmUsername,
        );
        final passField = find.widgetWithText(
          TextField,
          strings.lastFmPassword,
        );
        await tester.ensureVisible(userField);
        await tester.enterText(userField, 'aurelien_lfm');
        await tester.enterText(passField, 'wrong_secret_123');
        await tester.tap(find.text(strings.lastFmSignIn));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(tester.widget<TextField>(passField).controller!.text, '');
        expect(
          tester.widget<TextField>(userField).controller!.text,
          'aurelien_lfm',
        );

        await harness.controller.updates.refreshStatus();
        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_settings_tab_about')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.textContaining('64%'), findsOneWidget);

        updatePayload = <String, dynamic>{'stage': 'installing'};
        await harness.controller.updates.refreshStatus();
        await pumpBoundedFrames(tester, ticks: 1);
        expect(
          find.text(harness.controller.strings.aboutInstallingPrefix),
          findsOneWidget,
        );
      },
    );
  });
}
