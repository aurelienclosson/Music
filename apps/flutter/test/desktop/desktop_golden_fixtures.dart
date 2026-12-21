import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_qa_harness.dart';
import 'package:seaow_music/desktop/desktop_shell_entry.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/theme/contrast_scrim.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/theme/seaow_typography.dart';

/// Repaint boundary key wrapping the Desktop test root for pixel capture tests.
const Key desktopProbeBoundaryKey = ValueKey<String>(
  'desktop_test_probe_boundary',
);

bool _goldenFontsLoaded = false;

/// Loads all 4 bundled static `GoogleSans` TTF weights once per test isolate
/// so Skia renders crisp real Google Sans typography instead of Ahem blocks.
Future<void> ensureDesktopGoldenFontsLoaded() async {
  if (_goldenFontsLoaded) {
    return;
  }
  final loader = FontLoader(SeaowTypography.fontFamily);
  const files = <String>[
    'google_sans_regular.ttf',
    'google_sans_medium.ttf',
    'google_sans_semibold.ttf',
    'google_sans_bold.ttf',
  ];
  for (final name in files) {
    final direct = File('assets/fonts/$name');
    final file = direct.existsSync()
        ? direct
        : File('apps/flutter/assets/fonts/$name');
    final bytes = await file.readAsBytes();
    loader.addFont(Future<ByteData>.value(ByteData.sublistView(bytes)));
  }
  await loader.load();
  _goldenFontsLoaded = true;
}

/// Hermetic Desktop controller harness backed by [FakeCoreTransport] and
/// [FakeDesktopWindowGateway].
class DesktopTestHarness {
  const DesktopTestHarness({
    required this.controller,
    required this.transport,
    required this.windowGateway,
    this.tempDir,
  });

  final AppController controller;
  final FakeCoreTransport transport;
  final FakeDesktopWindowGateway windowGateway;
  final Directory? tempDir;

  Future<void> dispose() async {
    await controller.shutdown();
    controller.dispose();
    if (tempDir != null) {
      try {
        if (tempDir!.existsSync()) {
          tempDir!.deleteSync(recursive: true);
        }
      } catch (_) {}
    }
  }
}

/// Creates a seeded Desktop [AppController] with procedural in-RAM cover PNGs
/// and zero background timers.
Future<DesktopTestHarness> createDesktopTestHarness({
  bool signedIn = true,
  SeaowThemePreference theme = SeaowThemePreference.espresso,
  SeaowLocale locale = SeaowLocale.fr,
  bool autoLoadQueue = true,
  bool autoInitialize = true,
  void Function(FakeCoreTransport transport)? configureTransport,
}) async {
  final transport = FakeCoreTransport();
  final coverAtlas = buildDesktopCoverAtlas();
  seedDesktopQaTransport(
    transport,
    coverAtlas: coverAtlas,
    signedIn: signedIn,
    theme: theme,
    locale: locale,
  );
  configureTransport?.call(transport);

  final bridge = SeaowCoreBridge(transport: transport);
  final windowGateway = FakeDesktopWindowGateway();
  final controller = AppController(
    bridge: bridge,
    isDesktop: true,
    desktopWindow: windowGateway,
    localPlatform: ConnectPlatform.linux,
    initialSettings: AppSettings(
      themePreference: theme,
      locale: locale,
      sidebarWidth: 220,
      volume: 78,
    ),
  );
  final tempDir = Directory.systemTemp.createTempSync('seaow_test_desktop_');
  if (autoInitialize) {
    await controller.initialize(
      localDir: '${tempDir.path}${Platform.pathSeparator}local',
      configDir: '${tempDir.path}${Platform.pathSeparator}config',
      enableBackgroundTimers: false,
    );
    if (signedIn && autoLoadQueue) {
      await controller.player.loadQueue(
        qaSeedTracks(),
        startIndex: 0,
        autoPlay: true,
      );
      await controller.player.pollDesktopOnce();
    }
  }

  return DesktopTestHarness(
    controller: controller,
    transport: transport,
    windowGateway: windowGateway,
    tempDir: tempDir,
  );
}

/// Mounts [DesktopShell] at an exact `1.0` DPR viewport and deterministically
/// awaits image decoding so procedural `seao://` covers render without sleep
/// flakes or hanging on infinite playing animations.
Future<void> pumpDesktopShell(
  WidgetTester tester, {
  required DesktopTestHarness harness,
  Size viewport = const Size(1440.0, 900.0),
  DesktopNavEntry? initialEntry,
  DesktopSettingsTab? initialSettingsTab,
  int currentHourOverride = 20,
  TextScaler? textScaler,
}) async {
  tester.view.devicePixelRatio = 1.0;
  tester.view.physicalSize = viewport;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    PaintingBinding.instance.imageCache.clear();
    PaintingBinding.instance.imageCache.clearLiveImages();
  });

  await tester.pumpWidget(
    RepaintBoundary(
      key: desktopProbeBoundaryKey,
      child: ListenableBuilder(
        listenable: harness.controller.settings,
        builder: (BuildContext context, Widget? child) {
          final settings = harness.controller.settings;
          return MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: buildCremaLightTheme(),
            darkTheme: buildEspressoDarkTheme(),
            themeMode: resolveThemeMode(settings.themePreference),
            locale: Locale(settings.locale.code),
            builder: textScaler == null
                ? null
                : (BuildContext context, Widget? child) {
                    final mq = MediaQuery.of(context);
                    return MediaQuery(
                      data: mq.copyWith(textScaler: textScaler),
                      child: child ?? const SizedBox.shrink(),
                    );
                  },
            home: DesktopShell(
              key: ValueKey<Object?>(initialEntry),
              controller: harness.controller,
              initialEntry: initialEntry,
              initialSettingsTab: initialSettingsTab,
              enableQaEnvHook: false,
              currentHourOverride: currentHourOverride,
            ),
          );
        },
      ),
    ),
  );

  await pumpBoundedFrames(tester);
}

/// Deterministically awaits real Skia image decoding for every mounted
/// [Image] in the widget tree (zero wall-clock sleeps), then pumps bounded
/// FakeAsync frames so `SeaowArtwork`'s 160ms fade-in settles cleanly while
/// continuous wave/equalizer animations remain bounded.
Future<void> pumpBoundedFrames(WidgetTester tester, {int ticks = 4}) async {
  final seen = <ImageProvider<Object>>{};
  for (var pass = 0; pass < 3; pass++) {
    final pending = <(Element, ImageProvider<Object>)>[];
    for (final element in tester.elementList(find.byType(Image))) {
      if (!element.mounted) {
        continue;
      }
      final widget = element.widget;
      if (widget is Image && seen.add(widget.image)) {
        pending.add((element, widget.image));
      }
    }
    if (pending.isEmpty) {
      break;
    }
    await tester.runAsync(() async {
      await Future.wait<void>(
        pending.map(
          ((Element, ImageProvider<Object>) entry) => precacheImage(
            entry.$2,
            entry.$1,
            onError: (Object _, StackTrace? _) {},
          ),
        ),
      );
    });
    await tester.pump();
  }
  for (var i = 0; i < ticks; i++) {
    await tester.pump(const Duration(milliseconds: 90));
  }
}

/// Decoded RGBA frame buffer captured from [desktopProbeBoundaryKey].
class CapturedRgbaFrame {
  const CapturedRgbaFrame({
    required this.width,
    required this.height,
    required this.bytes,
  });

  final int width;
  final int height;
  final Uint8List bytes;

  Color pixelAt(int x, int y) {
    final cx = x.clamp(0, width - 1);
    final cy = y.clamp(0, height - 1);
    final idx = (cy * width + cx) * 4;
    return Color.fromARGB(
      bytes[idx + 3],
      bytes[idx],
      bytes[idx + 1],
      bytes[idx + 2],
    );
  }

  /// Measures the minimum contrast ratio of [ink] against rendered background
  /// pixels 1px directly above and below [textRect].
  double minContrastAroundRect(Rect textRect, Color ink) {
    final xStart = textRect.left.ceil().clamp(0, width - 1);
    final xEnd = textRect.right.floor().clamp(xStart, width - 1);
    final yAbove = (textRect.top - 1.0).floor().clamp(0, height - 1);
    final yBelow = (textRect.bottom + 1.0).ceil().clamp(0, height - 1);
    var lowest = 21.0;
    for (final y in <int>[yAbove, yBelow]) {
      for (var x = xStart; x <= xEnd; x += 4) {
        final ratio = contrastRatio(ink, pixelAt(x, y));
        if (ratio < lowest) {
          lowest = ratio;
        }
      }
    }
    return lowest;
  }

  /// Computes maximum Euclidean RGB jump across vertical seam `xLeft` vs `xRight`.
  double maxVerticalSeamDelta(int xLeft, int xRight, List<int> scanYs) {
    var maxDelta = 0.0;
    for (final y in scanYs) {
      final a = pixelAt(xLeft, y);
      final b = pixelAt(xRight, y);
      final dr = (a.r - b.r) * 255.0;
      final dg = (a.g - b.g) * 255.0;
      final db = (a.b - b.b) * 255.0;
      final d = math.sqrt(dr * dr + dg * dg + db * db);
      if (d > maxDelta) {
        maxDelta = d;
      }
    }
    return maxDelta;
  }
}

/// Renders [desktopProbeBoundaryKey] into raw RGBA bytes for real-pixel checks.
Future<CapturedRgbaFrame> captureDesktopFrame(WidgetTester tester) async {
  final boundary = tester.renderObject<RenderRepaintBoundary>(
    find.byKey(desktopProbeBoundaryKey),
  );
  final result = await tester.runAsync<CapturedRgbaFrame>(() async {
    final image = await boundary.toImage(pixelRatio: 1.0);
    try {
      final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
      if (data == null) {
        throw StateError('Failed to extract rawRgba bytes from boundary.');
      }
      return CapturedRgbaFrame(
        width: image.width,
        height: image.height,
        bytes: data.buffer.asUint8List(),
      );
    } finally {
      image.dispose();
    }
  });
  return result!;
}
