import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/main.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/lyrics_panel.dart';
import 'package:seaow_music/widgets/pixel_wave_scrubber.dart';
import 'package:seaow_music/widgets/play_fab.dart';
import 'package:seaow_music/widgets/qr_code_widget.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

/// Independent ISO/IEC 18004 ECC-M Versions 1–6 QR decoder used exclusively by
/// tests to verify format bits, unmasking, de-interleaving, GF(256) RS
/// syndromes == 0, and exact UTF-8 payload round-trip.
String _decodeQrMatrixAndVerifySyndromes(QrMatrix matrix) {
  final n = matrix.size;
  final version = matrix.version;
  const specs = <int, List<int>>{
    1: <int>[26, 16, 10, 1],
    2: <int>[44, 28, 16, 1],
    3: <int>[70, 44, 26, 1],
    4: <int>[100, 64, 18, 2],
    5: <int>[134, 86, 24, 2],
    6: <int>[172, 108, 16, 4],
  };
  final spec = specs[version]!;
  final totalCW = spec[0];
  final dataCW = spec[1];
  final ecPerBlock = spec[2];
  final blocks = spec[3];

  const c1Rows = <int>[8, 8, 8, 8, 8, 8, 8, 8, 7, 5, 4, 3, 2, 1, 0];
  const c1Cols = <int>[0, 1, 2, 3, 4, 5, 7, 8, 8, 8, 8, 8, 8, 8, 8];
  var fmt1 = 0;
  var fmt2 = 0;
  for (var i = 0; i < 15; i++) {
    fmt1 = (fmt1 << 1) | (matrix.moduleAt(c1Rows[i], c1Cols[i]) ? 1 : 0);
    final b2 = i < 7
        ? matrix.moduleAt(n - 1 - i, 8)
        : matrix.moduleAt(8, n - 15 + i);
    fmt2 = (fmt2 << 1) | (b2 ? 1 : 0);
  }
  expect(fmt1, fmt2);
  final unmaskedFmt = fmt1 ^ 0x5412;
  expect((unmaskedFmt >> 13) & 0x03, 0); // ECC Level M = 0b00
  final mask = (unmaskedFmt >> 10) & 0x07;
  expect(mask, matrix.maskPattern);
  expect(matrix.moduleAt(4 * version + 9, 8), isTrue);

  final isFn = List<bool>.filled(n * n, false);
  void markFn(int r, int c) {
    if (r >= 0 && r < n && c >= 0 && c < n) {
      isFn[r * n + c] = true;
    }
  }

  for (final a in <List<int>>[
    <int>[0, 0],
    <int>[0, n - 7],
    <int>[n - 7, 0],
  ]) {
    for (var dr = -1; dr <= 7; dr++) {
      for (var dc = -1; dc <= 7; dc++) {
        markFn(a[0] + dr, a[1] + dc);
      }
    }
  }
  if (version >= 2) {
    final coord = 10 + 4 * version;
    for (final ar in <int>[6, coord]) {
      for (final ac in <int>[6, coord]) {
        if (!isFn[ar * n + ac]) {
          for (var dr = -2; dr <= 2; dr++) {
            for (var dc = -2; dc <= 2; dc++) {
              markFn(ar + dr, ac + dc);
            }
          }
        }
      }
    }
  }
  for (var i = 8; i <= n - 9; i++) {
    markFn(6, i);
    markFn(i, 6);
  }
  for (var i = 0; i <= 8; i++) {
    markFn(8, i);
    markFn(i, 8);
  }
  for (var i = 0; i < 8; i++) {
    markFn(8, n - 1 - i);
    markFn(n - 1 - i, 8);
  }

  bool maskBit(int r, int c) {
    switch (mask) {
      case 0:
        return (r + c) % 2 == 0;
      case 1:
        return r % 2 == 0;
      case 2:
        return c % 3 == 0;
      case 3:
        return (r + c) % 3 == 0;
      case 4:
        return ((r ~/ 2) + (c ~/ 3)) % 2 == 0;
      case 5:
        return ((r * c) % 2) + ((r * c) % 3) == 0;
      case 6:
        return (((r * c) % 2) + ((r * c) % 3)) % 2 == 0;
      default:
        return (((r + c) % 2) + ((r * c) % 3)) % 2 == 0;
    }
  }

  final bits = <int>[];
  var col = n - 1;
  var upward = true;
  while (col > 0) {
    if (col == 6) {
      col -= 1;
    }
    for (var step = 0; step < n; step++) {
      final row = upward ? (n - 1 - step) : step;
      for (var dx = 0; dx < 2; dx++) {
        final c = col - dx;
        if (!isFn[row * n + c]) {
          bits.add((matrix.moduleAt(row, c) ^ maskBit(row, c)) ? 1 : 0);
        }
      }
    }
    upward = !upward;
    col -= 2;
  }

  final interleaved = Uint8List(totalCW);
  for (var i = 0; i < totalCW; i++) {
    var byte = 0;
    for (var b = 0; b < 8; b++) {
      byte = (byte << 1) | bits[i * 8 + b];
    }
    interleaved[i] = byte;
  }

  final gfExp = Uint8List(512);
  final gfLog = Uint8List(256);
  var x = 1;
  for (var i = 0; i < 255; i++) {
    gfExp[i] = x;
    gfLog[x] = i;
    x <<= 1;
    if ((x & 0x100) != 0) {
      x ^= 0x11D;
    }
  }
  for (var i = 255; i < 512; i++) {
    gfExp[i] = gfExp[i - 255];
  }
  int gfMul(int a, int b) =>
      (a == 0 || b == 0) ? 0 : gfExp[gfLog[a] + gfLog[b]];

  final dpb = dataCW ~/ blocks;
  final dataBytes = <int>[];
  for (var b = 0; b < blocks; b++) {
    final codeword = <int>[];
    for (var colIdx = 0; colIdx < dpb; colIdx++) {
      final v = interleaved[colIdx * blocks + b];
      codeword.add(v);
      dataBytes.add(v);
    }
    for (var colIdx = 0; colIdx < ecPerBlock; colIdx++) {
      codeword.add(interleaved[dataCW + colIdx * blocks + b]);
    }
    for (var rootIdx = 0; rootIdx < ecPerBlock; rootIdx++) {
      final root = gfExp[rootIdx];
      var eval = 0;
      for (final coeff in codeword) {
        eval = gfMul(eval, root) ^ coeff;
      }
      expect(
        eval,
        0,
        reason: 'RS syndrome non-zero for V$version blk $b root $rootIdx',
      );
    }
  }

  final dataBits = <int>[];
  for (final byte in dataBytes) {
    for (var b = 7; b >= 0; b--) {
      dataBits.add((byte >> b) & 1);
    }
  }
  int readBits(int offset, int count) {
    var v = 0;
    for (var i = 0; i < count; i++) {
      v = (v << 1) | dataBits[offset + i];
    }
    return v;
  }

  expect(readBits(0, 4), 0x04);
  final length = readBits(4, 8);
  final outBytes = List<int>.generate(
    length,
    (int i) => readBits(12 + i * 8, 8),
  );
  return utf8.decode(outBytes);
}

void main() {
  group('QrMatrix & QrCodeWidget (ISO/IEC 18004 V1–V6)', () {
    test('matches Annex I RS vector, BCH format words, and round-trips V1–V6', () {
      final annexI = Uint8List.fromList(const <int>[
        16, 32, 12, 86, 97, 128, 236, 17, 236, 17, 236, 17, 236, 17, 236, 17,
      ]);
      expect(
        QrMatrix.encodeReedSolomon(annexI, 10),
        orderedEquals(const <int>[165, 36, 212, 193, 237, 54, 199, 135, 44, 85]),
      );

      const expectedFmt = <int>[
        0x5412, 0x5125, 0x5E7C, 0x5B4B, 0x45F9, 0x40CE, 0x4F97, 0x4AA0,
      ];
      for (var mask = 0; mask < 8; mask++) {
        expect(QrMatrix.computeFormatBits(mask), expectedFmt[mask]);
      }

      final samples = <int, String>{
        1: 'PAIR:ABCDEF123',
        2: 'seaow://pair?code=26BYTES!',
        3: 'seaow://connect/pair?code=ABC123',
        4: List<String>.filled(62, '4').join(),
        5: List<String>.filled(84, '5').join(),
        6: List<String>.filled(106, '6').join(),
      };
      for (final entry in samples.entries) {
        final matrix = QrMatrix.encode(entry.value);
        expect(matrix.version, entry.key);
        expect(matrix.size, 17 + 4 * entry.key);
        expect(_decodeQrMatrixAndVerifySyndromes(matrix), entry.value);
      }

      final uriQr = QrMatrix.encode('seaow://connect/pair?code=ABC123');
      expect(uriQr.size, 29);
      for (var i = 0; i < 7; i++) {
        expect(uriQr.moduleAt(0, i), isTrue);
        expect(uriQr.moduleAt(6, i), isTrue);
        expect(uriQr.moduleAt(7, i), isFalse);
      }
      for (var i = 8; i <= 20; i++) {
        expect(uriQr.moduleAt(6, i), i.isEven);
        expect(uriQr.moduleAt(i, 6), i.isEven);
      }
      for (var dr = -2; dr <= 2; dr++) {
        for (var dc = -2; dc <= 2; dc++) {
          expect(
            uriQr.moduleAt(22 + dr, 22 + dc),
            math.max(dr.abs(), dc.abs()) != 1,
          );
        }
      }

      expect(QrMatrix.tryEncode(''), isNull);
      expect(QrMatrix.tryEncode('x' * 107), isNull);
      expect(() => QrMatrix.encode(''), throwsArgumentError);
    });

    testWidgets('QrCodeWidget renders on #FFFFFF plate and falls back cleanly', (
      WidgetTester tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: const Scaffold(
            body: Center(
              child: QrCodeWidget(
                data: 'seaow://connect/pair?code=ABC123',
                size: 160.0,
              ),
            ),
          ),
        ),
      );
      final painter =
          tester
                  .widget<CustomPaint>(find.byKey(QrCodeWidget.canvasKey))
                  .painter!
              as QrCodePainter;
      expect(painter.backgroundColor.toARGB32(), 0xFFFFFFFF);
      expect(
        painter.moduleColor.toARGB32(),
        SeaowLightColors.onSurface.toARGB32(),
      );
      expect(painter.matrix.version, 3);
      final rimBox = tester.widget<DecoratedBox>(
        find.ancestor(
          of: find.byKey(QrCodeWidget.canvasKey),
          matching: find.byType(DecoratedBox),
        ),
      );
      expect(rimBox.position, DecorationPosition.foreground);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildCremaLightTheme(),
          home: const Scaffold(body: Center(child: QrCodeWidget(data: ''))),
        ),
      );
      expect(find.byKey(QrCodeWidget.fallbackKey), findsOneWidget);
      expect(find.byKey(QrCodeWidget.canvasKey), findsNothing);

      // Verify 64px V6 raster decodes bit-exact at every geometric module center.
      final v6Matrix = QrMatrix.encode(List<String>.filled(106, '6').join());
      final rec = ui.PictureRecorder();
      final v6Painter = QrCodePainter(matrix: v6Matrix);
      v6Painter.paint(Canvas(rec), const Size.square(64.0));
      final pic = rec.endRecording();
      final img = await tester.runAsync(() => pic.toImage(64, 64));
      final bytes = await tester.runAsync(
        () => img!.toByteData(format: ui.ImageByteFormat.rawRgba),
      );
      pic.dispose();
      img!.dispose();
      final rgba = bytes!.buffer.asUint8List();
      final modulePx = 64.0 / (v6Matrix.size + 8);
      for (var r = 0; r < v6Matrix.size; r++) {
        for (var c = 0; c < v6Matrix.size; c++) {
          final px = ((4 + c + 0.5) * modulePx).floor().clamp(0, 63);
          final py = ((4 + r + 0.5) * modulePx).floor().clamp(0, 63);
          final red = rgba[(py * 64 + px) * 4];
          expect(red < 128, v6Matrix.moduleAt(r, c));
        }
      }
    });
  });

  group('SeaowApp Cross-Feature Integration (T3-06, T3-07, T3-08, T2-F08-05)', () {
    testWidgets(
      'T3-06 & T2-F08-05: live theme/locale toggle, zero scrollbars, zero brand text, zero 1.3x overflow',
      (WidgetTester tester) async {
        final bridge = SeaowCoreBridge(transport: FakeCoreTransport());
        final app = AppController(bridge: bridge, isDesktop: true);
        addTearDown(() async {
          await app.shutdown();
          app.dispose();
        });

        await tester.pumpWidget(
          MediaQuery(
            data: const MediaQueryData(
              size: Size(412.0, 915.0),
              textScaler: TextScaler.linear(1.3),
            ),
            child: SeaowApp(controller: app, forceDesktopShell: false),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byType(Scrollbar), findsNothing);
        expect(find.byType(RawScrollbar), findsNothing);
        expect(find.byType(SeaowEmblem), findsOneWidget);
        for (final text in tester.widgetList<Text>(find.byType(Text))) {
          expect(text.data?.toLowerCase().contains('seaow') ?? false, isFalse);
        }

        await app.settings.setThemePreference(SeaowThemePreference.crema);
        await app.settings.setLocale(SeaowLocale.en);
        await tester.pumpAndSettle();
        final matApp = tester.widget<MaterialApp>(find.byType(MaterialApp));
        expect(matApp.locale, const Locale('en'));
        expect(
          tester
              .widget<Scaffold>(
                find.byKey(const ValueKey<String>('mobile_shell_root')),
              )
              .backgroundColor
              ?.toARGB32(),
          SeaowLightColors.surface.toARGB32(),
        );
        expect(find.text('Home'), findsOneWidget);
        expect(find.text('Library'), findsOneWidget);

        for (final viewport in const <Size>[
          Size(1440.0, 900.0),
          Size(372.0, 128.0),
        ]) {
          await tester.pumpWidget(
            MediaQuery(
              data: MediaQueryData(
                size: viewport,
                textScaler: const TextScaler.linear(1.3),
              ),
              child: SeaowApp(controller: app, forceDesktopShell: true),
            ),
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
          expect(
            find.byKey(const ValueKey<String>('desktop_shell_root')),
            findsOneWidget,
          );
        }
      },
    );

    testWidgets(
      'T3-07 & T3-08: PlayerController drives PixelWaveScrubber and LyricsPanel live',
      (WidgetTester tester) async {
        final transport = FakeCoreTransport();
        var pollPosition = 12.0;
        transport.registerHandler(
          'desktop_audio_poll_state',
          (_) => <String, dynamic>{
            'playing': true,
            'buffering': false,
            'positionSecs': pollPosition,
            'durationSecs': 120.0,
            'volume': 80,
            'muted': false,
          },
        );
        final bridge = SeaowCoreBridge(transport: transport);
        final app = AppController(
          bridge: bridge,
          isDesktop: true,
          desktopAudioPollInterval: const Duration(hours: 1),
        );
        addTearDown(() async {
          await app.shutdown();
          app.dispose();
        });

        const track = TrackItem(
          id: 'vid_42',
          title: 'Espresso Breeze',
          artist: 'Riyu',
          durationSeconds: 120,
        );
        final lyrics = LyricsData(
          synced: true,
          lines: List<LyricLine>.generate(
            20,
            (int i) => LyricLine(text: 'Synced verse $i', startMs: i * 5000),
          ),
        );

        await app.player.loadQueue(<TrackItem>[track], autoPlay: true);
        await app.player.pollDesktopOnce();

        final scrollCtrl = ScrollController();
        addTearDown(scrollCtrl.dispose);

        await tester.pumpWidget(
          ListenableBuilder(
            listenable: Listenable.merge(<Listenable>[
              app.settings,
              app.player,
            ]),
            builder: (BuildContext _, Widget? _) {
              final dark =
                  app.settings.themePreference != SeaowThemePreference.crema;
              return MaterialApp(
                theme: dark ? buildEspressoDarkTheme() : buildCremaLightTheme(),
                home: Scaffold(
                  body: Column(
                    children: <Widget>[
                      SeaowPlayFab(
                        playing: app.player.state.playing,
                        buffering: app.player.state.buffering,
                        onPressed: () {},
                      ),
                      PixelWaveScrubber(
                        positionSeconds: app.player.state.positionSeconds,
                        durationSeconds: app.player.state.durationSeconds,
                        playing: app.player.state.playing,
                        buffering: app.player.state.buffering,
                        onSeek: (_) {},
                      ),
                      Expanded(
                        child: LyricsPanel(
                          lyrics: lyrics,
                          positionSeconds: app.player.state.positionSeconds,
                          strings: app.strings,
                          scrollController: scrollCtrl,
                        ),
                      ),
                    ],
                  ),
                ),
              );
            },
          ),
        );
        await tester.pump(const Duration(milliseconds: 250));

        final painter1 =
            tester
                    .widget<CustomPaint>(
                      find.byKey(PixelWaveScrubber.canvasKey),
                    )
                    .painter!
                as PixelWaveScrubberPainter;
        expect(painter1.progress, closeTo(0.10, 0.02));
        expect(
          painter1.activeColor.toARGB32(),
          SeaowDarkColors.primary.toARGB32(),
        );

        pollPosition = 72.0;
        await app.player.pollDesktopOnce();
        await app.settings.setThemePreference(SeaowThemePreference.crema);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 450));

        final painter2 =
            tester
                    .widget<CustomPaint>(
                      find.byKey(PixelWaveScrubber.canvasKey),
                    )
                    .painter!
                as PixelWaveScrubberPainter;
        expect(painter2.progress, closeTo(0.60, 0.02));
        expect(
          painter2.activeColor.toARGB32(),
          SeaowLightColors.primary.toARGB32(),
        );
        expect(scrollCtrl.offset, greaterThan(0.0));

        await tester.pumpWidget(const SizedBox.shrink());
      },
    );
  });
}
