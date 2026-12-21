import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/core/protocol_constants.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/state/app_controller.dart';

String _readRepoFile(String relativeToFlutterRoot) {
  final file = File(relativeToFlutterRoot);
  expect(
    file.existsSync(),
    isTrue,
    reason: 'Expected file to exist: $relativeToFlutterRoot',
  );
  return file.readAsStringSync();
}

Future<void> _dispatchNativeCall(
  String channelName,
  String method, [
  Object? arguments,
]) async {
  const codec = StandardMethodCodec();
  final encoded = codec.encodeMethodCall(MethodCall(method, arguments));
  await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .handlePlatformMessage(channelName, encoded, (_) {});
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  const channelName = ProtocolConstants.desktopWindowChannel;
  const channel = MethodChannel(channelName);

  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, null);
  });

  group('MethodChannelDesktopWindow contract round-trip', () {
    test('invokes all 11 methods with exact arguments and parses replies', () async {
      final recorded = <MethodCall>[];
      var maximizedState = false;
      var traySupported = true;

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall call) async {
            recorded.add(call);
            switch (call.method) {
              case 'getNativeHandle':
                return 0x0012ABCD;
              case 'isMaximized':
                return maximizedState;
              case 'toggleMaximize':
                maximizedState = !maximizedState;
                return null;
              case 'setTrayEnabled':
                final map = Map<String, dynamic>.from(call.arguments as Map);
                return map['enabled'] == true && traySupported;
              default:
                return null;
            }
          });

      final gw = MethodChannelDesktopWindow(channel: channel);
      addTearDown(gw.dispose);

      expect(await gw.getNativeHandle(), 0x0012ABCD);
      await gw.startDrag();
      await gw.minimize();
      expect(await gw.isMaximized(), isFalse);
      await gw.toggleMaximize();
      expect(await gw.isMaximized(), isTrue);
      await gw.setMiniMode(enabled: true, alwaysOnTop: true);
      await gw.setAlwaysOnTop(enabled: false);
      await gw.showAndFocus();
      expect(
        await gw.setTrayEnabled(
          enabled: true,
          openLabel: 'Ouvrir',
          quitLabel: 'Quitter',
        ),
        isTrue,
      );
      await gw.closeWindow();

      traySupported = false;
      expect(
        await gw.setTrayEnabled(
          enabled: true,
          openLabel: 'Open',
          quitLabel: 'Quit',
        ),
        isFalse,
      );
      await gw.forceQuit();

      final names = recorded.map((c) => c.method).toList();
      expect(
        names,
        containsAll(<String>[
          'getNativeHandle',
          'startDrag',
          'minimize',
          'toggleMaximize',
          'isMaximized',
          'setMiniMode',
          'setAlwaysOnTop',
          'showAndFocus',
          'setTrayEnabled',
          'closeWindow',
          'forceQuit',
        ]),
      );

      final miniCall = recorded.firstWhere((c) => c.method == 'setMiniMode');
      expect(miniCall.arguments, <String, dynamic>{
        'enabled': true,
        'alwaysOnTop': true,
      });

      final pinCall = recorded.firstWhere((c) => c.method == 'setAlwaysOnTop');
      expect(pinCall.arguments, <String, dynamic>{'enabled': false});

      final trayCall = recorded.firstWhere((c) => c.method == 'setTrayEnabled');
      expect(trayCall.arguments, <String, dynamic>{
        'enabled': true,
        'openLabel': 'Ouvrir',
        'quitLabel': 'Quitter',
      });
    });

    test('delivers all 4 native-to-Dart callbacks cleanly', () async {
      final gw = MethodChannelDesktopWindow(channel: channel);
      addTearDown(gw.dispose);

      var closeCount = 0;
      var trayOpenCount = 0;
      var trayQuitCount = 0;
      final maximizeEvents = <bool>[];

      gw.onCloseRequested = () => closeCount++;
      gw.onTrayOpen = () => trayOpenCount++;
      gw.onTrayQuit = () => trayQuitCount++;
      gw.onMaximizeChanged = maximizeEvents.add;

      await _dispatchNativeCall(channelName, 'onCloseRequested');
      await _dispatchNativeCall(channelName, 'onTrayOpen');
      await _dispatchNativeCall(channelName, 'onTrayQuit');
      await _dispatchNativeCall(
        channelName,
        'onMaximizeChanged',
        <String, dynamic>{'maximized': true},
      );
      await _dispatchNativeCall(
        channelName,
        'onMaximizeChanged',
        <String, dynamic>{'maximized': false},
      );

      expect(closeCount, 1);
      expect(trayOpenCount, 1);
      expect(trayQuitCount, 1);
      expect(maximizeEvents, <bool>[true, false]);
    });

    test('falls back safely when runner plugin is not registered', () async {
      final gw = MethodChannelDesktopWindow(channel: channel);
      addTearDown(gw.dispose);

      expect(await gw.getNativeHandle(), 0);
      expect(await gw.isMaximized(), isFalse);
      expect(
        await gw.setTrayEnabled(
          enabled: true,
          openLabel: 'Open',
          quitLabel: 'Quit',
        ),
        isFalse,
      );
    });

    test(
      'AppController never hides to tray when native setTrayEnabled returns false',
      () async {
        final calls = <String>[];
        var trayAvailable = false;

        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (MethodCall call) async {
              calls.add(call.method);
              if (call.method == 'setTrayEnabled') {
                final args = Map<String, dynamic>.from(call.arguments as Map);
                return args['enabled'] == true && trayAvailable;
              }
              if (call.method == 'getNativeHandle') {
                return 0;
              }
              if (call.method == 'isMaximized') {
                return false;
              }
              return null;
            });

        final transport = FakeCoreTransport();
        final bridge = SeaowCoreBridge(transport: transport);
        final gw = MethodChannelDesktopWindow(channel: channel);
        final controller = AppController(
          bridge: bridge,
          isDesktop: true,
          desktopWindow: gw,
          localPlatform: ConnectPlatform.linux,
          initialSettings: AppSettings(
            locale: SeaowLocale.fr,
            closeToTray: true,
          ),
        );
        addTearDown(controller.dispose);

        await controller.initialize(
          localDir: '/tmp/test_runner_local',
          configDir: '/tmp/test_runner_cfg',
          enableBackgroundTimers: false,
        );
        await controller.settings.setCloseToTray(true);

        // Case 1: tray unavailable -> must forceQuit and NEVER call closeWindow.
        calls.clear();
        trayAvailable = false;
        await controller.handleDesktopCloseRequested();
        expect(calls, contains('setTrayEnabled'));
        expect(calls, contains('forceQuit'));
        expect(calls, isNot(contains('closeWindow')));

        // Case 2: tray active -> hides via closeWindow and restores via onTrayOpen.
        calls.clear();
        trayAvailable = true;
        await controller.handleDesktopCloseRequested();
        expect(controller.hiddenToTray, isTrue);
        expect(calls, contains('setTrayEnabled'));
        expect(calls, contains('closeWindow'));
        expect(calls, isNot(contains('forceQuit')));

        calls.clear();
        await controller.restoreFromTray();
        expect(controller.hiddenToTray, isFalse);
        expect(calls, equals(<String>['showAndFocus']));
      },
    );
  });

  group('Native Linux GTK3 runner static contracts', () {
    test('CMakeLists, my_application, and desktop_window_channel match spec', () {
      final topCmake = _readRepoFile('linux/CMakeLists.txt');
      expect(topCmake, contains('set(BINARY_NAME "seaow-music")'));
      expect(topCmake, contains('set(APPLICATION_ID "com.seaow.music")'));
      expect(topCmake, contains(r'set(CMAKE_INSTALL_RPATH "$ORIGIN/lib")'));

      final runnerCmake = _readRepoFile('linux/runner/CMakeLists.txt');
      expect(runnerCmake, contains('"desktop_window_channel.cc"'));
      expect(runnerCmake, contains('"linux_tray_icon.cc"'));
      expect(runnerCmake, contains(r'${CMAKE_DL_LIBS}'));
      expect(runnerCmake, isNot(contains('PkgConfig::GIO')));

      final myApp = _readRepoFile('linux/runner/my_application.cc');
      expect(myApp, contains('gtk_window_set_title(window, "Seaow Music")'));
      expect(myApp, contains('gtk_window_set_decorated(window, FALSE)'));
      expect(myApp, contains('#161210'));
      expect(myApp, contains('G_APPLICATION_NON_UNIQUE'));
      expect(myApp, contains('desktop_window_channel_new'));

      final channelHeader = _readRepoFile(
        'linux/runner/desktop_window_channel.h',
      );
      expect(channelHeader, contains('kDesktopDefaultWidth = 1440'));
      expect(channelHeader, contains('kDesktopDefaultHeight = 900'));
      expect(channelHeader, contains('kDesktopMinWidth = 860'));
      expect(channelHeader, contains('kDesktopMinHeight = 540'));
      expect(channelHeader, contains('kDesktopMiniWidth = 372'));
      expect(channelHeader, contains('kDesktopMiniHeight = 128'));

      final channelCc = _readRepoFile('linux/runner/desktop_window_channel.cc');
      final trayCc = _readRepoFile('linux/runner/linux_tray_icon.cc');
      final combinedLinux = '$channelCc\n$trayCc';
      for (final symbol in const <String>[
        'com.seaow.music/desktop_window',
        'getNativeHandle',
        'startDrag',
        'minimize',
        'toggleMaximize',
        'isMaximized',
        'closeWindow',
        'forceQuit',
        'setMiniMode',
        'setAlwaysOnTop',
        'showAndFocus',
        'setTrayEnabled',
        'onCloseRequested',
        'onTrayOpen',
        'onTrayQuit',
        'onMaximizeChanged',
        'libayatana-appindicator3.so.1',
        'org.kde.StatusNotifierWatcher',
      ]) {
        expect(combinedLinux, contains(symbol));
      }

      // Unmaximize MUST run strictly before locking/resizing to mini dimensions.
      final miniFnStart = channelCc.indexOf('void HandleSetMiniMode');
      expect(miniFnStart, greaterThanOrEqualTo(0));
      final miniFnBody = channelCc.substring(miniFnStart);
      final unmaxIdx = miniFnBody.indexOf('gtk_window_unmaximize');
      final resizeIdx = miniFnBody.indexOf('gtk_window_resize');
      expect(unmaxIdx, greaterThan(0));
      expect(unmaxIdx, lessThan(resizeIdx));

      // AppIndicator registers permanent GLib GTypes; never unload via dlclose.
      expect(combinedLinux, isNot(contains('dlclose(')));
    });
  });

  group('Native Windows Win32 runner static contracts', () {
    test('CMakeLists, Runner.rc, icon parity, and Win32 C++ match spec', () {
      final topCmake = _readRepoFile('windows/CMakeLists.txt');
      expect(topCmake, contains('set(BINARY_NAME "seaow-music")'));

      final runnerCmake = _readRepoFile('windows/runner/CMakeLists.txt');
      expect(runnerCmake, contains('"desktop_window_channel.cpp"'));
      expect(runnerCmake, contains('"dwmapi.lib"'));
      expect(runnerCmake, contains('"shell32.lib"'));

      final runnerRc = _readRepoFile('windows/runner/Runner.rc');
      expect(runnerRc, contains('FLUTTER_VERSION_BUILD <= 65535'));
      expect(runnerRc, contains('VALUE "CompanyName", "Seaow"'));
      expect(runnerRc, contains('VALUE "FileDescription", "Seaow Music"'));
      expect(runnerRc, contains('VALUE "ProductName", "Seaow Music"'));
      expect(runnerRc, contains('VALUE "InternalName", "seaow-music"'));
      expect(runnerRc, contains('VALUE "OriginalFilename", "seaow-music.exe"'));
      expect(runnerRc, contains('VALUE "LegalCopyright", "Copyright (C) 2026 Seaow"'));

      final srcIcon = File('../desktop/shell/icons/icon.ico').readAsBytesSync();
      final dstIcon = File(
        'windows/runner/resources/app_icon.ico',
      ).readAsBytesSync();
      expect(dstIcon, equals(srcIcon));

      final mainCpp = _readRepoFile('windows/runner/main.cpp');
      expect(
        mainCpp,
        contains('SetCurrentProcessExplicitAppUserModelID(L"com.seaow.music")'),
      );
      expect(mainCpp, contains('L"Seaow Music"'));
      expect(mainCpp, contains('"--minimized"'));

      final win32Cpp = _readRepoFile('windows/runner/win32_window.cpp');
      expect(win32Cpp, contains('DWMWA_WINDOW_CORNER_PREFERENCE'));
      expect(win32Cpp, contains('kDwmwaWindowCornerPreference = 33'));
      expect(win32Cpp, contains('kDwmwcpRound = 2'));
      expect(win32Cpp, contains('DwmSetWindowAttribute'));
      expect(win32Cpp, contains('kMiniWidthLogical = 372'));
      expect(win32Cpp, contains('kMiniHeightLogical = 128'));
      expect(win32Cpp, contains('kMinWidthLogical = 860'));
      expect(win32Cpp, contains('kMinHeightLogical = 540'));
      expect(win32Cpp, contains('FlutterDesktopGetDpiForHWND'));
      expect(win32Cpp, contains('HTTRANSPARENT'));
      expect(win32Cpp, contains('SetPropW'));

      final miniIdx = win32Cpp.indexOf('void Win32Window::SetMiniMode');
      expect(miniIdx, greaterThan(0));
      final miniBody = win32Cpp.substring(miniIdx);
      final restoreIdx = miniBody.indexOf('SW_RESTORE');
      final setPosIdx = miniBody.indexOf('SetWindowPos');
      expect(restoreIdx, greaterThan(0));
      expect(restoreIdx, lessThan(setPosIdx));

      final flutterWinCpp = _readRepoFile('windows/runner/flutter_window.cpp');
      final preMsgIdx = flutterWinCpp.indexOf('HandlePreFlutterMessage');
      final topProcIdx = flutterWinCpp.indexOf('HandleTopLevelWindowProc');
      expect(preMsgIdx, greaterThan(0));
      expect(preMsgIdx, lessThan(topProcIdx));

      final winChannelCpp = _readRepoFile(
        'windows/runner/desktop_window_channel.cpp',
      );
      for (final symbol in const <String>[
        'com.seaow.music/desktop_window',
        'getNativeHandle',
        'startDrag',
        'minimize',
        'toggleMaximize',
        'isMaximized',
        'closeWindow',
        'forceQuit',
        'setMiniMode',
        'setAlwaysOnTop',
        'showAndFocus',
        'setTrayEnabled',
        'onCloseRequested',
        'onTrayOpen',
        'onTrayQuit',
        'onMaximizeChanged',
        'Shell_NotifyIconW',
        'TaskbarCreated',
        'PostMessageW(hwnd, WM_CLOSE, 0, 0)',
        'SetMethodCallHandler(nullptr)',
      ]) {
        expect(winChannelCpp, contains(symbol));
      }

      // _HAS_EXCEPTIONS=0: zero C++ exception constructs or throwing std::get<T>.
      for (final filePath in const <String>[
        'windows/runner/desktop_window_channel.cpp',
        'windows/runner/win32_window.cpp',
        'windows/runner/flutter_window.cpp',
        'windows/runner/main.cpp',
        'windows/runner/utils.cpp',
      ]) {
        final src = _readRepoFile(filePath);
        expect(src, isNot(matches(RegExp(r'\b(try|catch|throw)\b'))));
        expect(src, isNot(contains('std::get<')));
      }
    });
  });
}
