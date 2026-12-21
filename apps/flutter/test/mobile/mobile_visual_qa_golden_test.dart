import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/state/player_controller.dart';

import 'mobile_golden_fixtures.dart';

void main() {
  setUpAll(ensureMobileGoldenFontsLoaded);

  const themes = <(String, SeaowThemePreference)>[
    ('dark', SeaowThemePreference.espresso),
    ('light', SeaowThemePreference.crema),
  ];

  for (final (String suffix, SeaowThemePreference theme) in themes) {
    testWidgets('golden: v240_mobile_sign_in_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(
        theme: theme,
        signedIn: false,
        preloadPlayback: false,
      );
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_sign_in_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_home_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_home_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_explore_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_nav_tab_search')),
      );
      await pumpMobileBoundedFrames(tester);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_explore_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_library_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
      );
      await pumpMobileBoundedFrames(tester);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_library_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_playlist_detail_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
      );
      await pumpMobileBoundedFrames(tester);

      await tester.tap(find.text('Nuit calme').first);
      await pumpMobileBoundedFrames(tester, ticks: 5);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_playlist_detail_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_now_playing_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await pumpMobileBoundedFrames(tester, ticks: 5);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_now_playing_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_now_playing_lyrics_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      app.player.setFocusMode(true);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await pumpMobileBoundedFrames(tester);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_tab_lyrics')),
      );
      await pumpMobileBoundedFrames(tester, ticks: 10);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_now_playing_lyrics_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_devices_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(
        theme: theme,
        generatePairCode: true,
      );
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await pumpMobileBoundedFrames(tester);
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_output_pill')),
      );
      await pumpMobileBoundedFrames(tester, ticks: 5);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_devices_$suffix.png'),
      );
    });

    testWidgets('golden: v240_mobile_settings_$suffix', (
      WidgetTester tester,
    ) async {
      final app = await createMobileGoldenApp(theme: theme);
      addTearDown(app.dispose);
      await pumpMobileGoldenShell(tester, app: app);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
      );
      await pumpMobileBoundedFrames(tester, ticks: 5);

      await expectLater(
        find.byType(MaterialApp),
        matchesGoldenFile('goldens/v240_mobile_settings_$suffix.png'),
      );
    });
  }
}
