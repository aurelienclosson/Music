import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';

import 'mobile_test_harness.dart';

void main() {
  group('M3A-1 Iteration 2 Regressions — Layout, Overflows & Touch Targets', () {
    testWidgets(
      '320x640 @ 1.0x (Ahem + Linux): zero overflow on Sort Bar, Triptych, Overflow Sheet delete bounds, and Rename Dialog keyboard',
      (WidgetTester tester) async {
        const narrowSize = Size(320.0, 640.0);
        configureMobileViewport(tester, size: narrowSize);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            viewportSize: narrowSize,
            platform: TargetPlatform.linux,
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_library_sort_btn')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);

        final deleteAction = find.byKey(
          const ValueKey<String>('mobile_detail_delete_action'),
        );
        expect(deleteAction, findsOneWidget);
        expect(tester.getRect(deleteAction).bottom, lessThanOrEqualTo(640.0));

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_rename_action')),
        );
        await tester.pumpAndSettle();
        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            viewportSize: narrowSize,
            viewInsets: const EdgeInsets.only(bottom: 280.0),
            platform: TargetPlatform.linux,
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_artist_link')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectCleanMobileChrome(tester);
      },
    );

    testWidgets(
      '412x915 @ 1.5x (Ahem): zero overflow on Library Sort Bar and Collection/Artist Triptychs',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          wrapMobileShellForTest(app: h.app, textScale: 1.5),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'interactive touch targets meet >= 40dp minimum and expose localized tooltips',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(
          signedIn: true,
          distribution: 'direct',
        );
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
        await tester.pumpAndSettle();

        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[makeTestTrack('vid_1', 'Track', 'Artist')],
            currentIndex: 0,
            playing: false,
          ),
        );
        h.mobile.emitUpdateState(
          const UpdateState(
            stage: UpdateStage.available,
            availableVersion: '2.5.0',
            distributionFlavor: 'direct',
            isStoreManaged: false,
          ),
        );
        await tester.pumpAndSettle();

        expect(
          tester
              .getSize(
                find.byKey(const ValueKey<String>('mobile_ota_action_btn')),
              )
              .height,
          greaterThanOrEqualTo(40.0),
        );
        final dismissBtn = find.byKey(
          const ValueKey<String>('mobile_ota_dismiss_btn'),
        );
        expect(tester.getSize(dismissBtn).width, greaterThanOrEqualTo(40.0));
        expect(tester.getSize(dismissBtn).height, greaterThanOrEqualTo(40.0));
        expect(
          tester.widget<IconButton>(dismissBtn).tooltip,
          h.app.strings.commonCancel,
        );

        final devicesBtn = find.byKey(
          const ValueKey<String>('mobile_mini_devices_btn'),
        );
        expect(tester.getSize(devicesBtn).width, greaterThanOrEqualTo(40.0));
        expect(tester.getSize(devicesBtn).height, greaterThanOrEqualTo(40.0));
        expect(
          tester.widget<IconButton>(devicesBtn).tooltip,
          h.app.strings.navDevices,
        );

        expect(
          tester
              .getSize(find.byKey(const ValueKey<String>('mobile_mood_forYou')))
              .height,
          greaterThanOrEqualTo(40.0),
        );

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_search')),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey<String>('mobile_search_field')),
          'daft',
        );
        await tester.pump(const Duration(milliseconds: 350));
        await tester.pumpAndSettle();
        expect(
          tester
              .getSize(
                find.byKey(const ValueKey<String>('mobile_search_suggestions')),
              )
              .height,
          greaterThanOrEqualTo(40.0),
        );
        expect(
          tester
              .getSize(
                find.byKey(const ValueKey<String>('mobile_search_filter_all')),
              )
              .height,
          greaterThanOrEqualTo(40.0),
        );

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_library_create_btn')),
        );
        await tester.pumpAndSettle();
        expect(
          tester
              .getSize(
                find.byKey(
                  const ValueKey<String>('mobile_create_privacy_private'),
                ),
              )
              .height,
          greaterThanOrEqualTo(40.0),
        );
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();

        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        expect(
          tester
              .getSize(
                find.byKey(const ValueKey<String>('mobile_detail_artist_link')),
              )
              .height,
          greaterThanOrEqualTo(40.0),
        );
      },
    );
  });
}
