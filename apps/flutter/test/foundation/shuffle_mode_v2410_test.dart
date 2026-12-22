import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/state/queue_shuffle.dart';

List<TrackItem> _sampleTracks(int count) {
  return List<TrackItem>.generate(
    count,
    (int i) => TrackItem(
      id: 't$i',
      title: 'Track $i',
      artist: 'Artist $i',
      durationSeconds: 180 + i,
    ),
  );
}

void main() {
  group('Seaow v2.4.10 Immediate Shuffle & Unshuffle', () {
    test(
      'shuffleKeepingAnchorAtZero immediately avoids old sequential next track across 30 seeds',
      () {
        final tracks = _sampleTracks(10);
        for (var seed = 0; seed < 30; seed++) {
          final shuffled = shuffleKeepingAnchorAtZero(
            tracks,
            anchorIndex: 2,
            random: math.Random(seed),
          );
          expect(shuffled.length, tracks.length);
          expect(shuffled.first.id, 't2');
          // Must NEVER leave old sequential next ('t3') at index 1!
          expect(shuffled[1].id, isNot('t3'));
          expect(
            shuffled.map((TrackItem t) => t.id).toSet(),
            tracks.map((TrackItem t) => t.id).toSet(),
          );
        }
      },
    );

    test(
      'Desktop PlayerController: toggling Shuffle mid-playback immediately shuffles upcoming queue without restarting active track, and toggling OFF restores original order',
      () async {
        final transport = FakeCoreTransport();
        transport.registerHandler(
          'resolve_audio_stream',
          (Map<String, dynamic> args) => <String, dynamic>{
            'url': 'https://cdn.seaow.com/test/${args['videoId']}.m4a',
            'durationSecs': 180,
          },
        );
        transport.registerHandler(
          'desktop_audio_load_and_play',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler(
          'desktop_audio_poll_state',
          (_) => <String, dynamic>{
            'playing': true,
            'positionSecs': 12.0,
            'durationSecs': 180.0,
          },
        );
        transport.registerHandler(
          'desktop_media_publish',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler(
          'taste_record_signal',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler('lyrics', (_) => <String, dynamic>{});
        final bridge = SeaowCoreBridge(transport: transport);
        final player = PlayerController(
          bridge: bridge,
          stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
          settingsProvider: () => AppSettings(),
          isDesktop: true,
        );
        addTearDown(() async {
          player.dispose();
          await bridge.dispose();
        });

        final tracks = _sampleTracks(12);
        await player.loadQueue(tracks, startIndex: 0, autoPlay: true);
        expect(player.currentTrack?.id, 't0');
        expect(player.state.queue[1].id, 't1');

        // Toggle Shuffle ON while playing t0:
        await player.toggleShuffle();
        expect(player.state.shuffleMode, ShuffleMode.shuffle);
        expect(player.currentTrack?.id, 't0');
        expect(player.state.currentIndex, 0);
        // Very first upcoming track is IMMEDIATELY shuffled (never sequential t1)!
        expect(player.state.queue[1].id, isNot('t1'));
        final firstShuffledNextId = player.state.queue[1].id;

        // Skipping next immediately plays the shuffled track!
        await player.skipNext();
        expect(player.currentTrack?.id, firstShuffledNextId);

        // Toggling Shuffle OFF restores exact original order while keeping active track!
        await player.toggleShuffle();
        expect(player.state.shuffleMode, ShuffleMode.off);
        expect(
          player.state.queue.map((TrackItem t) => t.id).toList(),
          tracks.map((TrackItem t) => t.id).toList(),
        );
        expect(player.currentTrack?.id, firstShuffledNextId);
      },
    );

    test(
      'Mobile PlayerController: toggling Shuffle syncs shuffled queue to native without playerLoadQueue restart, and tapping a track preserves active Shuffle',
      () async {
        final transport = FakeCoreTransport();
        transport.registerHandler(
          'taste_record_signal',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler('lyrics', (_) => <String, dynamic>{});
        transport.registerHandler('has_video_clip', (_) => false);
        final bridge = SeaowCoreBridge(transport: transport);
        final mobile = FakeMobilePlatformGateway();
        final player = PlayerController(
          bridge: bridge,
          stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
          settingsProvider: () => AppSettings(),
          isDesktop: false,
          mobilePlatform: mobile,
        );
        addTearDown(() async {
          player.dispose();
          await mobile.dispose();
          await bridge.dispose();
        });

        final tracks = _sampleTracks(10);
        await player.loadQueue(tracks, startIndex: 1, autoPlay: true);
        final loadCallsBefore = mobile.calls
            .where((String c) => c == 'playerLoadQueue')
            .length;

        // Toggle Shuffle ON mid-track:
        await player.toggleShuffle();
        expect(player.state.shuffleMode, ShuffleMode.shuffle);
        expect(player.currentTrack?.id, 't1');
        expect(player.state.currentIndex, 0);
        expect(player.state.queue[1].id, isNot('t2'));
        // Must NOT call playerLoadQueue (would restart active track)!
        expect(
          mobile.calls.where((String c) => c == 'playerLoadQueue').length,
          loadCallsBefore,
        );
        // Must pass synced queue & index via playerSetShuffle!
        final shuffleCallIdx = mobile.calls.lastIndexOf('playerSetShuffle');
        expect(shuffleCallIdx, greaterThanOrEqualTo(0));
        final lastShuffleArg = mobile.callPayloads[shuffleCallIdx];
        expect(lastShuffleArg['enabled'], isTrue);
        expect(lastShuffleArg['queueLength'], tracks.length);
        expect(lastShuffleArg['currentIndex'], 0);

        // Tapping another track row (shuffle: null) preserves active Shuffle and immediately shuffles upcoming tracks!
        await player.loadQueue(tracks, startIndex: 4, autoPlay: true);
        expect(player.state.shuffleMode, ShuffleMode.shuffle);
        expect(player.currentTrack?.id, 't4');
        expect(player.state.currentIndex, 0);
        expect(player.state.queue[1].id, isNot('t5'));

        // Explicit sequential Play (shuffle: false) disables Shuffle cleanly.
        await player.loadQueue(
          tracks,
          startIndex: 0,
          autoPlay: true,
          shuffle: false,
        );
        expect(player.state.shuffleMode, ShuffleMode.off);
        expect(
          player.state.queue.map((TrackItem t) => t.id).toList(),
          tracks.map((TrackItem t) => t.id).toList(),
        );
      },
    );

    test(
      'Wrapping around at end of a shuffled queue re-shuffles without repeating the track that just finished',
      () async {
        final transport = FakeCoreTransport();
        transport.registerHandler(
          'resolve_audio_stream',
          (Map<String, dynamic> args) => <String, dynamic>{
            'url': 'https://cdn.seaow.com/test/${args['videoId']}.m4a',
            'durationSecs': 180,
          },
        );
        transport.registerHandler(
          'desktop_audio_load_and_play',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler(
          'desktop_audio_poll_state',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler(
          'desktop_media_publish',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler(
          'taste_record_signal',
          (_) => <String, dynamic>{},
        );
        transport.registerHandler('lyrics', (_) => <String, dynamic>{});
        final bridge = SeaowCoreBridge(transport: transport);
        final player = PlayerController(
          bridge: bridge,
          stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
          settingsProvider: () => AppSettings(),
          isDesktop: true,
        );
        addTearDown(() async {
          player.dispose();
          await bridge.dispose();
        });

        final tracks = _sampleTracks(8);
        await player.loadQueue(tracks, shuffle: true, autoPlay: true);
        expect(player.state.shuffleMode, ShuffleMode.shuffle);
        await player.jumpToIndex(tracks.length - 1);
        final lastTrackId = player.currentTrack!.id;

        await player.skipNext(userInitiated: true);
        expect(player.state.currentIndex, 0);
        expect(player.currentTrack?.id, isNot(lastTrackId));
      },
    );
  });
}
