import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/state/settings_controller.dart';

void main() {
  group('PlayerController Desktop playback, 8s ping, scrobble, and Anti-15-Skips', () {
    test('Resolves stream, ticks position, fires 8s register_playback, triggers scrobble, and reranks after 2 fast skips', () async {
      final transport = FakeCoreTransport();
      var pollPos = 0.0;
      var pollPlaying = true;

      transport.registerHandler('resolve_audio_stream', (args) => <String, dynamic>{
        'trackId': args['id'],
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
        'pingUrl': 'https://music.youtube.com/api/stats/playback?id=${args['id']}',
      });
      transport.registerHandler('desktop_audio_poll_state', (_) => <String, dynamic>{
        'playing': pollPlaying,
        'positionSecs': pollPos,
        'durationSecs': 60.0,
        'volume': 78,
        'muted': false,
        'ended': false,
      });
      transport.registerHandler('taste_rank_queue', (args) {
        final candidates = (args['candidates'] as List<dynamic>).reversed.toList();
        return candidates;
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final scrobbled = <String>[];
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: true,
        desktopPollInterval: const Duration(hours: 1),
        onScrobbleReady: (TrackItem track, int _) async {
          scrobbled.add(track.id);
        },
      );
      addTearDown(() {
        player.dispose();
        bridge.dispose();
      });

      const queue = <TrackItem>[
        TrackItem(id: 't1', title: 'One', artist: 'A', durationSeconds: 60),
        TrackItem(id: 't2', title: 'Two', artist: 'B', durationSeconds: 60),
        TrackItem(id: 't3', title: 'Three', artist: 'C', durationSeconds: 60),
        TrackItem(id: 't4', title: 'Four', artist: 'D', durationSeconds: 60),
        TrackItem(id: 't5', title: 'Five', artist: 'E', durationSeconds: 60),
      ];

      await player.loadQueue(queue, startIndex: 0, autoPlay: true);
      expect(player.currentTrack?.id, 't1');
      expect(player.state.playing, isTrue);
      expect(player.state.desktopTab, DesktopPlayerTab.lyrics);
      player.setDesktopTab(DesktopPlayerTab.queue);
      expect(player.state.desktopTab, DesktopPlayerTab.queue);

      // Step position in <= 5s increments to accumulate 32s listened
      for (var step = 1; step <= 8; step++) {
        pollPos = step * 4.0;
        await player.pollDesktopOnce();
      }
      expect(transport.callsFor('register_playback').length, 1);
      expect(scrobbled, <String>['t1']);

      // Previous when position > 3.5s rewinds to 0 and records Replayed
      await player.skipPrevious();
      expect(player.state.positionSeconds, 0.0);
      expect(player.currentTrack?.id, 't1');

      // Two fast skips (< 12s) trigger Anti-15-Skips taste_rank_queue pivot
      pollPos = 2.0;
      await player.pollDesktopOnce();
      await player.skipNext();
      expect(player.currentTrack?.id, 't2');

      pollPos = 1.5;
      await player.pollDesktopOnce();
      await player.skipNext();
      expect(player.consecutiveFastSkips, greaterThanOrEqualTo(2));
      expect(transport.callsFor('taste_rank_queue'), isNotEmpty);

      // Desktop strictly ignores Mobile-only Focus, VideoClip, and SleepTimer
      player.setFocusMode(true);
      expect(player.state.focusMode, isFalse);
      await player.setSleepTimerMinutes(15);
      expect(player.state.sleepTimer.isActive, isFalse);
      await player.setVideoClipMode(true);
      expect(player.state.videoClipModeActive, isFalse);
    });
  });

  group('PlayerController Mobile has_video_clip auto-reset and Sleep Timer', () {
    test('Resets videoClipMode on skip to audio-only track and pauses on end-of-track sleep timer', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('has_video_clip', (args) => args['id'] == 'clip_track');
      transport.registerHandler('resolve_video_stream', (_) => <String, dynamic>{
        'videoUrl': 'https://rr1.googlevideo.com/video/clip_track',
        'userAgent': 'SeaowTest',
      });

      final mobile = FakeMobilePlatformGateway();
      final bridge = SeaowCoreBridge(transport: transport);
      final player = PlayerController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        settingsProvider: AppSettings.new,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        player.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      const clipTrack = TrackItem(
        id: 'clip_track',
        title: 'With Clip',
        artist: 'A',
        durationSeconds: 180,
        hasVideoClip: true,
      );
      const audioOnlyTrack = TrackItem(
        id: 'audio_only',
        title: 'Audio Only',
        artist: 'B',
        durationSeconds: 180,
        hasVideoClip: false,
      );

      await player.loadQueue(<TrackItem>[clipTrack, audioOnlyTrack]);
      expect(player.state.hasVideoClip, isTrue);

      await player.setVideoClipMode(true);
      expect(player.state.videoClipModeActive, isTrue);
      expect(player.state.videoClipState.stream?.videoUrl, isNotEmpty);

      // Skipping to audio-only track MUST reset videoClipMode to false
      await player.skipNext();
      expect(player.currentTrack?.id, 'audio_only');
      expect(player.state.hasVideoClip, isFalse);
      expect(player.state.videoClipModeActive, isFalse);

      // Sleep timer end-of-track pauses cleanly on natural track end
      await player.setSleepTimerEndOfTrack();
      expect(player.state.sleepTimer.endOfTrack, isTrue);
      await player.skipNext(userInitiated: false);
      expect(player.state.playing, isFalse);
      expect(player.state.sleepTimer.isActive, isFalse);
    });
  });

  group('SettingsController instant FR/EN reload, closeToTray default, EQ, and taste_reset', () {
    test('Defaults closeToTray to false, switches FR<->EN immediately, and runs taste_reset', () async {
      final transport = FakeCoreTransport();
      final bridge = SeaowCoreBridge(transport: transport);
      final languageCallbacks = <SeaowLocale>[];
      final audioCallbacks = <AudioSettings>[];

      final settings = SettingsController(
        bridge: bridge,
        isDesktop: true,
        onLanguageChanged: (locale) async => languageCallbacks.add(locale),
        onAudioSettingsChanged: (audio) async => audioCallbacks.add(audio),
      );
      addTearDown(() {
        settings.dispose();
        bridge.dispose();
      });

      await settings.load();
      expect(settings.settings.closeToTray, isFalse);
      expect(settings.locale, SeaowLocale.fr);
      expect(settings.strings.navHome, 'Accueil');

      await settings.setLanguageCode('en');
      expect(settings.locale, SeaowLocale.en);
      expect(settings.strings.navHome, 'Home');
      expect(bridge.languageCode, 'en');
      expect(languageCallbacks, <SeaowLocale>[SeaowLocale.en]);

      // Unsupported locale falls back to French
      await settings.setLanguageCode('de');
      expect(settings.locale, SeaowLocale.fr);
      expect(bridge.languageCode, 'fr');

      await settings.applyEqPreset(EqPresetId.bass);
      expect(settings.settings.audio.bandsDb.first, greaterThan(0.0));
      expect(audioCallbacks, isNotEmpty);

      await settings.setEqBand(0, 99.0);
      expect(settings.settings.audio.bandsDb.first, 12.0);

      await settings.setLaunchAtStartup(true);
      expect(transport.callsFor('desktop_autostart_sync').length, 1);

      await settings.setDiscordPresence(false);
      expect(transport.callsFor('desktop_discord_disconnect').length, 1);

      expect(await settings.resetRecommendations(), isTrue);
      expect(settings.recommendationsResetDone, isTrue);
      expect(transport.callsFor('taste_reset').length, 1);
    });
  });
}
