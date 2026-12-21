import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/l10n/strings_fr.dart';
import 'package:seaow_music/mobile/fused_now_playing_pill.dart';
import 'package:seaow_music/mobile/mobile_now_playing_screen.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/theme/seaow_typography.dart';
import 'package:seaow_music/widgets/lyrics_panel.dart';
import 'package:seaow_music/widgets/play_fab.dart';

import 'mobile_test_harness.dart';

/// Registers player, lyrics, clip, connect, listen-together, Last.fm, and
/// offline purge handlers used across M3A-2 widget test suites.
void registerPlayerAndSocialFixtures(
  FakeCoreTransport transport, {
  Set<String> clipVideoIds = const <String>{'trk_clip'},
}) {
  transport.registerHandler('has_video_clip', (Map<String, dynamic> args) {
    final id = args['videoId']?.toString() ?? args['id']?.toString() ?? '';
    return clipVideoIds.contains(id);
  });
  transport.registerHandler('video_clip_id', (Map<String, dynamic> args) {
    final id = args['videoId']?.toString() ?? args['id']?.toString() ?? '';
    return clipVideoIds.contains(id) ? id : null;
  });
  transport.registerHandler(
    'resolve_video_stream',
    (Map<String, dynamic> args) {
      final id = args['id']?.toString() ?? args['videoId']?.toString() ?? 'clip';
      return <String, dynamic>{
        'videoUrl': 'https://cdn.example.test/$id.mp4',
        'userAgent': 'TestAgent/2.4',
      };
    },
  );
  transport.registerHandler(
    'lyrics',
    (_) => <String, dynamic>{
      'synced': true,
      'lines': <Map<String, dynamic>>[
        <String, dynamic>{'text': 'Opening horizon', 'startMs': 0},
        <String, dynamic>{'text': '', 'startMs': 60000},
        <String, dynamic>{'text': 'Midnight espresso echo', 'startMs': 120000},
      ],
    },
  );
  transport.registerHandler(
    'connect_pair_create',
    (_) => <String, dynamic>{
      'groupId': 'grp_1',
      'deviceId': 'dev_local',
      'deviceToken': 'tok_local',
      'code': 'ABC123',
      'qrUri': 'seaow://connect/pair?code=ABC123',
      'expiresAt': 1900000000,
      'devices': <Map<String, dynamic>>[
        <String, dynamic>{
          'deviceId': 'dev_pc',
          'deviceName': 'ROG-B550A',
          'platform': 'windows',
          'online': true,
        },
        <String, dynamic>{
          'deviceId': 'dev_mac',
          'deviceName': 'MacBook Air',
          'platform': 'macos',
          'online': false,
        },
      ],
    },
  );
  transport.registerHandler(
    'connect_pair_claim',
    (_) => <String, dynamic>{
      'groupId': 'grp_1',
      'deviceId': 'dev_local',
      'deviceToken': 'tok_claimed',
      'devices': <Map<String, dynamic>>[
        <String, dynamic>{
          'deviceId': 'dev_pc',
          'deviceName': 'ROG-B550A',
          'platform': 'windows',
          'online': true,
        },
      ],
    },
  );
  transport.registerHandler(
    'connect_devices',
    (_) => <String, dynamic>{
      'activeDeviceId': null,
      'devices': <Map<String, dynamic>>[
        <String, dynamic>{
          'deviceId': 'dev_pc',
          'deviceName': 'ROG-B550A',
          'platform': 'windows',
          'online': true,
        },
        <String, dynamic>{
          'deviceId': 'dev_mac',
          'deviceName': 'MacBook Air',
          'platform': 'macos',
          'online': false,
        },
      ],
      'serverTime': 1700000000,
    },
  );
  transport.registerHandler(
    'connect_unlink_device',
    (_) => <String, dynamic>{
      'activeDeviceId': null,
      'devices': <Map<String, dynamic>>[],
      'serverTime': 1700000000,
    },
  );
  transport.registerHandler(
    'derive_together_short_code',
    (Map<String, dynamic> args) => <String, dynamic>{
      'canonicalCode': args['code']?.toString().isNotEmpty == true
          ? args['code'].toString().toUpperCase()
          : 'ABCD-EFGHK',
      'relayServer': 'wss://relay.example.test',
      'roomId': 'room_1',
      'roomKeyBase64url': 'key_1',
    },
  );
  transport.registerHandler('lastfm_login', (_) => 'aurelien_lfm');
  transport.registerHandler('lastfm_logout', (_) => null);
  transport.registerHandler('purge_offline', (_) => null);
  transport.registerHandler('taste_reset', (_) => null);
  transport.registerHandler(
    'download_track',
    (_) => <String, dynamic>{
      'entry': sampleTrackJson('trk_clip', 'Origami Master', 'Brandon'),
      'sizeBytes': 3200000,
    },
  );
  transport.registerHandler('remove_offline_track', (_) => null);
}

void main() {
  testWidgets('FusedNowPlayingPill fuses 1/3 -> 2/3 cleanly with Focus', (
    WidgetTester tester,
  ) async {
    configureMobileViewport(tester);
    const strings = seaowStringsFr;
    FusedPillTab? sideTab;
    var focus = false;

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Center(
            child: StatefulBuilder(
              builder: (BuildContext context, StateSetter setState) {
                return FusedNowPlayingPill(
                  activeSideTab: sideTab,
                  focusActive: focus,
                  strings: strings,
                  onToggleLyrics: () => setState(() {
                    sideTab = sideTab == FusedPillTab.lyrics
                        ? null
                        : FusedPillTab.lyrics;
                  }),
                  onToggleFocus: () => setState(() => focus = !focus),
                  onToggleQueue: () => setState(() {
                    sideTab = sideTab == FusedPillTab.queue
                        ? null
                        : FusedPillTab.queue;
                  }),
                );
              },
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final pillRect = tester.getRect(
      find.byKey(const ValueKey<String>('mobile_fused_pill')),
    );
    final innerWidth = pillRect.width - 8.0;

    final opacityIdle = tester.widget<AnimatedOpacity>(
      find.ancestor(
        of: find.byKey(const ValueKey<String>('mobile_fused_pill_capsule')),
        matching: find.byType(AnimatedOpacity),
      ),
    );
    expect(opacityIdle.opacity, 0.0);

    await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_lyrics')));
    await tester.pumpAndSettle();
    final lyricsBox = tester.getRect(
      find.byKey(const ValueKey<String>('mobile_fused_pill_capsule')),
    );
    expect(lyricsBox.width, closeTo(innerWidth / 3.0, 2.0));

    await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_focus')));
    await tester.pumpAndSettle();
    final fusedLeft = tester.getRect(
      find.byKey(const ValueKey<String>('mobile_fused_pill_capsule')),
    );
    expect(fusedLeft.width, closeTo(innerWidth * 2.0 / 3.0, 2.0));

    await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_queue')));
    await tester.pumpAndSettle();
    final fusedRight = tester.getRect(
      find.byKey(const ValueKey<String>('mobile_fused_pill_capsule')),
    );
    expect(fusedRight.width, closeTo(innerWidth * 2.0 / 3.0, 2.0));
    expect(fusedRight.left, greaterThan(fusedLeft.left));
  });

  testWidgets(
    'Now Playing covers swipe-to-skip, conditional Titre|Clip, Focus lyric, Lyrics & Queue clear',
    (WidgetTester tester) async {
      configureMobileViewport(tester);
      final h = await createMobileHarness(
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(h.app.dispose);

      const tracks = <TrackItem>[
        TrackItem(
          id: 'trk_clip',
          title: 'Origami Master',
          artist: 'Brandon Fiechter',
          artistId: 'UC_brandon',
          album: 'Sakura Skies',
          albumId: 'MPREb_sakura',
          durationSeconds: 320,
          hasVideoClip: true,
        ),
        TrackItem(
          id: 'trk_audio_only',
          title: 'Acoustic Only',
          artist: 'Lina Vance',
          artistId: 'UC_lina',
          durationSeconds: 205,
        ),
        TrackItem(
          id: 'trk_third',
          title: 'Late Espresso',
          artist: 'Milo Sol',
          durationSeconds: 185,
        ),
      ];

      await h.app.player.loadQueue(tracks, startIndex: 0, autoPlay: false);
      await tester.pump(const Duration(milliseconds: 50));

      Map<String, dynamic>? capturedClipParams;
      var collapsed = false;
      String? openedArtistId;

      await tester.pumpWidget(
        wrapMobileShellForTest(
          app: h.app,
          nowPlayingBuilder: (
            BuildContext context,
            controller, {
            required VoidCallback onCollapse,
            required VoidCallback onOpenDevices,
            required ValueChanged<TrackItem> onOpenOverflow,
            required ValueChanged<TrackItem> onOpenPlaylistPicker,
            required void Function(String id, String name, String? cover)
            onOpenArtist,
          }) {
            return MobileNowPlayingScreen(
              controller: controller,
              onCollapse: () {
                collapsed = true;
                onCollapse();
              },
              onOpenDevices: onOpenDevices,
              onOpenOverflow: onOpenOverflow,
              onOpenPlaylistPicker: onOpenPlaylistPicker,
              onOpenArtist: (String id, String name, String? cover) {
                openedArtistId = id;
                onOpenArtist(id, name, cover);
              },
              videoClipViewBuilder: (Map<String, dynamic> params) {
                capturedClipParams = params;
                return const SizedBox(
                  key: ValueKey<String>('test_clip_platform_view'),
                );
              },
            );
          },
        ),
      );
      await tester.pump(const Duration(milliseconds: 100));

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await tester.pump(const Duration(milliseconds: 200));

      final fab = tester.widget<SeaowPlayFab>(
        find.byKey(const ValueKey<String>('mobile_np_play_fab')),
      );
      expect(fab.size, 64.0);

      expect(
        find.byKey(const ValueKey<String>('mobile_np_clip_toggle')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey<String>('mobile_np_mode_clip')));
      await tester.pump(const Duration(milliseconds: 200));
      expect(
        find.byKey(const ValueKey<String>('test_clip_platform_view')),
        findsOneWidget,
      );
      expect(capturedClipParams?['videoId'], 'trk_clip');
      expect(
        capturedClipParams?['streamUrl'],
        'https://cdn.example.test/trk_clip.mp4',
      );
      expect(capturedClipParams?['userAgent'], 'TestAgent/2.4');

      await tester.tap(find.byKey(const ValueKey<String>('mobile_np_mode_track')));
      await tester.pump(const Duration(milliseconds: 100));
      await h.app.player.seek(65.0);
      await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_focus')));
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        find.byKey(const ValueKey<String>('mobile_np_focus_lyric')),
        findsOneWidget,
      );
      expect(find.text('\u{2022} \u{2022} \u{2022}'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_lyrics')));
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byType(LyricsPanel), findsOneWidget);
      expect(find.byType(Scrollbar), findsNothing);
      final lyricsFab = tester.widget<SeaowPlayFab>(
        find.byKey(const ValueKey<String>('mobile_np_lyrics_play_fab')),
      );
      expect(lyricsFab.size, 52.0);

      await tester.tap(find.byKey(const ValueKey<String>('mobile_np_tab_queue')));
      await tester.pump(const Duration(milliseconds: 200));
      expect(h.app.player.state.queue.length, 3);
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_queue_clear_btn')),
      );
      await tester.pump(const Duration(milliseconds: 100));
      expect(h.app.player.state.queue.length, 1);
      expect(h.app.player.state.currentTrack?.id, 'trk_clip');

      await h.app.player.loadQueue(tracks, startIndex: 0, autoPlay: false);
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_panel_close_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      await tester.drag(
        find.byKey(const ValueKey<String>('mobile_np_cover_stage')),
        const Offset(-140.0, 0.0),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(h.app.player.state.currentTrack?.id, 'trk_audio_only');
      expect(
        find.byKey(const ValueKey<String>('mobile_np_clip_toggle')),
        findsNothing,
      );

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_artist_btn')),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(collapsed, isTrue);
      expect(openedArtistId, 'UC_lina');
    },
  );

  testWidgets(
    'Overflow Sheet (9 actions + Share) and Sleep Timer Sheet (presets, end-of-track, cancel)',
    (WidgetTester tester) async {
      configureMobileViewport(tester);
      final h = await createMobileHarness(
        configureTransport: registerPlayerAndSocialFixtures,
      );
      addTearDown(h.app.dispose);

      const track = TrackItem(
        id: 'trk_clip',
        title: 'Origami Master',
        artist: 'Brandon Fiechter',
        artistId: 'UC_brandon',
        album: 'Sakura Skies',
        albumId: 'MPREb_sakura',
        durationSeconds: 320,
      );
      await h.app.player.loadQueue(<TrackItem>[track], autoPlay: false);

      await tester.pumpWidget(wrapMobileShellForTest(app: h.app));
      await tester.pump(const Duration(milliseconds: 120));

      await tester.tap(find.byKey(const ValueKey<String>('mobile_mini_player')));
      await tester.pump(const Duration(milliseconds: 150));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_overflow_btn')),
      );
      await tester.pump(const Duration(milliseconds: 150));

      for (final key in const <String>[
        'mobile_overflow_sheet',
        'mobile_overflow_play_next',
        'mobile_overflow_add_queue',
        'mobile_overflow_playlist',
        'mobile_overflow_like',
        'mobile_overflow_download',
        'mobile_overflow_sleep_timer',
        'mobile_overflow_share',
        'mobile_overflow_go_album',
        'mobile_overflow_go_artist',
      ]) {
        expect(find.byKey(ValueKey<String>(key)), findsOneWidget);
      }

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_overflow_share')),
      );
      await tester.pump(const Duration(milliseconds: 100));
      expect(h.mobile.calls, contains('shareTrack'));

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_overflow_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_overflow_sleep_timer')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(
        find.byKey(const ValueKey<String>('mobile_sleep_timer_sheet')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const ValueKey<String>('mobile_sleep_opt_30')));
      await tester.pump(const Duration(milliseconds: 120));
      expect(h.app.player.state.sleepTimer.isActive, isTrue);
      expect(h.app.player.state.sleepTimer.remainingSeconds, greaterThan(1700));

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_overflow_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_overflow_sleep_timer')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(
        find.byKey(const ValueKey<String>('mobile_sleep_timer_status')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_sleep_opt_end_of_track')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(h.app.player.state.sleepTimer.endOfTrack, isTrue);

      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_np_overflow_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_overflow_sleep_timer')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const ValueKey<String>('mobile_sleep_cancel_btn')),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(h.app.player.state.sleepTimer.isActive, isFalse);
    },
  );
}
