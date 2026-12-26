import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/protocol_constants.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_settings_panes.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/mobile/mobile_settings_sections.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';

void main() {
  group('In-settings update channel switching', () {
    test('AppSettings serializes and parses updateChannel with safe defaults', () {
      final defaults = AppSettings.fromJson(const <String, dynamic>{});
      expect(defaults.updateChannel, activeSeaowChannel());

      final beta = defaults.copyWith(updateChannel: SeaowAppChannel.beta);
      expect(beta.toJson()['updateChannel'], 'beta');
      expect(AppSettings.fromJson(beta.toJson()).updateChannel, SeaowAppChannel.beta);

      final nightly = AppSettings.fromJson(const <String, dynamic>{
        'updateChannel': 'NIGHTLY',
      });
      expect(nightly.updateChannel, SeaowAppChannel.nightly);

      final invalid = AppSettings.fromJson(const <String, dynamic>{
        'updateChannel': 'unknown',
      });
      expect(invalid.updateChannel, SeaowAppChannel.release);
    });

    test('Desktop switchChannel persists and forwards target + installed channels', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('desktop_update_check_and_stage', (args) {
        return <String, dynamic>{
          'stage': 'ready',
          'availableVersion': args['channel'] == 'nightly' ? '2.5.0-nightly.1' : '2.4.11-beta.1',
          'percent': 100,
        };
      });
      final bridge = SeaowCoreBridge(transport: transport);
      await bridge.open(localDir: '/tmp/l', configDir: '/tmp/c');
      final controller = AppController(bridge: bridge, isDesktop: true);
      addTearDown(() async {
        controller.dispose();
        await bridge.dispose();
      });

      await controller.settings.setUpdateChannel(SeaowAppChannel.nightly);

      expect(controller.settings.updateChannel, SeaowAppChannel.nightly);
      final saveCalls = transport.callsFor('desktop_settings_save');
      expect(saveCalls, isNotEmpty);
      expect(
        (saveCalls.last.args['settings'] as Map<String, dynamic>)['updateChannel'],
        'nightly',
      );
      final updateCalls = transport.callsFor('desktop_update_check_and_stage');
      expect(updateCalls.length, 1);
      expect(updateCalls.single.args['channel'], 'nightly');
      expect(updateCalls.single.args['installedChannel'], 'release');
      expect(controller.updates.state.stage, UpdateStage.ready);
      expect(controller.updates.state.availableVersion, '2.5.0-nightly.1');
    });

    test('Mobile switchChannel forwards channel to Android platform gateway', () async {
      final transport = FakeCoreTransport();
      final mobile = FakeMobilePlatformGateway()
        ..updateState = const UpdateState(
          stage: UpdateStage.available,
          availableVersion: '2.4.11-beta.1',
        );
      final bridge = SeaowCoreBridge(transport: transport);
      await bridge.open(localDir: '/tmp/l', configDir: '/tmp/c');
      final controller = AppController(
        bridge: bridge,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        controller.dispose();
        await bridge.dispose();
      });

      await controller.settings.setUpdateChannel(SeaowAppChannel.beta);

      expect(controller.settings.updateChannel, SeaowAppChannel.beta);
      expect(mobile.lastUpdateCheckChannel, 'beta');
      expect(controller.updates.state.stage, UpdateStage.available);
      expect(controller.updates.state.availableVersion, '2.4.11-beta.1');
    });

    testWidgets('Desktop About pane toggles Production / Beta / Nightly', (
      WidgetTester tester,
    ) async {
      final transport = FakeCoreTransport();
      transport.registerHandler('desktop_update_check_and_stage', (_) {
        return <String, dynamic>{'stage': 'upToDate', 'upToDate': true};
      });
      final bridge = SeaowCoreBridge(transport: transport);
      await bridge.open(localDir: '/tmp/l', configDir: '/tmp/c');
      final controller = AppController(bridge: bridge, isDesktop: true);
      addTearDown(() async {
        controller.dispose();
        await bridge.dispose();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: Scaffold(
            body: ListenableBuilder(
              listenable: Listenable.merge(<Listenable>[
                controller.settings,
                controller.updates,
              ]),
              builder: (BuildContext context, Widget? _) {
                return DesktopSettingsPaneContent(
                  controller: controller,
                  tab: DesktopSettingsTab.about,
                  onCloseSettings: () {},
                );
              },
            ),
          ),
        ),
      );

      expect(
        find.byKey(const ValueKey<String>('desktop_settings_channel_selector')),
        findsOneWidget,
      );
      await tester.tap(find.text('Beta'));
      await tester.pumpAndSettle();
      expect(controller.settings.updateChannel, SeaowAppChannel.beta);

      await tester.tap(find.text('Nightly'));
      await tester.pumpAndSettle();
      expect(controller.settings.updateChannel, SeaowAppChannel.nightly);
    });

    testWidgets('Mobile About section switches channel and renders Android downgrade guidance', (
      WidgetTester tester,
    ) async {
      final transport = FakeCoreTransport();
      final mobile = FakeMobilePlatformGateway()
        ..updateState = const UpdateState(
          stage: UpdateStage.error,
          reason: 'channel_downgrade_reinstall',
        );
      final bridge = SeaowCoreBridge(transport: transport);
      await bridge.open(localDir: '/tmp/l', configDir: '/tmp/c');
      final controller = AppController(
        bridge: bridge,
        isDesktop: false,
        mobilePlatform: mobile,
      );
      addTearDown(() async {
        controller.dispose();
        await bridge.dispose();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: ListenableBuilder(
                listenable: Listenable.merge(<Listenable>[
                  controller.settings,
                  controller.updates,
                ]),
                builder: (BuildContext context, Widget? _) {
                  return MobileSettingsAboutSection(
                    controller: controller,
                    isStoreDistribution: false,
                  );
                },
              ),
            ),
          ),
        ),
      );

      expect(
        find.byKey(const ValueKey<String>('mobile_settings_channel_segmented')),
        findsOneWidget,
      );
      await tester.tap(find.text('Nightly'));
      await tester.pumpAndSettle();
      expect(controller.settings.updateChannel, SeaowAppChannel.nightly);
      expect(mobile.lastUpdateCheckChannel, 'nightly');
      expect(
        find.text(SeaowStrings.of(SeaowLocale.fr).aboutChannelDowngradeAndroid),
        findsOneWidget,
      );
      expect(
        ProtocolConstants.mapRawSentinel(
          'channel_downgrade_reinstall',
          SeaowStrings.of(SeaowLocale.en),
        ),
        SeaowStrings.of(SeaowLocale.en).aboutChannelDowngradeAndroid,
      );
    });
  });
}
