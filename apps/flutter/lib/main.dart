import 'dart:async';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import 'core/ffi_core_transport.dart';
import 'core/platform_channels.dart';
import 'core/seaow_core_bridge.dart';
import 'desktop/desktop_shell_entry.dart';
import 'mobile/mobile_shell_entry.dart';
import 'models/social.dart';
import 'state/app_controller.dart';
import 'theme/seaow_theme.dart';

bool _isDesktopPlatform(TargetPlatform platform) {
  return platform == TargetPlatform.windows ||
      platform == TargetPlatform.linux ||
      platform == TargetPlatform.macOS;
}

ConnectPlatform _connectPlatformFor(TargetPlatform platform) {
  switch (platform) {
    case TargetPlatform.android:
      return ConnectPlatform.android;
    case TargetPlatform.windows:
      return ConnectPlatform.windows;
    case TargetPlatform.linux:
      return ConnectPlatform.linux;
    case TargetPlatform.macOS:
      return ConnectPlatform.macos;
    default:
      return ConnectPlatform.web;
  }
}

/// Custom scroll behavior suppressing implicit Desktop/horizontal scrollbars
/// while preserving touch, mouse, trackpad, and stylus drag interactions.
class SeaowNoScrollbarBehavior extends MaterialScrollBehavior {
  const SeaowNoScrollbarBehavior();

  @override
  Set<PointerDeviceKind> get dragDevices => const <PointerDeviceKind>{
    PointerDeviceKind.touch,
    PointerDeviceKind.mouse,
    PointerDeviceKind.trackpad,
    PointerDeviceKind.stylus,
    PointerDeviceKind.invertedStylus,
  };

  @override
  Widget buildScrollbar(
    BuildContext context,
    Widget child,
    ScrollableDetails details,
  ) {
    return child;
  }
}

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final platform = defaultTargetPlatform;
  final isDesktop = _isDesktopPlatform(platform);
  PaintingBinding.instance.imageCache.maximumSize = isDesktop ? 100 : 80;
  PaintingBinding.instance.imageCache.maximumSizeBytes =
      (isDesktop ? 24 : 20) << 20;
  FlutterError.onError = (FlutterErrorDetails details) {
    FlutterError.presentError(details);
  };
  PlatformDispatcher.instance.onError = (Object error, StackTrace stack) {
    debugPrint('Seaow uncaught async error: $error');
    return true;
  };
  final bridge = SeaowCoreBridge(transport: FfiCoreTransport());
  final controller = AppController(
    bridge: bridge,
    isDesktop: isDesktop,
    mobilePlatform: isDesktop ? null : MethodChannelMobilePlatform(),
    desktopWindow: isDesktop ? MethodChannelDesktopWindow() : null,
    localPlatform: _connectPlatformFor(platform),
    enableDiskCoverCache: true,
  );
  unawaited(
    controller.initialize().catchError((Object error, StackTrace stack) {
      debugPrint('Seaow initialize error: $error');
    }),
  );
  runApp(SeaowApp(controller: controller));
}

/// Root application routing deterministically between Mobile and Desktop shells
/// with test overrides (`platformOverride`, `forceDesktopShell`).
class SeaowApp extends StatelessWidget {
  const SeaowApp({
    super.key,
    required this.controller,
    this.platformOverride,
    this.forceDesktopShell,
  });

  final AppController controller;
  final TargetPlatform? platformOverride;
  final bool? forceDesktopShell;

  bool get _useDesktopShell {
    if (forceDesktopShell != null) {
      return forceDesktopShell!;
    }
    if (platformOverride != null) {
      return _isDesktopPlatform(platformOverride!);
    }
    return controller.isDesktop;
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: controller.settings,
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final themeMode = resolveThemeMode(controller.settings.themePreference);
        final darkTheme = buildEspressoDarkTheme();
        final lightTheme = buildCremaLightTheme();
        final effectivePlatform = platformOverride ?? defaultTargetPlatform;

        return MaterialApp(
          debugShowCheckedModeBanner: false,
          title: strings.aboutAppName,
          scrollBehavior: const SeaowNoScrollbarBehavior(),
          theme: lightTheme.copyWith(platform: effectivePlatform),
          darkTheme: darkTheme.copyWith(platform: effectivePlatform),
          themeMode: themeMode,
          locale: Locale(strings.locale.code),
          localizationsDelegates: GlobalMaterialLocalizations.delegates,
          supportedLocales: const <Locale>[
            Locale('fr'),
            Locale('en'),
          ],
          home: _useDesktopShell
              ? buildDesktopShell(controller)
              : buildMobileShell(controller),
        );
      },
    );
  }
}
