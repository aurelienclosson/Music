import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/widgets/qr_code_widget.dart';

import 'mobile_player_sheets_test.dart';
import 'mobile_test_harness.dart';

void main() {
  testWidgets(
    'Devices Sheet has ZERO Sliders, routes Bluetooth, shows Connect QR & 1-tap Listen Together',
    (WidgetTester tester) async {
      configureMobileViewport(tester);
      final h = await createMobileHarness(
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(h.app.dispose);

      h.mobile.emitAudioOutputs(const <AudioOutputDevice>[
        AudioOutputDevice(
          id: 'bt_buds',
          name: 'Pixel Buds Pro',
          kind: AudioOutputKind.bluetooth,
          active: true,
        ),
        AudioOutputDevice(
          id: 'bt_jbl',
          name: 'JBL Flip 6',
          kind: AudioOutputKind.bluetooth,
          active: false,
        ),
        AudioOutputDevice(
          id: 'speaker',
          name: 'Ce téléphone',
          kind: AudioOutputKind.speaker,
          active: false,
        ),
      ]);
      await h.app.player.loadQueue(
        <TrackItem>[makeTestTrack('vid_1', 'Origami Master', 'Brandon')],
        autoPlay: false,
      );
      await h.app.social.refreshDevices();

      await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
      await tester.pump(const Duration(milliseconds: 120));

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_mini_devices_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));

      expect(
        find.byKey(const ValueKey<String>('mobile_devices_sheet')),
        findsOneWidget,
      );
      expect(find.byType(Slider), findsNothing);
      expect(find.byType(Scrollbar), findsNothing);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_audio_output_bt_jbl')),
      );
      await tester.pump(const Duration(milliseconds: 100));
      expect(h.mobile.calls, contains('selectAudioOutput'));

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_pair_generate_btn')),
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_pair_generate_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byType(QrCodeWidget), findsOneWidget);
      expect(find.textContaining('ABC 123'), findsOneWidget);

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_together_host_btn')),
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_together_host_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(h.app.social.togetherSession, isNotNull);
      expect(
        find.byKey(const ValueKey<String>('mobile_together_leave_btn')),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_together_leave_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(h.app.social.togetherSession, isNull);
    },
  );

  testWidgets(
    'Settings Sheet covers all 6 sections, FR/EN switch, Last.fm, 2-step purge, About brand & zero Car Mode',
    (WidgetTester tester) async {
      configureMobileViewport(tester);
      final h = await createMobileHarness(
        distribution: 'direct',
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(h.app.dispose);

      await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
      await tester.pump(const Duration(milliseconds: 120));

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
      );
      await tester.pump(const Duration(milliseconds: 180));

      expect(
        find.byKey(const ValueKey<String>('mobile_settings_sheet')),
        findsOneWidget,
      );
      expect(find.byType(Scrollbar), findsNothing);
      expect(find.textContaining('Voiture'), findsNothing);
      expect(find.textContaining('Car Mode'), findsNothing);

      await tester.enterText(
        find.byKey(const ValueKey<String>('mobile_settings_lastfm_user')),
        'aurelien',
      );
      await tester.enterText(
        find.byKey(const ValueKey<String>('mobile_settings_lastfm_pass')),
        'pass1234',
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_settings_lastfm_signin_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        find.byKey(const ValueKey<String>('mobile_settings_lastfm_connected')),
        findsOneWidget,
      );

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_reset_reco_btn')),
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_settings_reset_reco_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        find.byKey(const ValueKey<String>('mobile_settings_reset_reco_done')),
        findsOneWidget,
      );

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_theme_segmented')),
      );
      await tester.pump(const Duration(milliseconds: 50));
      await tester.tap(find.text('Crema'));
      await tester.pump(const Duration(milliseconds: 100));
      expect(h.app.settings.themePreference, SeaowThemePreference.crema);

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_lang_segmented')),
      );
      await tester.pump(const Duration(milliseconds: 50));
      await tester.tap(find.text('English'));
      await tester.pump(const Duration(milliseconds: 150));
      expect(h.app.settings.locale, SeaowLocale.en);
      expect(find.text('Settings'), findsOneWidget);

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_purge_step1_btn')),
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_settings_purge_step1_btn')),
      );
      await tester.pump(const Duration(milliseconds: 100));
      expect(h.app.library.confirmPurgePending, isTrue);
      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_purge_confirm_btn')),
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_settings_purge_confirm_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      expect(h.app.library.confirmPurgePending, isFalse);

      await tester.ensureVisible(
        find.byKey(const ValueKey<String>('mobile_settings_ota_btn')),
      );
      expect(find.text('Seaow Music'), findsOneWidget);
      expect(find.text('v${h.app.updates.currentVersion}'), findsOneWidget);
      expect(
        find.byKey(const ValueKey<String>('mobile_settings_ota_btn')),
        findsOneWidget,
      );

      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pump();
      final storeHarness = await createMobileHarness(
        distribution: 'store',
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(storeHarness.app.dispose);
      await tester.pumpWidget(wrapMobileShellForTest(app: storeHarness.app));
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
      );
      await tester.pump(const Duration(milliseconds: 180));
      await tester.pump();
      expect(
        find.byKey(const ValueKey<String>('mobile_settings_sheet')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey<String>('mobile_settings_ota_btn')),
        findsNothing,
      );
    },
  );

  testWidgets('Zero RenderFlex overflow at 320x640 and 412x915 @ 1.3x scale', (
    WidgetTester tester,
  ) async {
    for (final cfg in const <(Size, double)>[
      (Size(320.0, 640.0), 1.0),
      (Size(412.0, 915.0), 1.3),
    ]) {
      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pump();
      configureMobileViewport(tester, size: cfg.$1);
      final h = await createMobileHarness(
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(h.app.dispose);

      await h.app.player.loadQueue(
        <TrackItem>[
          const TrackItem(
            id: 'trk_clip',
            title: 'Origami Master Extended Edition',
            artist: 'Brandon Fiechter Orchestra',
            artistId: 'UC_brandon',
            album: 'Sakura Skies',
            albumId: 'MPREb_sakura',
            durationSeconds: 320,
            hasVideoClip: true,
          ),
        ],
        autoPlay: false,
      );

      await tester.pumpWidget(
        wrapMobileShellForTest(
          app: h.app,
          viewportSize: cfg.$1,
          textScale: cfg.$2,
        ),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(tester.takeException(), isNull);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await tester.pump(const Duration(milliseconds: 160));
      expect(tester.takeException(), isNull);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_overflow_btn')),
      );
      await tester.pump(const Duration(milliseconds: 140));
      expect(tester.takeException(), isNull);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_overflow_sleep_timer')),
      );
      await tester.pump(const Duration(milliseconds: 140));
      expect(tester.takeException(), isNull);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_sleep_close_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_output_pill')),
      );
      await tester.pump(const Duration(milliseconds: 140));
      expect(tester.takeException(), isNull);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_devices_close_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_collapse_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
      );
      await tester.pump(const Duration(milliseconds: 160));
      final err = tester.takeException();
      expect(
        err,
        isNull,
        reason: 'cfg=$cfg error=${err is FlutterError ? err.toStringDeep() : err}',
      );
    }
  });
}
