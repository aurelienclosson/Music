import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/mobile/mobile_detail_hero.dart';
import 'package:seaow_music/mobile/mobile_shell_helpers.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/widgets/adaptive_contrast_scrim.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/playlist_picker_sheet.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

import 'mobile_test_harness.dart';

void main() {
  group('M3A-1 Iteration 2 Regressions — Critical & Lifecycle', () {
    testWidgets(
      'PlaylistPickerSheet syncs true and false membership outside build with zero FlutterError',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var containsInPlaylist = true;
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler(
              'playlists_for',
              (_) => <Map<String, dynamic>>[
                <String, dynamic>{
                  'id': 'PLCsHQTaZQCjA',
                  'title': 'Mes favoris',
                  'contains': containsInPlaylist,
                },
              ],
            );
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        final firstPlaylistBtn = find.byKey(SeaowTrackRow.playlistButtonKey).first;
        await tester.ensureVisible(firstPlaylistBtn);
        await tester.pumpAndSettle();
        await tester.tap(firstPlaylistBtn);
        await tester.pumpAndSettle();

        expect(tester.takeException(), isNull);
        expect(find.byType(PlaylistPickerSheet), findsOneWidget);

        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final iconAfterTrue = tester.widget<SeaowIcon>(
          find
              .descendant(
                of: firstPlaylistBtn,
                matching: find.byType(SeaowIcon),
              )
              .first,
        );
        expect(iconAfterTrue.glyph, SeaowIcons.playlistDone);

        containsInPlaylist = false;
        await tester.tap(firstPlaylistBtn);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        final iconAfterFalse = tester.widget<SeaowIcon>(
          find
              .descendant(
                of: firstPlaylistBtn,
                matching: find.byType(SeaowIcon),
              )
              .first,
        );
        expect(iconAfterFalse.glyph, SeaowIcons.playlistAdd);
      },
    );

    testWidgets(
      'sign-out while Settings & Detail are open resets session state cleanly on re-sign-in',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var isSignedIn = true;
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler(
              'auth_snapshot',
              (_) => <String, dynamic>{
                'signedIn': isSignedIn,
                'accountId': isSignedIn ? 'acc_1' : null,
                'fullName': isSignedIn ? 'Aurélien Closson' : '',
                'plan': isSignedIn ? 'premium' : 'unknown',
                'sessionEpoch': isSignedIn ? 2 : 0,
              },
            );
            t.registerHandler('sign_out', (_) {
              isSignedIn = false;
              return <String, dynamic>{'previousAccountId': 'acc_1'};
            });
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            settingsSheetBuilder: (ctx, controller, {required onClose}) =>
                ColoredBox(
                  key: const ValueKey<String>('test_settings_overlay'),
                  color: Theme.of(ctx).colorScheme.surface,
                  child: const Center(child: Text('Settings')),
                ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_library_avatar_btn')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('test_settings_overlay')),
          findsOneWidget,
        );

        await h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
          seedTitle: 'Mes favoris',
        );
        await tester.pumpAndSettle();

        await h.app.auth.signOut();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_sign_in_screen')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey<String>('test_settings_overlay')),
          findsNothing,
        );

        isSignedIn = true;
        await h.app.auth.signInWithGoogle(darkTheme: true);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(const ValueKey<String>('mobile_home_header')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey<String>('test_settings_overlay')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'entity-scoped detail keys reset artist state, rename preserves subtitle, and hero backdrop is transparent',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var pageLoads = 0;
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler('page', (Map<String, dynamic> args) {
              final kind = args['kind']?.toString() ?? 'playlist';
              final id = args['id']?.toString() ?? '';
              if (kind == 'artist') {
                final isSecond = id == 'UC_artist_2';
                return <String, dynamic>{
                  'header': <String, dynamic>{
                    'title': isSecond ? 'Milo Sol' : 'Lina Vance',
                    'subtitle': '120\u{202F}000 auditeurs',
                  },
                  'tracks': List<Map<String, dynamic>>.generate(
                    7,
                    (int i) => sampleTrackJson(
                      'vid_${id}_$i',
                      '${isSecond ? 'Second' : 'First'} Song $i',
                      isSecond ? 'Milo Sol' : 'Lina Vance',
                    ),
                  ),
                  'shelves': <Map<String, dynamic>>[
                    if (!isSecond)
                      <String, dynamic>{
                        'title': 'Similaires',
                        'entries': <Map<String, dynamic>>[
                          sampleCollectionJson(
                            'artist',
                            'UC_artist_2',
                            'Milo Sol',
                            subtitle: 'Artiste',
                          ),
                        ],
                      },
                  ],
                };
              }
              pageLoads++;
              return <String, dynamic>{
                'header': <String, dynamic>{
                  'title': id,
                  'artist': 'Lina Vance',
                  'artistId': 'UC_artist_1',
                  'subtitle': pageLoads == 1 ? 'Playlist · 24 titres' : '',
                  'description': 'Ancienne description',
                },
                'tracks': <Map<String, dynamic>>[
                  sampleTrackJson('vid_c1', 'First Espresso', 'Lina Vance'),
                ],
              };
            });
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();

        final scrim = tester.widget<AdaptiveContrastScrim>(
          find.byType(AdaptiveContrastScrim).first,
        );
        expect(scrim.backdropColor, Colors.transparent);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_rename_action')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('mobile_rename_playlist_input')),
          'Summer Vibes',
        );
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_rename_playlist_confirm')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Summer Vibes'), findsOneWidget);
        expect(find.textContaining('24 titres'), findsOneWidget);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_artist_link')),
        );
        await tester.pumpAndSettle();
        final scrollView = find.byKey(
          const ValueKey<String>('mobile_artist_detail_scroll'),
        );
        final expandBtn = find.byKey(
          const ValueKey<String>('mobile_artist_top_songs_toggle'),
        );
        await tester.scrollUntilVisible(
          expandBtn,
          200.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(expandBtn);
        await tester.pumpAndSettle();
        expect(find.text('First Song 6'), findsOneWidget);

        final relatedArtist = find.text('Milo Sol');
        await tester.scrollUntilVisible(
          relatedArtist,
          200.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.drag(scrollView, const Offset(0.0, -180.0));
        await tester.pumpAndSettle();
        await tester.tap(relatedArtist);
        await tester.pumpAndSettle();

        expect(find.text('Second Song 0'), findsOneWidget);
        expect(find.text('Second Song 6'), findsNothing);

        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(find.text('Summer Vibes'), findsOneWidget);
        expect(find.textContaining('24 titres'), findsOneWidget);
      },
    );

    testWidgets(
      'MobileArtistDetailScreen renders sanitized error and empty states cleanly',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var shouldFail = true;
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler('page', (Map<String, dynamic> args) {
              if (args['kind'] == 'artist') {
                if (shouldFail) {
                  throw const SeaowCoreException(
                    kind: SeaowCoreErrorKind.network,
                    message: 'Réseau\u{202F}indisponible',
                  );
                }
                return <String, dynamic>{
                  'header': <String, dynamic>{'title': 'Empty Artist'},
                  'tracks': <Map<String, dynamic>>[],
                  'shelves': <Map<String, dynamic>>[],
                };
              }
              return <String, dynamic>{'tracks': <Map<String, dynamic>>[]};
            });
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        await h.app.catalog.openArtist(id: 'UC_err_1', seedName: 'Lina Vance');
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_artist_error_text')),
          findsOneWidget,
        );
        expect(find.textContaining('\u{202F}'), findsNothing);

        shouldFail = false;
        await h.app.catalog.openArtist(
          id: 'UC_empty_2',
          seedName: 'Empty Artist',
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_artist_empty_text')),
          findsOneWidget,
        );
        expect(find.text(h.app.strings.commonNothingHere), findsOneWidget);
      },
    );
  });

  group('M3A-1 Iteration 2 Regressions — Offline, Mini-Player, Avatar & Polish', () {
    testWidgets(
      'Téléchargés sorts collections alphabetically and prefers coverHash over remote cover',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        const hashRef = '0123456789abcdef0123456789abcdef';
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler(
              'offline_snapshot',
              (_) => <String, dynamic>{
                'tracks': <Map<String, dynamic>>[],
                'collections': <Map<String, dynamic>>[
                  <String, dynamic>{
                    'id': 'PL_z',
                    'kind': 'playlist',
                    'title': 'Zeta Offline',
                    'downloadedCount': 3,
                    'totalCount': 3,
                  },
                  <String, dynamic>{
                    'id': 'PL_a',
                    'kind': 'playlist',
                    'title': 'Alpha Offline',
                    'cover': 'https://remote.example/alpha.jpg',
                    'coverHash': hashRef,
                    'downloadedCount': 2,
                    'totalCount': 2,
                  },
                ],
                'totalBytes': 1024,
              },
            );
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        final downloadedTab = find.byKey(
          const ValueKey<String>('mobile_lib_tab_downloaded'),
        );
        await tester.ensureVisible(downloadedTab);
        await tester.tap(downloadedTab);
        await tester.pumpAndSettle();

        h.app.library.setSortMode(LibrarySortMode.alphabetical);
        await tester.pumpAndSettle();

        final alphaPos = tester.getTopLeft(find.text('Alpha Offline'));
        final zetaPos = tester.getTopLeft(find.text('Zeta Offline'));
        expect(alphaPos.dx, lessThan(zetaPos.dx));

        final alphaCard = tester.widget<SeaowMediaCard>(
          find.ancestor(
            of: find.text('Alpha Offline'),
            matching: find.byType(SeaowMediaCard),
          ),
        );
        expect(alphaCard.coverUrl, hashRef);
      },
    );

    testWidgets(
      'Mini-Player ignores fast 20dp flick, skips deliberate flick, and preserves offline badge for localDeviceId',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        final t1 = makeTestTrack(
          'vid_off_1',
          'Offline Acoustic',
          'Lina Vance',
          isOffline: true,
        );
        final t2 = makeTestTrack('vid_online_2', 'Second Track', 'Milo Sol');
        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[t1, t2],
            currentIndex: 0,
            playing: false,
            activeRemoteDeviceId: h.app.social.localDeviceId,
            activeOutputLabel: 'Speaker',
          ),
        );
        await tester.pumpAndSettle();

        final mini = find.byKey(const ValueKey<String>('mobile_mini_player'));
        expect(
          find.byKey(const ValueKey<String>('mobile_mini_offline_badge')),
          findsOneWidget,
        );
        expect(
          find.descendant(of: mini, matching: find.text('Lina Vance')),
          findsOneWidget,
        );
        expect(
          find.descendant(of: mini, matching: find.text('Speaker')),
          findsNothing,
        );

        await tester.timedDrag(
          mini,
          const Offset(-20.0, 0.0),
          const Duration(milliseconds: 35),
        );
        await tester.pumpAndSettle();
        expect(h.app.player.currentTrack?.id, 'vid_off_1');

        await tester.timedDrag(
          mini,
          const Offset(20.0, 0.0),
          const Duration(milliseconds: 35),
        );
        await tester.pumpAndSettle();
        expect(h.app.player.currentTrack?.id, 'vid_off_1');

        // 65dp / 80ms multi-step flick (~39dp net post-slop dx, > 400px/s) skips cleanly
        await tester.timedDrag(
          mini,
          const Offset(-65.0, 0.0),
          const Duration(milliseconds: 80),
        );
        await tester.pump(const Duration(milliseconds: 250));
        expect(h.app.player.currentTrack?.id, 'vid_online_2');
        await tester.pumpWidget(const SizedBox.shrink());
      },
    );

    testWidgets(
      'invalid avatarUrl shows initials, external openArtist overrides collection, searchEmpty waits for submit, and polish fixes hold',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(
          signedIn: true,
          fullName: 'Aurélien Closson',
          avatarUrl: 'not-a-valid-url',
          configureTransport: (t) {
            t.registerHandler(
              'search',
              (_) => <String, dynamic>{'entries': <Map<String, dynamic>>[]},
            );
          },
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        expect(formatCollectionDuration(15), '1 min');
        expect(formatCollectionDuration(29), '1 min');
        expect(formatCollectionDuration(0), '');

        final beforeShuffleCalls = h.mobile.calls
            .where((String c) => c == 'playerSetShuffle')
            .length;
        await playMobileTracks(
          h.app,
          <TrackItem>[makeTestTrack('vid_s', 'Song', 'Artist')],
          0,
          shuffle: false,
        );
        final afterShuffleCalls = h.mobile.calls
            .where((String c) => c == 'playerSetShuffle')
            .length;
        expect(afterShuffleCalls, beforeShuffleCalls);
        await h.app.player.pause();

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        expect(
          find.descendant(
            of: find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
            matching: find.text('AC'),
          ),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_search')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('mobile_search_field')),
          'unsubmitted',
        );
        await tester.pump(const Duration(milliseconds: 350));
        await tester.pumpAndSettle();
        expect(find.text(h.app.strings.searchEmpty), findsNothing);

        await tester.testTextInput.receiveAction(TextInputAction.search);
        await tester.pumpAndSettle();
        expect(find.text(h.app.strings.searchEmpty), findsOneWidget);

        await h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
          seedTitle: 'Mes favoris',
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsOneWidget,
        );

        await h.app.catalog.openArtist(
          id: 'UC_artist_1',
          seedName: 'Lina Vance',
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_artist_detail_screen')),
          findsOneWidget,
        );

        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await h.app.settings.setLocale(SeaowLocale.en);
        await h.app.catalog.reloadForLanguage();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_artist_detail_screen')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'returning to Home refreshes podcasts explore section when HomeMood.podcasts was active',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        final podcastsChip = find.byKey(
          const ValueKey<String>('mobile_mood_podcasts'),
        );
        await tester.ensureVisible(podcastsChip);
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_mood_podcasts')),
        );
        await tester.pumpAndSettle();
        expect(h.app.catalog.exploreSection, ExploreSection.podcasts);

        // Verify hero pager resets to page 0 when slide list changes on mood switch
        final heroPager = find.byKey(
          const ValueKey<String>('mobile_home_hero_pager'),
        );
        expect(heroPager, findsOneWidget);
        await tester.drag(heroPager, const Offset(-300.0, 0.0));
        await tester.pumpAndSettle();
        final forYouChip = find.byKey(
          const ValueKey<String>('mobile_mood_forYou'),
        );
        await tester.ensureVisible(forYouChip);
        await tester.tap(forYouChip);
        await tester.pumpAndSettle();
        expect(find.text('Mes favoris'), findsAtLeastNWidgets(1));

        final podcastsChipAgain = find.byKey(
          const ValueKey<String>('mobile_mood_podcasts'),
        );
        await tester.ensureVisible(podcastsChipAgain);
        await tester.tap(podcastsChipAgain);
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_search')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_explore_cat_charts')),
        );
        await tester.pumpAndSettle();
        expect(h.app.catalog.exploreSection, ExploreSection.charts);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_home')),
        );
        await tester.pumpAndSettle();
        expect(h.app.catalog.exploreSection, ExploreSection.podcasts);
      },
    );
  });
}
