import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/widgets/play_fab.dart';
import 'package:seaow_music/widgets/playlist_picker_sheet.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

import 'mobile_test_harness.dart';

void main() {
  group('M3A-1 Collection & Artist Detail + Raw PL Title Preservation', () {
    testWidgets(
      'preserves real title on raw PL load, supports continuation, rename/delete, and Artist drill-down',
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
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsOneWidget,
        );
        expect(find.text('Mes favoris'), findsOneWidget);
        expect(find.text('PLCsHQTaZQCjA'), findsNothing);
        expect(find.textContaining('1 506 titres'), findsOneWidget);
        expect(find.text('First Espresso'), findsOneWidget);

        // Save toggle & download toggle
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_save_btn')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('save_to_library'), hasLength(1));

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_download_btn')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('remove_offline_collection'), hasLength(1));

        // Continuation "Afficher plus" appends Third Pour
        final loadMoreBtn = find.byKey(
          const ValueKey<String>('mobile_detail_load_more_btn'),
        );
        await tester.scrollUntilVisible(
          loadMoreBtn,
          200.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(loadMoreBtn);
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('continue_page'), hasLength(1));
        expect(find.text('Third Pour'), findsOneWidget);

        // Overflow -> Rename dialog calls playlist_update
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
          'Mes favoris 2026',
        );
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_rename_playlist_confirm')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('playlist_update'), hasLength(1));

        // Overflow -> Share triggers shareTrack
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_share_action')),
        );
        await tester.pumpAndSettle();
        expect(h.mobile.calls, contains('shareTrack'));

        // Tap clickable artist link -> MobileArtistDetailScreen
        await tester.scrollUntilVisible(
          find.byKey(const ValueKey<String>('mobile_detail_artist_link')),
          -250.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_artist_link')),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_artist_detail_screen')),
          findsOneWidget,
        );
        expect(find.text('Lina Vance'), findsAtLeastNWidgets(1));
        expect(find.text('Top Song 0'), findsOneWidget);
        expect(find.text('Top Song 6'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_artist_subscribe_btn')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('toggle_subscribe'), hasLength(1));
        expect(find.text('Abonné'), findsOneWidget);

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
        expect(find.text('Top Song 6'), findsOneWidget);

        // Return to Collection and verify renamed title + stats preserved & Delete dialog
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_back_btn')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Mes favoris 2026'), findsOneWidget);
        expect(find.text('Mes favoris'), findsNothing);
        expect(find.textContaining('1 506 titres'), findsOneWidget);
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_more_btn')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_detail_delete_action')),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_delete_playlist_confirm')),
        );
        await tester.pumpAndSettle();
        expect(h.transport.callsFor('playlist_delete'), hasLength(1));
      },
    );
  });

  group('M3A-1 Floating Bottom Chrome, Mini-Player, OTA & Back Unwinding', () {
    testWidgets(
      'Mini-Player swipe-to-skip, round FAB, offline/remote badges, and direct-only OTA banner',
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

        var nowPlayingTapped = 0;
        var devicesTapped = 0;
        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            onNowPlayingRequested: () => nowPlayingTapped++,
            onDevicesRequested: () => devicesTapped++,
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey<String>('mobile_mini_player')),
          findsNothing,
        );

        final t1 = makeTestTrack(
          'vid_off_1',
          'Offline Acoustic',
          'Lina Vance',
          isOffline: true,
        );
        final t2 = makeTestTrack('vid_2', 'Second Track', 'Milo Sol');
        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[t1, t2],
            currentIndex: 0,
            playing: false,
            positionSeconds: 42.0,
            durationSeconds: 195.0,
          ),
        );
        await tester.pumpAndSettle();

        final miniFinder = find.byKey(
          const ValueKey<String>('mobile_mini_player'),
        );
        expect(miniFinder, findsOneWidget);
        expect(
          find.byKey(const ValueKey<String>('mobile_mini_offline_badge')),
          findsOneWidget,
        );

        final playFab = tester.widget<SeaowPlayFab>(
          find.byKey(const ValueKey<String>('mobile_mini_play_fab')),
        );
        expect(playFab.size, 42.0);

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_mini_devices_btn')),
        );
        await tester.pumpAndSettle();
        expect(devicesTapped, 1);

        await tester.tap(find.text('Offline Acoustic'));
        await tester.pumpAndSettle();
        expect(nowPlayingTapped, 1);

        await tester.drag(miniFinder, const Offset(-120.0, 0.0));
        await tester.pump(const Duration(milliseconds: 250));
        expect(h.app.player.currentTrack?.id, 'vid_2');
        expect(find.text('Second Track'), findsOneWidget);

        await tester.drag(miniFinder, const Offset(120.0, 0.0));
        await tester.pump(const Duration(milliseconds: 250));
        expect(h.app.player.currentTrack?.id, 'vid_off_1');
        expect(find.text('Offline Acoustic'), findsOneWidget);

        // Remote Connect label replaces artist in primary color
        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[t1, t2],
            currentIndex: 0,
            playing: false,
            activeRemoteDeviceId: 'dev_pc',
            activeOutputLabel: 'Bureau PC',
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text('Bureau PC'), findsOneWidget);

        // Store-managed updates MUST NOT show banner
        h.mobile.emitUpdateState(
          const UpdateState(
            stage: UpdateStage.available,
            availableVersion: '2.5.0',
            distributionFlavor: 'store',
            isStoreManaged: true,
          ),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_ota_banner')),
          findsNothing,
        );

        // Direct-flavor OTA banner: show -> CTA -> confirmation -> dismiss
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
          find.byKey(const ValueKey<String>('mobile_ota_banner')),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_ota_action_btn')),
        );
        await tester.pumpAndSettle();
        expect(h.mobile.calls, contains('updateStart'));

        h.mobile.emitUpdateState(
          const UpdateState(
            stage: UpdateStage.downloading,
            percent: 45,
            availableVersion: '2.5.0',
            distributionFlavor: 'direct',
            isStoreManaged: false,
          ),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_ota_progress')),
          findsOneWidget,
        );

        h.mobile.emitUpdateState(
          const UpdateState(
            stage: UpdateStage.confirmation,
            availableVersion: '2.5.0',
            distributionFlavor: 'direct',
            isStoreManaged: false,
          ),
        );
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_ota_action_btn')),
        );
        await tester.pumpAndSettle();
        expect(h.mobile.calls, contains('updateRetryConfirmation'));

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_ota_dismiss_btn')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_ota_banner')),
          findsNothing,
        );

        // Playing state animates Wave + Equalizer cleanly without pumpAndSettle
        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[t1, t2],
            currentIndex: 0,
            playing: true,
            positionSeconds: 50.0,
            durationSeconds: 195.0,
          ),
        );
        await tester.pump(const Duration(milliseconds: 250));
        expect(find.byType(SeaowEqualizerBars), findsAtLeastNWidgets(1));

        await tester.pumpWidget(const SizedBox.shrink());
      },
    );

    testWidgets(
      'PopScope unwinds PlaylistPicker -> Overflow -> NowPlaying -> Detail -> Tab -> Home + FR/EN live switch',
      (WidgetTester tester) async {
        configureMobileViewport(tester);
        final h = await createMobileHarness(signedIn: true);
        addTearDown(() async {
          await h.app.shutdown();
          h.app.dispose();
          await h.mobile.dispose();
        });

        await tester.pumpWidget(
          wrapMobileShellForTest(
            app: h.app,
            currentHourOverride: 10,
            nowPlayingBuilder:
                (
                  BuildContext ctx,
                  controller, {
                  required onCollapse,
                  required onOpenDevices,
                  required onOpenOverflow,
                  required onOpenPlaylistPicker,
                  required onOpenArtist,
                }) => ColoredBox(
                  key: const ValueKey<String>('test_now_playing_overlay'),
                  color: Theme.of(ctx).colorScheme.surface,
                  child: Center(
                    child: FilledButton(
                      key: const ValueKey<String>('test_open_overflow_btn'),
                      onPressed: () => onOpenOverflow(
                        makeTestTrack('vid_1', 'Test Song', 'Lina Vance'),
                      ),
                      child: const Text('Overflow'),
                    ),
                  ),
                ),
            overflowSheetBuilder:
                (
                  BuildContext ctx,
                  controller,
                  track, {
                  required onClose,
                  required onOpenSleepTimer,
                  required onOpenPlaylistPicker,
                  required onOpenCollection,
                  required onOpenArtist,
                }) => ColoredBox(
                  key: const ValueKey<String>('test_overflow_overlay'),
                  color: Theme.of(ctx).colorScheme.surfaceContainerHigh,
                  child: Center(
                    child: FilledButton(
                      key: const ValueKey<String>('test_open_picker_btn'),
                      onPressed: () => onOpenPlaylistPicker(track),
                      child: const Text('Picker'),
                    ),
                  ),
                ),
          ),
        );
        await tester.pumpAndSettle();

        h.mobile.emitPlayerSnapshot(
          PlayerStateSnapshot(
            queue: <TrackItem>[
              makeTestTrack('vid_1', 'Test Song', 'Lina Vance'),
            ],
            currentIndex: 0,
            playing: false,
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(const ValueKey<String>('mobile_nav_tab_library')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.text('Mes favoris').first);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsOneWidget,
        );

        await tester.tap(find.text('Test Song'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('test_now_playing_overlay')),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(const ValueKey<String>('test_open_overflow_btn')),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('test_overflow_overlay')),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(const ValueKey<String>('test_open_picker_btn')),
        );
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsOneWidget);

        // Step 1: PlaylistPicker modal pops first
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(find.byType(PlaylistPickerSheet), findsNothing);
        expect(
          find.byKey(const ValueKey<String>('test_overflow_overlay')),
          findsOneWidget,
        );

        // Step 2: Overflow overlay
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('test_overflow_overlay')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey<String>('test_now_playing_overlay')),
          findsOneWidget,
        );

        // Step 3: NowPlaying overlay
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('test_now_playing_overlay')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsOneWidget,
        );

        // Step 4: Collection detail -> Library
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_collection_detail_screen')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey<String>('mobile_library_tabs')),
          findsOneWidget,
        );

        // Step 5: Library tab -> Home tab
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey<String>('mobile_home_header')),
          findsOneWidget,
        );

        // Live FR -> EN switch updates Home & Nav immediately
        await h.app.settings.setLocale(SeaowLocale.en);
        await tester.pumpAndSettle();
        expect(find.text('Home'), findsOneWidget);
        expect(find.text('Search'), findsOneWidget);
        expect(find.text('Library'), findsOneWidget);
        expect(find.text('FOR YOU'), findsAtLeastNWidgets(1));
      },
    );
  });
}
