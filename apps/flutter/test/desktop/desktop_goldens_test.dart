import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/player_controller.dart';

import 'desktop_golden_fixtures.dart';

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('Desktop M4A Skia Goldens (16 PNGs: Espresso Dark + Crema Light)', () {
    for (final (SeaowThemePreference theme, String suffix)
        in const <(SeaowThemePreference, String)>[
          (SeaowThemePreference.espresso, 'dark'),
          (SeaowThemePreference.crema, 'light'),
        ]) {
      testWidgets('Golden Home ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_home_$suffix.png'),
        );
      });

      testWidgets('Golden Explore ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await harness.controller.catalog.loadExplore(ExploreSection.featured);
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(section: DesktopSection.explore),
        );
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_explore_$suffix.png'),
        );
      });

      testWidgets('Golden Library ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(section: DesktopSection.library),
        );
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_library_$suffix.png'),
        );
      });

      testWidgets('Golden Playlist Detail ($suffix)', (
        WidgetTester tester,
      ) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await harness.controller.catalog.openCollection(
          id: 'PLqa9x8y7z6w5v',
          kind: 'playlist',
          seedTitle: 'Nuit calme',
          seedSubtitle: 'Par Aurélien Closson · 24 titres · 1 h 18',
          seedCover: 'seao://qa_cover_wave',
        );
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.collection,
            targetId: 'PLqa9x8y7z6w5v',
            targetKind: 'playlist',
            seedTitle: 'Nuit calme',
            seedCover: 'seao://qa_cover_wave',
          ),
        );
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_playlist_detail_$suffix.png'),
        );
      });

      testWidgets('Golden Sanctuary ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        harness.controller.player.setDesktopTab(DesktopPlayerTab.lyrics);
        harness.controller.player.setExpandedSanctuary(true);
        await pumpDesktopShell(tester, harness: harness);
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_sanctuary_$suffix.png'),
        );
      });

      testWidgets('Golden Settings Account ($suffix)', (
        WidgetTester tester,
      ) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await harness.controller.social.refreshDevices();
        await harness.controller.social.createPairingCode();
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialSettingsTab: DesktopSettingsTab.account,
        );
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile(
            'goldens/v240_desktop_settings_account_$suffix.png',
          ),
        );
      });

      testWidgets('Golden Login ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(
          signedIn: false,
          autoLoadQueue: false,
          theme: theme,
        );
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_login_$suffix.png'),
        );
      });

      testWidgets('Golden Mini-Player ($suffix)', (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(theme: theme);
        addTearDown(harness.dispose);
        await harness.controller.toggleMiniMode(enabled: true);
        await pumpDesktopShell(
          tester,
          harness: harness,
          viewport: const Size(372.0, 128.0),
        );
        await expectLater(
          find.byType(MaterialApp),
          matchesGoldenFile('goldens/v240_desktop_mini_player_$suffix.png'),
        );
      });
    }
  });
}
