import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/auth_controller.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/state/social_controller.dart';
import 'package:seaow_music/state/update_controller.dart';

class _ErrorEmittingMobileGateway extends FakeMobilePlatformGateway {
  final StreamController<PlayerStateSnapshot> _errPlayer =
      StreamController<PlayerStateSnapshot>.broadcast();
  final StreamController<List<AudioOutputDevice>> _errOutputs =
      StreamController<List<AudioOutputDevice>>.broadcast();
  final StreamController<UpdateState> _errUpdates =
      StreamController<UpdateState>.broadcast();
  final StreamController<String> _errDeeplink =
      StreamController<String>.broadcast();

  @override
  Stream<PlayerStateSnapshot> get playerEvents => _errPlayer.stream;
  @override
  Stream<List<AudioOutputDevice>> get audioOutputEvents => _errOutputs.stream;
  @override
  Stream<UpdateState> get updateEvents => _errUpdates.stream;
  @override
  Stream<String> get deeplinkEvents => _errDeeplink.stream;

  void emitAllStreamErrors() {
    final err = PlatformException(code: 'NATIVE_ERR', message: 'Transient error');
    _errPlayer.addError(err);
    _errOutputs.addError(err);
    _errUpdates.addError(err);
    _errDeeplink.addError(err);
  }

  @override
  Future<void> dispose() async {
    await _errPlayer.close();
    await _errOutputs.close();
    await _errUpdates.close();
    await _errDeeplink.close();
    await super.dispose();
  }
}

void main() {
  group('SocialController, AuthController, UpdateController & AppController M2A regressions', () {
    testWidgets('Post-dispose timer leak races for connectWsStart, togetherWsStart & AppController.shutdown leave zero pending timers', (WidgetTester tester) async {
      // 1. SocialController dispose during pending connect_ws_start and together_ws_start
      final transport1 = FakeCoreTransport();
      final connectStartGate = Completer<void>();
      final togetherSendGate = Completer<void>();

      transport1.registerHandler('connect_ws_start', (_) => connectStartGate.future);
      transport1.registerHandler('derive_together_short_code', (_) => <String, dynamic>{
        'canonicalCode': 'ABCD-EFGHK',
        'relayServer': 'wss://together.seaow.com',
        'roomId': 'room_9',
        'roomKeyBase64url': 'a2V5XzMyX2J5dGVzX3Rlc3Rfb25seQ',
      });
      transport1.registerHandler('together_ws_send', (_) => togetherSendGate.future);

      final bridge1 = SeaowCoreBridge(transport: transport1);
      final social = SocialController(
        bridge: bridge1,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        localDeviceId: 'dev_1',
        localDeviceName: 'PC',
        localPlatform: ConnectPlatform.linux,
        connectPollInterval: const Duration(milliseconds: 50),
        togetherPollInterval: const Duration(milliseconds: 50),
      );

      final connectFuture = social.startConnectSession(
        const ConnectCredentials(
          groupId: 'g1',
          deviceId: 'dev_1',
          deviceToken: 'tok',
        ),
      );
      final roomFuture = social.hostRoom(displayName: 'Host');
      await tester.pump();

      social.dispose();
      connectStartGate.complete();
      togetherSendGate.complete();
      await connectFuture;
      await roomFuture;
      await bridge1.dispose();

      // 2. AppController.shutdown() with active desktop poll, wakeup, connect & together timers
      final transport2 = FakeCoreTransport();
      transport2.registerHandler('resolve_audio_stream', (args) => <String, dynamic>{
        'trackId': args['id'],
        'isOffline': false,
        'url': 'https://rr1.googlevideo.com/stream/${args['id']}',
      });
      transport2.registerHandler('derive_together_short_code', (_) => <String, dynamic>{
        'canonicalCode': 'WXYZ-12345',
        'relayServer': 'wss://together.seaow.com',
        'roomId': 'room_10',
        'roomKeyBase64url': 'a2V5XzMyX2J5dGVzX3Rlc3Rfb25seQ',
      });

      final bridge2 = SeaowCoreBridge(transport: transport2);
      final app = AppController(
        bridge: bridge2,
        isDesktop: true,
        desktopAudioPollInterval: const Duration(milliseconds: 50),
      );
      await app.initialize(
        localDir: '/tmp/local',
        configDir: '/tmp/config',
        enableBackgroundTimers: true,
      );
      await app.player.loadQueue(const <TrackItem>[
        TrackItem(id: 't1', title: 'Track 1', artist: 'A', durationSeconds: 180),
      ]);
      await app.social.startConnectSession(
        const ConnectCredentials(
          groupId: 'g1',
          deviceId: 'local_device',
          deviceToken: 'tok',
        ),
      );
      await app.social.hostRoom(displayName: 'Host');

      // Shutdown MUST cancel all child polling timers before disposing bridge
      await app.shutdown();
      expect(bridge2.isDisposed, isTrue);
      app.dispose();
      // Flutter testWidgets automatically asserts zero pending timers on exit
    });

    test('SocialController.transferToRemoteDevice sends activate without tracks and valid transfer payload with tracks', () async {
      final transport = FakeCoreTransport();
      final bridge = SeaowCoreBridge(transport: transport);
      final social = SocialController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        localDeviceId: 'pc_1',
        localDeviceName: 'Desktop',
        localPlatform: ConnectPlatform.linux,
        connectPollInterval: const Duration(hours: 1),
      );
      addTearDown(() async {
        social.dispose();
        await bridge.dispose();
      });

      await social.startConnectSession(
        const ConnectCredentials(
          groupId: 'grp',
          deviceId: 'pc_1',
          deviceToken: 'tok',
        ),
      );

      await social.transferToRemoteDevice('phone_1');
      final activateFrame =
          transport.callsFor('connect_ws_send').last.args['frame']
              as Map<String, dynamic>;
      expect(activateFrame['command'], 'activate');
      expect(activateFrame['targetDeviceId'], 'phone_1');

      await social.transferToRemoteDevice(
        'phone_1',
        tracks: const <TrackItem>[
          TrackItem(
            id: 'trk1',
            title: 'Midnight',
            artist: 'Luna',
            album: 'Brew',
            durationSeconds: 210,
          ),
        ],
        index: 0,
        positionSeconds: 45.5,
        playing: true,
        repeat: RepeatMode.all,
      );
      final transferFrame =
          transport.callsFor('connect_ws_send').last.args['frame']
              as Map<String, dynamic>;
      expect(transferFrame['command'], 'transfer');
      final payload = transferFrame['payload'] as Map<String, dynamic>;
      expect((payload['tracks'] as List<dynamic>).length, 1);
      expect(payload['index'], 0);
      expect(payload['position'], 45.5);
      expect(payload['playing'], isTrue);
      expect(payload['repeat'], 'all');
    });

    test('AuthController._backgroundRefresh silent sign-out invokes onSignedOut without calling warmResolver', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('auth_snapshot', (_) => <String, dynamic>{
        'signedIn': true,
        'fullName': 'Aurélien Closson',
        'plan': 'premium',
      });
      transport.registerHandler('refresh_session', (_) => <String, dynamic>{
        'signedIn': false,
        'fullName': '',
        'plan': 'unknown',
      });

      final bridge = SeaowCoreBridge(transport: transport);
      var signedOutCount = 0;
      final auth = AuthController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: true,
        onSignedOut: () async => signedOutCount++,
      );
      addTearDown(() async {
        auth.dispose();
        await bridge.dispose();
      });

      await auth.bootstrap();
      await Future<void>.delayed(Duration.zero);

      expect(auth.signedIn, isFalse);
      expect(signedOutCount, 1);
      expect(transport.callsFor('warm_resolver'), isEmpty);
    });

    test('All 4 Mobile EventChannel subscriptions handle stream PlatformException without unhandled zone errors', () async {
      final unhandled = <Object>[];
      await runZonedGuarded<Future<void>>(
        () async {
          final transport = FakeCoreTransport();
          final mobile = _ErrorEmittingMobileGateway();
          final bridge = SeaowCoreBridge(transport: transport);
          final app = AppController(
            bridge: bridge,
            isDesktop: false,
            mobilePlatform: mobile,
          );

          mobile.emitAllStreamErrors();
          await Future<void>.delayed(Duration.zero);

          await app.shutdown();
          app.dispose();
          await mobile.dispose();
        },
        (Object err, StackTrace _) {
          unhandled.add(err);
        },
      );
      expect(unhandled, isEmpty);
    });

    test('AppController detects secondary Desktop instance, syncs Desktop volume/mute, and syncs Last.fm settings', () async {
      // Secondary Desktop instance detection: quits immediately via desktopWindow
      // without releasing the primary instance's lock or checking for updates.
      final secTransport = FakeCoreTransport();
      secTransport.registerHandler(
        'desktop_instance_acquire',
        (_) => <String, dynamic>{'acquired': false},
      );
      final secWindow = FakeDesktopWindowGateway();
      final secBridge = SeaowCoreBridge(transport: secTransport);
      final secApp = AppController(
        bridge: secBridge,
        isDesktop: true,
        desktopWindow: secWindow,
      );
      await secApp.initialize(
        localDir: '/tmp/local',
        configDir: '/tmp/config',
        enableBackgroundTimers: true,
      );
      expect(secApp.isSecondaryInstance, isTrue);
      expect(secWindow.forceQuitCalled, isTrue);
      expect(secTransport.callsFor('desktop_instance_release'), isEmpty);
      expect(secTransport.callsFor('desktop_update_check_and_stage'), isEmpty);
      await secApp.shutdown();
      secApp.dispose();

      // Primary Desktop instance: persisted volume sync + Last.fm sync
      final transport = FakeCoreTransport();
      transport.registerHandler('desktop_settings_load', (_) => <String, dynamic>{
        'themeMode': 'espresso',
        'language': 'fr',
        'volume': 42,
        'muted': true,
        'keepInTray': false,
      });
      transport.registerHandler('lastfm_login', (args) => args['username']);

      final bridge = SeaowCoreBridge(transport: transport);
      final app = AppController(bridge: bridge, isDesktop: true);
      addTearDown(() async {
        await app.shutdown();
        app.dispose();
      });

      await app.initialize(
        localDir: '/tmp/local',
        configDir: '/tmp/config',
        enableBackgroundTimers: false,
      );
      expect(app.isSecondaryInstance, isFalse);
      expect(app.player.state.volume, 42);
      expect(app.player.state.muted, isTrue);

      // Player volume & mute changes persist back into settings on Desktop
      await app.player.setVolume(65);
      expect(app.settings.settings.volume, 65);
      expect(app.settings.settings.muted, isFalse);

      await app.player.toggleMute();
      expect(app.settings.settings.muted, isTrue);

      // Last.fm sign-in enables scrobbling & stores username; sign-out clears username
      expect(
        await app.social.signInLastFm(username: 'espresso_user', password: 'pw'),
        isTrue,
      );
      expect(app.settings.settings.lastfmScrobbling, isTrue);
      expect(app.settings.settings.lastfmUsername, 'espresso_user');

      await app.social.signOutLastFm();
      expect(app.settings.settings.lastfmScrobbling, isFalse);
      expect(app.settings.settings.lastfmUsername, isEmpty);
    });

    test('UpdateController.dismissBanner preserves available/canStart, resets on new version, and coalesces re-entrant checks', () async {
      final transport = FakeCoreTransport();
      final checkCompleter = Completer<Map<String, dynamic>>();
      var checkCalls = 0;

      transport.registerHandler('desktop_update_check_and_stage', (_) async {
        checkCalls++;
        if (checkCalls == 1) {
          return checkCompleter.future;
        }
        return <String, dynamic>{
          'stage': 'available',
          'availableVersion': '2.4.2',
          'percent': 0,
        };
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final updates = UpdateController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: true,
      );
      addTearDown(() async {
        updates.dispose();
        await bridge.dispose();
      });

      // Concurrent re-entrant checkForUpdates() calls coalesce into 1 backend call
      final f1 = updates.checkForUpdates();
      final f2 = updates.checkForUpdates();
      await Future<void>.delayed(Duration.zero);
      expect(checkCalls, 1);

      checkCompleter.complete(<String, dynamic>{
        'stage': 'available',
        'availableVersion': '2.4.1',
        'percent': 0,
      });
      await Future.wait<void>(<Future<void>>[f1, f2]);

      expect(updates.state.stage, UpdateStage.available);
      expect(updates.state.canStart, isTrue);
      expect(updates.isBannerVisible, isTrue);

      // Dismissing banner hides floating banner WITHOUT wiping available/canStart
      await updates.dismissBanner();
      expect(updates.isBannerVisible, isFalse);
      expect(updates.state.stage, UpdateStage.available);
      expect(updates.state.canStart, isTrue);

      // A newer version re-shows the banner cleanly
      await updates.checkForUpdates();
      expect(updates.state.availableVersion, '2.4.2');
      expect(updates.isBannerVisible, isTrue);
    });

    test('LibraryController normalizes VLPL/PL IDs on update/delete and updates catalog title cache', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('library', (_) => <Map<String, dynamic>>[
        <String, dynamic>{
          'kind': 'playlist',
          'id': 'VLPL1234567890',
          'title': 'Old Name',
        },
      ]);
      transport.registerHandler('page', (_) => <String, dynamic>{
        'header': <String, dynamic>{'title': 'PL1234567890'},
        'tracks': const <Object>[],
        'shelves': const <Object>[],
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      final library = LibraryController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        onEntriesLoaded: catalog.indexEntries,
      );
      addTearDown(() async {
        library.dispose();
        catalog.dispose();
        await bridge.dispose();
      });

      await library.refreshAll();
      expect(
        await library.updatePlaylist(
          playlistId: 'PL1234567890',
          title: 'Renamed Mix',
        ),
        isTrue,
      );
      expect(library.playlists.single.title, 'Renamed Mix');

      await catalog.openCollection(id: 'PL1234567890', kind: 'playlist');
      expect(catalog.activeCollection!.title, 'Renamed Mix');

      expect(await library.deletePlaylist('PL1234567890'), isTrue);
      expect(library.playlists, isEmpty);
    });

    test('SettingsController supports sidebarWidth 68 and guards custom/failing EQ preset calls', () async {
      final transport = FakeCoreTransport();
      final bridge = SeaowCoreBridge(transport: transport);
      final app = AppController(bridge: bridge, isDesktop: true);
      addTearDown(() async {
        await app.shutdown();
        app.dispose();
      });

      await app.settings.setSidebarWidth(68);
      expect(app.settings.settings.sidebarWidth, 68);

      await app.settings.applyEqPreset(EqPresetId.custom);
      expect(transport.callsFor('eq_preset_gains'), isEmpty);

      transport.registerError(
        'eq_preset_gains',
        const SeaowCoreException(
          kind: SeaowCoreErrorKind.runtime,
          message: 'unavailable',
        ),
      );
      await app.settings.applyEqPreset(EqPresetId.bass);
      expect(app.settings.activeEqPreset, EqPresetId.flat);
    });
  });
}
