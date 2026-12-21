import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/widgets/seaow_artwork.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

import 'desktop_golden_fixtures.dart';

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('Desktop v2.4.5 User Fixes', () {
    testWidgets(
      'Sidebar omits Podcasts and uses uniform outline icons for Liked and Downloads',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);

        await pumpDesktopShell(tester, harness: harness);

        expect(
          find.byKey(const ValueKey<String>('desktop_nav_podcasts')),
          findsNothing,
        );

        final likedFinder = find.byKey(
          const ValueKey<String>('desktop_nav_liked'),
        );
        final downloadsFinder = find.byKey(
          const ValueKey<String>('desktop_nav_downloads'),
        );
        expect(likedFinder, findsOneWidget);
        expect(downloadsFinder, findsOneWidget);

        final likedIcon = tester.widget<SeaowIcon>(
          find.descendant(of: likedFinder, matching: find.byType(SeaowIcon)),
        );
        final downloadsIcon = tester.widget<SeaowIcon>(
          find.descendant(
            of: downloadsFinder,
            matching: find.byType(SeaowIcon),
          ),
        );
        expect(likedIcon.glyph, SeaowIcons.heartOutline);
        expect(downloadsIcon.glyph, SeaowIcons.download);
        expect(likedIcon.color, SeaowDarkColors.onSurfaceVariant);
        expect(downloadsIcon.color, SeaowDarkColors.onSurfaceVariant);
      },
    );

    testWidgets(
      'Sidebar playlists support instant mouse click-and-drag reordering while preserving click navigation',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);

        await pumpDesktopShell(tester, harness: harness);

        final initialIds = harness.controller.library.playlists
            .map((e) => e.id)
            .toList();
        expect(initialIds.length, greaterThanOrEqualTo(3));

        final firstKey = ValueKey<String>(
          'desktop_sidebar_playlist_${initialIds[0]}',
        );
        final thirdKey = ValueKey<String>(
          'desktop_sidebar_playlist_${initialIds[2]}',
        );
        final start = tester.getCenter(find.byKey(firstKey));
        final end = tester.getCenter(find.byKey(thirdKey));

        final gesture = await tester.startGesture(
          start,
          kind: PointerDeviceKind.mouse,
        );
        await tester.pump();
        await gesture.moveTo(Offset(start.dx, start.dy + 20.0));
        await tester.pump();
        await gesture.moveTo(end);
        await tester.pump();
        await gesture.up();
        await tester.pump(const Duration(milliseconds: 250));

        final reorderedIds = harness.controller.library.playlists
            .map((e) => e.id)
            .toList();
        expect(reorderedIds[2], initialIds[0]);
        expect(reorderedIds[0], initialIds[1]);

        // Plain click still opens the playlist detail screen cleanly.
        await tester.tap(find.byKey(firstKey));
        await tester.pump(const Duration(milliseconds: 250));
        expect(
          harness.controller.catalog.activeCollection?.id,
          isNotNull,
        );
      },
    );

    testWidgets(
      'Library playlist grid supports instant mouse drag-and-drop reordering',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);
        harness.controller.library.setActiveTab(LibraryTab.playlists);

        await pumpDesktopShell(tester, harness: harness);

        await tester.tap(
          find.byKey(const ValueKey<String>('desktop_nav_library')),
        );
        await tester.pump(const Duration(milliseconds: 250));

        final initialIds = harness.controller.library.playlists
            .map((e) => e.id)
            .toList();
        expect(initialIds.length, greaterThanOrEqualTo(2));

        final card0 = find.text(harness.controller.library.playlists[0].title).last;
        final card1 = find.text(harness.controller.library.playlists[1].title).last;
        final start = tester.getCenter(card0);
        final end = tester.getCenter(card1);

        final gesture = await tester.startGesture(
          start,
          kind: PointerDeviceKind.mouse,
        );
        await tester.pump();
        await gesture.moveTo(Offset(start.dx + 14.0, start.dy));
        await tester.pump();
        await gesture.moveTo(end);
        await tester.pump();
        await gesture.up();
        await tester.pump(const Duration(milliseconds: 250));

        final reorderedIds = harness.controller.library.playlists
            .map((e) => e.id)
            .toList();
        expect(reorderedIds[0], initialIds[1]);
        expect(reorderedIds[1], initialIds[0]);
      },
    );

    test(
      'SeaowArtwork upgrades low-res YouTube Music and ytimg thumbnails to crisp HD',
      () {
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/abc123=w60-h60-l90-rj',
          ),
          'https://lh3.googleusercontent.com/abc123=w1200-h1200-l92-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/abc123=w120-h120-s-l90-rj',
            targetPx: 544,
          ),
          'https://lh3.googleusercontent.com/abc123=w544-h544-l92-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://yt3.ggpht.com/artist_avatar=s120-c-k-c0x00ffffff-no-rj',
          ),
          'https://yt3.ggpht.com/artist_avatar=w1200-h1200-l92-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://i.ytimg.com/vi/L8eRzOYhLuw/default.jpg',
          ),
          'https://i.ytimg.com/vi/L8eRzOYhLuw/hqdefault.jpg',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://i.ytimg.com/vi/L8eRzOYhLuw/mqdefault.jpg?sqp=-oaymwE&rs=AOn4',
          ),
          'https://i.ytimg.com/vi/L8eRzOYhLuw/hqdefault.jpg',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://i.ytimg.com/vi/L8eRzOYhLuw/hqdefault.jpg?sqp=-oaymwE&rs=AOn4',
          ),
          'https://i.ytimg.com/vi/L8eRzOYhLuw/hqdefault.jpg',
        );
        final provider =
            SeaowArtwork.resolveImageProvider(
                  coverUrl:
                      'https://lh3.googleusercontent.com/abc123=w60-h60-l90-rj',
                )
                as NetworkImage?;
        expect(
          provider?.url,
          'https://lh3.googleusercontent.com/abc123=w1200-h1200-l92-rj',
        );
      },
    );
  });
}
