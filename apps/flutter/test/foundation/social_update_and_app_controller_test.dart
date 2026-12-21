import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/main.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/auth_controller.dart';
import 'package:seaow_music/state/social_controller.dart';
import 'package:seaow_music/state/update_controller.dart';

void main() {
  group('SocialController Connect, Listen Together, and Last.fm', () {
    test('Connect filters local device, polls WS events, hosts Listen Together, and logs into Last.fm', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('connect_pair_create', (_) => <String, dynamic>{
        'groupId': 'grp1',
        'deviceId': 'pc_local',
        'deviceToken': 'tok_secret',
        'code': 'AB12CD',
        'qrUri': 'seaow://connect/pair?code=AB12CD',
        'expiresAt': 9999999,
        'devices': <Map<String, dynamic>>[
          <String, dynamic>{
            'deviceId': 'pc_local',
            'deviceName': 'Desktop',
            'platform': 'linux',
            'online': true,
          },
          <String, dynamic>{
            'deviceId': 'phone_1',
            'deviceName': 'Pixel 9',
            'platform': 'android',
            'online': true,
          },
        ],
      });
      transport.registerHandler('connect_ws_poll_events', (_) => <Map<String, dynamic>>[
        <String, dynamic>{'event': 'connected'},
      ]);
      transport.registerHandler('derive_together_short_code', (args) => <String, dynamic>{
        'canonicalCode': args['rawCode'],
        'relayServer': 'wss://together.seaow.com',
        'roomId': 'room_42',
        'roomKeyBase64url': 'a2V5XzMyX2J5dGVzX3Rlc3Rfb25seQ',
      });
      transport.registerHandler('together_ws_poll_events', (_) => <Map<String, dynamic>>[
        <String, dynamic>{'event': 'connected'},
        <String, dynamic>{
          'event': 'message',
          'message': <String, dynamic>{
            'from': 'peer_2',
            't': 'hello',
            'name': 'Alex',
          },
        },
      ]);
      transport.registerHandler('lastfm_login', (args) => args['username']);

      final bridge = SeaowCoreBridge(transport: transport);
      final social = SocialController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        localDeviceId: 'pc_local',
        localDeviceName: 'Desktop',
        localPlatform: ConnectPlatform.linux,
        connectPollInterval: const Duration(hours: 1),
        togetherPollInterval: const Duration(hours: 1),
      );
      addTearDown(() {
        social.dispose();
        bridge.dispose();
      });

      final pair = await social.createPairingCode();
      expect(pair?.code, 'AB12CD');
      // Local device MUST be filtered out so Desktop never shows "Cet ordinateur"
      expect(social.remoteDevices.length, 1);
      expect(social.remoteDevices.first.deviceId, 'phone_1');

      await social.pollConnectEventsOnce();
      expect(social.connectConnected, isTrue);

      final room = await social.hostRoom(displayName: 'Host');
      expect(room?.canonicalCode, 'ABCD-EFGHK');
      await social.pollTogetherEventsOnce();
      expect(social.togetherSession?.connected, isTrue);
      expect(social.togetherSession?.participantCount, 2);

      await social.leaveRoom();
      expect(social.togetherSession, isNull);

      expect(
        await social.signInLastFm(username: 'aurélien', password: 'pw'),
        isTrue,
      );
      expect(social.lastFmStatus.connected, isTrue);
      expect(social.lastFmStatus.username, 'aurélien');

      await social.signOutLastFm();
      expect(social.lastFmStatus.connected, isFalse);
    });
  });

  group('UpdateController and AppController Desktop lifecycle & SeaowApp widget', () {
    test('UpdateController runs one-shot launch check and triggers 1-click install when ready', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('desktop_update_check_and_stage', (_) => <String, dynamic>{
        'stage': 'ready',
        'availableVersion': '2.4.1',
        'percent': 100,
      });
      transport.registerHandler('desktop_update_install_and_restart', (_) => true);

      final bridge = SeaowCoreBridge(transport: transport);
      final updates = UpdateController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: true,
      );
      addTearDown(() {
        updates.dispose();
        bridge.dispose();
      });

      await updates.checkOnLaunchOnce();
      await updates.checkOnLaunchOnce();
      expect(transport.callsFor('desktop_update_check_and_stage').length, 1);
      expect(updates.state.canStart, isTrue);

      expect(await updates.startOrInstallUpdate(), isTrue);
      expect(transport.callsFor('desktop_update_install_and_restart').length, 1);
    });

    test('AuthController handles bootstrap, Mobile sign-in cancel/ok/error, Desktop sign-in, and sign-out cascade', () async {
      final transport = FakeCoreTransport();
      var signedInBackend = false;
      transport.registerHandler('auth_snapshot', (_) => <String, dynamic>{
        'signedIn': signedInBackend,
        'fullName': signedInBackend ? 'Aurélien Closson' : '',
        'plan': signedInBackend ? 'premium' : 'unknown',
      });
      transport.registerHandler('desktop_google_auth_start', (_) {
        signedInBackend = true;
        return <String, dynamic>{
          'signedIn': true,
          'fullName': 'Aurélien Closson',
          'plan': 'premium',
        };
      });

      final mobile = FakeMobilePlatformGateway(
        signInResult: const MobileSignInResult(ok: false, cancelled: true),
      );
      final bridge = SeaowCoreBridge(transport: transport);
      var signedInCallbacks = 0;
      var signedOutCallbacks = 0;
      final mobileAuth = AuthController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
        isDesktop: false,
        mobilePlatform: mobile,
        onSignedIn: () async => signedInCallbacks++,
        onSignedOut: () async => signedOutCallbacks++,
      );
      addTearDown(() async {
        mobileAuth.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      await mobileAuth.bootstrap();
      expect(mobileAuth.initialized, isTrue);
      expect(mobileAuth.signedIn, isFalse);

      // Cancelled sign-in clears error silently
      expect(await mobileAuth.signInWithGoogle(), isFalse);
      expect(mobileAuth.errorMessage, isNull);

      // Error sign-in maps raw sentinel into consumer FR copy
      mobile.signInResult = const MobileSignInResult(
        ok: false,
        cancelled: false,
        error: 'awaiting_result',
      );
      expect(await mobileAuth.signInWithGoogle(), isFalse);
      expect(mobileAuth.errorMessage, SeaowStrings.of(SeaowLocale.fr).errorAuthTimeout);

      // Successful sign-in updates snapshot and triggers onSignedIn
      mobile.signInResult = const MobileSignInResult(ok: true);
      signedInBackend = true;
      expect(await mobileAuth.signInWithGoogle(), isTrue);
      expect(mobileAuth.signedIn, isTrue);
      expect(mobileAuth.firstName, 'Aurélien');
      expect(mobileAuth.initials, 'AC');
      expect(signedInCallbacks, 1);

      // Sign-out clears auth snapshot and invokes onSignedOut
      await mobileAuth.signOut();
      expect(mobileAuth.signedIn, isFalse);
      expect(signedOutCallbacks, 1);
    });

    test('AppController close-to-tray respects default false and real-tray guard, mini-mode unmaximizes, and shutdown disposes transport', () async {
      final transport = FakeCoreTransport();
      final window = FakeDesktopWindowGateway(trayAvailable: false);
      final bridge = SeaowCoreBridge(transport: transport);
      final app = AppController(
        bridge: bridge,
        isDesktop: true,
        desktopWindow: window,
      );

      await app.initialize(
        localDir: '/tmp/local',
        configDir: '/tmp/config',
        enableBackgroundTimers: false,
      );
      expect(app.initialized, isTrue);
      expect(app.settings.settings.closeToTray, isFalse);

      // Maximize -> toggleMiniMode MUST unmaximize before locking mini mode
      await window.toggleMaximize();
      expect(window.maximized, isTrue);
      await app.toggleMiniMode(enabled: true);
      expect(app.isMiniMode, isTrue);
      expect(window.maximized, isFalse);
      expect(window.miniMode, isTrue);
      await app.toggleMiniMode(enabled: false);
      expect(app.isMiniMode, isFalse);

      // Even if closeToTray is true, unavailable native tray MUST quit instead of hiding zombie window
      await app.settings.setCloseToTray(true);
      await app.handleDesktopCloseRequested();
      expect(app.hiddenToTray, isFalse);
      expect(window.forceQuitCalled, isTrue);
      expect(transport.isDisposed, isTrue);

      app.dispose();
    });

    testWidgets('SeaowApp routes Mobile/Desktop shells, switches theme/locale live, and avoids overflow at 1.3x text scale', (WidgetTester tester) async {
      final transport = FakeCoreTransport();
      final bridge = SeaowCoreBridge(transport: transport);
      final app = AppController(bridge: bridge, isDesktop: true);
      addTearDown(() async {
        await app.shutdown();
        app.dispose();
      });

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(
            size: Size(412, 915),
            textScaler: TextScaler.linear(1.3),
          ),
          child: SeaowApp(controller: app, forceDesktopShell: false),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey<String>('mobile_shell_root')), findsOneWidget);
      expect(find.text('Aucun titre en cours'), findsOneWidget);

      // Switch theme to Crema Light and language to English live
      await app.settings.setThemePreference(SeaowThemePreference.crema);
      await app.settings.setLocale(SeaowLocale.en);
      await tester.pumpAndSettle();

      expect(find.text('No song playing'), findsOneWidget);
      final scaffold = tester.widget<Scaffold>(
        find.byKey(const ValueKey<String>('mobile_shell_root')),
      );
      expect(scaffold.backgroundColor?.toARGB32(), 0xFFFFF8F4);

      // Verify Desktop shell override renders cleanly too
      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(
            size: Size(1440, 900),
            textScaler: TextScaler.linear(1.3),
          ),
          child: SeaowApp(controller: app, forceDesktopShell: true),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey<String>('desktop_shell_root')), findsOneWidget);
      expect(find.text('Home'), findsOneWidget);
    });
  });
}
