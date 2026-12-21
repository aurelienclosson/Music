import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_qa_harness.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/playlist_picker_sheet.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

import 'desktop_golden_fixtures.dart';

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('Desktop Iteration 2 Lifecycle, Search, Ctrl+K, Sorting & Menu Fixes', () {
    testWidgets(
      'Playlist form dialog Cancel/Escape/Submit lifecycle has zero disposal errors & delete surfaces backend errors',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(
          autoLoadQueue: false,
          configureTransport: (transport) {
            transport.registerHandler('playlist_create', (_) {
              return <String, dynamic>{'id': 'PL_created_ok'};
            });
            transport.registerHandler('playlist_delete', (_) {
              throw Exception('service_unavailable');
            });
          },
        );
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_sidebar_new_playlist_btn')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('desktop_playlist_title_input')),
          'Brouillon',
        );
        await tester.tap(find.text('Annuler'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_sidebar_new_playlist_btn')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('desktop_playlist_title_input')),
          'Test Escape',
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_sidebar_new_playlist_btn')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('desktop_playlist_title_input')),
          'Mix Hiver',
        );
        await tester.pump();
        await tester.tap(find.text('Créer'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(harness.transport.callsFor('playlist_create').length, 1);

        await harness.controller.catalog.openCollection(
          id: 'PLqa9x8y7z6w5v',
          kind: 'playlist',
          seedTitle: 'Nuit calme',
        );
        await tester.tap(
          find.byKey(
            const ValueKey<String>('desktop_sidebar_playlist_PLqa9x8y7z6w5v'),
          ),
        );
        await tester.pumpAndSettle();
        final deleteBtn = find.byTooltip('Supprimer');
        expect(deleteBtn, findsOneWidget);
        await tester.tap(deleteBtn);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Supprimer la playlist'));
        await tester.pumpAndSettle();
        expect(find.byType(AlertDialog), findsOneWidget);
        expect(harness.controller.library.errorMessage, isNotNull);
        expect(
          find.text(harness.controller.library.errorMessage!),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Live search debounces 420ms, lets 260ms suggestions fire, syncs Back/Forward & shows searchError',
      (WidgetTester tester) async {
        var failSearch = false;
        final harness = await createDesktopTestHarness(
          configureTransport: (transport) {
            transport.registerHandler('suggest', (_) {
              return <String>['daft punk', 'daft punk live'];
            });
            transport.registerHandler('search', (args) {
              if (failSearch) {
                throw Exception('network_error');
              }
              return <String, dynamic>{
                'entries': qaSeedTracks()
                    .take(2)
                    .map((t) => t.toJson())
                    .toList(growable: false),
              };
            });
          },
        );
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);

        final searchFinder = find.byKey(
          const ValueKey<String>('desktop_search_input'),
        );
        for (final prefix in const <String>['d', 'da', 'daf', 'daft']) {
          await tester.enterText(searchFinder, prefix);
          await tester.pump(const Duration(milliseconds: 50));
        }

        // At +280ms: 260ms suggest fired, 420ms live search has NOT fired yet
        await tester.pump(const Duration(milliseconds: 280));
        expect(harness.transport.callsFor('suggest').length, 1);
        expect(find.text('daft punk'), findsOneWidget);
        expect(harness.transport.callsFor('search').length, 0);

        // At +200ms more (480ms total): search fires ONCE for 'daft'
        await tester.pump(const Duration(milliseconds: 200));
        expect(harness.transport.callsFor('search').length, 1);
        expect(harness.controller.catalog.recentSearches, <String>['daft']);

        // Back clears TopBar input; Forward restores 'daft'
        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_nav_back_btn')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        expect(tester.widget<TextField>(searchFinder).controller!.text, '');

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_nav_forward_btn')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        expect(tester.widget<TextField>(searchFinder).controller!.text, 'daft');

        // Failing search renders catalog.searchError
        failSearch = true;
        await tester.enterText(searchFinder, 'boom');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.controller.catalog.searchError, isNotNull);
        expect(
          find.text(harness.controller.catalog.searchError!),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Ctrl+K closes Sanctuary, exits Mini-Player entered from Sanctuary without re-opening Sanctuary, and pops open modal dialogs',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);
        await pumpDesktopShell(tester, harness: harness);

        Future<void> pressCtrlK() async {
          await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
          await tester.sendKeyDownEvent(LogicalKeyboardKey.keyK);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.keyK);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
          await tester.pump();
          await tester.pump(const Duration(milliseconds: 50));
          await tester.pump(const Duration(milliseconds: 50));
        }

        FocusNode currentSearchFocus() {
          final field = tester.widget<TextField>(
            find.byKey(const ValueKey<String>('desktop_search_input')),
          );
          return field.focusNode!;
        }

        harness.controller.player.setExpandedSanctuary(true);
        await pumpBoundedFrames(tester, ticks: 2);
        await pressCtrlK();
        expect(harness.controller.player.state.expandedSanctuary, isFalse);
        expect(currentSearchFocus().hasFocus, isTrue);

        FocusManager.instance.primaryFocus?.unfocus();
        harness.controller.player.setExpandedSanctuary(true);
        await pumpBoundedFrames(tester, ticks: 1);
        await harness.controller.toggleMiniMode(enabled: true);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.controller.isMiniMode, isTrue);

        await pressCtrlK();
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.controller.isMiniMode, isFalse);
        expect(harness.controller.player.state.expandedSanctuary, isFalse);
        expect(currentSearchFocus().hasFocus, isTrue);

        FocusManager.instance.primaryFocus?.unfocus();
        await tester.tap(find.byTooltip('Ajouter à une playlist').first);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.byType(PlaylistPickerSheet), findsOneWidget);

        await pressCtrlK();
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.byType(PlaylistPickerSheet), findsNothing);
        expect(currentSearchFocus().hasFocus, isTrue);
      },
    );

    testWidgets(
      'Search & Explore overflow menus open, Related Artists route to Artist Detail, and playable quick-play avoids page()',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness(
          configureTransport: (transport) {
            transport.registerHandler('search', (_) {
              return <String, dynamic>{
                'entries': <Map<String, dynamic>>[
                  qaSeedTracks().first.toJson(),
                ],
              };
            });
            transport.registerHandler('page', (args) {
              if (args['kind'] == 'artist') {
                return <String, dynamic>{
                  'header': <String, dynamic>{
                    'title': 'Brandon Fiechter',
                    'subtitle': '420 k abonnés',
                    'cover': 'seao://qa_cover_moon',
                    'subscribed': true,
                  },
                  'tracks': qaSeedTracks()
                      .take(2)
                      .map((t) => t.toJson())
                      .toList(growable: false),
                  'shelves': <Map<String, dynamic>>[
                    <String, dynamic>{
                      'title': 'Artistes similaires',
                      'entries': <Map<String, dynamic>>[
                        <String, dynamic>{
                          'kind': 'artist',
                          'id': 'UCrelated_99',
                          'title': 'Rosa Linn',
                          'subtitle': '1,2 M abonnés',
                          'cover': 'seao://qa_cover_sunset',
                        },
                        qaSeedTracks()[1].toJson(),
                      ],
                    },
                  ],
                };
              }
              return <String, dynamic>{
                'header': <String, dynamic>{'title': 'Playlist'},
                'tracks': const <Object>[],
                'shelves': const <Object>[],
              };
            });
          },
        );
        addTearDown(harness.dispose);
        await harness.controller.catalog.submitSearch('origami');
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.search,
            searchQuery: 'origami',
          ),
        );

        final searchMore = find.descendant(
          of: find.byType(SeaowTrackRow).first,
          matching: find.byWidgetPredicate(
            (Widget w) => w is SeaowIcon && w.glyph == SeaowIcons.moreVert,
          ),
        );
        await tester.tap(searchMore);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.text('Lire ensuite'), findsOneWidget);
        expect(find.text('Ajouter à une playlist'), findsOneWidget);
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await pumpBoundedFrames(tester, ticks: 2);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_nav_explore')),
        );
        await pumpBoundedFrames(tester, ticks: 2);
        await tester.tap(find.text('Nouveautés').first);
        await pumpBoundedFrames(tester, ticks: 2);
        final exploreMore = find.descendant(
          of: find.byType(SeaowTrackRow).first,
          matching: find.byWidgetPredicate(
            (Widget w) => w is SeaowIcon && w.glyph == SeaowIcons.moreVert,
          ),
        );
        await tester.tap(exploreMore);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(find.text('Lire ensuite'), findsOneWidget);
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await pumpBoundedFrames(tester, ticks: 2);

        await harness.controller.catalog.openArtist(
          id: 'UCartist_brandon',
          seedName: 'Brandon Fiechter',
        );
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.artist,
            targetId: 'UCartist_brandon',
            targetKind: 'artist',
            seedTitle: 'Brandon Fiechter',
          ),
        );
        final cards = tester
            .widgetList<SeaowMediaCard>(find.byType(SeaowMediaCard))
            .toList();
        expect(cards.first.isArtist, isTrue);

        final pageCallsBefore = harness.transport.callsFor('page').length;
        final playableCard = find.byType(SeaowMediaCard).at(1);
        await tester.ensureVisible(playableCard);
        final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
        await mouse.addPointer(location: Offset.zero);
        addTearDown(mouse.removePointer);
        await mouse.moveTo(tester.getCenter(playableCard));
        await pumpBoundedFrames(tester, ticks: 2);
        await tester.tap(find.byKey(SeaowMediaCard.quickPlayButtonKey));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.transport.callsFor('page').length, pageCallsBefore);
        expect(harness.controller.player.currentTrack?.id, 'trk_snap');

        await tester.tap(find.byType(SeaowMediaCard).first);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(harness.transport.callsFor('page').last.args['kind'], 'artist');
        expect(
          harness.transport.callsFor('page').last.args['id'],
          'UCrelated_99',
        );
      },
    );

    testWidgets(
      'Library Titres sorting sorts A-Z, Recently Played, and Recently Added',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);
        await pumpDesktopShell(
          tester,
          harness: harness,
          initialEntry: const DesktopNavEntry(section: DesktopSection.library),
        );

        await tester.tap(find.text('Titres'));
        await pumpBoundedFrames(tester, ticks: 2);

        List<String> renderedTrackTitles() {
          return tester
              .widgetList<SeaowTrackRow>(find.byType(SeaowTrackRow))
              .map((SeaowTrackRow r) => r.track.title)
              .toList(growable: false);
        }

        final original = renderedTrackTitles();
        expect(original.first, 'Origami Master');

        await tester.tap(find.text('Alphabétique A–Z'));
        await pumpBoundedFrames(tester, ticks: 2);
        final alpha = renderedTrackTitles();
        final expectedAlpha = List<String>.from(alpha)
          ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
        expect(alpha, expectedAlpha);
        expect(alpha.first, 'Cherry Mist');

        await tester.tap(find.text('Écoutés récemment'));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(renderedTrackTitles().first, 'Origami Master');

        await tester.tap(find.text('Récemment ajoutés'));
        await pumpBoundedFrames(tester, ticks: 2);
        expect(renderedTrackTitles(), original);
      },
    );
  });
}
