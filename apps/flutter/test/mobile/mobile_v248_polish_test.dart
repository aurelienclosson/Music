import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/text_sanitizer.dart';
import 'package:seaow_music/desktop/desktop_home_view.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_sanctuary_view.dart';
import 'package:seaow_music/models/catalog.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';

import 'mobile_test_harness.dart';

DesktopShellActions _noopDesktopActions() => DesktopShellActions(
  onNavigateSection: (_) {},
  onOpenCollection: ({
    required String id,
    required String kind,
    String? seedTitle,
    String? seedSubtitle,
    String? seedCover,
  }) {},
  onOpenArtist: ({
    required String id,
    String? seedName,
    String? seedCover,
  }) {},
  onGoBack: () {},
  onGoForward: () {},
  onSearchChanged: (_) {},
  onSearchSubmitted: (_) {},
  onClearSearch: () {},
  onOpenSettings: ([DesktopSettingsTab tab = DesktopSettingsTab.appearance]) {},
  onToggleTogetherPopover: () {},
  onToggleDevicesPopover: () {},
  onOpenCreatePlaylist: () {},
  onOpenEditPlaylist: ({
    required String playlistId,
    required String currentTitle,
    required String currentDescription,
  }) {},
  onOpenDeletePlaylist: ({
    required String playlistId,
    required String playlistTitle,
  }) {},
  onOpenPlaylistPicker: (_) {},
  onOpenTrackMenu: (_, _) {},
  onPlayCollection: (TrackItem _, {bool shuffle = false}) {},
);

void main() {
  group('v2.4.8 polish — moods, Nouveautés, descriptions, immersion & gestures', () {
    test('ExploreSection.newReleases maps to Rust browse section "new"', () {
      expect(ExploreSection.newReleases.browseKey, 'new');
    });

    test('sanitizeCollectionDescription strips edit placeholders & SEO boilerplate', () {
      expect(sanitizeCollectionDescription('Ajouter une description'), '');
      expect(sanitizeCollectionDescription('  Ajouter une description...  '), '');
      expect(sanitizeCollectionDescription('Add a description'), '');
      expect(sanitizeCollectionDescription('Description'), '');
      expect(sanitizeCollectionDescription('Aucune description'), '');
      expect(
        sanitizeCollectionDescription(
          'Profitez des vidéos et de la musique que vous aimez sur YouTube Music',
        ),
        '',
      );
      expect(
        sanitizeCollectionDescription('Ma sélection acoustique du matin'),
        'Ma sélection acoustique du matin',
      );
      final header = CollectionHeader.fromJson(<String, dynamic>{
        'kind': 'playlist',
        'id': 'PL_1',
        'title': 'Chill Mix',
        'description': 'Ajouter une description',
      });
      expect(header.description, '');
    });

    testWidgets(
      'Home moods (Détente, Focus, Nuit) load distinct shelves on Mobile and Desktop',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        h.transport.registerHandler('browse', (Map<String, dynamic> args) {
          final section = args['section']?.toString() ?? '';
          return switch (section) {
            'mood_chill' => <String, dynamic>{
              'shelves': <Map<String, dynamic>>[
                <String, dynamic>{
                  'title': 'Playlists Détente',
                  'entries': <Map<String, dynamic>>[
                    sampleCollectionJson('playlist', 'PL_CHILL', 'Nuages Lofi'),
                  ],
                },
              ],
            },
            'mood_focus' => <String, dynamic>{
              'shelves': <Map<String, dynamic>>[
                <String, dynamic>{
                  'title': 'Playlists Concentration',
                  'entries': <Map<String, dynamic>>[
                    sampleCollectionJson('playlist', 'PL_FOCUS', 'Deep Work Flow'),
                  ],
                },
              ],
            },
            'mood_night' => <String, dynamic>{
              'shelves': <Map<String, dynamic>>[
                <String, dynamic>{
                  'title': 'Ambiance Nocturne',
                  'entries': <Map<String, dynamic>>[
                    sampleCollectionJson('playlist', 'PL_NIGHT', 'Minuit Velours'),
                  ],
                },
              ],
            },
            'new' => <String, dynamic>{
              'shelves': <Map<String, dynamic>>[
                <String, dynamic>{
                  'title': 'Nouveaux albums',
                  'entries': <Map<String, dynamic>>[
                    sampleCollectionJson('album', 'MPREb_NEW1', 'Sortie 2026'),
                  ],
                },
              ],
            },
            _ => <String, dynamic>{'shelves': <Map<String, dynamic>>[]},
          };
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();
        expect(find.text('Écoutés récemment'), findsOneWidget);

        // Tap Détente -> loads mood_chill
        await tester.tap(find.byKey(const ValueKey<String>('mobile_mood_chill')));
        await tester.pumpAndSettle();
        expect(find.text('Playlists Détente'), findsOneWidget);
        expect(find.text('Nuages Lofi'), findsWidgets);

        // Tap Focus -> loads mood_focus
        await tester.tap(find.byKey(const ValueKey<String>('mobile_mood_focus')));
        await tester.pumpAndSettle();
        expect(find.text('Playlists Concentration'), findsOneWidget);
        expect(find.text('Deep Work Flow'), findsWidgets);

        // Tap Nuit -> loads mood_night
        final nightChip = find.byKey(const ValueKey<String>('mobile_mood_night'));
        await tester.ensureVisible(nightChip);
        await tester.pumpAndSettle();
        await tester.tap(nightChip);
        await tester.pumpAndSettle();
        expect(find.text('Ambiance Nocturne'), findsOneWidget);
        expect(find.text('Minuit Velours'), findsWidgets);

        // Navigate to Search tab -> tap Nouveautés -> sends section "new"
        await tester.tap(find.byKey(const ValueKey<String>('mobile_nav_tab_search')));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_explore_cat_newReleases')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Nouveaux albums'), findsOneWidget);
        expect(
          h.transport.callsFor('browse').any((c) => c.args['section'] == 'new'),
          isTrue,
        );

        // Desktop Home also renders the active mood's distinct shelf
        tester.view.physicalSize = const Size(1280.0, 800.0);
        tester.view.devicePixelRatio = 1.0;
        await tester.pumpWidget(
          MaterialApp(
            theme: resolveThemeData(SeaowThemePreference.espresso),
            home: Scaffold(
              body: DesktopHomeView(
                controller: h.app,
                actions: _noopDesktopActions(),
                currentHourOverride: 21,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text('Ambiance Nocturne'), findsOneWidget);
      },
    );

    testWidgets(
      'Mini-player progress bar is inset inside rounded capsule, animated immersion mounts, and SWR detail cache hits in 0ms',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await h.app.player.loadQueue(
          <TrackItem>[
            const TrackItem(
              id: 'vid_p1',
              title: 'Velvet Pulse',
              artist: 'Lina Vance',
              durationSeconds: 210,
            ),
          ],
          startIndex: 0,
          autoPlay: true,
        );

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pump(const Duration(milliseconds: 350));

        final miniRect = tester.getRect(
          find.byKey(const ValueKey<String>('mobile_mini_player')),
        );
        final progressRect = tester.getRect(
          find.byKey(const ValueKey<String>('mobile_mini_player_progress')),
        );
        expect(progressRect.left - miniRect.left, greaterThanOrEqualTo(20.0));
        expect(miniRect.right - progressRect.right, greaterThanOrEqualTo(20.0));

        // Open Now Playing -> living animated immersion backdrop is mounted
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_mini_player')),
        );
        await tester.pump(const Duration(milliseconds: 350));
        expect(
          find.byKey(const ValueKey<String>('seaow_animated_immersion_backdrop')),
          findsOneWidget,
        );

        // Collapse Now Playing
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_np_collapse_btn')),
        );
        await tester.pump(const Duration(milliseconds: 350));

        // Horizontal finger swipe on primary tabs pager moves from Home -> Search
        await tester.dragFrom(
          const Offset(360.0, 36.0),
          const Offset(-280.0, 0.0),
        );
        await tester.pump(const Duration(milliseconds: 350));
        await tester.pump(const Duration(milliseconds: 350));
        expect(
          find.byKey(const ValueKey<String>('mobile_search_field')),
          findsOneWidget,
        );

        // SWR 0ms cache hit when reopening an already-fetched playlist
        await h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
          seedTitle: 'Mes favoris',
        );
        expect(h.app.catalog.activeCollection?.tracks.isNotEmpty, isTrue);

        var sawImmediateTracks = false;
        void check() {
          final col = h.app.catalog.activeCollection;
          if (col != null && !col.loading && col.tracks.isNotEmpty) {
            sawImmediateTracks = true;
          }
        }
        h.app.catalog.addListener(check);
        final reopenFuture = h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
          seedTitle: 'Mes favoris',
        );
        check();
        h.app.catalog.removeListener(check);
        await reopenFuture;
        expect(sawImmediateTracks, isTrue);

        // Desktop Sanctuary mounts animated immersion backdrop too
        tester.view.physicalSize = const Size(1280.0, 800.0);
        tester.view.devicePixelRatio = 1.0;
        await tester.pumpWidget(
          MaterialApp(
            theme: resolveThemeData(SeaowThemePreference.espresso),
            home: DesktopSanctuaryView(
              controller: h.app,
              actions: _noopDesktopActions(),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 120));
        expect(
          find.byKey(const ValueKey<String>('seaow_animated_immersion_backdrop')),
          findsOneWidget,
        );
      },
    );
  });
}
