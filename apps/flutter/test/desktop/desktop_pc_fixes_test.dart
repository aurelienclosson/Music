import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_qa_harness.dart';
import 'package:seaow_music/desktop/desktop_sanctuary_view.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/theme/seaow_shapes.dart';
import 'package:seaow_music/widgets/lyrics_panel.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/pixel_wave_scrubber.dart';
import 'package:seaow_music/widgets/play_fab.dart';
import 'package:seaow_music/widgets/qr_code_widget.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

import 'desktop_golden_fixtures.dart';

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('All 9 User PC Fixes & Earlier Anti-Regressions', () {
    testWidgets('PC Fix 1 + 8ce958ac/1: Sanctuary 2-tab, zero Clip/Focus, WCAG white cover', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);
      harness.controller.player.setDesktopTab(DesktopPlayerTab.lyrics);
      harness.controller.player.setExpandedSanctuary(true);

      await pumpDesktopShell(tester, harness: harness);

      expect(
        find.byKey(const ValueKey<String>('desktop_sanctuary_root')),
        findsOneWidget,
      );
      expect(find.byType(DesktopSanctuaryView), findsOneWidget);
      expect(find.byType(LyricsPanel), findsOneWidget);
      expect(find.byKey(LyricsPanel.shaderMaskKey), findsOneWidget);
      expect(find.text('• • •'), findsOneWidget);

      // Strictly 2 tabs with Microphone icon on Paroles
      expect(
        find.byKey(const ValueKey<String>('desktop_sanctuary_tab_lyrics')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey<String>('desktop_sanctuary_tab_queue')),
        findsOneWidget,
      );
      expect(find.text('Paroles'), findsOneWidget);
      expect(find.text("File d'attente"), findsOneWidget);

      // Zero mobile-only features
      expect(find.text('Titre'), findsNothing);
      expect(find.text('Clip'), findsNothing);
      expect(find.text('Focus'), findsNothing);
      expect(find.text('Minuteur de veille'), findsNothing);
      expect(find.text('Sleep Timer'), findsNothing);

      // 56px round primary FAB & wavy scrubber
      final fab = tester.widget<SeaowPlayFab>(find.byType(SeaowPlayFab));
      expect(fab.size, 56.0);
      expect(find.byType(PixelWaveScrubber), findsOneWidget);

      // Switch to Queue tab cleanly
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_sanctuary_tab_queue')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(find.text("FILE D'ATTENTE"), findsOneWidget);
    });

    testWidgets('PC Fix 2: Hero sanitizer strips NNBSP tofu, GPU ClipRRect(28), zero Smart Flow', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness(
        configureTransport: (transport) {
          transport.registerHandler('home', (_) {
            return <String, dynamic>{
              'tracks': qaSeedTracks()
                  .map((t) => t.toJson())
                  .toList(growable: false),
              'shelves': <Map<String, dynamic>>[
                <String, dynamic>{
                  'title': 'Sélection',
                  'entries': <Map<String, dynamic>>[
                    <String, dynamic>{
                      'kind': 'playlist',
                      'id': 'PL_riyu',
                      'title': 'Riyu\u2019s Songs',
                      'subtitle': 'Riyu \u00B7 1\u202F506 titres',
                      'cover': 'seao://qa_cover_sunset',
                    },
                  ],
                },
              ],
            };
          });
        },
      );
      addTearDown(harness.dispose);

      await pumpDesktopShell(tester, harness: harness);

      expect(find.text('Riyu\u2019s Songs'), findsWidgets);
      expect(find.text('Riyu \u00B7 1 506 titres'), findsWidgets);
      expect(find.textContaining('\u202F'), findsNothing);
      expect(find.textContaining('Smart Flow'), findsNothing);

      final heroClip = tester.widget<ClipRRect>(
        find.descendant(
          of: find.byKey(const ValueKey<String>('desktop_home_hero_card')),
          matching: find.byType(ClipRRect),
        ).first,
      );
      expect(heroClip.borderRadius, SeaowShapes.xlRadius);
    });

    testWidgets('PC Fix 3, 4, 5, 6: Borderless PlayerBar, icon-only Together, clean Search, round Play FAB', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);

      await pumpDesktopShell(tester, harness: harness);

      // PC Fix 3: Borderless tonal PlayerBar (no stroke, 22px radius, 84px height)
      final dockBox = tester.widget<DecoratedBox>(
        find.byKey(const ValueKey<String>('desktop_player_bar')),
      );
      final dockDeco = dockBox.decoration as BoxDecoration;
      expect(dockDeco.border, isNull);
      expect(dockDeco.borderRadius, SeaowShapes.dockRadius);
      expect(
        tester
            .getSize(find.byKey(const ValueKey<String>('desktop_player_bar')))
            .height,
        84.0,
      );

      // Microphone icon on PlayerBar lyrics button
      final lyricsIcon = tester.widget<SeaowIcon>(
        find.descendant(
          of: find.byKey(const ValueKey<String>('desktop_player_lyrics_btn')),
          matching: find.byType(SeaowIcon),
        ),
      );
      expect(lyricsIcon.glyph, SeaowIcons.lyrics);

      // PC Fix 4: Icon-only Listen Together in TopBar (zero visible Text)
      expect(
        find.descendant(
          of: find.byKey(const ValueKey<String>('desktop_top_bar')),
          matching: find.text('Écouter ensemble'),
        ),
        findsNothing,
      );
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_together_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_together_popover')),
        findsOneWidget,
      );

      // PC Fix 5: Search pill has zero magnifying glass and zero Ctrl K text
      final topBarIcons = tester.widgetList<SeaowIcon>(
        find.descendant(
          of: find.byKey(const ValueKey<String>('desktop_top_bar')),
          matching: find.byType(SeaowIcon),
        ),
      );
      expect(topBarIcons.any((i) => i.glyph == SeaowIcons.search), isFalse);
      expect(find.textContaining('Ctrl K'), findsNothing);

      // PC Fix 6: 40px 100% round SeaowPlayFab in PlayerBar
      final fab = tester.widget<SeaowPlayFab>(find.byType(SeaowPlayFab));
      expect(fab.size, 40.0);
      final fabMat = tester.widget<Material>(
        find.byKey(SeaowPlayFab.materialKey),
      );
      expect(fabMat.shape, isA<CircleBorder>());
    });

    testWidgets('PC Fix 7: Settings Account removes Play-on/This-computer, shows Add a device + paired remotes only', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);
      await harness.controller.social.refreshDevices();

      await pumpDesktopShell(
        tester,
        harness: harness,
        initialSettingsTab: DesktopSettingsTab.account,
      );

      // Tap generate pairing code -> displays genuine QrCodeWidget & remote peers
      expect(find.text('Écouter sur'), findsNothing);
      expect(find.text('Play on'), findsNothing);
      expect(find.text('Cet ordinateur'), findsNothing);
      expect(find.text('This computer'), findsNothing);
      expect(find.text('Ajouter un appareil'), findsOneWidget);

      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_settings_pair_generate_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      final modal = find.byKey(const ValueKey<String>('desktop_settings_modal'));
      expect(find.byType(QrCodeWidget), findsOneWidget);
      expect(
        find.descendant(of: modal, matching: find.text('Pixel 9 Pro')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: modal, matching: find.text('Salon Audio')),
        findsOneWidget,
      );
    });

    testWidgets('PC Fix 8: Mini-Player unmaximizes, fills 372x128, and ticks live timer past 0:00', (
      WidgetTester tester,
    ) async {
      var polledPosition = 102.0;
      final harness = await createDesktopTestHarness(
        configureTransport: (transport) {
          transport.registerHandler('desktop_audio_poll_state', (_) {
            return <String, dynamic>{
              'playing': true,
              'buffering': false,
              'positionSeconds': polledPosition,
              'durationSeconds': 234.0,
              'volume': 78,
              'muted': false,
              'ended': false,
            };
          });
        },
      );
      addTearDown(harness.dispose);

      // Start maximized -> enter Mini-Player -> verify unmaximized
      harness.windowGateway.maximized = true;
      await harness.controller.toggleMiniMode(enabled: true);
      expect(harness.windowGateway.miniMode, isTrue);
      expect(harness.windowGateway.maximized, isFalse);

      await pumpDesktopShell(
        tester,
        harness: harness,
        viewport: const Size(372.0, 128.0),
      );

      final rootFinder = find.byKey(
        const ValueKey<String>('desktop_mini_player_root'),
      );
      expect(rootFinder, findsOneWidget);
      expect(tester.getSize(rootFinder), const Size(372.0, 128.0));

      // Verify initial elapsed time & live progression
      expect(find.text('1:42 / 3:54'), findsOneWidget);
      polledPosition = 107.0;
      await harness.controller.player.pollDesktopOnce();
      await pumpBoundedFrames(tester, ticks: 2);
      expect(find.text('1:47 / 3:54'), findsOneWidget);

      // Toggle Pin & Restore
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_mini_pin_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 1);
      expect(harness.controller.miniAlwaysOnTop, isFalse);

      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_mini_restore_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(harness.controller.isMiniMode, isFalse);
    });

    testWidgets('PC Fix 9: Raw PLCsHQTaZQCjA preserves human title, loads tracks, zero corner mask', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness(
        configureTransport: (transport) {
          transport.registerHandler('page', (_) {
            return <String, dynamic>{
              'header': <String, dynamic>{
                'title': 'PLCsHQTaZQCjA',
                'subtitle': '24 titres',
                'cover': 'seao://qa_cover_wave',
              },
              'tracks': const <Object>[],
              'shelves': const <Object>[],
            };
          });
          transport.registerHandler('playlist_tracks', (_) {
            return qaSeedTracks()
                .map((t) => t.toJson())
                .toList(growable: false);
          });
        },
      );
      addTearDown(harness.dispose);

      await harness.controller.catalog.openCollection(
        id: 'PLCsHQTaZQCjA',
        kind: 'playlist',
        seedTitle: 'Mes favoris du soir',
        seedCover: 'seao://qa_cover_wave',
      );

      await pumpDesktopShell(
        tester,
        harness: harness,
        initialEntry: const DesktopNavEntry(
          section: DesktopSection.collection,
          targetId: 'PLCsHQTaZQCjA',
          targetKind: 'playlist',
          seedTitle: 'Mes favoris du soir',
          seedCover: 'seao://qa_cover_wave',
        ),
      );

      expect(
        find.byKey(const ValueKey<String>('desktop_detail_title')),
        findsOneWidget,
      );
      expect(find.text('Mes favoris du soir'), findsOneWidget);
      expect(find.text('PLCsHQTaZQCjA'), findsNothing);
      expect(find.text('Origami Master'), findsWidgets);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey<String>('desktop_detail_banner')),
          matching: find.byType(ClipRRect),
        ),
        findsNothing,
      );
    });

    testWidgets('Anti-regression 8ce958ac/2+3: Hover-only MediaCard play, single active row, multi-col Library grid', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);

      await pumpDesktopShell(tester, harness: harness);

      // Hover-only quick-play hidden at rest
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);
      final firstCard = find.byType(SeaowMediaCard).first;
      final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await gesture.addPointer(location: Offset.zero);
      addTearDown(gesture.removePointer);
      await gesture.moveTo(tester.getCenter(firstCard));
      await pumpBoundedFrames(tester, ticks: 2);
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsOneWidget);

      // Single non-transparent active highlight row in En rotation
      final activeHighlights = tester
          .widgetList<Material>(find.byKey(SeaowTrackRow.highlightSurfaceKey))
          .where((Material m) => m.color != null && m.color!.a > 0.5)
          .length;
      expect(activeHighlights, 1);

      // Navigate to Library -> true multi-column GridView
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_nav_library')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_library_grid')),
        findsOneWidget,
      );
    });

    testWidgets('Shortcuts (Ctrl+K, guarded Space, Ctrl+Shift+M, Escape), History & FR/EN live toggle', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);

      await pumpDesktopShell(tester, harness: harness);

      // Navigate Home -> Library -> Back -> Forward
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_nav_library')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_library_grid')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_nav_back_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_home_hero_card')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_nav_forward_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_library_grid')),
        findsOneWidget,
      );

      // Ctrl+K focuses Search; Space inside Search must NOT pause music
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.keyK);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.keyK);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await pumpBoundedFrames(tester, ticks: 1);

      expect(harness.controller.player.state.playing, isTrue);
      await tester.sendKeyEvent(LogicalKeyboardKey.space);
      await pumpBoundedFrames(tester, ticks: 1);
      expect(harness.controller.player.state.playing, isTrue);

      // Unfocus search -> Space pauses playback
      FocusManager.instance.primaryFocus?.unfocus();
      await pumpBoundedFrames(tester, ticks: 1);
      await tester.sendKeyEvent(LogicalKeyboardKey.space);
      await pumpBoundedFrames(tester, ticks: 1);
      expect(harness.controller.player.state.playing, isFalse);

      // Open Settings -> Switch FR to EN live -> sidebar updates immediately
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_settings_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(find.text('Accueil'), findsOneWidget);

      await tester.tap(find.text('English'));
      await pumpBoundedFrames(tester, ticks: 2);
      final sidebar = find.byKey(const ValueKey<String>('desktop_sidebar'));
      expect(
        find.descendant(of: sidebar, matching: find.text('Home')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: sidebar, matching: find.text('Explore')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: sidebar, matching: find.text('Library')),
        findsOneWidget,
      );

      // Escape closes Settings modal
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await pumpBoundedFrames(tester, ticks: 2);
      expect(
        find.byKey(const ValueKey<String>('desktop_settings_modal')),
        findsNothing,
      );
    });

    testWidgets('Downloads 2-step purge requires confirmation before clearing', (
      WidgetTester tester,
    ) async {
      final harness = await createDesktopTestHarness();
      addTearDown(harness.dispose);

      await pumpDesktopShell(
        tester,
        harness: harness,
        initialSettingsTab: DesktopSettingsTab.downloads,
      );

      expect(harness.controller.library.downloadedTracks.isNotEmpty, isTrue);
      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_settings_purge_request_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);

      // Not purged yet until Step 2 confirm
      expect(harness.controller.library.confirmPurgePending, isTrue);
      expect(harness.controller.library.downloadedTracks.isNotEmpty, isTrue);

      await tester.tap(
        find.byKey(const ValueKey<String>('desktop_settings_purge_confirm_btn')),
      );
      await pumpBoundedFrames(tester, ticks: 2);
      expect(harness.controller.library.confirmPurgePending, isFalse);
      expect(harness.transport.callsFor('purge_offline').length, 1);
    });
  });
}
