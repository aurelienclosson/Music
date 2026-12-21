import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/main.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

import 'mobile_test_harness.dart';

void main() {
  group('M3A-1 Pre-bootstrap & Sign-In', () {
    testWidgets(
      'preserves uninitialized foundation contract at 412x915 @ 1.3x',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(initialize: false, signedIn: false);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          MediaQuery(
            data: const MediaQueryData(
              size: Size(412.0, 915.0),
              textScaler: TextScaler.linear(1.3),
            ),
            child: SeaowApp(controller: h.app, forceDesktopShell: false),
          ),
        );
        await tester.pumpAndSettle();

        expect(tester.takeException(), isNull);
        expect(
          find.byKey(const ValueKey<String>('mobile_shell_root')),
          findsOneWidget,
        );
        expect(find.byType(SeaowEmblem), findsOneWidget);
        expect(find.text('Aucun titre en cours'), findsOneWidget);
        expect(find.text('Accueil'), findsOneWidget);
        expect(find.text('Recherche'), findsOneWidget);
        expect(find.text('Bibliothèque'), findsOneWidget);
        expectCleanMobileChrome(tester);

        await h.app.settings.setThemePreference(SeaowThemePreference.crema);
        await h.app.settings.setLocale(SeaowLocale.en);
        await tester.pumpAndSettle();

        final scaffold = tester.widget<Scaffold>(
          find.byKey(const ValueKey<String>('mobile_shell_root')),
        );
        expect(
          scaffold.backgroundColor?.toARGB32(),
          SeaowLightColors.surface.toARGB32(),
        );
        expect(find.text('No song playing'), findsOneWidget);
        expect(find.text('Home'), findsOneWidget);
        expect(find.text('Search'), findsOneWidget);
        expect(find.text('Library'), findsOneWidget);
      },
    );

    testWidgets(
      'renders minimalist Sign-In screen, error banner, and invokes Google CTA',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: false);
        h.mobile.signInResult = const MobileSignInResult(
          ok: false,
          error: 'Connexion annulée.',
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_sign_in_screen')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey<String>('mobile_signin_emblem')),
          findsOneWidget,
        );
        expect(find.byType(SeaowEmblem), findsOneWidget);
        expect(find.text('Connectez-vous pour écouter'), findsOneWidget);
        expect(find.text('Se connecter avec Google'), findsOneWidget);
        expect(find.byType(TextField), findsNothing);
        expect(find.textContaining('Audio Hi-Fi'), findsNothing);
        expect(find.textContaining('Mode hors-ligne'), findsNothing);
        expectCleanMobileChrome(tester);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_signin_google_cta')),
        );
        await tester.pumpAndSettle();
        expect(h.mobile.calls, contains('startGoogleSignIn'));
        expect(
          find.byKey(const ValueKey<String>('mobile_signin_error_banner')),
          findsOneWidget,
        );
      },
    );
  });

  group('M3A-1 Home Screen & Media Cards', () {
    testWidgets(
      'renders greeting, mood chips, POUR VOUS hero, sanitized text, and zero resting quick-play',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        var settingsTapped = 0;
        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            currentHourOverride: 10,
            textScale: 1.3,
            onSettingsRequested: () => settingsTapped++,
          ),
        );
        await tester.pumpAndSettle();

        expect(tester.takeException(), isNull);
        expect(find.text('Bonjour, Aurélien'), findsOneWidget);
        expect(find.byType(SeaowEmblem), findsOneWidget);
        expect(
          find.byKey(const ValueKey<String>('mobile_home_hero_pager')),
          findsOneWidget,
        );
        expect(find.text('POUR VOUS'), findsOneWidget);
        expect(find.textContaining('SMART FLOW'), findsNothing);
        expect(find.text('1 506 écoutes'), findsAtLeastNWidgets(1));
        expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);
        expectCleanMobileChrome(tester);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_home_avatar_btn')),
        );
        await tester.pumpAndSettle();
        expect(settingsTapped, 1);

        final podcastsChip = find.byKey(
          const ValueKey<String>('mobile_mood_podcasts'),
        );
        await tester.ensureVisible(podcastsChip);
        await tester.pumpAndSettle();
        await tester.tap(podcastsChip);
        await tester.pumpAndSettle();
        expect(h.app.catalog.homeMood, HomeMood.podcasts);
        expect(find.text('Café & Sons'), findsAtLeastNWidgets(1));

        await tester.pumpWidget(
          wrapMobileShellForTest(app: h.app, currentHourOverride: 20),
        );
        await tester.pumpAndSettle();
        expect(find.text('Bonsoir, Aurélien'), findsOneWidget);
      },
    );
  });

  group('M3A-1 Explore & Search', () {
    testWidgets(
      'renders empty banners + trending, autocomplete chips, filters, and clear button',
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

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_search')),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_explore_categories')),
          findsOneWidget,
        );
        expect(find.text('Nouveautés'), findsOneWidget);
        expect(find.text('Classements'), findsOneWidget);
        expect(find.text('Podcasts'), findsOneWidget);
        expect(find.text('Trend One'), findsOneWidget);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_explore_cat_charts')),
        );
        await tester.pumpAndSettle();
        expect(h.app.catalog.exploreSection, ExploreSection.charts);
        expect(find.text('Top Tendances'), findsOneWidget);

        final searchField = find.byKey(
          const ValueKey<String>('mobile_search_field'),
        );
        await tester.enterText(searchField, 'daft');
        await tester.pump(const Duration(milliseconds: 350));
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_search_suggestions')),
          findsOneWidget,
        );
        expect(find.text('daft punk'), findsOneWidget);

        await tester.testTextInput.receiveAction(TextInputAction.search);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_search_filters')),
          findsOneWidget,
        );
        expect(find.text('Instant Crush'), findsOneWidget);
        expect(find.text('Random Access Memories'), findsOneWidget);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_search_filter_albums')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Random Access Memories'), findsOneWidget);
        expect(find.text('Instant Crush'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_search_clear_btn')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_recent_searches')),
          findsOneWidget,
        );
        expect(find.text('daft'), findsOneWidget);
      },
    );
  });

  group('M3A-1 Library Screen', () {
    testWidgets(
      'uses Espresso primary tab dot, 2-col GridView, sort sheet, create dialog, songs, and downloads',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          wrapMobileShellForTest(app: h.app, textScale: 1.3),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();

        expect(tester.takeException(), isNull);
        final dot = tester.widget<AnimatedContainer>(
          find.byKey(const ValueKey<String>('mobile_lib_tab_dot_playlists')),
        );
        expect(
          (dot.decoration! as BoxDecoration).color?.toARGB32(),
          SeaowDarkColors.primary.toARGB32(),
        );

        final grid = tester.widget<GridView>(
          find.byKey(const ValueKey<String>('mobile_lib_grid_playlists')),
        );
        final delegate =
            grid.gridDelegate as SliverGridDelegateWithFixedCrossAxisCount;
        expect(delegate.crossAxisCount, 2);
        expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_library_sort_btn')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_lib_sort_alphabetical')),
        );
        await tester.pumpAndSettle();
        expect(h.app.library.sortMode, LibrarySortMode.alphabetical);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_library_create_btn')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('mobile_create_playlist_input')),
          'Espresso Late Night',
        );
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_create_privacy_public')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_create_playlist_confirm')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('playlist_create'), hasLength(1));

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_lib_tab_songs')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Alpha Rain'), findsOneWidget);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_lib_tab_albums')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_lib_grid_albums')),
          findsOneWidget,
        );

        final artistsTab = find.byKey(
          const ValueKey<String>('mobile_lib_tab_artists'),
        );
        await tester.ensureVisible(artistsTab);
        await tester.pumpAndSettle();
        await tester.tap(artistsTab);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_lib_grid_artists')),
          findsOneWidget,
        );

        final downloadedTab = find.byKey(
          const ValueKey<String>('mobile_lib_tab_downloaded'),
        );
        await tester.ensureVisible(downloadedTab);
        await tester.pumpAndSettle();
        await tester.tap(downloadedTab);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_lib_grid_downloaded')),
          findsOneWidget,
        );
        expect(find.text('Offline Acoustic'), findsOneWidget);

        await h.app.settings.setThemePreference(SeaowThemePreference.crema);
        await tester.pumpAndSettle();
        final lightDot = tester.widget<AnimatedContainer>(
          find.byKey(const ValueKey<String>('mobile_lib_tab_dot_downloaded')),
        );
        expect(
          (lightDot.decoration! as BoxDecoration).color?.toARGB32(),
          SeaowLightColors.primary.toARGB32(),
        );
      },
    );
  });
}
