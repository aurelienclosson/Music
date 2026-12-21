import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/mobile/mobile_browse_widgets.dart';
import 'package:seaow_music/mobile/mobile_home_screen.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/widgets/playlist_picker_sheet.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

import 'mobile_test_harness.dart';

Finder _k(String key) => find.byKey(ValueKey<String>(key));

Future<void> _tapKey(WidgetTester tester, String key) async {
  final target = _k(key);
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

void _clean(
  ({FakeCoreTransport transport, FakeMobilePlatformGateway mobile, AppController app}) h,
) => addTearDown(() async {
  await h.app.shutdown();
  h.app.dispose();
  await h.mobile.dispose();
});

void _expectTouchTarget(WidgetTester tester, String key) {
  final size = tester.getSize(_k(key));
  expect(size.width, greaterThanOrEqualTo(40.0));
  expect(size.height, greaterThanOrEqualTo(40.0));
}

Future<void> _loadBundledGoogleSans(WidgetTester tester) async {
  await tester.runAsync(() async {
    final loader = FontLoader('GoogleSans');
    for (final name in const <String>[
      'google_sans_regular.ttf',
      'google_sans_medium.ttf',
      'google_sans_semibold.ttf',
      'google_sans_bold.ttf',
    ]) {
      final file = File('assets/fonts/$name');
      if (file.existsSync()) {
        loader.addFont(
          Future<ByteData>.value(ByteData.sublistView(file.readAsBytesSync())),
        );
      }
    }
    await loader.load();
  });
}

void main() {
  group('M3A-1 Iteration 3 Regressions — Session, Picker, Swipe & Layout', () {
    testWidgets(
      'account switch suppresses open & dismissed details and closes overlays without resurrection',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var accountId = 'acc_1';
        var epoch = 1;
        var name = 'Alice One';
        final h = await createMobileHarness(
          signedIn: true,
          accountId: accountId,
          sessionEpoch: epoch,
          fullName: name,
          configureTransport: (t) {
            t.registerHandler('auth_snapshot', (_) => <String, dynamic>{
              'signedIn': true,
              'accountId': accountId,
              'fullName': name,
              'plan': 'premium',
              'sessionEpoch': epoch,
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            settingsSheetBuilder: (_, _, {required onClose}) =>
                Container(key: const ValueKey<String>('stub_settings')),
            nowPlayingBuilder:
                (_, _, {
                  required onCollapse,
                  required onOpenDevices,
                  required onOpenOverflow,
                  required onOpenPlaylistPicker,
                  required onOpenArtist,
                }) => Container(key: const ValueKey<String>('stub_np')),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        expect(_k('mobile_collection_detail_screen'), findsOneWidget);

        accountId = 'acc_2';
        epoch = 2;
        name = 'Bob Two';
        await h.app.auth.signInWithGoogle(switchAccount: true);
        await tester.pumpAndSettle();
        expect(_k('mobile_collection_detail_screen'), findsNothing);
        expect(_k('mobile_home_header'), findsOneWidget);

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_home_avatar_btn');
        expect(_k('stub_settings'), findsOneWidget);

        accountId = 'acc_3';
        epoch = 3;
        name = 'Cara Three';
        await h.app.auth.signInWithGoogle(switchAccount: true);
        await tester.pumpAndSettle();
        expect(_k('stub_settings'), findsNothing);
        expect(_k('mobile_collection_detail_screen'), findsNothing);
        expect(_k('mobile_home_header'), findsOneWidget);

        await h.app.catalog.openArtist(
          id: 'UC_artist_1',
          seedName: 'Lina Vance',
        );
        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[makeTestTrack('vid_1', 'Track', 'Lina Vance')],
            currentIndex: 0,
            playing: false,
          ),
        );
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_mini_player');
        expect(_k('stub_np'), findsOneWidget);

        epoch = 4;
        await h.app.auth.signInWithGoogle(switchAccount: true);
        await tester.pumpAndSettle();
        expect(_k('stub_np'), findsNothing);
        expect(_k('mobile_artist_detail_screen'), findsNothing);
        expect(_k('mobile_home_header'), findsOneWidget);
      },
    );

    testWidgets(
      'initial accountId hydration null -> acc_1 on same sessionEpoch preserves Library tab',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        String? accountId;
        final h = await createMobileHarness(
          signedIn: true,
          accountId: null,
          sessionEpoch: 1,
          configureTransport: (t) {
            t.registerHandler('auth_snapshot', (_) => <String, dynamic>{
              'signedIn': true,
              'accountId': ?accountId,
              'fullName': 'Aurélien Closson',
              'plan': 'premium',
              'sessionEpoch': 1,
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_nav_tab_library');
        expect(_k('mobile_library_tabs'), findsOneWidget);

        accountId = 'acc_1';
        await h.app.auth.bootstrap();
        await tester.pumpAndSettle();
        expect(_k('mobile_library_tabs'), findsOneWidget);
      },
    );

    testWidgets(
      'sign-out and account switch dismiss open PlaylistPickerSheet modal routes cleanly',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var isSignedIn = true;
        var accountId = 'acc_1';
        var epoch = 1;
        final h = await createMobileHarness(
          signedIn: true,
          accountId: accountId,
          sessionEpoch: epoch,
          configureTransport: (t) {
            t.registerHandler('auth_snapshot', (_) => <String, dynamic>{
              'signedIn': isSignedIn,
              'accountId': isSignedIn ? accountId : null,
              'fullName': isSignedIn ? 'Aurélien Closson' : '',
              'plan': isSignedIn ? 'premium' : 'unknown',
              'sessionEpoch': epoch,
            });
            t.registerHandler('sign_out', (_) {
              isSignedIn = false;
              return <String, dynamic>{'signedOut': true};
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        final addBtn = find.byKey(SeaowTrackRow.playlistButtonKey).first;
        await tester.ensureVisible(addBtn);
        await tester.pumpAndSettle();
        await tester.tap(addBtn);
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsOneWidget);

        accountId = 'acc_2';
        epoch = 2;
        await h.app.auth.signInWithGoogle(switchAccount: true);
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsNothing);
        expect(find.byType(MobileHomeScreen), findsOneWidget);

        await tester.ensureVisible(addBtn);
        await tester.pumpAndSettle();
        await tester.tap(addBtn);
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsOneWidget);

        await h.app.auth.signOut();
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsNothing);
        expect(_k('mobile_sign_in_screen'), findsOneWidget);
      },
    );

    testWidgets(
      'external same-ID re-open navigates reliably while reloadForLanguage keeps dismissed details closed',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        _clean(h);

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        await h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
          seedTitle: 'Mes favoris',
        );
        await tester.pumpAndSettle();
        expect(_k('mobile_collection_detail_screen'), findsOneWidget);

        await h.app.catalog.openArtist(id: 'UC_artist_1', seedName: 'Lina');
        await tester.pumpAndSettle();
        expect(_k('mobile_artist_detail_screen'), findsOneWidget);

        await h.app.catalog.openCollection(
          id: 'PL_alpha_a',
          kind: 'playlist',
          seedTitle: 'Aube Calme',
        );
        await tester.pumpAndSettle();
        expect(_k('mobile_collection_detail_screen'), findsOneWidget);

        await h.app.catalog.openArtist(id: 'UC_artist_1', seedName: 'Lina');
        await tester.pumpAndSettle();
        expect(_k('mobile_artist_detail_screen'), findsOneWidget);

        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await h.app.settings.setLocale(SeaowLocale.en);
        await h.app.catalog.reloadForLanguage();
        await tester.pumpAndSettle();
        expect(_k('mobile_artist_detail_screen'), findsNothing);
        expect(_k('mobile_collection_detail_screen'), findsNothing);

        await h.app.catalog.openCollection(
          id: 'PL_alpha_a',
          kind: 'playlist',
          seedTitle: 'Aube Calme',
        );
        await tester.pumpAndSettle();
        expect(_k('mobile_collection_detail_screen'), findsOneWidget);
      },
    );

    testWidgets(
      'PlaylistPickerSheet never contaminates Track B on playlists_for error and recovers for Track C',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler('playlists_for', (Map<String, dynamic> args) {
              final videoId = args['videoId']?.toString() ?? '';
              if (videoId == 'vid_fy2') {
                throw Exception('network unavailable');
              }
              return <Map<String, dynamic>>[
                <String, dynamic>{
                  'id': 'PLCsHQTaZQCjA',
                  'title': 'Mes favoris',
                  'contains': videoId == 'vid_fy1',
                },
              ];
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        Future<void> openPickerAt(int idx) async {
          final btn = find.byKey(SeaowTrackRow.playlistButtonKey).at(idx);
          await tester.ensureVisible(btn);
          await tester.pumpAndSettle();
          await tester.tap(btn);
          await tester.pumpAndSettle();
        }

        SeaowIconGlyph glyphAt(int idx) {
          final btn = find.byKey(SeaowTrackRow.playlistButtonKey).at(idx);
          return tester
              .widget<SeaowIcon>(
                find.descendant(of: btn, matching: find.byType(SeaowIcon)).first,
              )
              .glyph;
        }

        await openPickerAt(0);
        expect(_k('playlist_choice_PLCsHQTaZQCjA'), findsOneWidget);
        await tester.tap(find.byKey(PlaylistPickerSheet.closeButtonKey));
        await tester.pumpAndSettle();
        expect(glyphAt(0), SeaowIcons.playlistDone);

        await openPickerAt(1);
        expect(_k('playlist_choice_PLCsHQTaZQCjA'), findsNothing);
        await h.app.library.refreshAll();
        await tester.pumpAndSettle();
        expect(_k('playlist_choice_PLCsHQTaZQCjA'), findsNothing);
        await tester.tap(find.byKey(PlaylistPickerSheet.closeButtonKey));
        await tester.pumpAndSettle();
        expect(glyphAt(1), SeaowIcons.playlistAdd);

        await openPickerAt(2);
        expect(_k('playlist_choice_PLCsHQTaZQCjA'), findsOneWidget);
      },
    );

    testWidgets(
      'playlist rename re-open and playlist creation with description never leak description into mobile_detail_metadata',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        var playlistTitle = 'Road Trip';
        var playlistDesc = 'Old desc';
        var createdTitle = '';
        var createdDesc = '';
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler('library', (_) => <Map<String, dynamic>>[
              sampleCollectionJson(
                'playlist',
                'PLCsHQTaZQCjA',
                playlistTitle,
                subtitle: '',
              ),
            ]);
            t.registerHandler('playlist_update', (Map<String, dynamic> args) {
              playlistTitle = args['title']?.toString() ?? playlistTitle;
              playlistDesc = args['description']?.toString() ?? playlistDesc;
              return null;
            });
            t.registerHandler('playlist_create', (Map<String, dynamic> args) {
              createdTitle = args['title']?.toString() ?? '';
              createdDesc = args['description']?.toString() ?? '';
              return 'PL_created_new';
            });
            t.registerHandler('page', (Map<String, dynamic> args) {
              if (args['id']?.toString() == 'PL_created_new') {
                return <String, dynamic>{
                  'header': <String, dynamic>{
                    'title': createdTitle,
                    'subtitle': '',
                    'stats': '0 titres',
                    'description': createdDesc,
                    'inLibrary': true,
                  },
                  'tracks': <Map<String, dynamic>>[],
                };
              }
              return <String, dynamic>{
                'header': <String, dynamic>{
                  'title': playlistTitle,
                  'artist': 'Lina Vance',
                  'artistId': 'UC_artist_1',
                  'subtitle': '',
                  'stats': '24 titres',
                  'description': playlistDesc,
                  'inLibrary': true,
                },
                'tracks': <Map<String, dynamic>>[
                  sampleTrackJson('vid_c1', 'Song One', 'Lina Vance'),
                ],
              };
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_nav_tab_library');
        await tester.tap(find.text('Road Trip').first);
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_detail_more_btn');
        await _tapKey(tester, 'mobile_detail_rename_action');

        await tester.enterText(
          _k('mobile_rename_playlist_input'),
          'Summer Vibes',
        );
        await tester.enterText(
          find
              .descendant(
                of: _k('mobile_rename_playlist_dialog'),
                matching: find.byType(TextField),
              )
              .at(1),
          'Description Clobber Check',
        );
        await _tapKey(tester, 'mobile_rename_playlist_confirm');

        final metaImmediate = tester.widget<Text>(_k('mobile_detail_metadata'));
        expect(metaImmediate.data, isNot(contains('Description Clobber Check')));
        expect(metaImmediate.data, contains('24 titres'));

        // Back to Library -> re-tap renamed playlist (pure UI flow).
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await tester.tap(find.text('Summer Vibes').first);
        await tester.pumpAndSettle();
        final metaReopenLib = tester.widget<Text>(_k('mobile_detail_metadata'));
        expect(metaReopenLib.data, isNot(contains('Description Clobber Check')));
        expect(metaReopenLib.data, contains('24 titres'));

        // External re-open without seedSubtitle must also stay unpolluted.
        await h.app.catalog.openCollection(
          id: 'PLCsHQTaZQCjA',
          kind: 'playlist',
        );
        await tester.pumpAndSettle();
        final metaExternal = tester.widget<Text>(_k('mobile_detail_metadata'));
        expect(metaExternal.data, isNot(contains('Description Clobber Check')));
        expect(metaExternal.data, contains('24 titres'));

        // Back to Library -> create new playlist with description -> tap it.
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        await _tapKey(tester, 'mobile_library_create_btn');
        await tester.enterText(
          _k('mobile_create_playlist_input'),
          'Evening Jazz',
        );
        await tester.enterText(
          _k('mobile_create_playlist_desc'),
          'Smooth sax for coding',
        );
        await _tapKey(tester, 'mobile_create_playlist_confirm');
        await tester.tap(find.text('Evening Jazz').first);
        await tester.pumpAndSettle();
        final metaCreated = tester.widget<Text>(_k('mobile_detail_metadata'));
        expect(metaCreated.data, isNot(contains('Smooth sax for coding')));
        expect(metaCreated.data, contains('0 titres'));
        expect(find.text('Smooth sax for coding'), findsOneWidget);
      },
    );

    testWidgets(
      'Mini-Player swipe matrix enforces exact touch-slop-free thresholds',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        _clean(h);

        await h.app.player.loadQueue(
          <TrackItem>[
            makeTestTrack('vid_1', 'One', 'Artist'),
            makeTestTrack('vid_2', 'Two', 'Artist'),
            makeTestTrack('vid_3', 'Three', 'Artist'),
          ],
          startIndex: 0,
          autoPlay: false,
        );
        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();
        final mini = _k('mobile_mini_player');

        Future<void> swipe(double dx, int ms, String expectedId) async {
          await tester.timedDrag(
            mini,
            Offset(dx, 0.0),
            Duration(milliseconds: ms),
          );
          await tester.pump(const Duration(milliseconds: 250));
          expect(h.app.player.currentTrack?.id, expectedId);
        }

        await swipe(-20.0, 35, 'vid_1');
        await swipe(20.0, 35, 'vid_1');
        await swipe(-32.0, 40, 'vid_2');
        await swipe(-52.0, 300, 'vid_3');
        await swipe(52.0, 300, 'vid_2');
        await swipe(32.0, 40, 'vid_1');
        await tester.pumpWidget(const SizedBox.shrink());
      },
    );

    testWidgets(
      'Create Dialog Ahem overflow, 4-slide Hero dot non-overlap, >=40dp GoogleSans widths, and Podcasts chip re-tap',
      (WidgetTester tester) async {
        const narrowSize = Size(320.0, 640.0);
        configureMobileViewport(tester, size: narrowSize);
        final h = await createMobileHarness(
          signedIn: true,
          configureTransport: (t) {
            t.registerHandler('page', (_) => <String, dynamic>{
              'header': <String, dynamic>{
                'title': 'Mes favoris',
                'artist': 'M',
                'artistId': 'UC_m',
                'subtitle': '12 titres',
              },
              'tracks': <Map<String, dynamic>>[
                sampleTrackJson('vid_m1', 'Solo', 'M'),
              ],
            });
          },
        );
        _clean(h);

        await tester.pumpWidget(
          wrapMobileShellForTest(app: h.app, viewportSize: narrowSize),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(
          tester.getRect(_k('mobile_hero_shuffle_btn')).right,
          lessThanOrEqualTo(tester.getRect(_k('mobile_hero_dots')).left),
        );

        await _tapKey(tester, 'mobile_mood_podcasts');
        expect(h.app.catalog.exploreSection, ExploreSection.podcasts);
        await _tapKey(tester, 'mobile_mood_forYou');
        await _tapKey(tester, 'mobile_nav_tab_search');
        await _tapKey(tester, 'mobile_explore_cat_charts');
        expect(h.app.catalog.exploreSection, ExploreSection.charts);
        await _tapKey(tester, 'mobile_nav_tab_home');
        await _tapKey(tester, 'mobile_mood_podcasts');
        expect(h.app.catalog.exploreSection, ExploreSection.podcasts);

        await _tapKey(tester, 'mobile_nav_tab_library');
        await _tapKey(tester, 'mobile_library_create_btn');
        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            viewportSize: narrowSize,
            viewInsets: const EdgeInsets.only(bottom: 280.0),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        tester.view.physicalSize = const Size(412.0, 915.0);
        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            viewportSize: const Size(412.0, 915.0),
            viewInsets: const EdgeInsets.only(bottom: 280.0),
            textScale: 1.5,
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();

        await _loadBundledGoogleSans(tester);
        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();
        _expectTouchTarget(tester, 'mobile_lib_tab_songs');

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        _expectTouchTarget(tester, 'mobile_detail_artist_link');

        // Bounded MobilePillChip(leadingIcon) inside horizontal Scrollable.
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: SizedBox(
                  width: 120.0,
                  child: MobilePillChip(
                    label: 'Very long label inside bounded horizontal slot',
                    leadingIcon: SeaowIcons.search,
                    onTap: () {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );
  });
}
